

#ifndef NVIDIA_VIDEO_DECODER_FACTORY_H_
#define NVIDIA_VIDEO_DECODER_FACTORY_H_

#include <memory>
#include <mutex>
#include <vector>

#include "api/environment/environment.h"
#include "api/video_codecs/sdp_video_format.h"
#include "api/video_codecs/video_decoder_factory.h"
#include "cuda_context.h"

namespace webrtc {

class NvidiaVideoDecoderFactory : public VideoDecoderFactory {
 public:
  NvidiaVideoDecoderFactory();
  ~NvidiaVideoDecoderFactory() override;

  static bool IsSupported();

  // Whether a software H.264 decoder works, so a failing NVDEC decoder can fall
  // back to it (set by the main decoder factory).
  static void SetSoftwareH264Available(bool available);

  std::vector<webrtc::SdpVideoFormat> GetSupportedFormats() const override;
  std::unique_ptr<VideoDecoder> Create(
      const Environment& env,
      const SdpVideoFormat& format) override;

 private:
  void EnsureFormats() const;
  static std::unique_ptr<VideoDecoder> WithSoftwareFallback(
      const Environment& env,
      std::unique_ptr<VideoDecoder> hardware);

  mutable std::mutex mutex_;
  mutable bool formats_ready_ = false;
  mutable std::vector<SdpVideoFormat> supported_formats_;
  livekit_ffi::CudaContext* cu_context_;
};

}  // namespace webrtc

#endif  // NVIDIA_VIDEO_DECODER_FACTORY_H_
