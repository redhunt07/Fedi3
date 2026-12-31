// Fedi3 change: see FEDI3_CHANGES.md.

#ifndef EGL_SCOPE_H_
#define EGL_SCOPE_H_

#include <epoxy/egl.h>
#include <gdk/gdk.h>

// Makes an OpenGL ES context current on this thread and, at the end of the
// scope, puts back what was there before: the context of Flutter on the render
// thread, the one of GTK or none on the platform thread. On X11 the one of GTK
// is a GLX context, and EGL refuses to make another current over it.
class EglScope {
 public:
  EglScope(EGLDisplay display, EGLContext context)
      : display_(display),
        previous_display_(eglGetCurrentDisplay()),
        previous_context_(eglGetCurrentContext()),
        previous_draw_(eglGetCurrentSurface(EGL_DRAW)),
        previous_read_(eglGetCurrentSurface(EGL_READ)),
        previous_api_(eglQueryAPI()),
        previous_gdk_(gdk_gl_context_get_current()) {
    if (previous_gdk_ != NULL) {
      g_object_ref(previous_gdk_);
      gdk_gl_context_clear_current();
    }
    eglBindAPI(EGL_OPENGL_ES_API);
    current_ = eglMakeCurrent(display, EGL_NO_SURFACE, EGL_NO_SURFACE, context);
  }

  ~EglScope() {
    eglMakeCurrent(display_, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
    eglBindAPI(previous_api_);
    if (previous_gdk_ != NULL) {
      gdk_gl_context_make_current(previous_gdk_);
      g_object_unref(previous_gdk_);
    } else if (previous_context_ != EGL_NO_CONTEXT) {
      eglMakeCurrent(previous_display_, previous_draw_, previous_read_,
                     previous_context_);
    }
  }

  EglScope(const EglScope&) = delete;
  EglScope& operator=(const EglScope&) = delete;

  bool current() const { return current_; }

 private:
  EGLDisplay display_;
  EGLDisplay previous_display_;
  EGLContext previous_context_;
  EGLSurface previous_draw_;
  EGLSurface previous_read_;
  EGLenum previous_api_;
  GdkGLContext* previous_gdk_;
  bool current_ = false;
};

#endif  // EGL_SCOPE_H_
