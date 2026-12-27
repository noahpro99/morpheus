set shell := ["bash", "-euo", "pipefail", "-c"]

hs := env("MORPHEUS_HOMESERVER", "http://localhost:8008")

# Without full Xcode macOS has no `metal` compiler, so GPUI compiles its shaders at startup.
shaders := if os() == "macos" { "--features runtime-shaders" } else { "" }

# List recipes
default:
    @just --list --unsorted

# ---------------------------------------------------------------- build & run

# Type-check everything (fastest feedback loop)
check:
    cargo check --workspace --all-targets

# Format all crates
fmt:
    cargo fmt --all

# Keep target/ to the builds in use (see scripts/prune-target.sh). The build
# recipes run this first; the dev shell runs it every few hours.
sweep:
    ./scripts/prune-target.sh

# Clippy with warnings as errors
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Unit tests (live tests self-skip without a homeserver), on an audio server of
# the run's own so a call test never opens your microphone and speakers (#845)
test: sweep
    scripts/private-audio.sh run -- cargo test --workspace

# End-to-end tests against the local homeserver (run `just hs-up hs-seed` first)
test-live:
    MORPHEUS_TEST_HOMESERVER={{hs}} cargo test -p morpheus-core --test live -- --nocapture

# The UniFFI layer (crates/ffi) against the local homeserver
test-ffi:
    MORPHEUS_TEST_HOMESERVER={{hs}} cargo test -p morpheus-ffi --test live -- --nocapture

# The desktop app with the in-app test bridge, its own binary (morpheus-desktop-e2e, an
# [[bin]] of apps/desktop that needs the e2e feature): cargo writes
# target/debug/morpheus-desktop-e2e directly and never touches
# target/debug/morpheus-desktop, which you may be running (`cargo r`); that one has no
# bridge and opens on your screen.
e2e-build:
    @scripts/e2e-link.sh
    @test -d "${MORPHEUS_E2E_DIR:-../morpheus-e2e$(basename "$PWD" | sed s/^morpheus//)}/bridge" || { echo "The test bridge is in the private repo noahpro99/morpheus-e2e; check it out at ../morpheus-e2e (or set MORPHEUS_E2E_DIR)." >&2; exit 1; }
    cargo build -p morpheus-desktop --bin morpheus-desktop-e2e --features e2e

# Needs `just hs-up hs-seed`. Checks that need a display are skipped and counted;
# `just e2e-display` runs them on the hidden Hyprland test monitor.
# Desktop e2e tests, headless: `just e2e` (all), `just e2e timeline` or `just e2e timeline pictures`
e2e file="" name="": (e2e-headless file name)

# Pixel checks need the session unlocked.
# Desktop e2e tests in real windows on the hidden Hyprland test monitor (pixel checks too)
e2e-display file="" name="": e2e-build hs-seed
    MORPHEUS_E2E_BIN=$PWD/target/debug/morpheus-desktop-e2e MORPHEUS_TEST_HOMESERVER={{hs}} scripts/e2e-cargo.sh {{ if file == "" { "" } else { "--test " + file } }} {{name}} -- --nocapture --test-threads=1 ${E2E_TEST_ARGS:-}

# The app runs on gpui's headless platform (offscreen windows: real layout and
# input, no pixels), so it works with the screen locked, in CI, and touches no
# window of the session. Checks that need a display (pixels, a window manager)
# are skipped loudly and counted at the end.
# Desktop e2e tests with no display at all: `just e2e-headless timeline [name]`
e2e-headless file="" name="": e2e-build hs-seed
    #!/usr/bin/env bash
    set -uo pipefail
    skips=target/e2e/display-skips.log
    mkdir -p target/e2e && rm -f "$skips"
    env -u WAYLAND_DISPLAY -u DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE MORPHEUS_E2E_HEADLESS=1 \
        MORPHEUS_E2E_BIN=$PWD/target/debug/morpheus-desktop-e2e MORPHEUS_TEST_HOMESERVER={{hs}} \
        scripts/e2e-cargo.sh {{ if file == "" { "" } else { "--test " + file } }} {{name}} -- --nocapture --test-threads=1 ${E2E_TEST_ARGS:-}
    status=$?
    if [ -s "$skips" ]; then
        echo "headless: $(cut -f1 "$skips" | sort -u | wc -l) test(s) skipped a check that needs a display (run them with \`just e2e-display\`):"
        sort -u "$skips" | sed 's/^/  /; s/\t/: /'
    else
        echo "headless: no test skipped a check for want of a display"
    fi
    exit $status

