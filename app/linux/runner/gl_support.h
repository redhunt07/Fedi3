/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

#ifndef RUNNER_GL_SUPPORT_H_
#define RUNNER_GL_SUPPORT_H_

#include <glib.h>

// Whether Impeller can show its frames with the graphics driver of this
// computer. Call it once GTK has opened the display. It also prints which
// driver draws the window, the first thing to know about a slow or black one.
gboolean gl_supports_impeller();

#endif  // RUNNER_GL_SUPPORT_H_
