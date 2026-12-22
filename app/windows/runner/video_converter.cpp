/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

#include "video_converter.h"

#include <windows.h>

#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Media.Editing.h>
#include <winrt/Windows.Media.MediaProperties.h>
#include <winrt/Windows.Media.Transcoding.h>
#include <winrt/Windows.Storage.FileProperties.h>
#include <winrt/Windows.Storage.h>

#include <algorithm>
#include <chrono>
#include <cmath>
#include <filesystem>
#include <thread>

namespace {

using namespace winrt::Windows::Media::MediaProperties;
using namespace winrt::Windows::Media::Transcoding;
using namespace winrt::Windows::Storage;

constexpr double kAudioBitrate = 128'000;
constexpr double kMinBitrate = 700'000;

// The rules are the same as in `VideoCompressor.kt`.
int32_t Convert(const std::filesystem::path& input,
                const std::filesystem::path& output, int32_t short_side,
                int32_t bitrate, int64_t max_bytes, int32_t* progress) {
  const auto file = StorageFile::GetFileFromPathAsync(input.c_str()).get();
  const auto source = MediaEncodingProfile::CreateFromFileAsync(file).get();
  const auto video = source.Video();
  const auto audio = source.Audio();
  if (!video || video.Width() == 0 || video.Height() == 0) return E_FAIL;
  const auto properties = file.Properties().GetVideoPropertiesAsync().get();
  const double seconds = std::max(
      0.1, std::chrono::duration<double>(properties.Duration()).count());
  const double size = static_cast<double>(std::filesystem::file_size(input));

  const double source_side = std::min(video.Width(), video.Height());
  const double shrink = std::min(1.0, short_side / source_side);
  // Smaller pictures need fewer bits.
  const double scale = std::min(1.0, source_side / short_side);
  const double wanted = std::max(kMinBitrate, bitrate * scale * scale);
  const bool compatible =
      video.Subtype() == MediaEncodingSubtypes::H264() &&
      (!audio || audio.Subtype() == MediaEncodingSubtypes::Aac()) &&
      source.Container().Subtype() == MediaEncodingSubtypes::Mpeg4();
  try { const auto clip = winrt::Windows::Media::Editing::MediaClip::CreateFromFileAsync(file).get(); wprintf(L"TRIAL clip %f\n", std::chrono::duration<double>(clip.OriginalDuration()).count()); } catch (const winrt::hresult_error& e) { wprintf(L"TRIAL clip error %x\n", static_cast<unsigned>(e.code())); }
  wprintf(L"TRIAL seconds %f size %f wanted %f compatible %d\n", seconds, size, wanted, compatible);
  wprintf(L"TRIAL %s | %s | %s | %ux%u fps %u/%u\n", source.Container().Subtype().c_str(), video.Subtype().c_str(), audio ? audio.Subtype().c_str() : L"-", video.Width(), video.Height(), video.FrameRate().Numerator(), video.FrameRate().Denominator());
  if (compatible && source_side <= short_side &&
      size * 8 / seconds <= wanted * 1.25 + kAudioBitrate &&
      size <= static_cast<double>(max_bytes)) {
    return 0;
  }
  // Long videos get fewer bits so that they fit the upload limit.
  const double fitting = max_bytes * 0.9 * 8 / seconds - kAudioBitrate;
  if (fitting < kMinBitrate) return 0;

  auto target = MediaEncodingProfile::CreateMp4(VideoEncodingQuality::HD720p);
  // H.264 needs even sizes.
  const auto even = [shrink](uint32_t value) {
    return std::max(2u, static_cast<uint32_t>(value * shrink / 2 + 0.5) * 2);
  };
  target.Video().Width(even(video.Width()));
  target.Video().Height(even(video.Height()));
  target.Video().Bitrate(static_cast<uint32_t>(std::min(wanted, fitting)));
  const auto rate = video.FrameRate();
  const double fps = rate.Denominator() == 0
                         ? 0
                         : static_cast<double>(rate.Numerator()) /
                               rate.Denominator();
  const bool keep_rate = fps > 0 && fps <= 35;
  target.Video().FrameRate().Numerator(keep_rate ? rate.Numerator() : 30);
  target.Video().FrameRate().Denominator(keep_rate ? rate.Denominator() : 1);
  target.Audio(audio ? AudioEncodingProperties::CreateAac(
                           48'000, 2, static_cast<uint32_t>(kAudioBitrate))
                     : nullptr);

  const auto folder =
      StorageFolder::GetFolderFromPathAsync(output.parent_path().c_str()).get();
  const auto destination =
      folder
          .CreateFileAsync(output.filename().c_str(),
                           CreationCollisionOption::ReplaceExisting)
          .get();
  MediaTranscoder transcoder;
  transcoder.AlwaysReencode(true);
  const auto prepared =
      transcoder.PrepareFileTranscodeAsync(file, destination, target).get();
  if (!prepared.CanTranscode()) return E_NOTIMPL;
  const auto work = prepared.TranscodeAsync();
  work.Progress([progress](const auto&, double percent) {
    *progress = static_cast<int32_t>(percent);
  });
  work.get();
  return !compatible ||
         static_cast<double>(std::filesystem::file_size(output)) < size;
}

}  // namespace

int32_t fedi3_convert_video(const wchar_t* input, const wchar_t* output,
                            int32_t short_side, int32_t bitrate,
                            int64_t max_bytes, int32_t* progress) {
  int32_t result = E_FAIL;
  // Waiting for Windows needs a thread of a kind that the caller may not have.
  std::thread([&] {
    winrt::init_apartment();
    try {
      result =
          Convert(input, output, short_side, bitrate, max_bytes, progress);
    } catch (const winrt::hresult_error& error) {
      result = error.code();
    } catch (const std::exception&) {
      result = E_FAIL;
    }
    winrt::uninit_apartment();
  }).join();
  return result;
}