# The old name of `just e2e`
gpui-e2e file="" name="": (e2e file name)

# One e2e test file with per-step timings, e.g. `just e2e-one perf` (rebuilds the test copy first).
# Reseeds first: the moderation tests kick and ban users and the seed puts them back.
e2e-one file: e2e-build hs-seed
    MORPHEUS_E2E_BIN=$PWD/target/debug/morpheus-desktop-e2e MORPHEUS_TEST_HOMESERVER={{hs}} MORPHEUS_E2E_TIMINGS=1 scripts/e2e-cargo.sh --test {{file}} -- --nocapture --test-threads=1

# Everything CI would run
ci: fmt lint test

# Run the desktop app
desktop: sweep
    cargo run -p morpheus-desktop {{shaders}}

# Run the desktop app without the GPU: drawn by Mesa's software Vulkan
# (lavapipe) and with hardware video encode/decode off (MORPHEUS_HW_VIDEO=0).
# For checking a machine with no usable GPU, or a GPU driver problem.
desktop-no-gpu: sweep
    #!/usr/bin/env bash
    set -euo pipefail
    icd=/run/opengl-driver/share/vulkan/icd.d/lvp_icd.x86_64.json
    [ -f "$icd" ] || { echo "no lavapipe at $icd (needs Mesa's Vulkan drivers)" >&2; exit 1; }
    VK_DRIVER_FILES="$icd" VK_ICD_FILENAMES="$icd" MORPHEUS_HW_VIDEO=0 \
        cargo run -p morpheus-desktop {{shaders}}

# Run the desktop app as a named profile (separate data dir), e.g. `just desktop-as bob`
desktop-as profile: sweep
    MORPHEUS_DATA_DIR="$PWD/.dev-data/{{profile}}" cargo run -p morpheus-desktop {{shaders}}

# Release build of the desktop app
desktop-release: sweep
    cargo build --release -p morpheus-desktop

# Run on a plugged-in Android phone (USB debugging on; check with `adb devices`)
android: sweep
    nix develop .#android-emulator -c bash -c 'cd apps/android && gradle installDebug -PrustAbis=arm64-v8a && adb shell am start -n dev.morpheus.app/.MainActivity'

# The native Android app (apps/android): debug APK for the emulator (x86_64) in apps/android/app/build/outputs/apk/debug
android-native-build abi="x86_64":
    nix develop .#android-emulator -c bash -c "cd apps/android && gradle assembleDebug -PrustAbis={{abi}}"

# The debug APK for a real phone (arm64 only), copied to target/phone-apk (the emulators' x86_64 build is untouched): then `MORPHEUS_APK=target/phone-apk/app-debug.apk` for scripts/android-e2e-run.sh (lane phone2 sets it)
android-native-build-phone:
    nix develop .#android-emulator -c bash -c "cd apps/android && gradle assembleDebug -PrustAbis=arm64-v8a" && mkdir -p target/phone-apk && cp apps/android/app/build/outputs/apk/debug/app-debug.apk apps/android/app/build/outputs/apk/debug/output-metadata.json target/phone-apk/

# Create the virtual phone (once; downloads the emulator and a system image, a few GB): a Pixel-sized Android 14 device in ~/.android/avd
android-avd:
    nix develop .#android-emulator -c bash -c 'echo no | avdmanager create avd --force -n morpheus -d pixel_7 -k "system-images;android-35;google_apis;x86_64"'
    # Software rendering and 2 GB made it crawl: give it RAM, cores and the GPU.
    sed -i 's/^hw.ramSize=.*/hw.ramSize=4G/; s/^hw.cpu.ncore=.*/hw.cpu.ncore=8/; s/^vm.heapSize=.*/vm.heapSize=512M/; s/^hw.gpu.enabled=.*/hw.gpu.enabled=yes/; s/^hw.gpu.mode=.*/hw.gpu.mode=host/; s/^hw.keyboard=.*/hw.keyboard=yes/' ~/.android/avd/morpheus.avd/config.ini

