/*
 * Copyright 2025 LiveKit, Inc.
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

#include "livekit/video_decoder_factory.h"

#include <atomic>

#include "livekit/webrtc.h"

#include <modules/video_coding/codecs/av1/av1_svc_config.h>
#include "api/environment/environment.h"
#include "api/video_codecs/av1_profile.h"
#include "api/video_codecs/sdp_video_format.h"
#include "livekit/objc_video_factory.h"
#include "media/base/media_constants.h"
#include "modules/video_coding/codecs/h264/include/h264.h"
#include "modules/video_coding/codecs/vp8/include/vp8.h"
#include "modules/video_coding/codecs/vp9/include/vp9.h"
#include "rtc_base/logging.h"

#if defined(RTC_DAV1D_IN_INTERNAL_DECODER_FACTORY)
#include "modules/video_coding/codecs/av1/dav1d_decoder.h"  // nogncheck
#endif

#ifdef WEBRTC_ANDROID
#include "livekit/android.h"
#endif

#if defined(USE_NVIDIA_VIDEO_CODEC)
#include "nvidia/nvidia_decoder_factory.h"
#endif

// Morpheus patch: Windows' hardware H.264 decoding (Media Foundation).
#if defined(USE_MEDIA_FOUNDATION_VIDEO_CODEC)
#include "mf/mf_h264_decoder.h"
#endif

namespace livekit_ffi {
rust::String hardware_video_decoder_status();
}

namespace livekit_ffi {

namespace {
// Morpheus patch: Settings' "Hardware video acceleration". Off, a new
// decoder is a software one where there is one for the codec (the
// platform's otherwise, e.g. VideoToolbox for H.264 when FFmpeg has none).
std::atomic<bool> g_hardware_decoding{true};

// H264Decoder::IsSupported() only reflects the WEBRTC_USE_H264 build flag;
// desktop prebuilts link an FFmpeg without the H.264 codec, which only
// surfaces when Configure() fails at runtime ("FFmpeg H.264 decoder not
// found"). Probe once so the SDP does not advertise decode support the
// internal decoder cannot deliver.
bool IsInternalH264DecoderAvailable() {
  if (!webrtc::H264Decoder::IsSupported()) {
    RTC_LOG(LS_WARNING) << "Internal H264 decoder not compiled in "
                           "(WEBRTC_USE_H264 off)";
    return false;
  }
  auto decoder = webrtc::H264Decoder::Create();
  if (!decoder) {
    RTC_LOG(LS_WARNING) << "H264Decoder::Create() returned null";
    return false;
  }
  webrtc::VideoDecoder::Settings settings;
  settings.set_codec_type(webrtc::kVideoCodecH264);
  if (!decoder->Configure(settings)) {
    RTC_LOG(LS_WARNING) << "Internal H264 decoder failed to configure; "
                           "FFmpeg likely lacks the H.264 codec";
    return false;
  }
  return true;
}
}  // namespace

VideoDecoderFactory::VideoDecoderFactory()
    : internal_h264_decoder_works_(IsInternalH264DecoderAvailable()) {
#ifdef __APPLE__
  factories_.push_back(livekit_ffi::CreateObjCVideoDecoderFactory());
#endif

#ifdef WEBRTC_ANDROID
  factories_.push_back(CreateAndroidVideoDecoderFactory());
#endif

#if defined(USE_NVIDIA_VIDEO_CODEC)
  if (webrtc::NvidiaVideoDecoderFactory::IsSupported()) {
    webrtc::NvidiaVideoDecoderFactory::SetSoftwareH264Available(
        internal_h264_decoder_works_);
    factories_.push_back(std::make_unique<webrtc::NvidiaVideoDecoderFactory>());
  }
#endif

#if defined(USE_MEDIA_FOUNDATION_VIDEO_CODEC)
  if (MediaFoundationVideoDecoderFactory::IsSupported()) {
    factories_.push_back(std::make_unique<MediaFoundationVideoDecoderFactory>(
        internal_h264_decoder_works_));
  }
#endif

  if (!internal_h264_decoder_works_) {
    RTC_LOG(LS_WARNING) << "Internal H264 decoder is unavailable, "
                           "not advertising its formats";
  }
}

std::vector<webrtc::SdpVideoFormat> VideoDecoderFactory::GetSupportedFormats()
    const {
  std::vector<webrtc::SdpVideoFormat> formats;

  for (const auto& factory : factories_) {
    auto supported_formats = factory->GetSupportedFormats();
    formats.insert(formats.end(), supported_formats.begin(),
                   supported_formats.end());
  }

  formats.push_back(webrtc::SdpVideoFormat(webrtc::kVp8CodecName));
  for (const webrtc::SdpVideoFormat& format :
       webrtc::SupportedVP9DecoderCodecs())
    formats.push_back(format);
  if (internal_h264_decoder_works_) {
    for (const webrtc::SdpVideoFormat& h264_format :
         webrtc::SupportedH264DecoderCodecs()) {
      formats.push_back(h264_format);
    }
  }

  formats.push_back(webrtc::SdpVideoFormat(
      webrtc::SdpVideoFormat::AV1Profile0(),
      webrtc::LibaomAv1EncoderSupportedScalabilityModes()));
  return formats;
}

VideoDecoderFactory::CodecSupport VideoDecoderFactory::QueryCodecSupport(
    const webrtc::SdpVideoFormat& format,
    bool reference_scaling) const {
  if (reference_scaling) {
    webrtc::VideoCodecType codec =
        webrtc::PayloadStringToCodecType(format.name);
    if (codec != webrtc::kVideoCodecVP9 && codec != webrtc::kVideoCodecAV1) {
      return {/*is_supported=*/false, /*is_power_efficient=*/false};
    }
  }

  CodecSupport codec_support;
  codec_support.is_supported = format.IsCodecInList(GetSupportedFormats());
  return codec_support;
}

