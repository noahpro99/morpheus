# Native iOS app

SwiftUI over the shared Rust core through UniFFI, the iPhone counterpart of `apps/android` (issues #520, #521). It
replaced the Dioxus phone build (`apps/mobile`, `ios.yml`, since removed).

There is no Mac on the dev machines, so **everything Apple-side runs in GitHub Actions** (`.github/workflows/ios-native.yml`).
This machine only writes the Swift and the tests, runs the Rust-only checks, and generates the bindings.

## Install on iPhone/iPad (preview)

The iOS app is a preview while the port is matched to Android. Each release has `morpheus-<version>-ios-arm64-unsigned.ipa`: a build for real devices that
is **not signed** (no paid Apple account, no TestFlight), so it is installed with a tool that signs it with your own free Apple ID:

- **SideStore** (recommended): re-signs the app every 7 days on its own once it is set up. <https://sidestore.io>
- **AltStore** (needs AltServer running on a computer on the same network): <https://altstore.io>
- **xtool** (from Linux or macOS, `xtool install morpheus-<version>-ios-arm64-unsigned.ipa`): <https://xtool.sh>

Steps: download the `.ipa` from the [latest release](https://github.com/noahpro99/morpheus/releases/latest) on the device (or send it to the
device), open it in the sideloading app and sign in with your Apple ID when it asks. On iOS 16 and later turn on **Developer Mode** first
(Settings > Privacy & Security > Developer Mode, then restart). A free Apple ID allows three sideloaded apps at once and the app stops opening
after 7 days unless it is refreshed, which SideStore does by itself. The .ipa is built on the release machine with `just release-ios` (xtool, no Mac; docs/releasing.md step 6b). `.github/workflows/ios-ipa.yml` is an optional fallback that builds the same file on GitHub's Macs (run by hand only: with a tag it attaches the file to that release, with none it is a dry run that only keeps the run artifact).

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

## iOS simulator on this PC (Simbox, no Mac, no macOS CI wait) (#967)

Apple's own ARM64 iOS simulator runs on the x86_64 Linux PC through [Simbox](https://github.com/anshpay/simbox) (MIT; it installs and drives
[x86Sim](https://github.com/x86sim/x86sim), which runs the unmodified simulator on Darling and a dynarmic translator, Metal over Vulkan). The app
is built with the xtool pipeline above for `arm64-apple-ios-simulator`, installed unsigned and driven through the accessibility tree.
A CI macOS run takes about an hour; this loop is a minute or two. **Before pushing an iOS UI change run it** (screens you touched:
`just ios-sim-shot <name>` and the check that fits).

Licence: Apple's Xcode and SDK licence limits their use to Apple-branded hardware, and Simbox's NOTICE.md says the same. The user has chosen to
proceed with this, as with xtool.

### Everyday

```
just ios-sim                   # build (scripts/ios-xtool.sh sim), boot the iPhone if it is not up, install, launch (signed out)
just ios-sim-check lists       # sign in as alice on the dev homeserver (:8008, `just hs-up hs-seed`), print the frames of the lists, assert
just ios-sim-check settings    # ... DMs, your picture, Settings: the frames of its rows
just ios-sim-check chat        # #general: the four chips under the composer equal in width, flush with the composer pill, 8 pt apart (#981)
just ios-sim-check dms         # the highlighted DM row as wide as the list bar pill (#982); `lists` does the same against the rail on Servers
just ios-sim-check servermenu   # the server menu sheet never empty: placeholders while its rows are held back, an error with Retry when the ask fails (#1027)
just ios-sim-check frames      # every element of the screen as it is: id, role, frame in points (402x874)
just ios-sim-shot <name>       # ~/morpheus-agent-scratch/simbox/shots/<name>.png (waits 2 s: animations settle; take shots only at rest)
scripts/ios-sim.sh tree|launch|stop|up
```

`scripts/ios-sim-check.py` is the driver (a few `simbox native` calls: snapshot as JSON, tap by accessibility id, type, swipe); add a check
function and a name there. Our accessibility ids are the XCUITests' ids. Frames are in points, so they compare with the Kotlin dp numbers.
The raw tools: `simbox native snapshot|tap|type|swipe|screenshot|install|launch DEVICE ...`, and x86sim's own (`scripts/ios-sim-x86sim --phone iphone
ax-audit`, `launch --env K=V`, `terminate`, `test` for XCUITest).

A screenshot taken within about a second of signing in or of a page swipe shows the page mid-slide (the server rail off the edge, rows
shifted): wait, or read the frames (the tree is the resting layout).

### Timings (this PC: i9-13950HX, RTX 4060, 31 GB)

- Cold, nothing built: Rust core for aarch64-apple-ios-sim 16 min + SwiftPM 10 min = 26 min. One time (target dir was cold).
- Warm, nothing changed: `just ios-sim` 1 min 40 s (build 46 s, install and launch about 50 s). A Swift edit costs the Swift compile on top.
- Simulator boot: first ever boot about 6 min (it translates the system once); the AOT image of the iOS runtime is built once (`x86sim aot
  --device device-a64-iphone update`, 12 s here after the runtime download).
- Screenshot about 3 s, a tree snapshot under 1 s, a check (sign in + screen) 25 to 35 s.

### One-time setup (done on the main PC; all files under ~/morpheus-agent-scratch/simbox, nothing needs root)

1. `git clone https://github.com/anshpay/simbox` into `simbox/src`; `UV_TOOL_DIR=.../simbox/uv-tools UV_TOOL_BIN_DIR=.../simbox/bin nix shell
   nixpkgs#python312 -c uv tool install --python python3.12 .`. (Official repository only; the PyPI 0.1.1 lacks the commands.)
2. `SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt nix shell nixpkgs#vulkan-tools nixpkgs#python312 -c simbox setup --yes --xcode
   ~/Downloads/Xcode_27.3.xip`: downloads the x86sim engine (checksummed), extracts SimulatorHID and CoreSimulatorBridge from Xcode, downloads
   Apple's iOS 27.2 runtime (8.3 GB, ~30 GB unpacked), creates the device `iphone` (iPhone 18 Pro). About 40 GB of disk.
3. NixOS: x86sim's AppImage needs the FHS environment of `appimage-run` (`scripts/ios-sim-x86sim` is that wrapper, passed to Simbox as
   `SIMBOX_X86SIM_BIN`). Without it Darling lacks libcrypto and, with only a library path added, the phone's boot stalls. KVM and /dev/udmabuf
   must be accessible to the user (they are here); no kernel module, udev rule or service was needed.
4. `x86sim aot --device device-a64-iphone update` once (and after a runtime change).

### What does not work / limits

- Simbox's `simbox native launch` cannot pass environment or arguments: use `scripts/ios-sim-x86sim --phone iphone launch --env K=V BUNDLE args`.
  The app ignores `MORPHEUS_HOMESERVER` outside the XCUITests, so the checks type the homeserver into the sign-in field.
- iOS asks "Save Password?" after a sign-in: the checks tap "Not Now".
- The simulator is x86Sim's translation, not Apple's: timing, GPU effects and some system services differ. CI's XCUITests stay the gate.


### What the simulator's tree reports (the shared e2e suite, #971)
The e2e driver (`NativeIos` in morpheus-e2e) reads `simbox native snapshot --json`, which lists the app's **leaf** accessibility elements. What that means for an `accessibilityIdentifier`:
- It shows on a leaf: a `Button`, a `Text`, a `TextField`, an image with a label, a row that is one combined element (`.accessibilityElement(children: .combine)`).
- It does **not** show on a container (a `VStack`/`LazyVStack`, a `ScrollView`, an `.accessibilityElement(children: .contain)` wrapper): the e2e tags `timeline`, `rail`, `message-row`, `inbox` are such containers and the tree has no element for them (the driver stands in for them from their children). Put the identifier on the leaf the test taps or reads.
- An alert's text fields and buttons (SwiftUI `.alert`) are reported without their identifiers; the driver finds them by role and words ("Recovery key", "Unlock"). A `TextField` inside a sheet (the emoji picker's search) was also reported without the identifier set on it.
- A picture inside a row that is one combined element (the DM row's `Avatar`) has no element of its own.
- A text field's value is its placeholder while it is empty (the composer says the room's name there, which is what the driver reports as `room-title`).
### The shared e2e on this PC's simulator (`ios-e2e-local.sh`)

