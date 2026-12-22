/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

#ifndef RUNNER_VIDEO_CONVERTER_H_
#define RUNNER_VIDEO_CONVERTER_H_

#include <cstdint>

// Converts a video to H.264 and AAC in MP4 with the codecs of Windows. The Dart side is
// `app/lib/services/windows_video_converter.dart`, which finds this function in the
// executable and calls it outside the interface thread.
//
// Returns 1 when `output` was written, 0 when the video should be sent as it is, and a
// negative HRESULT when Windows cannot convert it. `progress` receives a percentage.
extern "C" __declspec(dllexport) int32_t fedi3_convert_video(
    const wchar_t* input, const wchar_t* output, int32_t short_side,
    int32_t bitrate, int64_t max_bytes, int32_t* progress);

#endif  // RUNNER_VIDEO_CONVERTER_H_
