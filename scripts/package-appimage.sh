#!/usr/bin/env bash
# Makes the lean Linux AppImage of the desktop app (#885): an AppDir holding
# the stripped release program, its .desktop file and icon, and the shared
# libraries it links that a distribution does not have (on a build from the
# flake: its glibc, glib, sound and SQLite; Vulkan, Wayland, X11 and the GPU
# drivers come from the host, like other AppImages). appimagetool packs it.
#
#   scripts/package-appimage.sh [binary]        (default target/release/morpheus-desktop)
#   scripts/package-appimage.sh --check-size <AppImage>
#
# Prints the image's path. Used by CI (linux.yml: nix build .#appimage) and by
# hand; MORPHEUS_APPIMAGE_MAX_MB is the size the image may not grow past, and
# MORPHEUS_APPIMAGE_RUNTIME names the type-2 runtime (else appimagetool
# downloads one).
set -euo pipefail
unset ZIP ZIPOPT
repo=$(cd "$(dirname "$0")/.." && pwd)

strip=${STRIP:-strip}
patchelf=${PATCHELF:-patchelf}
ldd=${LDD:-ldd}
appimagetool=${APPIMAGETOOL:-appimagetool}
runtime=${MORPHEUS_APPIMAGE_RUNTIME:-}
max_mb=${MORPHEUS_APPIMAGE_MAX_MB:-180}
version=${MORPHEUS_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo/Cargo.toml" | head -1)}
icon=${MORPHEUS_ICON:-$repo/apps/desktop/icons/icon.png}
out=${DIST:-$repo/dist}

check_size() { # image
    [ -f "$1" ] || { echo "no AppImage at $1" >&2; exit 1; }
    local bytes mb
    bytes=$(wc -c < "$1")
    mb=$(( bytes / 1000000 ))
    echo "AppImage size: $mb MB (limit ${max_mb} MB)" >&2
    if [ "$mb" -gt "$max_mb" ]; then
        echo "too big: $1 is $mb MB, past the ${max_mb} MB limit (raise MORPHEUS_APPIMAGE_MAX_MB only if that is intended)" >&2
        exit 1
    fi
}

if [ "${1:-}" = "--check-size" ]; then
    check_size "${2:?usage: scripts/package-appimage.sh --check-size <AppImage>}"
    exit 0
fi

bin=${1:-${MORPHEUS_APPIMAGE_BINARY:-$repo/target/release/morpheus-desktop}}
[ -f "$bin" ] || {
    echo "build it first: cargo build --release -p morpheus-desktop --locked (or nix build .#appimage)" >&2
    exit 1
}
[ -f "$icon" ] || { echo "no icon at $icon" >&2; exit 1; }
command -v "$appimagetool" >/dev/null || { echo "no appimagetool on PATH (or APPIMAGETOOL=...)" >&2; exit 1; }

name="morpheus-$version-linux-x86_64"
work=$(mktemp -d "${TMPDIR:-/tmp}/morpheus-appimage.XXXXXX")
trap 'chmod -R u+w "$work" 2>/dev/null; rm -rf "$work"' EXIT
appdir=$work/AppDir
mkdir -p "$appdir/usr/bin" "$appdir/usr/lib" "$appdir/usr/share/icons/hicolor/1024x1024/apps"

cp "$bin" "$appdir/usr/bin/morpheus-desktop"
chmod u+w "$appdir/usr/bin/morpheus-desktop"
# No debug symbols or symbol table in the image: the program only.
"$strip" --strip-all "$appdir/usr/bin/morpheus-desktop"

interpreter=$("$patchelf" --print-interpreter "$appdir/usr/bin/morpheus-desktop" 2>/dev/null || true)
bundling_glibc=0
case "$interpreter" in
    /lib/* | /lib64/* | /usr/lib/*) ;;
    *) bundling_glibc=1 ;; # the Nix loader: carry it and its glibc
esac

# The libraries the host does not have: everything outside /lib, /lib64 and
# /usr/lib, followed into their own dependencies. A cargo release build (CI,
# scripts/package-linux.sh) links only the distribution's libraries and brings
# none; a build from the flake links the Nix store's, which are bundled.
declare -A copied=()
queue=("$appdir/usr/bin/morpheus-desktop")
while [ "${#queue[@]}" -gt 0 ]; do
    file=${queue[0]}
    queue=("${queue[@]:1}")
    while read -r soname path; do
        [ -n "$soname" ] || continue
        if [ "$soname" = "not-found" ]; then
            echo "missing $path, needed by $file" >&2
            exit 1
        fi
        case "$path" in
            /lib/* | /lib64/* | /usr/lib/*) continue ;; # the distribution's
        esac
        [ -n "${copied[$soname]:-}" ] && continue
        copied[$soname]=$path
        cp -L "$path" "$appdir/usr/lib/$soname"
        chmod u+w "$appdir/usr/lib/$soname"
        queue+=("$appdir/usr/lib/$soname")
    done < <("$ldd" "$file" 2>/dev/null | awk '
        /=> not found/ { print "not-found", $1; next }
        /=> \// { n=split($1,a,"/"); print a[n], $3; next }
        /^[ \t]*\// { n=split($1,a,"/"); print a[n], $1 }
    ')
done

if [ "$bundling_glibc" = 1 ]; then
    # run through the Nix loader: the binary's interpreter is a store path a
    # plain box does not have. NSS (DNS for the homeserver) and gconv live in
    # the same glibc.
    glibc_dir=$(dirname "$interpreter")
    cp -L "$interpreter" "$appdir/usr/lib/ld-linux-x86-64.so.2"
    for lib in "$glibc_dir"/libnss_*.so* "$glibc_dir"/libresolv.so*; do
        [ -e "$lib" ] && cp -L "$lib" "$appdir/usr/lib/"
    done
    if [ -d "$glibc_dir/gconv" ]; then
        cp -rL "$glibc_dir/gconv" "$appdir/usr/lib/gconv"
        chmod -R u+w "$appdir/usr/lib/gconv"
    fi
fi

# The program finds the bundled libraries beside it; each library finds the
# others in its own folder. (An absolute Nix store path would not exist there.)
chmod -R u+w "$appdir/usr/lib"
"$patchelf" --set-rpath '$ORIGIN/../lib' "$appdir/usr/bin/morpheus-desktop"
for lib in "$appdir/usr/lib"/*.so*; do
    [ -f "$lib" ] || continue
    case "$lib" in */ld-linux-*) continue ;; esac # the loader must not be patched
    "$patchelf" --set-rpath '$ORIGIN' "$lib"
