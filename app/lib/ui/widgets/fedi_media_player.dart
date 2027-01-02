/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:media_kit/media_kit.dart';
import 'package:media_kit_video/media_kit_video.dart';

import 'package:visibility_detector/visibility_detector.dart';

import '../../l10n/gen/app_localizations.dart';
import 'live/media_stats.dart';
import '../../services/hls_seek.dart';
import '../../services/peertube/peertube_stream.dart';
import '../../services/video_player.dart';
import '../utils/chat_media_url.dart';
import '../utils/open_url.dart';
import 'network_picture.dart';
import '../theme/ui_tokens.dart';

/// Inline video player used by feed, chat and the full-screen viewer.
///
/// It owns the playback controls instead of relying on the platform defaults:
/// play/pause, seek, volume/mute, video-track (resolution) selection, fit mode
/// and a full-screen/minimise toggle. A tap on the video surface toggles
/// playback and is absorbed so the surrounding post card does not open its
/// thread. When the widget scrolls mostly out of view the player pauses.
class FediMediaPlayer extends StatefulWidget {
  const FediMediaPlayer({
    super.key,
    required this.url,
    this.pageUrl,
    this.autoplay = false,
    this.loop = false,
    this.fit = BoxFit.contain,
    this.showControls = true,
    this.muted = false,
    this.posterUrl,
    this.fullscreen = false,
    this.startAt,
    this.initialVolume,
    this.paused = false,
    this.onProgress,
    this.onCompleted,
  });

  final String url;

  /// Page to open in the browser when [url] does not play.
  final String? pageUrl;
  final bool autoplay;
  final bool loop;
  final BoxFit fit;
  final bool showControls;
  final bool muted;

  /// Optional still image shown until the decoder presents the first frame.
  final String? posterUrl;

  /// True when this instance is already inside the full-screen route.
  final bool fullscreen;

  /// Resume position, used when entering full-screen from an inline player.
  final Duration? startAt;

  /// Initial volume (0..100), shared with the full-screen instance.
  final double? initialVolume;

  /// Held by the parent (a story kept pressed): playback stops until false.
  final bool paused;

  /// Position and length as playback advances (stories pace their bars on it).
  final void Function(Duration position, Duration duration)? onProgress;

  /// The media played to its end (never fires while looping).
  final VoidCallback? onCompleted;

  @override
  State<FediMediaPlayer> createState() => _FediMediaPlayerState();
}

class _FediMediaPlayerState extends State<FediMediaPlayer> {
  late final Player _player = createVideoPlayer();
  late final VideoController _controller = VideoController(_player);

  StreamSubscription<bool>? _playingSub;
  StreamSubscription<int?>? _widthSub;
  StreamSubscription<Duration>? _positionSub;
  StreamSubscription<Duration>? _durationSub;
  StreamSubscription<double>? _volumeSub;
  StreamSubscription<bool>? _bufferingSub;
  StreamSubscription<Tracks>? _tracksSub;
  StreamSubscription<bool>? _completedSub;
  StreamSubscription<void>? _failureSub;

  bool _playing = false;
  bool _hasFrame = false;

  /// Nothing of [FediMediaPlayer.url] could be played.
  bool _failed = false;
  Timer? _startLimit;
  bool _buffering = false;
  bool _controlsVisible = true;
  bool _volumePanelVisible = false;
  bool _statsVisible = false;
  bool _muted = false;
  double _volume = 100;
  Duration _position = Duration.zero;

  /// [_position] as the controls show it. The player tells a new one with every
  /// frame of the video: only what shows it is built again, a few times a
  /// second, and not at all while the controls are hidden.
  final _shownPosition = ValueNotifier(Duration.zero);
  static const _shownStep = Duration(milliseconds: 200);
  Duration _duration = Duration.zero;

  /// Where the open file starts in the video: see [HlsSeek].
  Duration _offset = Duration.zero;

  /// Moment being opened; the position of the file still open does not count.
  Duration? _seekingTo;
  Timer? _seekDelay;

  /// Lines of the picture chosen in the menu, null for the best one.
  int? _height;
  Future<HlsSeek?>? _hls;
  Directory? _hlsFolder;

