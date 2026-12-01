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

#include "livekit/windows_audio_device.h"

#if defined(WEBRTC_WIN) || defined(_WIN32)

#include <avrt.h>
#include <functiondiscoverykeys_devpkey.h>
#include <ksmedia.h>
#include <stringapiset.h>

#include <algorithm>
#include <cstring>
#include <vector>

#include "rtc_base/logging.h"

#pragma comment(lib, "avrt.lib")

namespace livekit_ffi {

namespace {

// PKEY_Device_FriendlyName: {a45c254e-df1c-4efd-8020-67d146a850e0}, 14
static const PROPERTYKEY kPKeyDeviceFriendlyName = {
    {0xa45c254e, 0xdf1c, 0x4efd, {0x80, 0x20, 0x67, 0xd1, 0x46, 0xa8, 0x50, 0xe0}}, 14};

class ScopedCoInit {
 public:
  ScopedCoInit() {
    hr_ = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
  }
  ~ScopedCoInit() {
    if (SUCCEEDED(hr_)) {
      CoUninitialize();
    }
  }
  bool Succeeded() const { return SUCCEEDED(hr_) || hr_ == RPC_E_CHANGED_MODE; }

 private:
  HRESULT hr_;
};

static int32_t GetDeviceNameAndGuid(
    EDataFlow data_flow,
    uint16_t index,
    char name[webrtc::kAdmMaxDeviceNameSize],
    char guid[webrtc::kAdmMaxGuidSize]) {
  if (name) name[0] = '\0';
  if (guid) guid[0] = '\0';

  ScopedCoInit com;
  Microsoft::WRL::ComPtr<IMMDeviceEnumerator> enumerator;
  if (FAILED(CoCreateInstance(__uuidof(MMDeviceEnumerator), nullptr,
                              CLSCTX_ALL, IID_PPV_ARGS(&enumerator))) || !enumerator) {
    return -1;
  }

  Microsoft::WRL::ComPtr<IMMDeviceCollection> collection;
  if (FAILED(enumerator->EnumAudioEndpoints(data_flow, DEVICE_STATE_ACTIVE, &collection)) || !collection) {
    return -1;
  }

  UINT count = 0;
  collection->GetCount(&count);
  if (index >= count) return -1;

  Microsoft::WRL::ComPtr<IMMDevice> device;
  if (FAILED(collection->Item(index, &device)) || !device) return -1;

  if (guid) {
    LPWSTR dev_id = nullptr;
    if (SUCCEEDED(device->GetId(&dev_id)) && dev_id) {
      WideCharToMultiByte(CP_UTF8, 0, dev_id, -1, guid, webrtc::kAdmMaxGuidSize, nullptr, nullptr);
      guid[webrtc::kAdmMaxGuidSize - 1] = '\0';
      CoTaskMemFree(dev_id);
    }
  }

  if (name) {
    Microsoft::WRL::ComPtr<IPropertyStore> props;
    if (SUCCEEDED(device->OpenPropertyStore(STGM_READ, &props)) && props) {
      PROPVARIANT pv;
      PropVariantInit(&pv);
      if (SUCCEEDED(props->GetValue(kPKeyDeviceFriendlyName, &pv)) && pv.vt == VT_LPWSTR && pv.pwszVal) {
        WideCharToMultiByte(CP_UTF8, 0, pv.pwszVal, -1, name, webrtc::kAdmMaxDeviceNameSize, nullptr, nullptr);
        name[webrtc::kAdmMaxDeviceNameSize - 1] = '\0';
      }
      PropVariantClear(&pv);
    }
  }

  return 0;
}

static bool IsFloatMixFormat(const WAVEFORMATEX* fmt) {
  if (!fmt) return false;
  if (fmt->wFormatTag == WAVE_FORMAT_IEEE_FLOAT) return true;
  if (fmt->wFormatTag == WAVE_FORMAT_EXTENSIBLE &&
      fmt->cbSize >= sizeof(WAVEFORMATEXTENSIBLE) - sizeof(WAVEFORMATEX)) {
    const auto* ext = reinterpret_cast<const WAVEFORMATEXTENSIBLE*>(fmt);
    return IsEqualGUID(ext->SubFormat, KSDATAFORMAT_SUBTYPE_IEEE_FLOAT) != 0;
  }
  return false;
}

}  // namespace

WindowsAudioDevice::WindowsAudioDevice(const webrtc::Environment& env)
    : env_(env) {}

WindowsAudioDevice::~WindowsAudioDevice() {
  Terminate();
}

int32_t WindowsAudioDevice::ActiveAudioLayer(AudioLayer* audioLayer) const {
  *audioLayer = AudioLayer::kWindowsCoreAudio;
  return 0;
}

int32_t WindowsAudioDevice::RegisterAudioCallback(webrtc::AudioTransport* transport) {
  audio_transport_.store(transport, std::memory_order_release);
  return 0;
}

int32_t WindowsAudioDevice::Init() {
  webrtc::MutexLock lock(&mutex_);
  initialized_ = true;
  return 0;
}

int32_t WindowsAudioDevice::Terminate() {
  StopPlayout();
  webrtc::MutexLock lock(&mutex_);
  initialized_ = false;
  playout_initialized_ = false;
  return 0;
}

bool WindowsAudioDevice::Initialized() const {
  webrtc::MutexLock lock(&mutex_);
  return initialized_;
}

int16_t WindowsAudioDevice::PlayoutDevices() {
  ScopedCoInit com;
  Microsoft::WRL::ComPtr<IMMDeviceEnumerator> enumerator;
  if (FAILED(CoCreateInstance(__uuidof(MMDeviceEnumerator), nullptr,
                              CLSCTX_ALL, IID_PPV_ARGS(&enumerator))) || !enumerator) {
    return 0;
  }
  Microsoft::WRL::ComPtr<IMMDeviceCollection> collection;
  if (FAILED(enumerator->EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE, &collection)) || !collection) {
    return 0;
  }
  UINT count = 0;
  collection->GetCount(&count);
  return static_cast<int16_t>(count);
}