# Boot the virtual phone in its own window (KVM-accelerated); the app reaches the dev homeserver at http://10.0.2.2:8008
android-emulator:
    nix develop .#android-emulator -c env LD_LIBRARY_PATH=/run/opengl-driver/lib emulator -avd morpheus -gpu host -netdelay none -netspeed full

# A release build for a plugged-in phone (arm64): built with the release Rust
# profile, signed with the release key, verified free of test hooks, and
# installed over the old one. `ANDROID_SERIAL=<id>` names the phone when
# several are attached; the emulator is never chosen.
android-native-phone:
    nix develop .#android -c bash -c 'set -euo pipefail; (cd apps/android && gradle assembleRelease -PrustAbis=arm64-v8a -PrustProfile=release); serial="${ANDROID_SERIAL:-$(adb devices | awk '"'"'$2=="device" && $1 !~ /^emulator/ {print $1; exit}'"'"')}"; [ -n "$serial" ] || { echo "no phone attached (adb devices)"; exit 1; }; apk=apps/android/app/build/outputs/apk/release/app-release.apk; [ -f "$apk" ] || { echo "$apk is missing: no release key at ~/.config/morpheus/release.keystore?"; exit 1; }; scripts/check-no-test-hooks.sh "$apk"; adb -s "$serial" install -r "$apk"'

# Build, sign and verify the release APK into target/dist/morpheus-<version>-android-arm64.apk
release-android:
    nix develop .#android -c bash scripts/release-android.sh

# The iOS .ipa as a release file (#993): target/release-ios/morpheus-<version>-ios-arm64-unsigned.ipa, built here with xtool, unsigned (docs/releasing.md)
release-ios:
    nix develop .#ios -c bash scripts/release-ios.sh

# The virtual phone without a window or sound, from a quick-boot snapshot; a no-op when running. Flags: --cold, --window, --stop (scripts/android-emulator.sh)
android-emulator-headless *flags:
    scripts/android-emulator.sh {{flags}}

# The e2e recipes below start the headless phone when none is running (a no-op when one is; never touches a plugged-in phone)
_android-emulator-up:
    scripts/android-emulator.sh

# The second Synapse for the desktop lane (:8009, its own users and rooms): the desktop e2e runs of local-run.sh --lane desktop
hs-up-desk:
    MORPHEUS_HS_INSTANCE=desk dev/homeserver/up.sh

# Seed the desktop-lane Synapse (`just hs-seed` does the same under local-run.sh --lane desktop)
hs-seed-desk:
    MORPHEUS_HS_INSTANCE=desk dev/homeserver/seed.sh

# The third Synapse, for the phone2 lane (:8010, its own users and rooms; the Pixel 6 Pro reaches it through adb reverse)
hs-up-desk2:
    MORPHEUS_HS_INSTANCE=desk2 dev/homeserver/up.sh

hs-seed-desk2:
    MORPHEUS_HS_INSTANCE=desk2 dev/homeserver/seed.sh

hs-up-phone:
    MORPHEUS_HS_INSTANCE=phone dev/homeserver/up.sh

# Seed the phone-lane Synapse
hs-seed-phone:
    MORPHEUS_HS_INSTANCE=phone dev/homeserver/seed.sh

# The second person in the phone's call tests: morpheus-ffi's call_peer example, built on the host. In the Android shell and
# its own target tree (target/android-host), the same as the e2e run builds it (see scripts/android-e2e-run.sh)
call-peer-build:
    nix develop .#android-emulator -c env CARGO_TARGET_DIR=$PWD/target/android-host cargo build -p morpheus-ffi --example call_peer

# Drive the native app on the virtual phone (`just android-emulator-headless` first): builds (Gradle skips what did not change), installs, runs
e2e-android-native file="android_lists" name="": (android-native-build "x86_64") (e2e-android-native-run file name)

# Only install the last build and run the native app's tests: for a change to the tests alone
e2e-android-native-run file="android_lists" name="": _android-emulator-up hs-seed-if-needed
    nix develop .#android-emulator -c env MORPHEUS_TEST_HOMESERVER={{hs}} scripts/android-e2e-run.sh {{file}} {{name}}

