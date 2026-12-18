#!/usr/bin/env bash
# libclang_rt.$name.a for the Linux iOS build (#954): Xcode's clang ships the compiler runtime (the builtins C code from LLVM's compiler-rt:
# 128-bit arithmetic, the @available version check) and the SDK xtool extracts has none. Builds the builtins from LLVM's source (nix
# pinned: $IOS_COMPILER_RT_SRC) into build/xtool/rt/libclang_rt.$name.a. Run by scripts/ios-xtool.sh when it is missing.
set -euo pipefail
cd "$(dirname "$0")/.."
src=$IOS_COMPILER_RT_SRC/lib/builtins
name=${IOS_RT_NAME:-ios}
out=apps/ios/build/${IOS_LIBDIR:-xtool}/rt
rm -rf "$out"; mkdir -p "$out/obj"
cc=$PWD/scripts/ios-xtool-cc.sh
flags=(-O2 -fno-builtin -fPIC -fvisibility=hidden -DVISIBILITY_HIDDEN -I"$src" -DHAVE_SYSTEM_CXX_HEADERS=0)
ok=0
for f in "$src"/*.c "$src"/aarch64/*.S "$src"/aarch64/*.c; do
    [ -f "$f" ] || continue
    case "$(basename "$f")" in
        # Not for Darwin or not needed by the app.
        emutls.c|gcc_personality_v0.c|eprintf.c|enable_execute_stack.c|trampoline_setup.c|atomic.c|cpu_model.c|*fmv*) continue ;;
    esac
    if "$cc" "${flags[@]}" -c "$f" -o "$out/obj/$(basename "$f").o" 2>"$out/err.txt"; then ok=$((ok + 1)); else echo "skipped $(basename "$f")" >&2; fi
done
llvm-ar rcs "$out/libclang_rt.$name.a" "$out"/obj/*.o
echo "built $out/libclang_rt.$name.a from $ok files"
