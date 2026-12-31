# Changes to media_kit_video 2.0.1

Copy of `media_kit_video` 2.0.1 from pub.dev, without its example. The app uses
it through `dependency_overrides`. The Android, iOS and macOS code is the original
one, and the Dart code has one change.

- Linux and Windows: a video can be closed while it is being drawn. The original
  freed the memory of the output without waiting for the frame in progress, for
  the resize already queued, or for the callbacks of libmpv.
- Linux: OpenGL textures are freed on the thread of Flutter that owns them.
- Linux: videos are drawn by the graphics card. The original looked for the
  OpenGL context of Flutter on a thread where it is never current, and always
  fell back on the processor.
- Linux: the software renderer keeps the shape of videos taller than 1080 lines.
- Linux: with the NVIDIA driver, CUDA is not started. On Wayland, libva gets the
  display only if the compositor offers wl_drm, without which it crashes.
- Dart, `query_decoders.dart`: libmpv is not looked for again. That replaced the
  path given to `MediaKit.ensureInitialized` with the first libmpv of the system,
  so players came from another library than the one that draws them.
