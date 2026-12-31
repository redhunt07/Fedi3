- Linux: the graphics card draws the window again. The AppImage, deb, AUR and
  Flatpak packages, and the app itself with an NVIDIA card, could leave the whole
  interface to the processor, which made scrolling and clicks slow. If a driver
  does not work, `FEDI3_SOFTWARE_RENDERING=1` brings the old behaviour back.
- Desktop: a new chat message, a notification or a changed setting no longer
  redraws every post of the timeline.
- Linux: the app describes its interface to screen readers only when one is
  running, which makes every screen lighter.
- Timeline: when the live connection fails, the app waits before trying again
  instead of reloading at every redraw.
- Linux: the AppImage, deb and AUR packages follow the session of the desktop,
  Wayland or X11, instead of always using X11.
- Linux: with an NVIDIA driver that lacks what the new drawing engine needs, the
  app uses the previous one instead of showing a black window.
