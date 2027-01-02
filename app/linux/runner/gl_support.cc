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

// glDrawArrays() as it was before correct_frame_drawing().
static PFNGLDRAWARRAYSPROC draw_arrays = nullptr;

// Draws with the texture that was bound last, read as the texture itself asks.
//
// Where the blit is blocked Flutter draws the finished frame from a texture
// (composite_layer() in fl_compositor_opengl.cc), but leaves the texture unit
// and the sampler as Skia left them. After a picture drawn with mipmaps, such
// as the small ones of the emoji, that sampler asks for the mipmaps of the
// frame, which has none: the whole window turns black.
static void GLAPIENTRY draw_arrays_from_bound_texture(GLenum mode,
                                                      GLint first,
                                                      GLsizei count) {
  // GTK draws through here too, with contexts of its own.
  if (epoxy_is_desktop_gl() || epoxy_gl_version() < 30) {
    draw_arrays(mode, first, count);
    return;
  }
  GLint unit = GL_TEXTURE0;
  glGetIntegerv(GL_ACTIVE_TEXTURE, &unit);
  GLint texture = 0;
  glGetIntegerv(GL_TEXTURE_BINDING_2D, &texture);

  glActiveTexture(GL_TEXTURE0);
  GLint saved_texture = 0;
  glGetIntegerv(GL_TEXTURE_BINDING_2D, &saved_texture);
  GLint saved_sampler = 0;
  glGetIntegerv(GL_SAMPLER_BINDING, &saved_sampler);
  glBindTexture(GL_TEXTURE_2D, texture);
  glBindSampler(0, 0);

  draw_arrays(mode, first, count);

  // Skia expects to find everything as it was.
  glBindSampler(0, saved_sampler);
  glBindTexture(GL_TEXTURE_2D, saved_texture);
  glActiveTexture(unit);
}

// Flutter calls OpenGL through the pointers of libepoxy, and only to put the
// frame together: Skia and Impeller have their own. Needs a current context.
static void correct_frame_drawing() {
  if (draw_arrays != nullptr) {
    return;
  }
  // The first call makes libepoxy look for the real function.
  glDrawArrays(GL_TRIANGLES, 0, 0);
  draw_arrays = epoxy_glDrawArrays;
  epoxy_glDrawArrays = draw_arrays_from_bound_texture;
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
    const gboolean blocked = vendor != nullptr && blit_is_blocked(vendor);
    supported = !blocked ||
                epoxy_has_gl_extension("GL_EXT_multisampled_render_to_texture");
    g_print("[gl] %s | %s | %s%s\n", session,
            vendor != nullptr ? vendor : "?",
            renderer != nullptr ? renderer : "?",
            supported ? "" : " | without Impeller");
    if (blocked) {
      correct_frame_drawing();
    }
    eglMakeCurrent(egl_display, EGL_NO_SURFACE, EGL_NO_SURFACE,
                   EGL_NO_CONTEXT);
  }
  eglDestroyContext(egl_display, context);
  return supported;
}