# Wipe local app data (sessions, caches) for all dev profiles
clean-data:
    rm -rf .dev-data
    rm -rf "${XDG_DATA_HOME:-$HOME/.local/share}/morpheus"

# ---------------------------------------------------------------- homeserver

# Start the local Synapse (first run generates config)
hs-up:
    dev/homeserver/up.sh

# Stop the local Synapse
hs-down:
    cd dev/homeserver && docker compose down

# Tail Synapse logs
hs-logs:
    cd dev/homeserver && docker compose logs -f

# The OAuth (MAS) homeserver for the QR sign-in e2e (#760): Synapse + MAS + Postgres + Caddy on http://localhost:8018, alice/bob registered.
# Not part of the normal stack: only `just e2e-mas` needs it.
hs-mas-up:
    dev/homeserver/mas-up.sh up

hs-mas-down:
    dev/homeserver/mas-up.sh down

# Single sign-on end to end against the local MAS (#1009), never skipped quietly: brings MAS up, then the Android e2e (emulator lane: android_sso_mas,
# fast and after 60 s on its page) and the iOS simulator checks (the real system sheet, fast and slow). Run it before a release that touches sign-in.
sso-check:
    dev/homeserver/mas-up.sh up
    ~/morpheus-agent-scratch/local-run.sh --lane android --e2e android_sso_mas
    just ios-sim
    just ios-sim-check sso
    just ios-sim-check sso-slow

# The full QR sign-in e2e against the MAS homeserver (opt-in: ignored by the normal e2e runs): `just hs-mas-up` first
e2e-mas: e2e-build
    user=qr$(date +%s) && dev/homeserver/mas-up.sh user $user && env -u WAYLAND_DISPLAY -u DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE MORPHEUS_E2E_HEADLESS=1 MORPHEUS_E2E_BIN=$PWD/target/debug/morpheus-desktop-e2e MORPHEUS_MAS_HOMESERVER=http://localhost:8018 MORPHEUS_MAS_USER=$user scripts/e2e-cargo.sh --test qr_login_mas -- --ignored --nocapture --test-threads=1

# The identity-reset live test against the MAS homeserver (opt-in: skips itself unless
# MORPHEUS_MAS_HOMESERVER is set): `just hs-mas-up` first. A fresh user each run — a
# leftover account's identity cannot be bootstrapped by a plain sign-in.
test-live-mas:
    user=live$(date +%s) && dev/homeserver/mas-up.sh user $user && MORPHEUS_MAS_HOMESERVER=http://localhost:8018 MORPHEUS_MAS_USER=$user cargo test -p morpheus-core --test live an_identity_reset -- --nocapture

# Destroy the local Synapse and all its data
hs-reset: hs-down
    rm -rf dev/homeserver/data dev/homeserver/.seeded

# Create users alice/bob/carol and seeded rooms
hs-seed:
    dev/homeserver/seed.sh

# Seed only when the homeserver needs it (the Android e2e runs use this): MORPHEUS_FORCE_SEED=1 seeds anyway
hs-seed-if-needed:
    dev/homeserver/ensure-seeded.sh

# Register one user: `just hs-user dave secret [--admin]`
hs-user name password *flags:
    dev/homeserver/register.sh {{name}} {{password}} {{flags}}

# The native app's release build (R8 on) on the virtual phone: built for x86_64 and signed with the debug key (`just e2e-android-native-release release` signs it with the release key, as shipped; the emulator's copy is replaced), installed, and a smoke test run against it (`just android-emulator-headless` first)
e2e-android-native-release signing="debug": _android-emulator-up
    nix develop .#android-emulator -c bash -c 'set -euo pipefail; (cd apps/android && gradle assembleRelease -PrustAbis=x86_64 -PrustProfile=release -PreleaseSigning={{signing}}); s="${ANDROID_SERIAL:-emulator-5554}"; apk=apps/android/app/build/outputs/apk/release/app-release.apk; adb -s "$s" install -r "$apk" || { adb -s "$s" uninstall dev.morpheus.mobile; adb -s "$s" install "$apk"; }'
    nix develop .#android-emulator -c scripts/check-no-test-hooks.sh apps/android/app/build/outputs/apk/release/app-release.apk
    nix develop .#android-emulator -c env MORPHEUS_E2E_ANDROID_RELEASE=1 ANDROID_SERIAL="${ANDROID_SERIAL:-emulator-5554}" scripts/e2e-cargo.sh --test android_release -- --nocapture