int16_t WindowsAudioDevice::RecordingDevices() {
  ScopedCoInit com;
  Microsoft::WRL::ComPtr<IMMDeviceEnumerator> enumerator;
  if (FAILED(CoCreateInstance(__uuidof(MMDeviceEnumerator), nullptr,
                              CLSCTX_ALL, IID_PPV_ARGS(&enumerator))) || !enumerator) {
    return 0;
  }
  Microsoft::WRL::ComPtr<IMMDeviceCollection> collection;
  if (FAILED(enumerator->EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE, &collection)) || !collection) {
    return 0;
  }
  UINT count = 0;
  collection->GetCount(&count);
  return static_cast<int16_t>(count);
}

int32_t WindowsAudioDevice::PlayoutDeviceName(
    uint16_t index,
    char name[webrtc::kAdmMaxDeviceNameSize],
    char guid[webrtc::kAdmMaxGuidSize]) {
  return GetDeviceNameAndGuid(eRender, index, name, guid);
}

int32_t WindowsAudioDevice::RecordingDeviceName(
    uint16_t index,
    char name[webrtc::kAdmMaxDeviceNameSize],
    char guid[webrtc::kAdmMaxGuidSize]) {
  return GetDeviceNameAndGuid(eCapture, index, name, guid);
}

int32_t WindowsAudioDevice::SetPlayoutDevice(uint16_t index) {
  bool restart = false;
  {
    webrtc::MutexLock lock(&mutex_);
    if (selected_playout_index_.has_value() && *selected_playout_index_ == index &&
        !selected_playout_role_.has_value()) {
      return 0;
    }
    selected_playout_index_ = index;
    selected_playout_role_ = std::nullopt;
    restart = playing_;
  }
  if (restart) {
    StopPlayout();
    StartPlayout();
  }
  return 0;
}