`local-run.sh --lane ios-sim --e2e <file>` runs the Android suite against the iOS app on envy. When envy is full, busy or away, the same run happens on
this PC: `~/morpheus-agent-scratch/ios-e2e-local.sh <file> [test]` builds and installs the app from the tree you stand in (`NO_INSTALL=1` skips that when
it is installed already), starts x86sim's automation server and runs `cargo test --test <file>` with `MORPHEUS_E2E_PLATFORM=ios` (the e2e sibling is
`$MORPHEUS_E2E_DIR`, default `../morpheus-e2e-work` for `morpheus-work`). It holds `~/morpheus-agent-scratch/ios-sim.lock` for the whole run, so another
agent's install can never replace the app under a test. A failed build stops the run with its exit code (and prints the Swift errors), and `scripts/ios-sim.sh fresh [built|installed]` (also run by `ios-sim.sh check` and `scripts/ios-call-audio.sh`) refuses an app whose stamp (`scripts/ios-stamp.sh`: a hash of the tracked files of apps/ios and crates, dirty edits included) differs from the tree you stand in (#1040; `IOS_SIM_STALE_OK=1` skips). The driver (`morpheus-e2e` `src/native_ios.rs`) reads the resting tree (two reads 200 ms apart
the same, because a page sliding in has moving elements) and lets the screen settle before a back swipe.

### Parity check (#972): `just parity`

Side-by-side Android/iOS screenshots of named scenarios (signin, servers, dms, switcher, settings-home and five Settings pages), each reached the
way a person does, from alice on the dev homeserver, in the Dark default. `just parity` runs the Android half on the lane runner
(`morpheus-e2e` `tests/android_parity.rs`, `--lane android-any`; it writes `<scenario>-android.png/.json`), the iOS half in the simulator
(`scripts/parity.py`, the same names) and builds `~/morpheus-agent-scratch/parity/<date>/report.html`. `just parity ios` runs only the iOS half
(`android`, `report` likewise). Then an agent goes through each pair for **structure** (item order, page or sheet, missing or extra elements,
alignment lines, tuned spacing, the rail order) and files one issue per mismatch; iOS components are meant to look iOS (icon tiles, glass),
only layout, behaviour and tuned spacing are compared. Run it after each iOS batch, before a build goes to the iPad.

Simulator limit: backdrop blurs (the soft scroll edge under the status bar, Liquid Glass) render garbled or missing in Simbox (Metal over Vulkan); check them on a device, not by switching to the hard variant.

Known limits: the Android half on envy has its own Synapse seed, so room names differ from this PC's (the structure does not); bottom-first
Settings pages show only their bottom on both, so a page's top needs a scrolled capture (to add); element frames are Android px, iOS points.
