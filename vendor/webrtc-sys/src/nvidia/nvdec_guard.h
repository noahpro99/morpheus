#ifndef WEBRTC_NVIDIA_NVDEC_GUARD_H_
#define WEBRTC_NVIDIA_NVDEC_GUARD_H_

// Morpheus patch (#1056): a failing NVDEC call must never take the app down.
// The upstream helpers LOG(FATAL) + exit() on any CUDA error, and the NvDecoder
// throws across the FFI boundary. These helpers keep the CUDA context current
// on the calling thread and let a decoder fail softly, so the software
// fallback wrapper takes the track over.

#include <cuda.h>

#include <cstdlib>
#include <string>

#include "rtc_base/logging.h"

namespace webrtc {
namespace nvdec_guard {

// Test knob (never set in real use): LK_NVDEC_TEST_FAIL=configure makes every
// NVDEC decoder fail to open (as CUDA_ERROR_INVALID_CONTEXT did in #1056),
// =decode makes it fail on the first picture. Either pretends a GPU is
// present, so the fallback can be exercised on a machine without one.
inline const char* TestFailMode() {
  const char* mode = std::getenv("LK_NVDEC_TEST_FAIL");
  return (mode && *mode) ? mode : nullptr;
}

inline bool TestFailIs(const char* what) {
  const char* mode = TestFailMode();
  return mode && std::string(mode) == what;
}

// Makes `context` current on this thread for the scope (push/pop), so a decode
// on any thread works, and reports whether that worked.
class ScopedContext {
 public:
  explicit ScopedContext(CUcontext context) {
    if (!context) {
      result_ = CUDA_ERROR_INVALID_CONTEXT;
      return;
    }
    result_ = cuCtxPushCurrent(context);
    pushed_ = result_ == CUDA_SUCCESS;
  }
  ~ScopedContext() {
    if (pushed_) {
      cuCtxPopCurrent(nullptr);
    }
  }
  ScopedContext(const ScopedContext&) = delete;
  ScopedContext& operator=(const ScopedContext&) = delete;
  bool ok() const { return result_ == CUDA_SUCCESS; }
  CUresult result() const { return result_; }

 private:
  CUresult result_ = CUDA_SUCCESS;
  bool pushed_ = false;
};

inline std::string ErrorName(CUresult result) {
  const char* name = nullptr;
  if (cuGetErrorName(result, &name) != CUDA_SUCCESS || !name) {
    return "CUDA error " + std::to_string(static_cast<int>(result));
  }
  return name;
}

}  // namespace nvdec_guard
}  // namespace webrtc

#endif  // WEBRTC_NVIDIA_NVDEC_GUARD_H_