int32_t WindowsAudioDevice::SetPlayoutDevice(WindowsDeviceType device) {
  bool restart = false;
  {
    webrtc::MutexLock lock(&mutex_);
    if (selected_playout_role_.has_value() && *selected_playout_role_ == device &&
        !selected_playout_index_.has_value()) {
      return 0;
    }
    selected_playout_role_ = device;
    selected_playout_index_ = std::nullopt;
    restart = playing_;
  }
  if (restart) {
    StopPlayout();
    StartPlayout();
  }
  return 0;
}

int32_t WindowsAudioDevice::SetRecordingDevice(uint16_t index) {
  webrtc::MutexLock lock(&mutex_);
  selected_recording_index_ = index;
  selected_recording_role_ = std::nullopt;
  return 0;
}

int32_t WindowsAudioDevice::SetRecordingDevice(WindowsDeviceType device) {
  webrtc::MutexLock lock(&mutex_);
  selected_recording_role_ = device;
  selected_recording_index_ = std::nullopt;
  return 0;
}

int32_t WindowsAudioDevice::PlayoutIsAvailable(bool* available) {
  *available = true;
  return 0;
}

Microsoft::WRL::ComPtr<IMMDevice> WindowsAudioDevice::GetSelectedPlayoutDevice(
    IMMDeviceEnumerator* enumerator,
    std::optional<uint16_t> device_index) {
  Microsoft::WRL::ComPtr<IMMDevice> device;
  if (device_index.has_value()) {
    Microsoft::WRL::ComPtr<IMMDeviceCollection> collection;
    if (SUCCEEDED(enumerator->EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE, &collection)) && collection) {
      UINT count = 0;
      collection->GetCount(&count);
      if (*device_index < count) {
        collection->Item(*device_index, &device);
      }
    }
  }
  if (!device) {
    // Console role (eConsole): never the communications role, which causes Windows to duck other apps (#622, #667)!
    enumerator->GetDefaultAudioEndpoint(eRender, eConsole, &device);
  }
  return device;
}

int32_t WindowsAudioDevice::InitPlayout() {
  webrtc::MutexLock lock(&mutex_);
  playout_initialized_ = true;
  return 0;
}

bool WindowsAudioDevice::PlayoutIsInitialized() const {
  webrtc::MutexLock lock(&mutex_);
  return playout_initialized_;
}

int32_t WindowsAudioDevice::RecordingIsAvailable(bool* available) {
  *available = true;
  return 0;
}

int32_t WindowsAudioDevice::InitRecording() {
  return 0;
}

bool WindowsAudioDevice::RecordingIsInitialized() const {
  return true;
}

int32_t WindowsAudioDevice::StartPlayout() {
  std::optional<uint16_t> device_index;
  HANDLE shutdown_event = nullptr;
  std::promise<bool> started_promise;
  std::future<bool> started_future = started_promise.get_future();

  {
    webrtc::MutexLock lock(&mutex_);
    if (playing_) return 0;
    playout_initialized_ = true;
    device_index = selected_playout_index_;
    shutdown_event = CreateEvent(nullptr, TRUE, FALSE, nullptr);
    if (!shutdown_event) return -1;
    shutdown_event_ = shutdown_event;
    playing_ = true;
    render_thread_ = std::make_unique<std::thread>(
        &WindowsAudioDevice::RenderThreadProc,
        this,
        device_index,
        shutdown_event,
        std::move(started_promise));
  }

  const bool ok = started_future.get();
  if (!ok) {
    StopPlayout();
    return -1;
  }
  return 0;
}

int32_t WindowsAudioDevice::StopPlayout() {
  std::unique_ptr<std::thread> thread_to_join;
  HANDLE shutdown_event = nullptr;
  {
    webrtc::MutexLock lock(&mutex_);
    if (!playing_ && !render_thread_) return 0;
    playing_ = false;
    shutdown_event = shutdown_event_;
    shutdown_event_ = nullptr;
    if (shutdown_event) {
      SetEvent(shutdown_event);
    }
    thread_to_join = std::move(render_thread_);
  }

  if (thread_to_join && thread_to_join->joinable()) {
    thread_to_join->join();
  }
  if (shutdown_event) {
    CloseHandle(shutdown_event);
  }
  return 0;
}

