//! Windows lowers every other app while a process plays or records in the communications role (#622, #667).
//! WebRTC's prebuilt AudioDeviceWindowsCore in libwebrtc.lib unconditionally set AudioCategory_Communications in WASAPI,
//! causing Windows to duck other apps even when selecting the console default device (#622).
//! The fix (#667) replaces it on Windows with WindowsAudioDevice: a custom AudioDeviceModule that uses standard shared
//! WASAPI playback on the console role (eConsole) and avoids AudioCategory_Communications entirely.
//!
//! WebRTC's device module is C++ (vendor/webrtc-sys) and only built on Windows, so this reads our source:
//! the Windows path must instantiate WindowsAudioDevice, open eConsole (never eCommunications or
//! AudioCategory_Communications), select the console role through `SetPlayoutDevice/SetRecordingDevice(
//! WindowsDeviceType::kDefaultDevice)`, and never use `kDefaultCommunicationDevice`.

use std::fs;

fn source(file: &str) -> String {
    let path = format!("{}/../../vendor/webrtc-sys/src/{file}", env!("CARGO_MANIFEST_DIR"));
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn the_windows_device_module_is_custom_non_ducking() {
    let adm = source("adm_proxy.cpp");
    // On Windows, AdmProxy creates WindowsAudioDevice (not the ducking AudioDeviceWindowsCore or CoreAudio ADM2).
    assert!(adm.contains("platform_adm_ = webrtc::make_ref_counted<WindowsAudioDevice>(env_);"));
    assert!(!adm.contains("kWindowsCoreAudio2"));
}

#[test]
fn the_windows_path_selects_the_console_role_through_windows_device_type() {
    let adm = source("adm_proxy.cpp");
    assert!(
        adm.contains("kWindowsConsoleRole =\n    webrtc::AudioDeviceModule::kDefaultDevice"),
        "the console role is WindowsDeviceType::kDefaultDevice"
    );
    for file in [
        "adm_proxy.cpp",
        "audio_device_controller.cpp",
        "synthetic_audio_device.cpp",
        "windows_audio_device.cpp",
    ] {
        assert!(
            !source(file).contains("kDefaultCommunicationDevice"),
            "{file} never selects the communications device"
        );
    }
    // Nothing chosen: the module is made with the console role for playout and recording (the WindowsDeviceType overloads).
    assert!(adm.contains("selected_playout_device_ = DeviceSelection(kWindowsConsoleRole)"));
    assert!(adm.contains("selected_recording_device_ = DeviceSelection(kWindowsConsoleRole)"));
    assert!(adm.contains("platform_adm_->SetPlayoutDevice(\n          std::get<WindowsDeviceType>(*selected_playout_device_))"));
    assert!(adm.contains("platform_adm_->SetRecordingDevice(\n          std::get<WindowsDeviceType>(*selected_recording_device_))"));
    // The role is logged.
    assert!(adm.contains("Windows audio role: console"));
}

#[test]
fn windows_audio_device_uses_console_role_and_never_communications_ducking() {
    let win_adm = source("windows_audio_device.cpp");
    // Uses the console role (eConsole), never eCommunications.
    assert!(win_adm.contains("eConsole"));
    assert!(!win_adm.contains("eCommunications"));
    // Never sets AudioCategory_Communications (which triggers WASAPI ducking).
    assert!(!win_adm.contains("AudioCategory_Communications"));
}

#[test]
fn a_device_that_is_not_found_falls_back_to_the_console_role_not_to_index_0() {
    let controller = source("audio_device_controller.cpp");
    assert_eq!(controller.matches("SetPlayoutDevice(webrtc::AudioDeviceModule::kDefaultDevice)").count(), 1);
    assert_eq!(controller.matches("SetRecordingDevice(webrtc::AudioDeviceModule::kDefaultDevice)").count(), 1);
    // No index stands for a role.
    assert!(!source("adm_proxy.cpp").contains("kWindowsCommunicationsIndex"));
}
