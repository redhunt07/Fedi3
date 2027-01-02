# Media codec and compression

Fedi3 applies a codec and compression policy to every media kind. The rule is
to compress only when that cannot degrade the media: the stored original is
either kept as it is or re-encoded losslessly/high-quality, and previews are derived
files that never replace it. The exceptions are the photos and videos sent from the app at
standard quality, which are made smaller on purpose. Private metadata is always removed (see
[Private metadata](#private-metadata)).

## Uploads

All uploads go through the shared `fedi3_media` crate before they are persisted,
both in the local core and in the relay. The pipeline classifies the payload from
its magic bytes and MIME type and then applies the matching profile.

### Images

The app sends its choice, **Settings > Appearance & language > Quality of the photos and
videos you send**, to the core in the `X-Fedi3-Quality` header. With `standard`, the
default:

- JPEG photos are limited to 2048 px on the longest edge and re-encoded at quality 85;
- an opaque PNG or WebP becomes a JPEG with the same limits when that is at least four
  times smaller than the lossless file. That happens with photos; screenshots, drawings
  and pictures with transparency stay lossless.

With `high`, without the header, and always on the relay, only the rules below apply.

- PNG/GIF/static WebP: re-encoded to lossless WebP only when that is at least
  10% smaller. Pixels are preserved exactly; animated GIF/WebP/APNG are never
  re-encoded so the animation survives; animated media has no static
  preview, so feed tiles keep loading the animated original.
- AVIF/HEIC/HEIF (ISO-BMFF images) are accepted as-is: the decoder features are
  not enabled, so they are stored without re-encoding or a derived preview. On
  Android 9 and later the app first converts them to JPEG (`PhotoConverter.kt`), because many
  browsers and platforms cannot show them; when the phone cannot read one, or it has
  transparency, the original is sent.
- JPEG: re-encoded at quality 92 only when that is at least 10% smaller. It
  typically saves 20-40% on camera originals. The quality
  is visually lossless for photos.
- Images larger than 4096 px on the longest edge are downscaled with a Lanczos
  filter before storage. The cap is above any display size.
- The RGB colour profile (ICC) of the original is kept in the re-encoded image and
  in the preview, so wide-gamut photos keep their colours.
- Every image gets a blurhash placeholder and a derived preview (longest edge
  960 px: JPEG quality 85 for photos, lossless WebP for graphics/screenshots).

### Audio and video

Audio and video are already compressed by the capture stack, so re-encoding
would introduce generation loss. The pipeline sniffs the container and codec
(H.264/HEVC/VP8/VP9/AV1, Opus/AAC/MP3/Vorbis/FLAC) and keeps the audio
and video data unchanged. Efficient codecs are recognised as such; PCM/WAV payloads are kept as
uploaded and can be converted by the capture settings.

The app converts videos before it encrypts or uploads them. Android uses
Media3 Transformer with the hardware codecs of the phone (`VideoCompressor.kt`); Linux
uses the encoding mode of libmpv, already needed for playback, with the x264 or OpenH264
encoder of the system (`mpv_video_converter.dart`); Windows uses its own codecs
(`video_converter.cpp`, Windows.Media.Transcoding):

- H.264 and AAC in MP4, the only format that every platform reached by a post plays;
- 720p at 2.5 Mbps, or 1080p at 5 Mbps with **Settings > Appearance & language > Quality of the
  photos and videos you send**; at most 30 frames per second, HDR converted to SDR;
- fewer bits for long videos, so that they fit the 20 MiB upload limit, down to
  700 kbps (about three minutes);
- a video that is already H.264/AAC in MP4 and light enough is sent as it is, and so
  is one that the device cannot convert, within the limit. On Linux the converted file is
  opened again before it is sent, because libmpv leaves out a track when its encoder is
  missing.

Windows converts HEVC and VP8/VP9 videos only when the matching extension of the Microsoft
Store is installed; otherwise the original is sent. The parts of a recorded live stay VP8.

Phones store portrait videos as landscape pictures plus a rotation. The Android converter
writes them upright. On Linux and Windows the player turns the others with a filter
(`video_player.dart`), because the software renderer of libmpv closes the app when it
receives a rotated picture.

Capture settings use efficient codecs explicitly:

- audio notes: AAC-LC, 48 kHz, mono, 96 kbps (transparent for voice and about a
  third of the previous 128 kbps stereo payload);
- video notes: 480p at 1.5 Mbps with the encoder of the phone or Mac. On Linux and Windows
  VP8 at 720p30 and Opus, recorded by the core and converted like the other videos;
- calls: Opus at 48 kHz mono with in-band FEC, see below.

### Private metadata

GPS position, camera, author, dates and embedded thumbnails are removed from every
photo and video before it is stored, also when the media itself is not re-encoded:

- JPEG: EXIF, XMP, IPTC, comments and anything after the picture (motion photo
  clips). The rotation and the colour profile stay.
- PNG and WebP: EXIF, XMP and text blocks.
- HEIC and AVIF: the EXIF and XMP items.
- MP4, MOV and 3GP: `udta`, `meta` and XMP blocks, and the timed metadata tracks
  where action cameras record the position. Audio files keep title, artist and
  cover, and lose the position.

ISO-BMFF files are blanked in place, so the media data does not move. GIF, WebM,
Matroska, subtitle tracks and documents such as PDF are not changed.

### Slow connections

An upload has 30 seconds plus the time to move the file at 64 KiB/s (60 seconds plus
the same time in the app), instead of a fixed limit. Downloads of media use the
same rule for the largest file and stop when a server sends nothing for 20 seconds.

## Previews and bandwidth

The preview is stored next to the original under `<stem>.thumb` and served by
the same media route with `?thumb=1`:

```
GET /users/{username}/media/{id}?thumb=1
```

Clients request the preview for feed and chat tiles and the original for the
full-screen viewer. Servers that are not Fedi3 ignore the query parameter and
keep serving the original, so the URL stays compatible. When the preview is
absent the route answers `404` instead of streaming the original: for a video
that would download the whole file just to show a poster. The client falls back
to the original image or to the player's first frame. Previews are deleted
together with their original media by the relay and by the core storage GC.
WebDAV media has no local copy, so its preview falls back to the original URL.

### Video posters

The Flutter client extracts the first frame of every uploaded video with
`media_kit` (JPEG, best-effort) and sends it to
`POST /users/{username}/media/{id}/poster`. The core stores it as `<stem>.thumb`
next to its media copy and forwards it to the relay, which stores the same key.
Feed and chat tiles therefore show a cheap static poster instead of a black
rectangle, and the inline player overlays that poster until the decoder presents
the first frame. Videos uploaded before this feature, or federated Fedi3 videos
whose poster was not uploaded, fall back to a paused player that decodes the
first frame. For non-Fedi3 media the client skips `?thumb=1` because those
servers would stream the whole video; the paused player provides the poster.

### Link previews in chats

The sender's app reads the first page linked in a message and sends its title,
text and picture inside the encrypted message (`link_preview`). The picture is
encrypted like every chat file. The reader's app never contacts the linked site
by itself, and ignores a preview whose address is not in the text. The message
waits for the preview four seconds at most, then leaves without it.

### Embedded web videos

Link previews play web videos inside Fedi3 with the project player instead of
opening a browser or a third-party embed. The resolver reverse-scrapes:

- YouTube: the InnerTube `player` answer. A file with picture and sound is
  preferred, then the live playlist, then an H.264 and an AAC track joined in an
  `edl://` address. Each file is asked once before it is used: YouTube refuses
  many of them to players that are not its own.
- PeerTube (pages with `og:platform`): the `/api/v1/videos/{id}` answer of the
  server. The best whole file with a picture, up to 1080p, is preferred to the
  HLS playlist. The files inside a playlist are in pieces, and a long video
  would take minutes to open.
- Vimeo: the public `player.vimeo.com/video/{id}/config` answer, except for
  encrypted videos.
- Other pages: `og:video`/`twitter:player:stream`, `<video>`/`<source>` tags and
  JSON-LD `contentUrl`; relative URLs are resolved against the page.
- FFmpeg before 8.0 loses its place when it seeks in an HLS playlist of MP4
  pieces, or changes its picture. To open one, to change its quality and for a
  jump past what is loaded, `HlsSeek` writes a copy of the playlist
  without the pieces before that moment, with one picture and its sound, and the
  player opens that. Other playlists seek as usual.
- Direct files and HLS/DASH manifests (`mp4`, `webm`, `mov`, `m3u8`, `mpd`) are
  played as-is.

Stream addresses expire, so they are looked for at every play. A video that is
encrypted, or whose site asks for a sign-in or a check, is not worked around: the
card says that it can only be watched on its site and offers to open it.
Dailymotion refuses most requests for its playlists at random, so its links open in
the browser.

### Player controls

The inline player owns its controls instead of relying on platform defaults:
play/pause, seek, volume/mute, video-track (resolution) selection, fit mode and
a full-screen/minimise toggle. A tap on the video surface reveals the controls
and is absorbed, so the surrounding post card does not open its thread; the
pause button then toggles playback. Controls auto-hide while playing and stay
visible while paused. When the tile scrolls mostly out of view the player
pauses automatically.

## Calls

`CallMediaPolicy` (client) applies the call codec/bitrate profile:

| Profile | Audio | Video |
| --- | --- | --- |
| 1:1 audio call | Opus 48 kHz mono, 32 kbps, in-band FEC | - |
| 1:1 video call | Opus 32 kbps | 720p30, 1.5 Mbps, balanced degradation |
| Group call | Opus 24 kbps per peer | 720p capture downscaled to 480p, 500 kbps per peer, 24 fps |
| Screen share | Opus 32 kbps | 15 fps, 2.5 Mbps, resolution priority |

The microphone is captured as a single mono 48 kHz channel with echo
cancellation, noise suppression and auto gain. Audio transceivers prefer Opus
with in-band FEC; video codec negotiation is left to WebRTC so hardware
encoders and RTX retransmission stay available.

### Screen sharing on Linux/Wayland (known limitation)

Screen sharing calls `getDisplayMedia`, which on Linux goes through the XDG
desktop portal (PipeWire). On KDE Plasma Wayland with a Mesa/zink GL stack the
capturer returns black frames: the shared area renders black on the remote
device with only the compositor cursor visible. Verified on 18 November 2026
(Plasma Wayland, 1920x1080 SDR, `flutter_webrtc` 1.6.3, the current release):
both a full-screen source and a single-window source are black, while the
stream is still produced and sent (RTP flows, about 190 kbps for a mostly
static screen), so the defect is visual only.

Spectacle captures the same screen correctly. This narrows the failure to the
app/plugin capture path but does not establish its exact cause. A later real
test on 19 November also reproduced black capture with `GDK_BACKEND=x11`:
libwebrtc detects the Wayland session independently of GTK. This variable is
**not a verified workaround**; do not unset session variables to bypass portal
consent.

The double source picker has a separate source-level explanation in the shipped
`flutter_webrtc` 1.6.3 / libwebrtc m150.7871.07: source enumeration starts a
capturer and actual capture starts another. It is not caused by requesting
system audio. A native dependency correction and a new real-device test remain
necessary; the app's repeated-tap guard only prevents concurrent app requests.

## Limits

- `MAX_IMAGE_DIM` 8192 px and `MAX_IMAGE_ALLOC_BYTES` 512 MiB guard decode
  bombs. The local core rejects an undecodable image upload with `415`; the
  relay, whose signature check already matched the declared type, keeps a
  non-decodable payload unchanged without a preview.
- `max_body_bytes` still caps the whole upload body.
- Relay per-user media quota is accounted on the compressed size.

## Verification

- `cargo test -p fedi3_media`: codec sniffing, lossless PNG re-encode, JPEG
  re-encode only when smaller, downscale, preview derivation and blurhash.
- `cargo test -p fedi3_core -p fedi3_relay`: upload/serve/delete behaviour,
  including the `?thumb=1` route and quota accounting.
- `flutter test test/unit/media_codec_policy_test.dart`: preview URL and call
  policy constants/constraints.
- `flutter test test/unit/mpv_video_converter_test.dart` (Linux): a real conversion.
- `flutter test test/unit/web_video_test.dart`: direct video/HLS URL resolution
  without downloading the payload.
- Poster tests: `video_poster_is_stored_and_served_as_preview` (core) and
  `media_video_poster_is_served_as_preview` (relay), including the `404` for a
  missing preview.
