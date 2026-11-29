//! Windows lowers every other app while a process plays or records in the communications role (#622). WebRTC's device
//! module is C++ (vendor/webrtc-sys) and only built on Windows, so this reads its source: the Windows path must open the
//! console role (`kDefaultDevice`, eConsole), never `kDefaultCommunicationDevice`, also for a device picked by id.

use std::fs;

fn source(file: &str) -> String {
    let path = format!("{}/../../vendor/webrtc-sys/src/{file}", env!("CARGO_MANIFEST_DIR"));
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn the_windows_device_module_is_opened_on_the_console_role() {
    let adm = source("adm_proxy.cpp");
    assert!(
        adm.contains("kWindowsConsoleRole =\n    webrtc::AudioDeviceModule::kDefaultDevice"),
        "the console role is kDefaultDevice"
    );
    for file in ["adm_proxy.cpp", "audio_device_controller.cpp", "synthetic_audio_device.cpp"] {
        assert!(!source(file).contains("kDefaultCommunicationDevice"), "{file} never selects the communications device");
    }
    // Nothing chosen: the console role is set when the module is made.
    assert!(adm.contains("selected_playout_device_ = DeviceSelection(kWindowsConsoleRole)"));
    assert!(adm.contains("selected_recording_device_ = DeviceSelection(kWindowsConsoleRole)"));
    // The two default entries (0 console, 1 communications) both select the console role.
    assert!(adm.contains("if (index <= kWindowsCommunicationsIndex)"));
    assert_eq!(adm.matches("return SetPlayoutDevice(kWindowsConsoleRole)").count(), 1);
    assert_eq!(adm.matches("return SetRecordingDevice(kWindowsConsoleRole)").count(), 1);
    // The role is logged.
    assert!(adm.contains("Windows audio role: console"));
}

#[test]
fn a_device_picked_by_id_never_lands_on_the_communications_entry() {
    let controller = source("audio_device_controller.cpp");
    assert_eq!(controller.matches("if (i == 1) continue;").count(), 2, "playout and recording both skip entry 1");
}