# Android 15's 16 KB page size (#783): builds the debug APK (arm64-v8a and x86_64) and the release APK, and fails when any
# lib/*/*.so has an ELF LOAD alignment below 0x4000 or `zipalign -c -P 16 -v 4` fails.
android-16k:
    nix develop .#android -c bash -c 'set -euo pipefail; cd apps/android; gradle assembleDebug -PrustAbis=arm64-v8a,x86_64; gradle assembleRelease -PrustAbis=arm64-v8a,x86_64 -PrustProfile=release -PreleaseSigning=debug; cd ../..; rc=0; scripts/check-16k.sh apps/android/app/build/outputs/apk/debug/app-debug.apk || rc=1; scripts/check-16k.sh apps/android/app/build/outputs/apk/release/app-release.apk || rc=1; exit $rc'

# Android spec checks that never run the app (#468): Android Lint (with the Compose and Material 3
# checks), compose-rules through detekt, and our own source rules. Prepares the Kotlin bindings from
# the host build first (scripts/android-check-prep.sh), so no Android cross-build is needed.
android-lint: android-rules android-check-prep
    nix develop .#android -c bash -c 'cd apps/android && gradle lintDebug detekt -PrustPrebuilt=$PWD/../../target/android-checks'

# The Kotlin bindings and the WebRTC stub the Android checks compile against
android-check-prep:
    nix develop .#android -c scripts/android-check-prep.sh

# Screenshot tests on the JVM (Robolectric + Roborazzi, no emulator): the main screens' parts in light and
# dark against the approved pictures in apps/android/app/src/test/screenshots, with the Accessibility Test
# Framework run over each (48 dp targets, contrast, content descriptions). Fails when a pixel moves.
android-shots-verify: android-check-prep
    nix develop .#android -c bash -c 'cd apps/android && gradle verifyRoborazziDebug --tests "*ScreenShots*" -PrustPrebuilt=$PWD/../../target/android-checks'

# Approve a change of look: draw the screens again over the committed pictures (then look at the diff)
android-shots-record: android-check-prep
    nix develop .#android -c bash -c 'cd apps/android && gradle recordRoborazziDebug --tests "*ScreenShots*" -PrustPrebuilt=$PWD/../../target/android-checks'

# Our Material 3 source rules for the Android Kotlin (crates/view-model/src/android_rules.rs): no raw .sp or
# off-grid .dp, no unstyled Text, no emoji icons, no hand-made radio, switch, search or button. Builds the one
# file with rustc (std only), so it takes a second and CI needs no cargo build for it.
android-rules:
    rustc --edition 2021 --test crates/view-model/src/android_rules.rs -o target/android_rules
    target/android_rules

# The benchmark APK for the real phone (arm64): the release code (R8, not debuggable) with the test bridge, under the dev app's ID, signed with the debug key; copied to target/phone-apk-bench
android-native-build-phone-bench:
    nix develop .#android-emulator -c bash -c "cd apps/android && gradle assembleBenchmark -PrustAbis=arm64-v8a" && mkdir -p target/phone-apk-bench && cp apps/android/app/build/outputs/apk/benchmark/app-benchmark.apk target/phone-apk-bench/app-debug.apk && cp apps/android/app/build/outputs/apk/benchmark/output-metadata.json target/phone-apk-bench/

# The non-minified benchmark APK for the real phone (arm64), the one a baseline profile is recorded from: copied to target/phone-apk-gen
android-native-build-phone-gen:
    nix develop .#android-emulator -c bash -c "cd apps/android && gradle assembleProfileGen -PrustAbis=arm64-v8a" && mkdir -p target/phone-apk-gen && cp apps/android/app/build/outputs/apk/profileGen/app-profileGen.apk target/phone-apk-gen/app-debug.apk && cp apps/android/app/build/outputs/apk/profileGen/output-metadata.json target/phone-apk-gen/

# Record the ART baseline profile from a plugged-in phone (after android-native-build-phone-gen + flows)
android-baseline-profile:
    scripts/android-baseline-profile.sh

