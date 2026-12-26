/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../l10n/l10n_ext.dart';
import '../../../services/voice/note_file.dart';
import '../../../services/voice/video_capture.dart';
import '../../../services/voice/voice_player.dart';
import '../call/call_labels.dart';

/// Records a video message, shown in a circle like the chat will show it. It
/// starts as soon as the camera is ready.
class VideoRecorder extends StatefulWidget {
  const VideoRecorder({super.key, required this.capture});

  final VideoCapture capture;

  static const limit = Duration(seconds: 60);

  /// The builder runs again when the keyboard closes or the phone turns, so
  /// [capture] must not be made there: it would replace the one that records.
  static Future<RecordedNote?> show(
          BuildContext context, VideoCapture capture) =>
      showDialog<RecordedNote>(
        context: context,
        // A tap beside it must not throw away what was said.
        barrierDismissible: false,
        builder: (_) => VideoRecorder(capture: capture),
      );

  @override
  State<VideoRecorder> createState() => _VideoRecorderState();
}

enum _Stage { starting, recording, closing, failed }

class _VideoRecorderState extends State<VideoRecorder>
    with WidgetsBindingObserver {
  final Stopwatch _clock = Stopwatch();
  Timer? _ticker;
  _Stage _stage = _Stage.starting;
  String? _error;
  bool _flipping = false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    unawaited(VoicePlayer.instance.stop());
    unawaited(_start());
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _ticker?.cancel();
    unawaited(widget.capture.dispose());
    super.dispose();
  }

  /// The system takes the camera from an app in the background: what was
  /// recorded until then is all there is.
  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.paused && _stage == _Stage.recording) {
      Navigator.of(context).pop();
    }
  }

  Future<void> _start() async {
    try {
      await widget.capture.start();
      if (!mounted) return;
      _clock.start();
      _ticker = Timer.periodic(const Duration(milliseconds: 100), (_) {
        if (_clock.elapsed >= VideoRecorder.limit) {
          unawaited(_send());
        } else {
          setState(() {});
        }
      });
      setState(() => _stage = _Stage.recording);
    } catch (error) {
      debugPrint('Video recording: $error');
      if (!mounted) return;
      final l10n = context.l10n;
      _fail(switch (error) {
        CaptureException(problem: CaptureProblem.denied) =>
          l10n.visualCameraDenied,
        _ => l10n.videoRecordFailed,
      });
    }
  }

  void _fail(String message) {
    _ticker?.cancel();
    setState(() {
      _stage = _Stage.failed;
      _error = message;
    });
    unawaited(widget.capture.dispose());
  }

  Future<void> _flip() async {
    if (_flipping) return;
    setState(() => _flipping = true);
    try {
      await widget.capture.flip();
    } catch (error) {
      debugPrint('Camera not switched: $error');
    } finally {
      if (mounted) setState(() => _flipping = false);
    }
  }

  Future<void> _send() async {
    if (_stage != _Stage.recording) return;
    _clock.stop();
    _ticker?.cancel();
    setState(() => _stage = _Stage.closing);
    try {
      final bytes = await widget.capture.stop();
      if (!mounted) return;
      if (bytes == null) return _fail(context.l10n.chatRecordingEmpty);
      Navigator.of(context).pop(RecordedNote(
        name: 'video.${widget.capture.extension}',
        bytes: bytes,
        duration: _clock.elapsed,
      ));
    } catch (error) {
      debugPrint('Video recording not closed: $error');
      if (mounted) _fail(context.l10n.videoRecordFailed);
    }
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final recording = _stage == _Stage.recording;
    return Dialog(
      child: Padding(
        padding: const EdgeInsets.all(20),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Flexible(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 280),
                child: AspectRatio(aspectRatio: 1, child: _circle(scheme)),
              ),
            ),
            const SizedBox(height: 12),
            Text(
              callClock(_clock.elapsed),
              style:
                  const TextStyle(fontFeatures: [FontFeature.tabularFigures()]),
            ),
            const SizedBox(height: 12),
            Row(
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              children: [
                IconButton(
                  tooltip: l10n.voiceDiscard,
                  onPressed: () => Navigator.of(context).pop(),
                  icon: const Icon(Icons.delete_outline_rounded),
                  color: scheme.error,
                ),
                if (recording && widget.capture.canFlip)
                  IconButton(
                    tooltip: l10n.callSwitchCamera,
                    onPressed: _flipping ? null : _flip,
                    icon: const Icon(Icons.cameraswitch_rounded),
                  ),
                IconButton.filled(
                  tooltip: l10n.chatSendNote,
                  onPressed: recording && !_flipping ? _send : null,
                  icon: const Icon(Icons.send_rounded),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }

  Widget _circle(ColorScheme scheme) => Stack(
        fit: StackFit.expand,
        children: [
          Padding(
            padding: const EdgeInsets.all(6),
            child: ClipOval(
              child: ColoredBox(
                color: scheme.surfaceContainerHighest,
                child: switch (_stage) {
                  _Stage.starting =>
                    const Center(child: CircularProgressIndicator()),
                  _Stage.failed => Center(
                      child: Padding(
                        padding: const EdgeInsets.all(32),
                        child: Text(
                          _error ?? '',
                          textAlign: TextAlign.center,
                          style: TextStyle(color: scheme.error),
                        ),
                      ),
                    ),
                  _ => widget.capture.preview(),
                },
              ),
            ),
          ),
          if (_stage == _Stage.recording || _stage == _Stage.closing)
            CircularProgressIndicator(
              value: _clock.elapsedMilliseconds /
                  VideoRecorder.limit.inMilliseconds,
              strokeWidth: 3,
              color: Colors.redAccent,
            ),
        ],
      );
}
