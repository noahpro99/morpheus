/*
 * Copyright 2026 LiveKit, Inc.
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

#pragma once

#include <atomic>
#include <future>
#include <memory>
#include <optional>
#include <thread>

#include "api/environment/environment.h"
#include "modules/audio_device/include/audio_device.h"
#include "rtc_base/synchronization/mutex.h"

#if defined(WEBRTC_WIN) || defined(_WIN32)
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <audioclient.h>
#include <audiopolicy.h>
#include <mmdeviceapi.h>
#include <wrl/client.h>
#endif

namespace livekit_ffi {

#if defined(WEBRTC_WIN) || defined(_WIN32)

// WindowsAudioDevice is a custom Windows Audio Device Module (ADM) for WASAPI playback
// that opens the console role (eConsole) and deliberately avoids AudioCategory_Communications.
// WebRTC's built-in AudioDeviceWindowsCore unconditionally calls SetClientProperties with
// AudioCategory_Communications inside prebuilt libwebrtc.lib, which causes Windows WASAPI
// to duck (lower volume by 80%) all other running applications on the system (#622, #667).
//
// All WASAPI COM objects are created, used, and released exclusively on the render thread
// while COM is initialized on that thread for their entire lifetime.
class WindowsAudioDevice : public webrtc::AudioDeviceModule {
 public:
  explicit WindowsAudioDevice(const webrtc::Environment& env);
  ~WindowsAudioDevice() override;

  int32_t ActiveAudioLayer(AudioLayer* audioLayer) const override;
  int32_t RegisterAudioCallback(webrtc::AudioTransport* transport) override;

  int32_t Init() override;
  int32_t Terminate() override;
  bool Initialized() const override;

  int16_t PlayoutDevices() override;
  int16_t RecordingDevices() override;
  int32_t PlayoutDeviceName(uint16_t index,
                            char name[webrtc::kAdmMaxDeviceNameSize],
                            char guid[webrtc::kAdmMaxGuidSize]) override;
  int32_t RecordingDeviceName(uint16_t index,
                              char name[webrtc::kAdmMaxDeviceNameSize],
                              char guid[webrtc::kAdmMaxGuidSize]) override;

  int32_t SetPlayoutDevice(uint16_t index) override;
  int32_t SetPlayoutDevice(WindowsDeviceType device) override;
  int32_t SetRecordingDevice(uint16_t index) override;
  int32_t SetRecordingDevice(WindowsDeviceType device) override;

  int32_t PlayoutIsAvailable(bool* available) override;
  int32_t InitPlayout() override;
  bool PlayoutIsInitialized() const override;
  int32_t RecordingIsAvailable(bool* available) override;
  int32_t InitRecording() override;
  bool RecordingIsInitialized() const override;

  int32_t StartPlayout() override;
  int32_t StopPlayout() override;
  bool Playing() const override;
  int32_t StartRecording() override;
  int32_t StopRecording() override;
  bool Recording() const override;

  int32_t InitSpeaker() override;
  bool SpeakerIsInitialized() const override;
  int32_t InitMicrophone() override;
  bool MicrophoneIsInitialized() const override;

  int32_t SpeakerVolumeIsAvailable(bool* available) override;
  int32_t SetSpeakerVolume(uint32_t volume) override;
  int32_t SpeakerVolume(uint32_t* volume) const override;
  int32_t MaxSpeakerVolume(uint32_t* maxVolume) const override;
  int32_t MinSpeakerVolume(uint32_t* minVolume) const override;

  int32_t MicrophoneVolumeIsAvailable(bool* available) override;
  int32_t SetMicrophoneVolume(uint32_t volume) override;
  int32_t MicrophoneVolume(uint32_t* volume) const override;
  int32_t MaxMicrophoneVolume(uint32_t* maxVolume) const override;
  int32_t MinMicrophoneVolume(uint32_t* minVolume) const override;

  int32_t SpeakerMuteIsAvailable(bool* available) override;
  int32_t SetSpeakerMute(bool enable) override;
  int32_t SpeakerMute(bool* enabled) const override;

  int32_t MicrophoneMuteIsAvailable(bool* available) override;
  int32_t SetMicrophoneMute(bool enable) override;
  int32_t MicrophoneMute(bool* enabled) const override;

  int32_t StereoPlayoutIsAvailable(bool* available) const override;
  int32_t SetStereoPlayout(bool enable) override;
  int32_t StereoPlayout(bool* enabled) const override;
  int32_t StereoRecordingIsAvailable(bool* available) const override;
  int32_t SetStereoRecording(bool enable) override;
  int32_t StereoRecording(bool* enabled) const override;

  int32_t PlayoutDelay(uint16_t* delayMS) const override;

  bool BuiltInAECIsAvailable() const override;
  bool BuiltInAGCIsAvailable() const override;
  bool BuiltInNSIsAvailable() const override;

  int32_t EnableBuiltInAEC(bool enable) override;
  int32_t EnableBuiltInAGC(bool enable) override;
  int32_t EnableBuiltInNS(bool enable) override;

  int32_t SetObserver(webrtc::AudioDeviceObserver* observer) override;

 private:
  void RenderThreadProc(std::optional<uint16_t> device_index,
                        HANDLE shutdown_event,
                        std::promise<bool> started);
  static Microsoft::WRL::ComPtr<IMMDevice> GetSelectedPlayoutDevice(
      IMMDeviceEnumerator* enumerator,
      std::optional<uint16_t> device_index);

  const webrtc::Environment env_;
  mutable webrtc::Mutex mutex_;

  std::atomic<webrtc::AudioTransport*> audio_transport_{nullptr};
  webrtc::AudioDeviceObserver* observer_ = nullptr;

  bool initialized_ = false;
  bool playout_initialized_ = false;
  bool playing_ = false;
  bool recording_ = false;

  std::optional<uint16_t> selected_playout_index_;
  std::optional<WindowsDeviceType> selected_playout_role_;
  std::optional<uint16_t> selected_recording_index_;
  std::optional<WindowsDeviceType> selected_recording_role_;

  std::atomic<uint32_t> speaker_volume_{255};
  std::atomic<bool> speaker_mute_{false};
  std::atomic<bool> volume_dirty_{false};

  HANDLE shutdown_event_ = nullptr;
  std::unique_ptr<std::thread> render_thread_;
};

#endif  // defined(WEBRTC_WIN) || defined(_WIN32)

}  // namespace livekit_ffi