  /// Gives the video in part from who is watching it, null for most videos.
  PeerTubeStream? _shared;
  bool _alone = false;
  Timer? _giveUp;
  BoxFit _fit = BoxFit.contain;
  List<VideoTrack> _videoTracks = const [];
  int? _videoWidth;
  int? _videoHeight;
  Timer? _hideTimer;

  /// A server that sends nothing for this long is not going to.
  static const _startTimeout = Duration(seconds: 30);
  final Key _visibilityKey = UniqueKey();

  @override
  void initState() {
    super.initState();
    _fit = widget.fit;
    _muted = widget.muted;
    _volume = widget.initialVolume ?? (widget.muted ? 0 : 100);
    _playingSub = _player.stream.playing.listen((v) {
      if (!mounted) return;
      if (!v) _shownPosition.value = _position;
      setState(() => _playing = v);
      _scheduleHide();
    });
    _widthSub = _player.stream.width.listen((v) {
      if (!mounted || _hasFrame) return;
      if (v != null && v > 0) {
        setState(() {
          _hasFrame = true;
          _failed = false;
          _videoWidth = v;
        });
      }
    });
    _positionSub = _player.stream.position.listen((v) {
      if (!mounted || _seekingTo != null) return;
      final position = _offset + v;
      _position = position;
      if (_playing) _shared?.watch(position);
      if (_failed && v > Duration.zero) setState(() => _failed = false);
      if (_controlsVisible &&
          (position - _shownPosition.value).abs() >= _shownStep) {
        _shownPosition.value = position;
      }
      widget.onProgress?.call(position, _duration);
    });
    _completedSub = _player.stream.completed.listen((done) {
      if (!done || !mounted) return;
      if (!widget.loop) {
        widget.onCompleted?.call();
      } else if (_offset > Duration.zero) {
        // Only the end of the video is open: start it over from its beginning.
        _openFrom(Duration.zero);
      }
    });
    _durationSub = _player.stream.duration.listen((v) {
      // Of a video opened from a later moment, only the rest is counted here.
      if (!mounted || _seekingTo != null || _hlsFolder != null) return;
      setState(() => _duration = v);
    });
    _volumeSub = _player.stream.volume.listen((v) {
      if (!mounted) return;
      setState(() {
        _volume = v;
        _muted = v <= 0.5;
      });
    });
    _bufferingSub = _player.stream.buffering.listen((v) {
      if (!mounted) return;
      setState(() => _buffering = v);
    });
    _tracksSub = _player.stream.tracks.listen((tracks) {
      // The playlist that [_openFrom] writes has one of the pictures only.
      if (!mounted || _hlsFolder != null) return;
      final video = tracks.video
          .where((t) => t.id != 'auto' && t.id != 'no')
          .toList(growable: false);
      setState(() => _videoTracks = video);
    });
    _failureSub = playbackFailures(_player).listen((_) => _fail());
    _open();
  }

  /// Says that the media does not play, unless some of it already did.
  void _fail() {
    if (!mounted || _hasFrame || _position > Duration.zero) return;
    if (_shared != null) {
      // Some errors, as a missing sound card, do not stop the picture.
      _giveUp ??= Timer(const Duration(seconds: 3), _openAlone);
      return;
    }
    setState(() => _failed = true);
  }

  /// The video may still play without the other viewers.
  void _openAlone() {
    _giveUp = null;
    if (!mounted || _shared == null) return;
    if (_hasFrame || _position > Duration.zero) return;
    _alone = true;
    _leaveShared();
    _open(play: true);
  }

  void _retry() {
    setState(() => _failed = false);
    _open(play: true);
  }