bool WindowsAudioDevice::Playing() const {
  webrtc::MutexLock lock(&mutex_);
  return playing_;
}

int32_t WindowsAudioDevice::StartRecording() {
  webrtc::MutexLock lock(&mutex_);
  recording_ = true;
  return 0;
}

int32_t WindowsAudioDevice::StopRecording() {
  webrtc::MutexLock lock(&mutex_);
  recording_ = false;
  return 0;
}

bool WindowsAudioDevice::Recording() const {
  webrtc::MutexLock lock(&mutex_);
  return recording_;
}

int32_t WindowsAudioDevice::InitSpeaker() {
  return 0;
}

bool WindowsAudioDevice::SpeakerIsInitialized() const {
  return true;
}

int32_t WindowsAudioDevice::InitMicrophone() {
  return 0;
}

bool WindowsAudioDevice::MicrophoneIsInitialized() const {
  return true;
}

int32_t WindowsAudioDevice::SpeakerVolumeIsAvailable(bool* available) {
  *available = true;
  return 0;
}

int32_t WindowsAudioDevice::SetSpeakerVolume(uint32_t volume) {
  speaker_volume_.store(std::min<uint32_t>(volume, 255), std::memory_order_relaxed);
  volume_dirty_.store(true, std::memory_order_release);
  return 0;
}

int32_t WindowsAudioDevice::SpeakerVolume(uint32_t* volume) const {
  *volume = speaker_volume_.load(std::memory_order_relaxed);
  return 0;
}

int32_t WindowsAudioDevice::MaxSpeakerVolume(uint32_t* maxVolume) const {
  *maxVolume = 255;
  return 0;
}

int32_t WindowsAudioDevice::MinSpeakerVolume(uint32_t* minVolume) const {
  *minVolume = 0;
  return 0;
}

int32_t WindowsAudioDevice::MicrophoneVolumeIsAvailable(bool* available) {
  *available = false;
  return 0;
}

int32_t WindowsAudioDevice::SetMicrophoneVolume(uint32_t volume) {
  return 0;
}

int32_t WindowsAudioDevice::MicrophoneVolume(uint32_t* volume) const {
  *volume = 255;
  return 0;
}

int32_t WindowsAudioDevice::MaxMicrophoneVolume(uint32_t* maxVolume) const {
  *maxVolume = 255;
  return 0;
}

int32_t WindowsAudioDevice::MinMicrophoneVolume(uint32_t* minVolume) const {
  *minVolume = 0;
  return 0;
}

int32_t WindowsAudioDevice::SpeakerMuteIsAvailable(bool* available) {
  *available = true;
  return 0;
}

int32_t WindowsAudioDevice::SetSpeakerMute(bool enable) {
  speaker_mute_.store(enable, std::memory_order_relaxed);
  volume_dirty_.store(true, std::memory_order_release);
  return 0;
}

int32_t WindowsAudioDevice::SpeakerMute(bool* enabled) const {
  *enabled = speaker_mute_.load(std::memory_order_relaxed);
  return 0;
}

int32_t WindowsAudioDevice::MicrophoneMuteIsAvailable(bool* available) {
  *available = false;
  return 0;
}

int32_t WindowsAudioDevice::SetMicrophoneMute(bool enable) {
  return 0;
}

int32_t WindowsAudioDevice::MicrophoneMute(bool* enabled) const {
  *enabled = false;
  return 0;
}

int32_t WindowsAudioDevice::StereoPlayoutIsAvailable(bool* available) const {
  *available = true;
  return 0;
}

int32_t WindowsAudioDevice::SetStereoPlayout(bool enable) {
  return 0;
}

int32_t WindowsAudioDevice::StereoPlayout(bool* enabled) const {
  *enabled = true;
  return 0;
}

int32_t WindowsAudioDevice::StereoRecordingIsAvailable(bool* available) const {
  *available = true;
  return 0;
}

