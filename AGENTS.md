# Morpheus: Agent & Contributor Instructions

## 1. Development Workflow & Coordination
- **Issues are the backlog**: every request from the user gets a GitHub issue on `noahpro99/morpheus` (current milestone if there is one) before any work starts. Commits close them with `fixes #N`.
- **Coordinator Pattern**: the primary agent coordinates: it files or references the issue, then dispatches the implementation to a cheaper subagent with a full brief (the issue, the cause if known, and the rules in this file):
  - **Claude**: spawn a subagent on **Sonnet** (Agent tool, `model: "sonnet"`).
  - **Any other agent**: use a free opencode model, e.g. `opencode run --auto -m opencode/deepseek-v4.1-flash-free "<brief>"`.
- **Review & Verify**: once a subagent finishes, check its failing-test evidence, review the diff, and rerun the feature's tests and builds on the target platforms yourself.
- **Push**: when a set of features or fixes passes its e2e tests, push `morpheus` and `morpheus-e2e` to `origin/main` without asking. Never push with failing tests.
- **Commits**: commit only the files you changed; other agents work in the same tree.
- **Keep lanes busy**: when several independent tasks are queued, run them in parallel lanes (Android, desktop, iOS on CI), except while the machine is paused (§5).

## Architecture
- One shared Rust core (`crates/core`) and UI-agnostic view-models (`crates/view-model`) hold all business logic, state, caching and networking.
- GPUI is the desktop app (`apps/desktop`, binary `morpheus-desktop`). Mobile is native (Kotlin + Compose on Android, Swift on iOS) over UniFFI.
- Logic two UIs would share (room scoping, timeline grouping, rich-text spans, unread state) goes in core/view-model with no gpui or platform types, never in a UI crate.
- **Screens are defined once in the core** (`crates/view-model/src/screens.rs`, #963; `crates/ffi/src/screens.rs`): a screen's surface, sections, item order, stable ids (Android `testTag`, iOS `accessibilityIdentifier`), labels, semantic icons, kinds, actions, haptics and tuned tokens. The core defines the LOGICAL UI only, never how it looks: no colours, fonts, shapes, field styles or component choices (the tuned measurements of #920 and #761 are the one exception). Each app renders it natively, so iOS is a system sheet or list (Form or inset-grouped List, native buttons, text fields and detents, the system's light and dark) and Android is Material 3, and each keeps the state each control holds; a new row is added to the definition first, then drawn by both apps (the `every_row_of_every_settings_screen_is_drawn_by_both_apps` test fails until it is, or is listed with a reason).

## 2. Test-Driven Development (TDD) Rule (Mandatory)
- **Always write a failing test first**: For any functional change, feature, or bug fix (anything that is not purely visual/layout styling):
  1. **Red**: Write an end-to-end (e2e) test reproducing the bug or testing the new capability, run it, and verify that it fails.
  2. **Green**: Implement the fix or feature.
  3. **Refactor & Verify**: Run the e2e test suite to confirm the test now passes and no regressions were introduced.
- **Private E2E Test Repository**:
  - All end-to-end (e2e) tests belong strictly in the private sibling repository `morpheus-e2e` (`/home/noahpro/repos/morpheus-e2e/tests/`).
  - Do NOT commit e2e test files into the public `morpheus` repository; they must stay in `morpheus-e2e`.
  - To run e2e tests from `morpheus`: `just e2e <file> [test]` or `just e2e-android-native <file>`.
- **The test must describe the user's report**: reproduce exactly the symptom they described and see it fail for that reason. No speculative, logging-only or "while I'm here" code without such a test. If it can't be reproduced in a test, say so and ask for data instead of changing code.
- **What tests check**: behaviour, and the UI rules the app keeps (§4). Don't write a test that only checks one cosmetic detail; a purely cosmetic change needs no failing test.
- **Targeted runs**: build only what you test (`-p <crate>`, one `--test` file, one platform) and run only the feature's tests (`just e2e <file> <name>`, `cargo test -p <crate> <name>`). The full suite runs only before a release.
- E2E tests run against a shared, persistent seeded Synapse (`just hs-up hs-seed`), so they must be idempotent: normalise leftover state at the start. Never `hs-reset`.
- **OAuth (MAS) homeserver, opt-in**: the full QR sign-in e2e (`qr_login_mas`, #760) needs Synapse delegating to the Matrix Authentication Service: `just hs-mas-up` (http://localhost:8018, alice/bob), `just e2e-mas`, `just hs-mas-down`. It is `#[ignore]`d, so normal runs never need it. Single sign-on has its own check, never skipped quietly (#1009): `just sso-check` brings MAS up and runs the Android e2e `android_sso_mas` and the iOS simulator checks `sso` and `sso-slow`.

## 3. Platform Verification & Testing

### Desktop (GPUI / Rust)
- Check build and compilation:
  ```bash
  nix develop -c cargo check -p morpheus-desktop
  ```
- Run unit and e2e widget tests:
  ```bash
  nix develop -c cargo test -p morpheus-desktop --features e2e
  ```
- Run view-model tests:
  ```bash
  nix develop -c cargo test -p morpheus-view-model
  ```
- Binary build:
  ```bash
  nix develop -c cargo build -p morpheus-desktop
  # Output: target/debug/morpheus-desktop
  ```

### Android (Jetpack Compose / Kotlin / Rust Core)
- Check platform and Material 3 design rules:
  ```bash
  nix develop -c just android-rules
  ```
- Build debug APK:
  ```bash
  nix develop .#android-emulator -c bash -c "cd apps/android && gradle assembleDebug -PrustAbis=arm64-v8a"
  ```
- Test Device:
  - Connected test phone: Pixel 6 Pro (`24231FDEE000ZM`, raven).
  - Use `MORPHEUS_ALLOWED_PHONE=24231FDEE000ZM` when targeting ADB or running test scripts.
  - Install command:
    ```bash
    adb -s 24231FDEE000ZM install -r apps/android/app/build/outputs/apk/debug/app-debug.apk
    ```
  - The Pixel 8 Pro is the user's daily phone with the real app: hands off. Never install test builds or run tests on it unless the user asks.

## 4. UI Rules (all platforms)
- **Contrast**: all text, icons and glyphs on a filled or coloured background (selected buttons, chips, badges, toggles, accent buttons, hover/pressed fills) take their colour from the view-model theme contrast helpers (`on_colour`, `on_accent*`, `contrast`), in every theme, custom accent and transparency setting. Never hardcode a text colour on a fill.
- **Concentric radii**: anything inside a rounded container is concentric with it. An icon or button at a pill's end is treated as a circle of radius r = size/2 and inset R − r; a rounded shape inside another has radius = outer radius − padding. Use the shared helper, never hand-picked padding.
- **Escape closes every modal**: every dialog, sheet, popup, popover, menu, picker and overlay closes on Escape (desktop and any hardware keyboard on mobile; Android back does the same), returning focus to where it was. Only the topmost one closes per press. Build modals on the shared modal/sheet components so they get this for free, and add every new one to the Escape e2e test.
- **Toggle rows**: a setting that is just a toggle flips when its row is clicked anywhere (label, description, empty space), with a pointer cursor and a full-width hover over the whole row; Space/Enter on the focused row toggles. Use the shared toggle-row component, never a bare switch beside a label.
- **Settings are searchable**: every setting is registered in the shared settings index (label, keywords, page, row id) so settings search and the command palette find it and scroll to it; the "every settings row is in the index" test enforces this for new settings.
- **Android is bottom-first**: every pushed page, picker and short form rests its content at the bottom of the screen, near the thumb: the shared `BottomFirst` / `BottomFirstList` scaffold, with the room above the first item so it can come down, lists of choices filling upward from the bottom, and search fields at the bottom by the keyboard. A list that is still loading shows skeleton rows in the real rows' shape and position, so nothing flashes empty and nothing jumps when it arrives. `android_rules` enforces this; only modal bottom sheets and dialogs are exempt, because they are already anchored in the thumb's reach.
- **Ordered for the thumb (Android)**: because a page rests at the bottom, its order follows the thumb too: the row most likely to be used is the lowest, nearest the hand, and the least likely the highest. On Settings home the profile row is the last row (just above the search bar) and Sign out the first (the top), with the pages between them from Appearance, Notifications and Voice & Video near the bottom up to Bridges, Streamer mode and Help; inside a page the same (Appearance puts Theme at the bottom, then Layout, Zoom, Time format and Language above it). The phone's page order lives in `SettingsPage::on_the_phone` (bottom-up), `android_rules` guards it, and the #902 e2e measures the rows.
- **People suggestions**: anywhere friends are suggested (invites of any kind, share, new group DM, start call, people search), DM contacts are suggested too, after friends, deduplicated, from the one shared ranking in crates/view-model; never a picker's own list.
- **Nothing on screen ever jumps (hard rule)**: a message (or any row) that is already drawn never moves unless the user's own finger, wheel or keyboard moved it. On Android and desktop alike:
  - Late content reserves its exact space before it appears: a link preview either arrives with its message, or the message is drawn with a skeleton of the preview's exact size, or the preview waits until the next time the room is opened. Images, video and files use the size from their event (`w`/`h`) for a placeholder of that size. Reactions, read receipts, edits and "seen by" rows never change a row's height under a message the user is looking at.
  - Loading older messages (back-pagination) keeps every visible message exactly where it was: new rows go in off-screen, above, and the scroll offset compensates in the same frame.
  - The one exception is following the newest end: when the user is already at the bottom, a new message arriving may push the timeline up (that's what "following" means). Scrolled up, nothing moves.
  - Every timeline/list change is covered by the shared no-jump e2e check (sample visible rows' positions every frame while content loads; any move not caused by input fails).
- **Context menus**: every right-click menu (spell-check suggestions included) highlights the hovered item across the menu's full width. New menus use the shared menu-item component and are added to the full-width highlight e2e test.

### iOS (SwiftUI / Swift / Rust Core)
- **Before every iOS push run `just ios-check`**: the HIG source rules (`apps/ios/rules/ios_rules.rs`), SwiftLint `--strict` and the xtool build (the real Swift compile). CI's iOS lint job fails on the first two, which the build alone does not catch.
- iOS uses native components and animations (SwiftUI, SF Symbols, Liquid Glass), but **Android's layout, behaviour, surface type and tuned spacing**: a bottom sheet on iOS exactly when it is one on Android, a full page exactly when it is a full page there. Read the Kotlin; do not work from memory.
- **Before every iOS UI push also run the simulator check** (`just ios-sim`, then `just ios-sim-check lists|settings` and `just ios-sim-shot <name>` for the screens you changed, looking at the PNG; docs/IOS.md "iOS simulator on this PC"). Take shots only at rest (a page mid-slide is not the layout). A push that touches RoomView or the composer also needs `just ios-sim-check chat` (the four chips equal in width, edge to edge of the composer pill, 8 pt apart); one that touches the list rows or list bar needs `just ios-sim-check dms` and `lists` (the highlighted row as wide as the list bar pill). It is minutes, where a macOS CI run is about an hour.
- Do not install on the device (`just ios-xtool`); the user does.

## 5. Machine Resources
- On the main machine, builds and tests go through the lane runners in `~/morpheus-agent-scratch/` (`local-run.sh --lane desktop|android|android2|phone2`, `envy-run.sh` for envy-15); read `~/morpheus-agent-scratch/agent-rules.md` for lanes and per-platform worktrees before starting.
- Prefix heavy commands with `nice -n 19 ionice -c3`.
- **Gaming pause**: while `~/morpheus-agent-scratch/PAUSED` exists, run nothing heavy on the main PC (cargo check/build, gradle, `nix develop`, adb, emulators). Remote test machines and CI may continue. Only the user removes the pause.
- Never kill the user's own running `morpheus-desktop`.
- **Disk**: cargo never deletes old artifacts and `target/` has filled the disk before. Run `just sweep` after heavy build days; check `df -h /` and `free` when builds fail oddly. Deleting regenerable build cache is fine.
- A second NixOS test machine (`ssh envy-15`) has the same layout (`~/repos/morpheus`, `~/repos/morpheus-e2e`, its own homeserver). Edit and commit only on the main machine, push, then `git pull --ff-only` both repos there before running tests. Never commit from it.
- A third test machine, Gwen's laptop (Ubuntu in WSL2, user gswan, over Tailscale SSH), is used through `~/morpheus-agent-scratch/gwen-run.sh` (same interface and layout as `envy-run.sh`, its own queue lock, one job at a time, nice, 3 cores; it is someone else's laptop, so stay gentle).

## 6. CI & Releases
- GitHub Actions builds must stay fast with a working Rust cache on Linux, Windows and macOS: whenever CI runs, check the cache restore line and per-platform build time, and fix a cold or slow platform.
- Before a release run `just ns-gate` and `scripts/ios-call-audio.sh` (docs/releasing.md, "Quality checks before tagging"): they need the private clips and the simulator, so GitHub CI cannot.
- Release steps are in `docs/releasing.md`; tag `morpheus` and `morpheus-e2e` together.