done

# The app's entry point: the Nix loader when it is carried (no interpreter a
# distribution has), the program otherwise. PULSE_PROP and
# MIMALLOC_PURGE_DELAY are what the program sets on its own first launch;
# setting them here skips that re-exec, which would need the loader as the
# binary's interpreter.
cat > "$appdir/AppRun" <<'RUN'
#!/bin/sh
HERE=${APPDIR:-$(dirname "$(readlink -f "$0")")}
export PULSE_PROP="${PULSE_PROP:-state.restore-props=false}"
export MIMALLOC_PURGE_DELAY="${MIMALLOC_PURGE_DELAY:-0}"
if [ -d "$HERE/usr/lib/gconv" ]; then
    export GCONV_PATH="$HERE/usr/lib/gconv"
fi
if [ -x "$HERE/usr/lib/ld-linux-x86-64.so.2" ]; then
    # The bundled glibc loader does not know a distribution's multiarch
    # folders: give it the host's, where Vulkan, Wayland, X11 and the GPU
    # drivers live (and anything the person put in LD_LIBRARY_PATH).
    exec "$HERE/usr/lib/ld-linux-x86-64.so.2" \
        --library-path "$HERE/usr/lib:/usr/lib/x86_64-linux-gnu:/lib/x86_64-linux-gnu:/usr/lib64:/usr/lib:/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" \
        "$HERE/usr/bin/morpheus-desktop" "$@"
fi
exec "$HERE/usr/bin/morpheus-desktop" "$@"
RUN
chmod +x "$appdir/AppRun"

cp "$icon" "$appdir/morpheus.png"
cp "$icon" "$appdir/usr/share/icons/hicolor/1024x1024/apps/morpheus.png"
ln -s morpheus.png "$appdir/.DirIcon"
cat > "$appdir/morpheus.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Morpheus
GenericName=Matrix client
Comment=Chat, voice and video on Matrix
Exec=morpheus-desktop %u
Icon=morpheus
Terminal=false
Categories=Network;InstantMessaging;Chat;
StartupWMClass=morpheus-desktop
MimeType=x-scheme-handler/matrix;
X-AppImage-Version=$version
DESKTOP

mkdir -p "$out"
target=$out/$name.AppImage
rm -f "$target"
# appimagetool is itself an AppImage: extract and run it where FUSE is absent.
# A Nix build cannot download the type-2 runtime it would otherwise fetch, so
# the flake (and the dev shell) name the pinned one.
if [ -n "$runtime" ]; then
    ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 VERSION=$version \
        "$appimagetool" --no-appstream --runtime-file "$runtime" "$appdir" "$target" >&2
else
    ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 VERSION=$version \
        "$appimagetool" --no-appstream "$appdir" "$target" >&2
fi

check_size "$target"
echo "$target"