int32_t WindowsAudioDevice::SetStereoRecording(bool enable) {
  return 0;
}

int32_t WindowsAudioDevice::StereoRecording(bool* enabled) const {
  *enabled = false;
  return 0;
}

int32_t WindowsAudioDevice::PlayoutDelay(uint16_t* delayMS) const {
  *delayMS = 20;
  return 0;
}

bool WindowsAudioDevice::BuiltInAECIsAvailable() const {
  return false;
}

bool WindowsAudioDevice::BuiltInAGCIsAvailable() const {
  return false;
}

bool WindowsAudioDevice::BuiltInNSIsAvailable() const {
  return false;
}

int32_t WindowsAudioDevice::EnableBuiltInAEC(bool enable) {
  return 0;
}

int32_t WindowsAudioDevice::EnableBuiltInAGC(bool enable) {
  return 0;
}

int32_t WindowsAudioDevice::EnableBuiltInNS(bool enable) {
  return 0;
}

int32_t WindowsAudioDevice::SetObserver(webrtc::AudioDeviceObserver* observer) {
  webrtc::MutexLock lock(&mutex_);
  observer_ = observer;
  return 0;
}

void WindowsAudioDevice::RenderThreadProc(
    std::optional<uint16_t> device_index,
    HANDLE shutdown_event,
    std::promise<bool> started) {
  ScopedCoInit com;
  if (!com.Succeeded()) {
    RTC_LOG(LS_ERROR) << "WindowsAudioDevice: CoInitializeEx failed on render thread";
    started.set_value(false);
    return;
  }

  Microsoft::WRL::ComPtr<IMMDeviceEnumerator> enumerator;
  HRESULT hr = CoCreateInstance(__uuidof(MMDeviceEnumerator), nullptr,
                                CLSCTX_ALL, IID_PPV_ARGS(&enumerator));
  if (FAILED(hr) || !enumerator) {
    RTC_LOG(LS_ERROR) << "WindowsAudioDevice: Failed to create MMDeviceEnumerator, hr=" << hr;
    started.set_value(false);
    return;
  }

  Microsoft::WRL::ComPtr<IMMDevice> device = GetSelectedPlayoutDevice(enumerator.Get(), device_index);
  if (!device) {
    RTC_LOG(LS_ERROR) << "WindowsAudioDevice: Failed to obtain playout device";
    started.set_value(false);
    return;
  }

  Microsoft::WRL::ComPtr<IAudioClient> audio_client;
  hr = device->Activate(__uuidof(IAudioClient), CLSCTX_ALL, nullptr,
                        reinterpret_cast<void**>(audio_client.GetAddressOf()));
  if (FAILED(hr) || !audio_client) {
    RTC_LOG(LS_ERROR) << "WindowsAudioDevice: Failed to activate IAudioClient, hr=" << hr;
    started.set_value(false);
    return;
  }

  // Request 48 kHz 16-bit stereo PCM with WASAPI auto-conversion so any device sample rate
  // or channel layout works cleanly without manual resampling.
  WAVEFORMATEX wfx = {};
  wfx.wFormatTag = WAVE_FORMAT_PCM;
  wfx.nChannels = 2;
  wfx.nSamplesPerSec = 48000;
  wfx.wBitsPerSample = 16;
  wfx.nBlockAlign = 4;
  wfx.nAvgBytesPerSec = 48000 * 4;
  wfx.cbSize = 0;

  uint32_t sample_rate = 48000;
  uint16_t render_channels = 2;
  bool render_float = false;

  REFERENCE_TIME buffer_duration = 200000;  // 20 ms in 100-ns units
  hr = audio_client->Initialize(
      AUDCLNT_SHAREMODE_SHARED,
      AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM |
          AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
      buffer_duration,
      0,
      &wfx,
      nullptr);
  if (FAILED(hr)) {
    // Fallback to device mix format if AUTOCONVERTPCM is unavailable.
    WAVEFORMATEX* mix_format = nullptr;
    if (SUCCEEDED(audio_client->GetMixFormat(&mix_format)) && mix_format) {
      hr = audio_client->Initialize(
          AUDCLNT_SHAREMODE_SHARED,
          AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
          buffer_duration,
          0,
          mix_format,
          nullptr);
      if (SUCCEEDED(hr)) {
        sample_rate = mix_format->nSamplesPerSec;
        render_channels = mix_format->nChannels;
        render_float = IsFloatMixFormat(mix_format);
      }
      CoTaskMemFree(mix_format);
    }
    if (FAILED(hr)) {
      RTC_LOG(LS_ERROR) << "WindowsAudioDevice: IAudioClient::Initialize failed, hr=" << hr;
      started.set_value(false);
      return;
    }
  }

  // CRITICAL (#667): Deliberately do NOT set communications category properties.
  // By avoiding the communications category and opening eConsole instead of the
  // communications endpoint, Windows WASAPI treats this stream as AudioCategory_Other
  // and DOES NOT duck other running applications!

  HANDLE samples_ready_event = CreateEvent(nullptr, FALSE, FALSE, nullptr);
  if (!samples_ready_event) {
    RTC_LOG(LS_ERROR) << "WindowsAudioDevice: Failed to create samples ready event";
    started.set_value(false);
    return;
  }

  hr = audio_client->SetEventHandle(samples_ready_event);
  if (FAILED(hr)) {
    RTC_LOG(LS_ERROR) << "WindowsAudioDevice: SetEventHandle failed, hr=" << hr;
    CloseHandle(samples_ready_event);
    started.set_value(false);
    return;
  }

  Microsoft::WRL::ComPtr<IAudioRenderClient> render_client;
  hr = audio_client->GetService(__uuidof(IAudioRenderClient),
                                reinterpret_cast<void**>(render_client.GetAddressOf()));
  if (FAILED(hr) || !render_client) {
    RTC_LOG(LS_ERROR) << "WindowsAudioDevice: Failed to get IAudioRenderClient, hr=" << hr;
    CloseHandle(samples_ready_event);
    started.set_value(false);
    return;
  }

  Microsoft::WRL::ComPtr<ISimpleAudioVolume> simple_vol;
  audio_client->GetService(__uuidof(ISimpleAudioVolume),
                           reinterpret_cast<void**>(simple_vol.GetAddressOf()));

  auto apply_volume = [&]() {
    if (!simple_vol) return;
    float fvol = static_cast<float>(speaker_volume_.load(std::memory_order_relaxed)) / 255.0f;
    simple_vol->SetMasterVolume(fvol, nullptr);
    simple_vol->SetMute(speaker_mute_.load(std::memory_order_relaxed) ? TRUE : FALSE, nullptr);
    volume_dirty_.store(false, std::memory_order_release);
  };
  apply_volume();

  UINT32 buffer_frame_count = 0;
  hr = audio_client->GetBufferSize(&buffer_frame_count);
  if (FAILED(hr) || buffer_frame_count == 0) {
    RTC_LOG(LS_ERROR) << "WindowsAudioDevice: GetBufferSize failed, hr=" << hr;
    CloseHandle(samples_ready_event);
    started.set_value(false);
    return;
  }

  // Pre-roll with silence BEFORE Start() per MSDN WASAPI guidelines.
  BYTE* preroll = nullptr;
  if (SUCCEEDED(render_client->GetBuffer(buffer_frame_count, &preroll)) && preroll) {
    render_client->ReleaseBuffer(buffer_frame_count, AUDCLNT_BUFFERFLAGS_SILENT);
  }

  hr = audio_client->Start();
  if (FAILED(hr)) {
    RTC_LOG(LS_ERROR) << "WindowsAudioDevice: IAudioClient::Start failed, hr=" << hr;
    CloseHandle(samples_ready_event);
    started.set_value(false);
    return;
  }

  started.set_value(true);

  DWORD task_index = 0;
  HANDLE mmcss = AvSetMmThreadCharacteristicsA("Pro Audio", &task_index);
  if (!mmcss) {
    mmcss = AvSetMmThreadCharacteristicsA("Audio", &task_index);
  }

  const size_t samples_per_10ms = sample_rate / 100;
  const size_t webrtc_channels = std::min<uint16_t>(render_channels, 2);
  const size_t webrtc_bytes_per_frame = webrtc_channels * sizeof(int16_t);
  std::vector<int16_t> temp_buffer(samples_per_10ms * webrtc_channels);

  HANDLE wait_handles[2] = {shutdown_event, samples_ready_event};

  while (true) {
    DWORD wait = WaitForMultipleObjects(2, wait_handles, FALSE, 50);
    if (wait == WAIT_OBJECT_0) {
      break;
    }

    if (volume_dirty_.load(std::memory_order_acquire)) {
      apply_volume();
    }

    UINT32 padding = 0;
    hr = audio_client->GetCurrentPadding(&padding);
    if (hr == AUDCLNT_E_DEVICE_INVALIDATED) {
      RTC_LOG(LS_WARNING) << "WindowsAudioDevice: playout device invalidated";
      break;
    }
    if (FAILED(hr)) continue;

    UINT32 frames_needed = (buffer_frame_count > padding) ? (buffer_frame_count - padding) : 0;
    webrtc::AudioTransport* transport = audio_transport_.load(std::memory_order_acquire);

    while (frames_needed >= samples_per_10ms) {
      int64_t elapsed_time_ms = -1;
      int64_t ntp_time_ms = -1;
      size_t n_samples_out = 0;
      int32_t res = -1;

      if (transport) {
        res = transport->NeedMorePlayData(
            samples_per_10ms, webrtc_bytes_per_frame, webrtc_channels, sample_rate,
            temp_buffer.data(), n_samples_out, &elapsed_time_ms, &ntp_time_ms);
      }

      BYTE* render_data = nullptr;
      hr = render_client->GetBuffer(static_cast<UINT32>(samples_per_10ms), &render_data);
      if (hr == AUDCLNT_E_DEVICE_INVALIDATED) {
        RTC_LOG(LS_WARNING) << "WindowsAudioDevice: playout device invalidated on GetBuffer";
        frames_needed = 0;
        break;
      }
      if (SUCCEEDED(hr) && render_data) {
        if (res == 0 && n_samples_out > 0) {
          if (!render_float && render_channels == webrtc_channels) {
            std::memcpy(render_data, temp_buffer.data(), samples_per_10ms * webrtc_bytes_per_frame);
          } else if (render_float) {
            float* out = reinterpret_cast<float*>(render_data);
            constexpr float kScale = 1.0f / 32768.0f;
            for (size_t f = 0; f < samples_per_10ms; ++f) {
              for (uint16_t c = 0; c < render_channels; ++c) {
                out[f * render_channels + c] =
                    (c < webrtc_channels) ? (static_cast<float>(temp_buffer[f * webrtc_channels + c]) * kScale) : 0.0f;
              }
            }
          } else {
            int16_t* out = reinterpret_cast<int16_t*>(render_data);
            for (size_t f = 0; f < samples_per_10ms; ++f) {
              for (uint16_t c = 0; c < render_channels; ++c) {
                out[f * render_channels + c] =
                    (c < webrtc_channels) ? temp_buffer[f * webrtc_channels + c] : 0;
              }
            }
          }
          render_client->ReleaseBuffer(static_cast<UINT32>(samples_per_10ms), 0);
        } else {
          render_client->ReleaseBuffer(static_cast<UINT32>(samples_per_10ms), AUDCLNT_BUFFERFLAGS_SILENT);
        }
      }
      frames_needed -= static_cast<UINT32>(samples_per_10ms);
    }
    if (hr == AUDCLNT_E_DEVICE_INVALIDATED) {
      break;
    }
  }

  audio_client->Stop();
  audio_client->Reset();
  if (mmcss) {
    AvRevertMmThreadCharacteristics(mmcss);
  }
  CloseHandle(samples_ready_event);
}

}  // namespace livekit_ffi

#endif  // defined(WEBRTC_WIN) || defined(_WIN32)
