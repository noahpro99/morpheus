//! Windows lowers every other app while a process plays or records in the communications role (#622). WebRTC's device
//! module is C++ (vendor/webrtc-sys, built with kPlatformDefaultAudio: the legacy AudioDeviceWindowsCore, whose indices
//! count real devices only and which defaults to `kDefaultCommunicationDevice`) and only built on Windows, so this reads
//! our source: the Windows path must select the console role through `SetPlayoutDevice/SetRecordingDevice(
//! WindowsDeviceType::kDefaultDevice)`, never `kDefaultCommunicationDevice`, and no index may stand for a role.

use std::fs;

fn source(file: &str) -> String {
    let path = format!("{}/../../vendor/webrtc-sys/src/{file}", env!("CARGO_MANIFEST_DIR"));
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn the_device_module_is_the_legacy_one() {
    // Which module the role API below belongs to: AudioDeviceWindowsCore (not the CoreAudio ADM2 with its two extra entries).
    let adm = source("adm_proxy.cpp");
    assert!(adm.contains("CreateAudioDeviceModule(\n      env_, webrtc::AudioDeviceModule::kPlatformDefaultAudio)"));
    assert!(!adm.contains("kWindowsCoreAudio2"));
}

#[test]
fn the_windows_path_selects_the_console_role_through_windows_device_type() {
    let adm = source("adm_proxy.cpp");
    assert!(
        adm.contains("kWindowsConsoleRole =\n    webrtc::AudioDeviceModule::kDefaultDevice"),
        "the console role is WindowsDeviceType::kDefaultDevice"
    );
    for file in ["adm_proxy.cpp", "audio_device_controller.cpp", "synthetic_audio_device.cpp"] {
        assert!(!source(file).contains("kDefaultCommunicationDevice"), "{file} never selects the communications device");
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
fn a_device_that_is_not_found_falls_back_to_the_console_role_not_to_index_0() {
    let controller = source("audio_device_controller.cpp");
    assert_eq!(controller.matches("SetPlayoutDevice(webrtc::AudioDeviceModule::kDefaultDevice)").count(), 1);
    assert_eq!(controller.matches("SetRecordingDevice(webrtc::AudioDeviceModule::kDefaultDevice)").count(), 1);
    // No index stands for a role.
    assert!(!source("adm_proxy.cpp").contains("kWindowsCommunicationsIndex"));
}
