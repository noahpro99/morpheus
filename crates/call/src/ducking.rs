//! Windows: keep other apps at their volume during a call.
//!
//! Windows lowers every other app ("When Windows detects communications
//! activity: reduce other sounds by 80%") whenever any process opens an audio
//! stream that either uses the `eCommunications` role or sets
//! `AudioCategory_Communications` in WASAPI (`IAudioClient2::SetClientProperties`).
//! WebRTC's prebuilt `AudioDeviceWindowsCore` in `libwebrtc.lib` unconditionally
//! set `AudioCategory_Communications`, so selecting `kDefaultDevice` (#622) still
//! caused Windows to duck other apps (#667).
//! The true fix for that is in the device module (`vendor/webrtc-sys`,
//! `windows_audio_device.cpp`): the Windows platform ADM is `WindowsAudioDevice`,
//! which opens playout directly on the console role (`eConsole`) using standard
//! shared-mode WASAPI, completely avoiding `AudioCategory_Communications`.
//!
//! What is here is only a backstop, and it is not that fix:
//! `IAudioSessionControl2::SetDuckingPreference(TRUE)` stops *other* streams
//! from ducking *this* session (what a media player calls); it does not stop this
//! process's communications stream from ducking everyone else (3198c3c4 relied on
//! it and changed nothing). It is harmless, so each of this process's audio
//! sessions, on every active speaker and microphone, still gets it, the
//! process's default session on each device included (the call's streams
//! join it when they open later).
//!
//! COM through raw calls: this module alone may use `unsafe`.
#![allow(unsafe_code)]

use tracing::{info, warn};
use windows::{
    Win32::{
        Media::Audio::{
            DEVICE_STATE_ACTIVE, IAudioSessionControl, IAudioSessionControl2,
            IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator, eAll,
        },
        System::Com::{
            CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
        },
    },
    core::Interface as _,
};

/// Opt this process's audio sessions out of ducking, on a thread of its own
/// (COM is set up there). `why` goes in the log line.
pub(crate) fn opt_out(why: &'static str) {
    let _ = std::thread::Builder::new()
        .name("ducking-opt-out".into())
        .spawn(move || {
            // SAFETY: COM for this thread, undone below.
            if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
                warn!(why, "ducking opt-out: no COM");
                return;
            }
            match opt_out_all() {
                Ok((sessions, devices)) => {
                    info!(why, devices, "ducking opt-out: {sessions} sessions")
                }
                Err(err) => warn!(why, %err, "ducking opt-out failed"),
            }
            // SAFETY: matches the CoInitializeEx above.
            unsafe { CoUninitialize() };
        });
}

/// Opt out again as the call's streams come up: a stream's session exists only once its audio client has started, so the
/// pass at the call's start can miss it. Passes at once and after 0.5, 2 and 5 s (the process's sessions on each device,
/// whichever the stream joined). The call plays in the console role (#622).
pub(crate) fn opt_out_after_start(why: &'static str) {
    let _ = std::thread::Builder::new()
        .name("ducking-opt-out-late".into())
        .spawn(move || {
            // SAFETY: COM for this thread, undone below.
            if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
                warn!(why, "ducking opt-out: no COM");
                return;
            }
            info!(why, role = "console", "call audio role");
            for wait_ms in [0u64, 500, 1500, 3000] {
                std::thread::sleep(std::time::Duration::from_millis(wait_ms));
                match opt_out_all() {
                    Ok((sessions, devices)) => info!(why, devices, "ducking opt-out (late): {sessions} sessions"),
                    Err(err) => warn!(why, %err, "ducking opt-out failed"),
                }
            }
            // SAFETY: matches the CoInitializeEx above.
            unsafe { CoUninitialize() };
        });
}

/// Sessions opted out, and the active devices looked at.
fn opt_out_all() -> windows::core::Result<(u32, u32)> {
    let pid = std::process::id();
    let mut sessions = 0;
    // SAFETY: plain COM calls on interfaces this function owns.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = enumerator.EnumAudioEndpoints(eAll, DEVICE_STATE_ACTIVE)?;
        let count = devices.GetCount()?;
        for i in 0..count {
            let Ok(device) = devices.Item(i) else {
                continue;
            };
            let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                continue;
            };
            // The process's default session on this device (made now if
            // no stream opened it yet).
            if let Ok(own) = manager.GetAudioSessionControl(None, 0)
                && opt_out_one(&own, None)
            {
                sessions += 1;
            }
            // And any other session of ours already there.
            let Ok(list) = manager.GetSessionEnumerator() else {
                continue;
            };
            for s in 0..list.GetCount().unwrap_or(0) {
                if let Ok(session) = list.GetSession(s)
                    && opt_out_one(&session, Some(pid))
                {
                    sessions += 1;
                }
            }
        }
        Ok((sessions, count))
    }
}

/// Opt `session` out, if it is this process's (`pid`, when given).
unsafe fn opt_out_one(session: &IAudioSessionControl, pid: Option<u32>) -> bool {
    let Ok(session) = session.cast::<IAudioSessionControl2>() else {
        return false;
    };
    // SAFETY: a live session interface.
    unsafe {
        if let Some(pid) = pid
            && session.GetProcessId().ok() != Some(pid)
        {
            return false;
        }
        session.SetDuckingPreference(true).is_ok()
    }
}
