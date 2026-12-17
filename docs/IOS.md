# Native iOS app

SwiftUI over the shared Rust core through UniFFI, the iPhone counterpart of `apps/android` (issues #520, #521). It
replaced the Dioxus phone build (`apps/mobile`, `ios.yml`, since removed).

There is no Mac on the dev machines, so **everything Apple-side runs in GitHub Actions** (`.github/workflows/ios-native.yml`).
This machine only writes the Swift and the tests, runs the Rust-only checks, and generates the bindings.

## Layout

```
crates/ffi              the UniFFI surface (shared with Android); iOS needs no extra Rust
scripts/ios-ffi.sh      cargo rustc --crate-type staticlib per iOS target, bindings, MorpheusFFI.xcframework
apps/ios/project.yml    XcodeGen spec (the .xcodeproj is generated, never checked in)
apps/ios/Morpheus       the app: AppModel (session, sidebar), ListsView, RoomView, SignInView, Theme
apps/ios/MorpheusUITests  XCUITests, each also runs performAccessibilityAudit()
apps/ios/rules          our own HIG source rules (rustc --test, like android_rules.rs)
apps/ios/ci/homeserver.py  Synapse (pip) for the job, seeded: alice, bob, a DM, "Test Server" / "general" with 60 messages
```

Swift stays thin: the lists, rows, grouping, palette and swipe rules are Rust (`view-model`). Listeners
(`SidebarListener`, `TimelineListener`) push whole snapshots; `AppModel` and `RoomModel` hold them.

## The loop

1. Write the XCUITest in `apps/ios/MorpheusUITests`, push, watch it fail: `gh run watch` / `gh run view --log-failed`.
2. Write the Swift, push again.
3. Locally, before pushing: `rustc --edition 2021 --test apps/ios/rules/ios_rules.rs -o /tmp/ios_rules && /tmp/ios_rules`
   (run from the repo root), and regenerate bindings with `target/uniffi-bindgen/debug/uniffi-bindgen generate --library
   <any libmorpheus_ffi> --language swift --out-dir DIR` to read the real API names.

CI jobs: `lint` (HIG rules, SwiftLint --strict), `test` (simulator boots and Synapse installs while Rust builds; XCFramework;
xcodegen; `xcodebuild test`), `device` (aarch64-apple-ios build and an unsigned `.ipa` artifact). Cargo is cached by
Swatinem/rust-cache, pip by actions/cache.

## Running on a phone

The `Morpheus-unsigned-ipa` artifact of a run is unsigned: Apple installs only signed apps. Sideload with AltStore or SideStore
(they sign with your own Apple ID), or open `apps/ios` on a Mac, run `scripts/ios-ffi.sh`, `xcodegen generate`, pick your team.

## iPad from Linux (xtool, no Mac, no Xcode)

To try the app on your own iPad or iPhone from the dev machine (#954). CI is unchanged: it still builds from `apps/ios/project.yml`
with Xcode; `apps/ios/Package.swift`, `xtool.yml` and `Info.plist` are the same app for [xtool](https://github.com/xtool-org/xtool)
(SwiftPM on Linux), and `scripts/ios-xtool-check.sh` fails when they drift from `project.yml` (bundle id, name, iOS version, linked frameworks).

What the build does (`scripts/ios-xtool.sh`, in `nix develop .#ios`, which has xtool pinned by hash, Swift, clang and lld):

1. the Rust core: `cargo rustc -p morpheus-ffi --target aarch64-apple-ios --crate-type staticlib`, with clang against the iOS SDK xtool holds as
   the sysroot and the SDK's own `ld64.lld` as the linker (`scripts/ios-xtool-cc.sh`);
2. the UniFFI Swift bindings and the C module (`apps/ios/Generated`, `apps/ios/XtoolFFI`: not in git);
3. SwiftPM builds the app for `arm64-apple-ios` against the same SDK and links the Rust library; `xtool dev` signs it with your Apple ID and
   installs it over USB.

### One-time steps (yours: they need your Apple ID and your Apple download)

1. `nix develop .#ios`, then `xtool setup`: it asks you to sign in with your Apple ID (a free one works; the app then lasts 7 days) and to give it
   Xcode.xip (downloaded from developer.apple.com/download with that ID). It extracts the iOS SDK into `~/.config/xtool/darwin.xtoolsdk`.
   This machine has the iOS 27.3 SDK (`xtool sdk install Xcode_27.3.xip`); the Apple ID is already signed in.
2. Plug the iPad in over USB (the `usbmuxd` service must run: `services.usbmuxd.enable = true` on NixOS), unlock it and tap Trust.
3. iPad: Settings > Privacy & Security > Developer Mode on (it restarts the iPad once).
4. After the first install: Settings > General > VPN & Device Management > your Apple ID > Trust.

### Every time

```
just ios-xtool          # build everything and install on the plugged-in device
just ios-xtool-build    # the same without installing: Rust, bindings, `xtool dev build` (what to run to see it compiles)
```

The first Rust build compiles the whole core for iOS (tens of minutes); later ones are incremental. The app is built against the SDK, not run on
this machine: look at the iPad.

### Notes on this build

- **Swift 6.4.** xtool 2 passes `--experimental-build-dylibs-as-frameworks`, which Swift 6.2 lacks: `.#ios` takes Swift and SwiftPM from a second
  nixpkgs input (`nixpkgs-swift`, locked on its own in flake.lock), so updating the main nixpkgs does not move them. Use xtool 2's SDK
  (`xtool sdk install Xcode_27.3.xip`): it refuses the iOS 18.5 one as made by an older xtool.
- **The SDK layout** has the SDK under `Xcode.app/Contents/Developer` (the script finds both layouts; `IOS_XTOOL_SYSROOT` names another iPhoneOS
  sysroot for the Rust core).
- **The sandbox.** `xtool dev` runs in `bwrap` with (a) a `/usr/bin` of coreutils only: SwiftBuild calls `/usr/bin/touch`, which NixOS has none of;
  (b) the SDK's `toolset/bin` replaced by a copy (`apps/ios/build/xtool/sandbox`) whose `ld64.lld` drops the Linux link flags nix's clang wrapper adds
  (`-dynamic-linker`, `-L/nix/store/...`, glibc's `libresolv.so`) and runs this shell's lld. `~/.config/xtool` is never changed.
- **The Rust core against the 27.3 SDK:** LLVM 21's `float.h` no longer defines `NAN`/`INFINITY` for the SDK's `math.h` (WebRTC's headers use them,
  "use of undeclared identifier NAN"), so `scripts/ios-xtool-cc.sh` defines them on the command line.
- The first build compiles the Rust core for iOS (about 3 minutes with a warm cache, tens of minutes cold). `IOS_XTOOL_CONFIG` no longer applies:
  `xtool dev` chooses the configuration (see `xtool dev --help`; pass flags in `IOS_XTOOL_DEV_ARGS`).
- If provisioning says "no current IOS devices on this team matching the provided device IDs", run it again: the first run registers the device.
