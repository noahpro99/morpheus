# Morpheus: Agent & Contributor Instructions

## 1. Development Workflow & Coordination
- **Coordinator Pattern**: Primary agents act as coordinator: file or reference a GitHub issue first, and dispatch implementation subagents (using free models such as `opencode/deepseek-v4.1-flash-free`).
- **Review & Verify**: Once subagents finish, verify the changes with tests and builds on the target platforms before pushing to `origin/main`.

## 2. Test-Driven Development (TDD) Rule (Mandatory)
- **Always write a failing test first**: For any functional change, feature, or bug fix (anything that is not purely visual/layout styling):
  1. **Red**: Write an end-to-end (e2e) test reproducing the bug or testing the new capability, run it, and verify that it fails.
  2. **Green**: Implement the fix or feature.
  3. **Refactor & Verify**: Run the e2e test suite to confirm the test now passes and no regressions were introduced.
- **Private E2E Test Repository**:
  - All end-to-end (e2e) tests belong strictly in the private sibling repository `morpheus-e2e` (`/home/noahpro/repos/morpheus-e2e/tests/`).
  - Do NOT commit e2e test files into the public `morpheus` repository; they must stay in `morpheus-e2e`.
  - To run e2e tests from `morpheus`: `just e2e <file> [test]` or `just e2e-android-native <file>`.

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