  @override
  void didUpdateWidget(covariant FediMediaPlayer oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.url.trim() != widget.url.trim()) {
      _hasFrame = false;
      _failed = false;
      _position = _shownPosition.value = Duration.zero;
      _seekDelay?.cancel();
      _seekingTo = null;
      _alone = false;
      _leaveShared();
      _drop(_hlsFolder);
      _hlsFolder = null;
      _height = null;
      _open();
    }
    if (oldWidget.muted != widget.muted) {
      _applyMute(widget.muted);
    }
    if (oldWidget.paused != widget.paused) {
      if (widget.paused) {
        _player.pause();
      } else {
        _player.play();
      }
    }
  }

  Future<void> _open({bool? play}) async {
    final u = widget.url.trim();
    if (u.isEmpty) return;
    final autoplay = play ?? widget.autoplay;
    _offset = Duration.zero;
    _startLimit?.cancel();
    _startLimit = Timer(_startTimeout, () {
      if (_player.state.duration == Duration.zero) _fail();
    });
    try {
      await _player.setPlaylistMode(
          widget.loop ? PlaylistMode.single : PlaylistMode.none);
      await _player.setVolume(_volume);
      final startAt = widget.startAt ?? Duration.zero;
      await _joinShared(u);
      if (!mounted || u != widget.url.trim()) return;
      final hls = _segmented ? await _playable() : null;
      if (hls != null && hls.needed) {
        if (mounted && u == widget.url.trim()) {
          await _openFrom(startAt, play: autoplay);
        }
        return;
      }
      if (!mounted || u != widget.url.trim()) return;
      await _prepareSurface(hls);
      if (!mounted || u != widget.url.trim()) return;
      final media = Media(_source, start: widget.startAt);
      await _player.open(media, play: autoplay);
      if (!autoplay) {
        // Decode the first frame and stop again so the widget can act as a
        // poster instead of showing a black rectangle.
        await _player.play();
        await Future<void>.delayed(const Duration(milliseconds: 250));
        await _player.pause();
        await _player.seek(const Duration(milliseconds: 100));
        return;
      }
    } catch (_) {
      _fail();
    }
  }

  bool get _segmented =>
      _shared != null ||
      (Uri.tryParse(widget.url.trim())?.path.endsWith('.m3u8') ?? false);

  /// [_height], or what a shared video plays by itself: a taller picture is
  /// heavy for phones and for computers without a GPU.
  int? get _lines =>
      _height ??
      _shared?.heightFor(Platform.isAndroid || Platform.isIOS ? 720 : 1080);

  /// What the player opens: [FediMediaPlayer.url], or the same video from
  /// [_shared].
  String get _source => _shared?.address ?? widget.url.trim();

  Future<void> _joinShared(String url) async {
    if (_shared != null || _alone) return;
    final shared = await PeerTubeStream.acquire(url, widget.pageUrl);
    if (shared == null) return;
    if (!mounted || _shared != null || url != widget.url.trim()) {
      PeerTubeStream.release(shared);
      return;
    }
    _shared = shared;
    _hls = null;
    await waitLonger(_player);
  }

  void _leaveShared() {
    final shared = _shared;
    _shared = null;
    _giveUp?.cancel();
    _giveUp = null;
    _hls = null;
    if (shared != null) PeerTubeStream.release(shared);
  }

  Future<void> _prepareSurface(HlsSeek? hls) async {
    final size = hls?.size(height: _lines);
    if (size == null) return;
    await prepareSurface(_controller, width: size.width, height: size.height);
  }

  /// The playlists of a segmented video, null when they cannot be read.
  Future<HlsSeek?> _playable() => _hls ??= HlsSeek.load(
        Uri.parse(_source),
      ).then<HlsSeek?>((hls) => hls, onError: (_) => null);

  void _seek(Duration moment) {
    _seekDelay?.cancel();
    final inFile = moment - _offset;
    // What was just played, or is already loaded, is at hand.
    final loaded = _seekingTo == null &&
        !inFile.isNegative &&
        moment > _position - const Duration(seconds: 15) &&
        inFile <= _player.state.buffer;
    if (!_segmented || loaded) {
      _player.seek(inFile);
      return;
    }
    _shared?.watch(moment);
    setState(() {
      _seekingTo = moment;
      _position = _shownPosition.value = moment;
    });
    // A finger on the bar asks for many moments in a row.
    _seekDelay = Timer(const Duration(milliseconds: 300), () async {
      final hls = await _playable();
      if (!mounted || _seekingTo != moment) return;
      if (hls != null && hls.needed) {
        await _openFrom(moment, play: _playing);
      } else {
        await _player.seek(moment);
        if (mounted && _seekingTo == moment) _seekingTo = null;
      }
    });
  }

  static void _drop(Directory? folder) {
    try {
      folder?.deleteSync(recursive: true);
    } on FileSystemException {
      // The system empties its temporary folder by itself.
    }
  }

  /// Opens the video again from [moment], with its first segments left out.
  Future<void> _openFrom(Duration moment, {bool play = true}) async {
    _seekingTo = moment;
    final url = widget.url.trim();
    bool current() =>
        mounted && _seekingTo == moment && url == widget.url.trim();
    try {
      final hls = await _playable();
      if (hls == null || !hls.needed || !current()) return;
      final folder = await Directory.systemTemp.createTemp('fedi3_video');
      final ({String path, Duration start}) source;
      try {
        source = await hls.write(folder, moment, height: _lines);
      } catch (_) {
        _drop(folder);
        rethrow;
      }
      await _prepareSurface(hls);
      // Alone, the end of the video would repeat.
      await _player.setPlaylistMode(widget.loop && source.start == Duration.zero
          ? PlaylistMode.single
          : PlaylistMode.none);
      if (!current()) {
        _drop(folder);
        return;
      }
      final before = _hlsFolder;
      _hlsFolder = folder;
      setState(() {
        _offset = source.start;
        _position = _shownPosition.value = source.start;
        _duration = hls.duration;
        _videoTracks = [
          for (final height in hls.heights)
            VideoTrack('$height', null, null, h: height),
        ];
      });
      await _player.open(Media(source.path), play: play);
      _drop(before);
    } catch (_) {
      _fail();
    } finally {
      if (mounted && _seekingTo == moment) _seekingTo = null;
    }
  }

  void _applyMute(bool muted) {
    _muted = muted;
    _player.setVolume(muted ? 0 : (_volume <= 0.5 ? 100 : _volume));
  }

  void _scheduleHide() {
    _hideTimer?.cancel();
    if (!widget.showControls || !_playing) return;
    _hideTimer = Timer(const Duration(seconds: 4), () {
      if (!mounted || !_playing) return;
      setState(() => _controlsVisible = false);
    });
  }

  void _showControls() {
    if (!widget.showControls) return;
    _shownPosition.value = _position;
    setState(() {
      _controlsVisible = true;
      _volumePanelVisible = false;
    });
    _scheduleHide();
  }

  void _togglePlay() {
    if (_playing) {
      _player.pause();
    } else if (_player.state.completed && _offset > Duration.zero) {
      _openFrom(Duration.zero);
    } else {
      _player.play();
    }
    _showControls();
  }

  void _toggleMute() {
    _applyMute(!_muted);
    setState(() {});
    _scheduleHide();
  }

  void _seekTo(double milliseconds) {
    _seek(Duration(milliseconds: milliseconds.round()));
    _scheduleHide();
  }

  void _setVolume(double value) {
    final v = value.clamp(0.0, 100.0);
    setState(() {
      _volume = v;
      _muted = v <= 0.5;
    });
    _player.setVolume(v);
    _scheduleHide();
  }

  void _setFit(BoxFit fit) {
    setState(() => _fit = fit);
    _scheduleHide();
  }

  Future<void> _setVideoTrack(VideoTrack track) async {
    _height = track.h;
    // FFmpeg loses its place in these when the picture changes, too.
    if (_hlsFolder != null) {
      await _openFrom(_position, play: _playing);
      return;
    }
    try {
      await _player.setVideoTrack(track);
    } catch (_) {
      // Some streams expose a single track; keep the current one.
    }
    _scheduleHide();
  }

  Future<void> _enterFullscreen() async {
    final position = _position;
    final volume = _muted ? 0.0 : _volume;
    // Do not await the pause: a slow backend must not delay the route.
    unawaited(_player.pause());
    if (!mounted) return;
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        fullscreenDialog: true,
        builder: (_) => _FullscreenPlayerPage(
          url: widget.url,
          pageUrl: widget.pageUrl,
          posterUrl: widget.posterUrl,
          startAt: position,
          volume: volume,
        ),
      ),
    );
    if (!mounted) return;
    _seek(position);
    _showControls();
  }

  void _exitFullscreen() {
    if (widget.fullscreen) {
      Navigator.of(context).maybePop();
    } else {
      _enterFullscreen();
    }
  }

  @override
  void dispose() {
    VisibilityDetectorController.instance.forget(_visibilityKey);
    _hideTimer?.cancel();
    _startLimit?.cancel();
    _seekDelay?.cancel();
    _failureSub?.cancel();
    _playingSub?.cancel();
    _widthSub?.cancel();
    _positionSub?.cancel();
    _durationSub?.cancel();
    _volumeSub?.cancel();
    _bufferingSub?.cancel();
    _tracksSub?.cancel();
    _completedSub?.cancel();
    _shownPosition.dispose();
    final folder = _hlsFolder;
    _leaveShared();
    _player.dispose().whenComplete(() => _drop(folder));
    super.dispose();
  }

  String _time(Duration value) {
    final total = value.inSeconds;
    final h = total ~/ 3600;
    final m = (total % 3600) ~/ 60;
    final s = total % 60;
    if (h > 0) {
      return '${h.toString().padLeft(2, '0')}:'
          '${m.toString().padLeft(2, '0')}:'
          '${s.toString().padLeft(2, '0')}';
    }
    return '${m.toString().padLeft(2, '0')}:${s.toString().padLeft(2, '0')}';
  }

  String _resolutionLabel() {
    if (_videoWidth != null && _videoHeight != null) {
      return '${_videoHeight}p';
    }
    return 'Auto';
  }

  Widget _iconButton(
    IconData icon,
    String tooltip,
    VoidCallback onPressed, {
    double size = 22,
  }) {
    return IconButton(
      icon: Icon(icon, size: size, color: Colors.white),
      tooltip: tooltip,
      onPressed: onPressed,
      padding: const EdgeInsets.all(6),
      constraints: const BoxConstraints(minWidth: 32, minHeight: 32),
      visualDensity: VisualDensity.compact,
    );
  }

  Widget _qualityMenu() {
    final items = <PopupMenuEntry<int>>[
      const PopupMenuItem<int>(
        value: 0,
        child: Text('Auto'),
      ),
      for (final track in _videoTracks)
        PopupMenuItem<int>(
          value: track.id.hashCode,
          child: Text(
            track.h != null
                ? '${track.h}p'
                : (track.title ?? 'Track ${track.id}'),
          ),
        ),
    ];
    return PopupMenuButton<int>(
      tooltip: 'Quality (${_resolutionLabel()})',
      icon: const Icon(Icons.high_quality_outlined,
          size: 22, color: Colors.white),
      padding: const EdgeInsets.all(4),
      onSelected: (value) {
        if (value == 0) {
          _setVideoTrack(const VideoTrack('auto', null, null));
          return;
        }
        for (final track in _videoTracks) {
          if (track.id.hashCode == value) {
            _setVideoTrack(track);
            return;
          }
        }
      },
      itemBuilder: (_) => items,
    );
  }

  Widget _fitMenu() {
    return PopupMenuButton<BoxFit>(
      tooltip: 'Aspect',
      icon: const Icon(Icons.aspect_ratio, size: 22, color: Colors.white),
      padding: const EdgeInsets.all(4),
      onSelected: _setFit,
      itemBuilder: (_) => const [
        PopupMenuItem(value: BoxFit.contain, child: Text('Fit')),
        PopupMenuItem(value: BoxFit.cover, child: Text('Fill')),
        PopupMenuItem(value: BoxFit.none, child: Text('Original')),
      ],
    );
  }

  Widget _controlsOverlay(bool compact) {
    final durationMs = _duration.inMilliseconds.toDouble();
    return Stack(
      fit: StackFit.expand,
      children: [
        Align(
          alignment: Alignment.center,
          child: GestureDetector(
            onTap: _togglePlay,
            child: Icon(
              _playing ? Icons.pause_circle_filled : Icons.play_circle_fill,
              color: Colors.white,
              size: compact ? 44 : 64,
            ),
          ),
        ),
        if (_buffering)
          const Align(
            alignment: Alignment.center,
            child: SizedBox(
              width: 30,
              height: 30,
              child: CircularProgressIndicator(
                strokeWidth: 2,
                color: Colors.white,
              ),
            ),
          ),
        Positioned(
          left: 0,
          right: 0,
          bottom: 0,
          child: Container(
            padding: const EdgeInsets.fromLTRB(8, 18, 8, 6),
            decoration: const BoxDecoration(
              gradient: LinearGradient(
                begin: Alignment.topCenter,
                end: Alignment.bottomCenter,
                colors: [Colors.transparent, Colors.black87],
              ),
            ),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                SliderTheme(
                  data: SliderTheme.of(context).copyWith(
                    trackHeight: 2,
                    thumbShape:
                        const RoundSliderThumbShape(enabledThumbRadius: 6),
                    overlayShape:
                        const RoundSliderOverlayShape(overlayRadius: 12),
                  ),
                  child: ValueListenableBuilder<Duration>(
                    valueListenable: _shownPosition,
                    builder: (context, position, _) => Slider(
                      min: 0,
                      max: durationMs <= 0 ? 1 : durationMs,
                      value: position.inMilliseconds
                          .clamp(0, _duration.inMilliseconds)
                          .toDouble(),
                      onChanged: durationMs <= 0 ? null : _seekTo,
                    ),
                  ),
                ),
                if (_volumePanelVisible)
                  Padding(
                    padding: const EdgeInsets.only(top: 2),
                    child: Row(
                      children: [
                        IconButton(
                          icon: Icon(
                            _muted ? Icons.volume_off : Icons.volume_up,
                            size: 18,
                            color: Colors.white70,
                          ),
                          onPressed: _toggleMute,
                          padding: EdgeInsets.zero,
                          constraints: const BoxConstraints(
                            minWidth: 28,
                            minHeight: 28,
                          ),
                        ),
                        Expanded(
                          child: Slider(
                            min: 0,
                            max: 100,
                            value: _volume,
                            onChanged: _setVolume,
                          ),
                        ),
                      ],
                    ),
                  ),
                Row(
                  children: [
                    _iconButton(
                      _playing ? Icons.pause : Icons.play_arrow,
                      'Play/Pause',
                      _togglePlay,
                      size: 24,
                    ),
                    _iconButton(
                      _muted ? Icons.volume_off : Icons.volume_up,
                      'Mute',
                      () {
                        if (compact) {
                          setState(
                              () => _volumePanelVisible = !_volumePanelVisible);
                          _scheduleHide();
                        } else {
                          _toggleMute();
                        }
                      },
                      size: 22,
                    ),
                    if (!compact) ...[
                      SizedBox(
                        width: 84,
                        child: Slider(
                          min: 0,
                          max: 100,
                          value: _volume,
                          onChanged: _setVolume,
                        ),
                      ),
                    ],
                    const SizedBox(width: 4),
                    // The buttons keep their place, down to full screen.
                    Expanded(
                      child: FittedBox(
                        fit: BoxFit.scaleDown,
                        alignment: Alignment.centerLeft,
                        child: ValueListenableBuilder<Duration>(
                          valueListenable: _shownPosition,
                          builder: (context, position, _) => Text(
                            '${_time(position)} / ${_time(_duration)}',
                            style: const TextStyle(
                              color: Colors.white,
                              fontSize: UiTokens.textBadge,
                              fontFeatures: [FontFeature.tabularFigures()],
                            ),
                          ),
                        ),
                      ),
                    ),
                    _iconButton(
                      Icons.query_stats_rounded,
                      // The player is also mounted outside the localized app
                      // (tests, embedded views): fall back to English.
                      AppLocalizations.of(context)?.statsTitle ?? 'Stats',
                      () => setState(() => _statsVisible = !_statsVisible),
                    ),
                    _qualityMenu(),
                    _fitMenu(),
                    _iconButton(
                      widget.fullscreen
                          ? Icons.fullscreen_exit
                          : Icons.fullscreen,
                      widget.fullscreen ? 'Minimize' : 'Fullscreen',
                      _exitFullscreen,
                      size: 24,
                    ),
                  ],
                ),
              ],
            ),
          ),
        ),
      ],
    );
  }

  Widget _failure() {
    final l10n = AppLocalizations.of(context);
    final target = widget.pageUrl ?? widget.url;
    return ColoredBox(
      color: Colors.black54,
      child: Center(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(12),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              const Icon(Icons.error_outline, color: Colors.white, size: 32),
              const SizedBox(height: 6),
              Text(
                l10n?.mediaCannotPlay ?? 'This file cannot be played here.',
                textAlign: TextAlign.center,
                style: const TextStyle(color: Colors.white),
              ),
              if (widget.showControls)
                Wrap(
                  alignment: WrapAlignment.center,
                  spacing: 8,
                  children: [
                    TextButton(
                      onPressed: _retry,
                      style:
                          TextButton.styleFrom(foregroundColor: Colors.white),
                      child: Text(l10n?.retry ?? 'Retry'),
                    ),
                    if (isAllowedExternalUrl(target) &&
                        !isPrivateMediaUrl(target))
                      TextButton(
                        onPressed: () => openUrlExternal(target),
                        style:
                            TextButton.styleFrom(foregroundColor: Colors.white),
                        child:
                            Text(l10n?.mediaOpenInBrowser ?? 'Open in browser'),
                      ),
                  ],
                ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _body() {
    return Stack(
      fit: StackFit.expand,
      children: [
        Video(
          controller: _controller,
          fit: _fit,
          fill: Colors.black,
          controls: null,
        ),
        if ((widget.posterUrl ?? '').trim().isNotEmpty && !_hasFrame)
          Positioned.fill(
            child: networkPicture(
              widget.posterUrl!.trim(),
              fit: _fit,
              errorBuilder: (_, __, ___) => const SizedBox.shrink(),
            ),
          ),
        if (_statsVisible)
          Positioned(
            top: 8,
            left: 8,
            child: GestureDetector(
              onTap: () => setState(() => _statsVisible = false),
              child: MediaStatsPanel(
                  read: () async => playerStats(_player, shared: _shared)),
            ),
          ),
        if (_failed)
          _failure()
        else if (widget.showControls)
          LayoutBuilder(
            builder: (context, constraints) {
              final compact =
                  constraints.maxWidth < 480 || constraints.maxHeight < 200;
              return Stack(
                fit: StackFit.expand,
                children: [
                  AnimatedOpacity(
                    duration: const Duration(milliseconds: 180),
                    opacity: _controlsVisible ? 1 : 0,
                    child: IgnorePointer(
                      ignoring: !_controlsVisible,
                      child: _controlsOverlay(compact),
                    ),
                  ),
                  if (!_controlsVisible)
                    Positioned.fill(
                      child: GestureDetector(
                        behavior: HitTestBehavior.opaque,
                        // The first tap only reveals the controls so the
                        // buttons are reachable; the next tap can pause.
                        onTap: _showControls,
                      ),
                    ),
                ],
              );
            },
          ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    if (!widget.showControls) {
      // Poster mode: let the surrounding tile receive the tap. Visibility
      // tracking is unnecessary because nothing is playing.
      return IgnorePointer(child: _body());
    }
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: _failed ? null : _togglePlay,
      child: VisibilityDetector(
        key: _visibilityKey,
        onVisibilityChanged: (info) {
          if (info.visibleFraction < 0.1 && _playing) {
            _player.pause();
          }
        },
        child: _body(),
      ),
    );
  }
}

class _FullscreenPlayerPage extends StatefulWidget {
  const _FullscreenPlayerPage({
    required this.url,
    required this.pageUrl,
    required this.posterUrl,
    required this.startAt,
    required this.volume,
  });

  final String url;
  final String? pageUrl;
  final String? posterUrl;
  final Duration startAt;
  final double volume;

  @override
  State<_FullscreenPlayerPage> createState() => _FullscreenPlayerPageState();
}

class _FullscreenPlayerPageState extends State<_FullscreenPlayerPage> {
  @override
  void initState() {
    super.initState();
    SystemChrome.setEnabledSystemUIMode(SystemUiMode.immersiveSticky);
  }

  @override
  void dispose() {
    SystemChrome.setEnabledSystemUIMode(
      SystemUiMode.manual,
      overlays: SystemUiOverlay.values,
    );
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: Colors.black,
      body: FediMediaPlayer(
        url: widget.url,
        pageUrl: widget.pageUrl,
        autoplay: true,
        fit: BoxFit.contain,
        showControls: true,
        posterUrl: widget.posterUrl,
        fullscreen: true,
        startAt: widget.startAt,
        initialVolume: widget.volume,
      ),
    );
  }
}
