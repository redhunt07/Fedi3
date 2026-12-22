/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

// Converts one file with the function that the app uses, and prints the result.
#include <cstdio>
#include <cstdlib>

#include "../runner/video_converter.h"

int wmain(int argc, wchar_t** argv) {
  if (argc < 5) return 2;
  int32_t progress = 0;
  const int32_t result =
      fedi3_convert_video(argv[1], argv[2], _wtoi(argv[3]), 2'500'000,
                          _wtoi64(argv[4]), &progress);
  std::printf("%d %d\n", result, progress);
  return 0;
}