std::unique_ptr<webrtc::VideoDecoder> VideoDecoderFactory::Create(
    const webrtc::Environment& env, const webrtc::SdpVideoFormat& format) {
  if (!g_hardware_decoding.load()) {
    RTC_LOG(LS_INFO) << "Hardware video acceleration is off: decoding "
                     << format.name << " in software";
    if (absl::EqualsIgnoreCase(format.name, webrtc::kVp8CodecName))
      return webrtc::CreateVp8Decoder(env);
    if (absl::EqualsIgnoreCase(format.name, webrtc::kVp9CodecName))
      return webrtc::VP9Decoder::Create();
    if (absl::EqualsIgnoreCase(format.name, webrtc::kH264CodecName) &&
        internal_h264_decoder_works_)
      return webrtc::H264Decoder::Create();
  }

  for (const auto& factory : factories_) {
    for (const auto& supported_format : factory->GetSupportedFormats()) {
      if (supported_format.IsSameCodec(format)) {
        // Morpheus patch (#1056): a GPU decoder that cannot start is null,
        // and the software decoders below take the track.
        if (auto decoder = factory->Create(env, format))
          return decoder;
        break;
      }
    }
  }

  // IsSameCodec treats H.264 packetization-modes as distinct codecs, so when
  // the SFU sends mode=0 but the platform factory only advertises mode=1 the
  // strict match above fails. Retry with the factory's packetization-mode so
  // only that parameter is relaxed while the profile-level-id check is kept.
  if (absl::EqualsIgnoreCase(format.name, webrtc::kH264CodecName)) {
    for (const auto& factory : factories_) {
      for (const auto& sf : factory->GetSupportedFormats()) {
        if (!absl::EqualsIgnoreCase(sf.name, webrtc::kH264CodecName))
          continue;
        auto adjusted = format;
        auto it = sf.parameters.find("packetization-mode");
        if (it != sf.parameters.end())
          adjusted.parameters["packetization-mode"] = it->second;
        else
          adjusted.parameters.erase("packetization-mode");
        if (sf.IsSameCodec(adjusted)) {
          if (auto decoder = factory->Create(env, adjusted))
            return decoder;
          break;
        }
      }
    }
  }

  // Morpheus patch (#189): say why this one is in software.
  RTC_LOG(LS_WARNING) << "Decoding " << format.name
                      << " in software: no GPU decoder for it (GPU decoders: "
                      << hardware_video_decoder_status().c_str() << ")";
  if (absl::EqualsIgnoreCase(format.name, webrtc::kVp8CodecName))
    return webrtc::CreateVp8Decoder(env);
  if (absl::EqualsIgnoreCase(format.name, webrtc::kVp9CodecName))
    return webrtc::VP9Decoder::Create();
  if (absl::EqualsIgnoreCase(format.name, webrtc::kH264CodecName) &&
      internal_h264_decoder_works_)
    return webrtc::H264Decoder::Create();

#if defined(RTC_DAV1D_IN_INTERNAL_DECODER_FACTORY)
  if (absl::EqualsIgnoreCase(format.name, webrtc::kAv1CodecName)) {
    return webrtc::CreateDav1dDecoder();
  }
#endif


  RTC_LOG(LS_ERROR) << "No VideoDecoder found for " << format.name;
  return nullptr;
}

void set_hardware_video_decoding(bool on) {
  g_hardware_decoding.store(on);
}

}  // namespace livekit_ffi

namespace livekit_ffi {

// Morpheus patch: the Media Foundation decoder's GPU, and its self-test
// (Windows; elsewhere there is none).
rust::String media_foundation_h264_decoder_name() {
#if defined(USE_MEDIA_FOUNDATION_VIDEO_CODEC)
  return rust::String(MediaFoundationVideoDecoderFactory::DecoderName());
#else
  return rust::String();
#endif
}

rust::String media_foundation_h264_decode_self_test(bool gpu,
                                                    uint32_t frames) {
#if defined(USE_MEDIA_FOUNDATION_VIDEO_CODEC)
  return rust::String(
      MediaFoundationH264DecodeSelfTest(gpu, static_cast<int>(frames)));
#else
  (void)gpu;
  (void)frames;
  return rust::String("unavailable: not Windows");
#endif
}

}  // namespace livekit_ffi

namespace livekit_ffi {

// Morpheus patch: which GPU decoder this machine has, or why none (#189).
rust::String hardware_video_decoder_status() {
#if defined(USE_MEDIA_FOUNDATION_VIDEO_CODEC)
  if (MediaFoundationVideoDecoderFactory::IsSupported())
    return rust::String("Media Foundation on " +
                        MediaFoundationVideoDecoderFactory::DecoderName());
  return rust::String("none: " + MediaFoundationVideoDecoderFactory::Unavailable());
#elif defined(USE_NVIDIA_VIDEO_CODEC)
  // Asked for by a diagnostics page (or when video arrives), so CUDA may start here.
  if (webrtc::NvidiaVideoDecoderFactory::IsSupported() &&
      livekit_ffi::CudaContext::IsAvailable())
    return rust::String("NVDEC");
  return rust::String(
      "none: NVDEC unavailable (no NVIDIA driver with libcuda and "
      "libnvcuvid, or LK_DISABLE_NVDEC is set); VAAPI decoding is not "
      "implemented");
#elif defined(__APPLE__)
  return rust::String("VideoToolbox");
#else
  return rust::String(
      "none: this build has no GPU decoder (no CUDA headers at build time; "
      "VAAPI decoding is not implemented)");
#endif
}

}  // namespace livekit_ffi
