{
  description = "Morpheus - a Discord-style Matrix client in Rust (GPUI desktop, Dioxus phone)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # Splits the package build into the dependencies (their own derivation, rebuilt only when Cargo.lock or a manifest changes) and the
    # workspace itself (#940).
    crane.url = "github:ipetkov/crane";
    # A newer Swift for the iOS shell only (#954): xtool 2 passes --experimental-build-dylibs-as-frameworks, which the Swift (6.2) of the
    # main nixpkgs lacks. Locked on its own, so updating nixpkgs does not move it.
    nixpkgs-swift.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs =
    { nixpkgs, nixpkgs-swift, rust-overlay, crane, ... }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forEachSystem =
        f:
        nixpkgs.lib.genAttrs systems (
          system:
          f (
            import nixpkgs {
              inherit system;
              overlays = [ rust-overlay.overlays.default ];
              config = {
                allowUnfree = true;
                android_sdk.accept_license = true;
              };
            }
          )
        );

      # Calls' hardware video codecs (webrtc-sys): it builds VAAPI (Intel,
      # AMD) when pkg-config finds libva and NVENC/NVDEC when it finds
      # cuda.h. Both are dlopened at run time from the system's drivers
      # (/run/opengl-driver/lib on NixOS), so only headers are needed:
      # libva's dev output, and cuda.h on its own (the NvCodec sources
      # bring the rest) rather than CUDA's runtime or toolkit. cuda_cudart is
      # unfree, but only this header is copied out of it: it isn't in any
      # runtime closure.
      hwCodecEnvFor =
        pkgs:
        let
          cudaHeaders = pkgs.runCommand "cuda-headers" { } ''
            install -Dm644 ${pkgs.cudaPackages.cuda_cudart}/include/cuda.h $out/include/cuda.h
          '';
        in
        {
          CUDA_PATH = "${cudaHeaders}";
        };

      # Native libraries the GPUI desktop app links and loads at run time
      # (Wayland, X11 and Vulkan for the window, fontconfig and freetype for
      # text, sound, and what libwebrtc loads for calls and screen capture).
      desktopLibsFor =
        pkgs: with pkgs; [
          wayland
          libxkbcommon # also libxkbcommon-x11
          libxcb
          libx11
          libxext
          libxfixes
          libxdamage
          libxrandr
          libxcomposite
          libxtst
          libdrm
          libgbm
          libGL
          vulkan-loader
          fontconfig
          freetype
          openssl
          sqlite
          alsa-lib # call audio and sounds (cpal, rodio)
          libpulseaudio
          pipewire
        ];

      # The AppImage type-2 runtime appimagetool appends to an image. It would
      # download it while making the image, which a Nix build cannot.
      appimageRuntimeFor =
        pkgs:
        pkgs.fetchurl {
          url = "https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64";
          hash = "sha256-YXqncxTVfIuOT66cPws1r3sw1VKctp6Y9k+SUQ7ZikY=";
        };

      # appimagetool (#885) is not in this nixpkgs pin: the AppImage project's
      # own continuous release, pinned. It is itself a type-2 AppImage, so it
      # is run extracted (no FUSE in a Nix build or on CI).
      appimagetoolFor =
        pkgs:
        pkgs.stdenv.mkDerivation {
          pname = "appimagetool";
          version = "continuous";
          src = pkgs.fetchurl {
            url = "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage";
            hash = "sha256-6MEWnEr2bDGE1+4RBxPUvgS+/mcfo1jiwVke6EBVOwM=";
          };
          dontUnpack = true;
          # The file is an ELF runtime with the squashfs appended: the fixup
          # phase's strip would throw the squashfs away.
          dontStrip = true;
          dontPatchELF = true;
          # Run it extracted: there is no FUSE in a Nix build or on CI (and
          # scripts/package-appimage.sh sets this too).
          installPhase = ''
            install -Dm755 $src $out/bin/appimagetool
          '';
          meta = {
            description = "Turns an AppDir into a type-2 AppImage";
            homepage = "https://github.com/AppImage/appimagetool";
            license = pkgs.lib.licenses.mit;
            platforms = [ "x86_64-linux" ];
            mainProgram = "appimagetool";
          };
        };
    in
    {
      formatter = forEachSystem (pkgs: pkgs.nixfmt-rfc-style);

      # `nix build` / `nix run`: the desktop app, for installing on NixOS
      # (github:noahpro99/morpheus). The GPUI app, built with cargo: its fonts and
      # icons are inside the binary.
      packages = nixpkgs.lib.genAttrs [ "x86_64-linux" ] (
        system:
        let
          pkgs = import nixpkgs {
            inherit system;
            overlays = [ rust-overlay.overlays.default ];
            # Only CUDA packages (their evaluation for cuda.h pulls in siblings);
            # none is in the runtime closure.
            config.allowUnfreePredicate = p: builtins.any (l: (l.shortName or "") == "CUDA EULA") (nixpkgs.lib.toList (p.meta.license or [ ]));
          };
          inherit (pkgs) lib;
          toolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
          craneLib = (crane.mkLib pkgs).overrideToolchain toolchain;
          clang = pkgs.llvmPackages_21.clang;
          desktopLibs = desktopLibsFor pkgs;
          appimagetool = appimagetoolFor pkgs;
          # LiveKit's prebuilt libwebrtc (calls), which webrtc-sys would
          # download while building: the tag is webrtc-sys-build's WEBRTC_TAG.
          webrtc = pkgs.fetchzip {
            url = "https://github.com/livekit/rust-sdks/releases/download/webrtc-89d790b/webrtc-linux-x64-release.zip";
            hash = "sha256-qsjhLygyCqIJrk0PMxoP2aoUdd3DPvtFtYrlIOBLpx0=";
          };
          # DeepFilterNet's model (crates/call), which deep_filter includes from
          # its repository outside the crate, so cargo vendoring leaves it out.
          dfModel = pkgs.fetchurl {
            url = "https://github.com/Rikorose/DeepFilterNet/raw/7b14b895fe7fc42cab72b4a4c1e49c982bd6404b/models/DeepFilterNet3_onnx.tar.gz";
            hash = "sha256-yU2R9wkRAByUbg+rtKqa3DcEX0WgO1YAjLDIJEy2NhY=";
          };
          desktopItem = pkgs.makeDesktopItem {
            name = "morpheus";
            desktopName = "Morpheus";
            genericName = "Matrix client";
            comment = "Chat, voice and video on Matrix";
            exec = "morpheus %u";
            icon = "morpheus";
            categories = [
              "Network"
              "InstantMessaging"
              "Chat"
            ];
            # The window's app id, so a launcher or dock matches the window to this entry.
            startupWMClass = "morpheus-desktop";
            # matrix: links open in Morpheus (passed to the running one).
            mimeTypes = [ "x-scheme-handler/matrix" ];
          };
          version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package.version;
          src = lib.fileset.toSource {
            root = ./.;
            fileset = lib.fileset.unions [
              ./Cargo.toml
              ./Cargo.lock
              ./rust-toolchain.toml
              ./apps/desktop
              ./apps/launcher
              ./crates/core
              ./crates/call
              ./crates/view-model
              ./crates/video
              ./crates/ffi
              ./vendor # the patched gpui and xattr
            ];
          };
          # Every dependency, vendored from Cargo.lock. DeepFilterNet (crates/call) is a git dependency whose model deep_filter
          # includes from its repository outside the crate (../../models from its src), where cargo vendoring leaves it out: it is put
          # next to the vendored crates, where that path ends.
          cargoVendorDir = craneLib.vendorCargoDeps {
            cargoLock = ./Cargo.lock;
            outputHashes."git+https://github.com/Rikorose/DeepFilterNet?rev=7b14b895fe7fc42cab72b4a4c1e49c982bd6404b#7b14b895fe7fc42cab72b4a4c1e49c982bd6404b" = "sha256-27iMSscu9QLrWbhjJfI5+xVWBekFg9UY2SVkmWTzqIQ=";
            overrideVendorGitCheckout =
              ps: drv:
              if lib.any (p: p.name == "deep_filter") ps then
                drv.overrideAttrs (old: {
                  postInstall = (old.postInstall or "") + ''
                    install -Dm644 ${dfModel} $out/models/DeepFilterNet3_onnx.tar.gz
                  '';
                })
              else
                drv;
          };
          commonArgs = {
            pname = "morpheus";
            inherit version src cargoVendorDir;
            strictDeps = true;
            nativeBuildInputs = [
              pkgs.pkg-config
              pkgs.cmake # aws-lc-sys
              pkgs.nasm # OpenH264 (videos)
              clang # webrtc-sys runs clang++ itself
              pkgs.makeWrapper
              pkgs.copyDesktopItems
            ];
            # glib: crates/call (the screen-capture portal on Linux).
            # libva: VAAPI video (webrtc-sys builds it when pkg-config finds it).
            buildInputs = desktopLibs ++ [
              pkgs.glib
              pkgs.libva
            ];
            cargoExtraArgs = "--package morpheus-desktop";

            LK_CUSTOM_WEBRTC = webrtc;
            # cuda.h for NVENC/NVDEC, as in the dev shell.
            inherit (hwCodecEnvFor pkgs) CUDA_PATH;
            # As in the dev shell: libwebrtc is built against Chromium's libc++.
            CC_x86_64_unknown_linux_gnu = "${clang}/bin/clang";
            CXX_x86_64_unknown_linux_gnu = "${clang}/bin/clang++";
            dontUseCmakeConfigure = true;
            # Newer nixpkgs' cargo setup hook forces -sys crates onto system
            # libraries (AWS_LC_SYS_USE_SYSTEM, ZSTD_SYS_USE_PKG_CONFIG, ...),
            # some of which nixpkgs lacks in a usable form: keep the crates'
            # own bundled builds, as with this flake's pinned nixpkgs.
            # (the crates are built by crane here, not nixpkgs' cargo hook, which would force them: none to switch off.)
            # aws-lc-sys's cc builder gives clang (the CC above) the GNU-as-only
            # `-Wa,--debug-prefix-map` in release builds; its cmake build doesn't.
            AWS_LC_SYS_CMAKE_BUILDER = "1";
            doCheck = false;
          };
          # The dependencies are built from a stub of the workspace (its manifests and lock only), so a change of the crates' code does not
          # rebuild them. The patched crates under vendor/ stay whole (the stubs of a patch lack what the crates using it call).
          cargoArtifacts = craneLib.buildDepsOnly (
            commonArgs
            // {
              dummySrc = craneLib.mkDummySrc {
                inherit src;
                extraDummyScript = ''
                  rm -rf $out/vendor
                  cp -r --no-preserve=mode ${./vendor} $out/vendor
                '';
              };
            }
          );
          morpheus = craneLib.buildPackage (commonArgs // {
            inherit cargoArtifacts;
            # cargo's install hook puts the binary in bin/; it moves to lib/ and
            # bin/morpheus becomes the wrapper (postFixup).
            postInstall = ''
              mkdir -p $out/lib/morpheus
              mv $out/bin/morpheus-desktop $out/lib/morpheus/
              install -Dm644 apps/desktop/icons/icon.png $out/share/icons/hicolor/1024x1024/apps/morpheus.png
              install -Dm644 apps/desktop/icons/icon.svg $out/share/icons/hicolor/scalable/apps/morpheus.svg
            '';

            desktopItems = [ desktopItem ];
            # One wrapper, with what is loaded at run time: the window system
            # (Wayland, X11, Vulkan, GL), sound, screen capture.
            postFixup = ''
              makeWrapper $out/lib/morpheus/morpheus-desktop $out/bin/morpheus \
                --prefix LD_LIBRARY_PATH : "${lib.makeLibraryPath (desktopLibs ++ [ pkgs.libva ])}:${pkgs.addDriverRunpath.driverLink}/lib"
            '';

            meta = {
              description = "A Discord-style Matrix client";
              homepage = "https://github.com/noahpro99/morpheus";
              license = with lib.licenses; [
                mit
                asl20
              ];
              mainProgram = "morpheus";
              platforms = [ "x86_64-linux" ];
            };
          });

          # The lean Linux AppImage (#885): the flake's own release build,
          # stripped, with its .desktop file, icon and only the libraries a
          # distribution lacks, packed by scripts/package-appimage.sh with
          # appimagetool (not a whole-closure bundler such as `nix bundle`).
          # The size limit is checked while it is made (180 MB; about 90 MB).
          appimage = pkgs.stdenv.mkDerivation {
            pname = "morpheus-appimage";
            inherit (morpheus) version;
            dontUnpack = true;
            # The output is a finished AppImage (an ELF runtime with the
            # squashfs appended): the fixup phase must not strip or re-RPATH it.
            dontStrip = true;
            dontPatchELF = true;
            nativeBuildInputs = with pkgs; [
              bash
              binutils
              file
              glibc.bin # ldd
              patchelf
              appimagetool
            ];
            buildPhase = ''
              runHook preBuild
              export HOME=$TMPDIR
              export MORPHEUS_VERSION=${morpheus.version}
              export MORPHEUS_ICON=${./apps/desktop/icons/icon.png}
              export MORPHEUS_APPIMAGE_RUNTIME=${appimageRuntimeFor pkgs}
              export DIST=$TMPDIR/dist
              bash ${./scripts/package-appimage.sh} ${morpheus}/lib/morpheus/morpheus-desktop
              runHook postBuild
            '';
            installPhase = ''
              mkdir -p $out
              cp $TMPDIR/dist/*.AppImage $out/
            '';
            meta = {
              description = "The Linux AppImage of the Morpheus desktop app";
              homepage = morpheus.meta.homepage;
              license = morpheus.meta.license;
              platforms = [ "x86_64-linux" ];
            };
          };
        in
        {
          inherit morpheus appimagetool appimage cargoArtifacts cargoVendorDir;
          default = morpheus;
        }
      );

      devShells = forEachSystem (
        pkgs:
        let
          toolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;

          desktopLibs = desktopLibsFor pkgs;

          hwCodecEnv = hwCodecEnvFor pkgs;

          tools = with pkgs; [
            cargo-sweep # scripts/prune-target.sh
            sccache # shared Rust compile cache across git worktrees
            mold # fast parallel linker for Linux host builds
            just
            pkg-config
            cmake # aws-lc-sys (rustls backend used by matrix-sdk)
            nasm # OpenH264's x86 assembly (videos; plain C without it)
            jq
            curl
            docker-compose
            grim # window screenshots for e2e tests (Wayland)
            # The private audio server of every test run (#845): its own
            # pipewire, wireplumber and pulse, on its own bus.
            pipewire
            wireplumber
            dbus # dbus-run-session
            # The AppImage packager (#885): strip/readelf, patchelf and ldd, and
            # `file` and appimagetool (pinned by the flake, not in nixpkgs).
            pkgs.binutils
            pkgs.patchelf
            pkgs.file
            pkgs.glibc.bin
          ] ++ pkgs.lib.optionals pkgs.stdenv.hostPlatform.isx86_64 [ (appimagetoolFor pkgs) ];

          commonEnv = {
            LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (desktopLibs ++ [ pkgs.libva ]);
            # appimagetool is an AppImage: run it extracted (scripts/package-appimage.sh
            # sets this for itself too; here for running it by hand), and give it
            # the flake's pinned type-2 runtime instead of one downloaded while
            # the image is made (#885).
            APPIMAGE_EXTRACT_AND_RUN = "1";
            MORPHEUS_APPIMAGE_RUNTIME = "${appimageRuntimeFor pkgs}";
            # Vulkan's validation layer, found but off unless asked for:
            # MORPHEUS_GPU_VALIDATION=1 (or VK_INSTANCE_LAYERS=VK_LAYER_KHRONOS_validation).
            VK_ADD_LAYER_PATH = "${pkgs.vulkan-validation-layers}/share/vulkan/explicit_layer.d";
            # Calls: libwebrtc (webrtc-sys) is built against Chromium's libc++ and
            # needs a recent clang for the host; gcc stays the default elsewhere.
            CC_x86_64_unknown_linux_gnu = "${pkgs.llvmPackages_21.clang}/bin/clang";
            CXX_x86_64_unknown_linux_gnu = "${pkgs.llvmPackages_21.clang}/bin/clang++";
          };

          shellHook = ''
            # The dev homeserver; a lane (local-run.sh --lane android2, desktop: :8009; phone2: :8010) names its server and keeps it: a value set by the shell itself overrode it, and the harness then made rooms on :8008 while the phone was on :8009 (#575).
            export MORPHEUS_HOMESERVER="''${MORPHEUS_HOMESERVER:-http://localhost:8008}"
            export XDG_DATA_DIRS="$GSETTINGS_SCHEMAS_PATH''${XDG_DATA_DIRS:+:$XDG_DATA_DIRS}"
            # Shared compile cache across all worktrees (bounded) and fast parallel linking on Linux host.
            # Respect caller overrides (e.g. RUSTC_WRAPPER="" disables sccache).
            export SCCACHE_CACHE_SIZE="''${SCCACHE_CACHE_SIZE:-20G}"
            export RUSTC_WRAPPER="''${RUSTC_WRAPPER-${pkgs.sccache}/bin/sccache}"
            if [ -z "''${CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER+x}" ]; then
              export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER="${pkgs.llvmPackages_21.clang}/bin/clang"
            fi
            if [ -z "''${CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS+x}" ]; then
              export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS="-C link-arg=-fuse-ld=${pkgs.mold}/bin/mold"
            fi
            if [ -z "''${CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER+x}" ]; then
              export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER="${pkgs.llvmPackages_21.clang}/bin/clang"
            fi
            if [ -z "''${CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS+x}" ]; then
              export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS="-C link-arg=-fuse-ld=${pkgs.mold}/bin/mold"
            fi
            # Every 4 hours: keep target/ across all worktrees within the storage budget.
            stamp=target/.pruned
            if [ -d target ] && [ -z "$(find "$stamp" -mmin -240 2>/dev/null)" ]; then
              touch "$stamp"
              ./scripts/prune-target.sh >&2 || true
            fi
            echo "morpheus dev shell — run 'just' to list commands"
          '';
          androidShell =
            withEmulator:
            let
              androidToolchain = toolchain.override {
                targets = [
                  "aarch64-linux-android"
                  "x86_64-linux-android"
                ];
              };
              androidSdk =
                (pkgs.androidenv.composeAndroidPackages {
                  # dx 0.7's gradle template compiles against 34; the SDK in the
                  # store is read-only, so gradle cannot fetch what is missing.
                  # System images follow the platform list, so keep it to one.
                  platformVersions = [ "35" ];
                  buildToolsVersions = [
                    "34.0.0"
                    "35.0.0"
                  ];
                  includeNDK = true;
                  includeEmulator = withEmulator;
                  includeSystemImages = withEmulator;
                  systemImageTypes = [ "google_apis" ];
                  abiVersions = [ "x86_64" ];
                }).androidsdk;
              androidHome = "${androidSdk}/libexec/android-sdk";
            in
            pkgs.mkShell (
              commonEnv
              // {
                nativeBuildInputs = tools ++ [
                  androidToolchain
                  androidSdk
                  pkgs.jdk17
                  # apps/android (Kotlin, Compose): gradle from nix, its plugins from Maven.
                  pkgs.gradle
                  # scripts/android-e2e-run.sh reads the APK's metadata: not every host has unzip (WSL Ubuntu didn't).
                  pkgs.unzip
                ];
                buildInputs = desktopLibs ++ [ pkgs.glib ];
                ANDROID_HOME = androidHome;
                ANDROID_SDK_ROOT = androidHome;
                JAVA_HOME = pkgs.jdk17.home;
                # NixOS gotcha: gradle's bundled aapt2 is not patched for the nix store.
                GRADLE_OPTS = "-Dorg.gradle.project.android.aapt2FromMavenOverride=${androidHome}/build-tools/35.0.0/aapt2";
                shellHook = shellHook + ''
                  export ANDROID_NDK_HOME="$(ls -d "$ANDROID_HOME"/ndk/* | head -n1)"
                  export NDK_HOME="$ANDROID_NDK_HOME"
                  # Let plain cargo (and the C deps behind the SDK) use the NDK toolchain too.
                  NDK_BIN="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
                  NDK_CLANG="$(ls "$NDK_BIN"/aarch64-linux-android*-clang | sort -V | tail -n1)"
                  export CC_aarch64_linux_android="$NDK_CLANG" CXX_aarch64_linux_android="$NDK_CLANG++"
                  export AR_aarch64_linux_android="$NDK_BIN/llvm-ar" CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDK_CLANG"
                  # The emulator is x86_64.
                  NDK_CLANG_X86="$(ls "$NDK_BIN"/x86_64-linux-android*-clang | sort -V | tail -n1)"
                  export CC_x86_64_linux_android="$NDK_CLANG_X86" CXX_x86_64_linux_android="$NDK_CLANG_X86++"
                  export AR_x86_64_linux_android="$NDK_BIN/llvm-ar" CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$NDK_CLANG_X86"
                '';
              }
            );
        in
        {
          default = pkgs.mkShell (
            commonEnv
            // hwCodecEnv
            // {
              nativeBuildInputs = tools ++ [ toolchain ];
              buildInputs = desktopLibs ++ [ pkgs.glib pkgs.libva ];
              inherit shellHook;
            }
          );
          # `nix develop .#android` — the Android SDK/NDK and Rust targets for
          # `dx serve --platform android` on a plugged-in phone.
          android = androidShell false;
          # `nix develop .#android-emulator` — the same plus the emulator and an
          # x86_64 system image (a few GB) for the virtual phone.
          android-emulator = androidShell true;
          # `nix develop .#ios` — builds the iPhone/iPad app from Linux with xtool (#954): the Rust core for aarch64-apple-ios
          # against the iOS SDK xtool keeps in ~/.config/xtool, the SwiftPM app, and xtool itself (a pinned release, run in an FHS
          # sandbox as it is an AppImage). Nothing here signs in or downloads the SDK: `xtool setup` is the user's one-time step.
          ios =
            let
              # Swift 6.4 (xtool 2 needs it, see the input) for xtool dev and the SwiftPM build.
              newer = nixpkgs-swift.legacyPackages.${pkgs.stdenv.hostPlatform.system};
              xtool = pkgs.appimageTools.wrapType2 {
                pname = "xtool";
                version = "2.0.0-beta.2";
                src = pkgs.fetchurl {
                  url = "https://github.com/xtool-org/xtool/releases/download/2.0.0-beta.2/xtool-x86_64.AppImage";
                  hash = "sha256-US/OKZ1IsMWee9Mnh6B+zQGNYaUp7Rd1e5AZ1wmmZ/0=";
                };
                extraPkgs = p: [
                  newer.swift
                  p.libusb1
                  p.usbmuxd
                ];
              };
            in
            pkgs.mkShell {
              nativeBuildInputs = tools ++ [
                (toolchain.override { targets = [ "aarch64-apple-ios" ]; })
                xtool
                newer.swift
                newer.swiftpm
                # xtool dev runs SwiftPM in a sandbox with a /usr/bin (SwiftBuild calls /usr/bin/touch, which NixOS has none of).
                pkgs.bubblewrap
                pkgs.coreutils
                # The C and C++ the Rust crates compile for iOS, and the Mach-O archiver; the linker is the SDK's own ld64.lld.
                pkgs.llvmPackages_21.clang-unwrapped
                pkgs.llvmPackages_21.lld
                pkgs.llvmPackages_21.llvm
                pkgs.unzip
              ];
              LIBCLANG_PATH = "${pkgs.llvmPackages_21.libclang.lib}/lib";
              shellHook = ''
                export RUSTC_WRAPPER=""
                # The unwrapped clang (a nix wrapper refuses another target) with its own headers.
                export IOS_CLANG="${pkgs.llvmPackages_21.clang-unwrapped}/bin/clang"
                export IOS_CLANG_RESOURCE="${pkgs.llvmPackages_21.clang-unwrapped.lib}/lib/clang/21"
                export IOS_COMPILER_RT_SRC="${pkgs.llvmPackages_21.compiler-rt.src}/compiler-rt"
                echo "morpheus iOS shell — 'just ios-xtool' builds and installs on the plugged-in iPad (docs/IOS.md)"
              '';
            };
          # `nix develop .#windows` — cross-builds the desktop app for Windows
          # (MSVC, as LiveKit's prebuilt WebRTC is), through cargo-xwin:
          # Microsoft's headers and libraries are downloaded on first use.
          windows = pkgs.mkShell {
            nativeBuildInputs = [
              (toolchain.override { targets = [ "x86_64-pc-windows-msvc" ]; })
              pkgs.cargo-xwin
              pkgs.llvmPackages_21.clang-unwrapped
              pkgs.llvmPackages_21.lld
              pkgs.llvmPackages_21.llvm
              pkgs.cmake
              pkgs.nasm
              pkgs.just
              pkgs.jq
              pkgs.zip
            ];
          };
        }
      );
    };
}