# The iOS app built on Linux with xtool, no Xcode (#954; docs/IOS.md "iPad from Linux"): the Rust core for aarch64-apple-ios,
# the bindings and the SwiftPM build, then `xtool dev` signs and installs on the plugged-in iPad. `ios-xtool-build` stops before the install.
ios-xtool-build:
    nix develop .#ios -c scripts/ios-xtool.sh build
    scripts/ios-icon-check.sh

ios-xtool:
    nix develop .#ios -c scripts/ios-xtool.sh install

# Package.swift / xtool.yml / Info.plist say what project.yml says.
ios-xtool-check:
    scripts/ios-xtool-check.sh

# Everything CI's iOS lint and build check, before an iOS push (stops at the first failure): the HIG source rules, SwiftLint --strict, then the
# xtool build (the real Swift compile, no device).
ios-check:
    mkdir -p target/ios-rules
    rustc --edition 2021 --test apps/ios/rules/ios_rules.rs -o target/ios-rules/ios_rules
    target/ios-rules/ios_rules
    cd apps/ios && nix run nixpkgs#swiftlint -- lint --strict
    scripts/ios-lint-extra.sh
    nix develop .#ios -c scripts/ios-xtool.sh build
    scripts/ios-icon-check.sh

# The iOS app in Apple's simulator on this PC (Simbox; docs/IOS.md "iOS simulator on this PC"): build, install and launch it on the dev
# homeserver. The required local check before an iOS UI push: `just ios-sim`, `just ios-sim-check lists|settings`, `just ios-sim-shot <name>`.
ios-sim:
    scripts/ios-sim.sh run

# A screenshot of the simulator to ~/morpheus-agent-scratch/simbox/shots/<name>.png
ios-sim-shot name:
    scripts/ios-sim.sh shot {{name}}

# A named UI check in the simulator: frames | lists | settings | signin (scripts/ios-sim-check.py)
ios-sim-check name="frames":
    scripts/ios-sim.sh check {{name}}

# Android/iOS parity by screenshots (#972): every scenario on the Android lane and in the iOS simulator, one side-by-side report in
# ~/morpheus-agent-scratch/parity/<date>/report.html (then reviewed for structure, docs/IOS.md "Parity check"). `just parity ios` runs half.
parity half="all":
    scripts/ios-sim.sh parity {{half}} ~/morpheus-agent-scratch/parity/$(date +%F)

# The noise-suppression benchmark (#1028), run on envy-15: real speech + real noise through Off / Standard /
# Strong, scored with DNSMOS P.835, SI-SDR, ESTOI and PESQ (and Discord's recording if there is one); the
# report's path is printed. Extra args go to the runner: `just ns-bench --modes strong --label try1 --set atten_limit_db=30` (on envy-15, or here when envy is down).
ns-bench *args:
    scripts/ns-bench/run.sh {{args}}

# Strong's noise-suppression quality gate (#1028): six clips, fails when the mean DNSMOS OVRL/BAK/SIG falls more than 0.05 under scripts/ns-bench/gate.json.
ns-gate *args:
    scripts/ns-bench/gate.sh {{args}}

# The speaking ring against the benchmark corpus (#1062): run `just ns-bench` first (it writes systems/<label>/*.wav), then
# `just ring-bench --sys ~/morpheus-agent-scratch/ns-bench/systems/strong`: lit time on the noise-only clips, missed onsets and false-lit time on the mixes.
ring-bench *args:
    cargo run --release -p morpheus-call --example ring_bench -- --clean ~/morpheus-agent-scratch/ns-bench/corpus/clean {{args}}

# The motion inventory (#1037): every site in the Android, iOS and desktop UI code where a view can appear, disappear, move or
# restyle, scanned from the code into docs/motion-inventory.csv (statuses you classified are kept; new sites start as `new`),
# and the trigger cross-check docs/motion-triggers.csv. Builds the one file with rustc (std only).
motion-inventory:
    rustc --edition 2021 -O scripts/motion-inventory.rs -o target/motion-inventory
    target/motion-inventory generate

# The drift test (CI runs it too): fails when the code has a site the CSV lacks, the CSV lists one that is gone, a row is
# unclassified, or an event/action has no row (docs/motion-triggers.csv).
motion-check:
    rustc --edition 2021 --test scripts/motion-inventory.rs -o target/motion_inventory
    target/motion_inventory
