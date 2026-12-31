/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

#include "gl_support.h"

#include <epoxy/egl.h>
#include <epoxy/gl.h>
#include <gdk/gdk.h>
#ifdef GDK_WINDOWING_X11
#include <gdk/gdkx.h>
#endif
#ifdef GDK_WINDOWING_WAYLAND
#include <gdk/gdkwayland.h>
#endif

#include <cstring>

// Drivers on which Flutter does not trust glBlitFramebuffer (3.50.4,
// driver_supports_blit() in fl_opengl_manager.cc).
static gboolean blit_is_blocked(const char* vendor) {
  return strstr(vendor, "NVIDIA") != nullptr ||
         strcmp(vendor, "Vivante Corporation") == 0 ||
         strcmp(vendor, "ARM") == 0;
}

gboolean gl_supports_impeller() {
  GdkDisplay* display = gdk_display_get_default();
  EGLDisplay egl_display = EGL_NO_DISPLAY;
  const char* session = "unknown";
#ifdef GDK_WINDOWING_WAYLAND
  if (GDK_IS_WAYLAND_DISPLAY(display)) {
    session = "Wayland";
    egl_display = eglGetPlatformDisplayEXT(
        EGL_PLATFORM_WAYLAND_EXT, gdk_wayland_display_get_wl_display(display),
        nullptr);
  }
#endif
#ifdef GDK_WINDOWING_X11
  if (GDK_IS_X11_DISPLAY(display)) {
    session = "X11";
    egl_display = eglGetPlatformDisplayEXT(
        EGL_PLATFORM_X11_EXT, gdk_x11_display_get_xdisplay(display), nullptr);
  }
#endif
  // Flutter uses this same display: it must not be terminated here.
  if (egl_display == EGL_NO_DISPLAY ||
      !eglInitialize(egl_display, nullptr, nullptr) ||
      !eglBindAPI(EGL_OPENGL_ES_API)) {
    return TRUE;
  }
  const EGLint config_attributes[] = {EGL_RENDERABLE_TYPE, EGL_OPENGL_ES2_BIT,
                                      EGL_NONE};
  const EGLint context_attributes[] = {EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE};
  EGLConfig config = nullptr;
  EGLint count = 0;
  if (!eglChooseConfig(egl_display, config_attributes, &config, 1, &count) ||
      count == 0) {
    return TRUE;
  }
  EGLContext context = eglCreateContext(egl_display, config, EGL_NO_CONTEXT,
                                        context_attributes);
  if (context == EGL_NO_CONTEXT) {
    return TRUE;
  }
  gboolean supported = TRUE;
  if (eglMakeCurrent(egl_display, EGL_NO_SURFACE, EGL_NO_SURFACE, context)) {
    const char* vendor =
        reinterpret_cast<const char*>(glGetString(GL_VENDOR));
    const char* renderer =
        reinterpret_cast<const char*>(glGetString(GL_RENDERER));
    // Without the blit Flutter reads the frame from a texture. With Impeller
    // there is one only if the driver has this extension: without it the
    // window stays black.
    supported = vendor == nullptr || !blit_is_blocked(vendor) ||
                epoxy_has_gl_extension("GL_EXT_multisampled_render_to_texture");
    g_print("[gl] %s | %s | %s%s\n", session,
            vendor != nullptr ? vendor : "?",
            renderer != nullptr ? renderer : "?",
            supported ? "" : " | without Impeller");
    eglMakeCurrent(egl_display, EGL_NO_SURFACE, EGL_NO_SURFACE,
                   EGL_NO_CONTEXT);
  }
  eglDestroyContext(egl_display, context);
  return supported;
}
