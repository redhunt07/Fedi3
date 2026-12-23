/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:math';

import 'package:material_ui/material_ui.dart';
import 'package:record/record.dart';

import '../../../l10n/l10n_ext.dart';
import '../../../services/voice/note_file.dart';
import '../../../services/voice/voice_player.dart';
import '../../../services/voice/waveform.dart';
import '../call/call_labels.dart';
import 'voice_tile.dart';
import 'waveform_view.dart';

/// Records a voice message at the bottom of the chat. It starts at once; the
/// recording can be paused, listened to, thrown away or sent.
class VoiceRecorder extends StatefulWidget {
  const VoiceRecorder({super.key});

  /// Replaced in the tests, which have no microphone.
  @visibleForTesting
  static AudioRecorder Function() microphone = AudioRecorder.new;

  /// A longer recording would not fit in the files that the core accepts.
  static const limit = Duration(minutes: 20);

  static Future<RecordedNote?> show(BuildContext context) =>
      showModalBottomSheet<RecordedNote>(
        context: context,
        // A tap beside it must not throw away what was said.
        isDismissible: false,
        enableDrag: false,
        builder: (_) => const VoiceRecorder(),
      );

  @override
  State<VoiceRecorder> createState() => _VoiceRecorderState();
}

enum _Stage { starting, recording, paused, preview, failed }

class _VoiceRecorderState extends State<VoiceRecorder>
    with WidgetsBindingObserver {
  static const _tick = Duration(milliseconds: 100);

  late final AudioRecorder _recorder = VoiceRecorder.microphone();
  final Stopwatch _clock = Stopwatch();
  final List<double> _levels = [];
  StreamSubscription<Amplitude>? _amplitude;
  NoteFile? _file;
  _Stage _stage = _Stage.starting;
  String? _error;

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
    _amplitude?.cancel();
    unawaited(_release());
    super.dispose();
  }

  Future<void> _release() async {
    if (_stage == _Stage.preview) unawaited(VoicePlayer.instance.stop());
    try {
      await _recorder.dispose();
    } catch (_) {
      // The recorder never started.
    }
    await _file?.delete();
  }

  /// Android gives silence to an app in the background.
  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.paused) unawaited(_pause());
  }

  Future<void> _start() async {
    try {
      final allowed = await _recorder.hasPermission();
      if (!mounted) return;
      if (!allowed) return _fail(context.l10n.callNoPermission);
      final file = _file = await NoteFile.create('m4a');
      // Mono speech at 96 kbps is transparent and light.
      await _recorder.start(
        const RecordConfig(
          encoder: AudioEncoder.aacLc,
          bitRate: 96000,
          sampleRate: 48000,
          numChannels: 1,
          autoGain: true,
          noiseSuppress: true,
        ),
        path: file.path,
      );
      if (!mounted) {
        await _recorder.stop();
        await file.delete();
        return;
      }
      _clock.start();
      _amplitude = _recorder.onAmplitudeChanged(_tick).listen(_onLevel);
      setState(() => _stage = _Stage.recording);
    } catch (error) {
      debugPrint('Voice recording: $error');
      if (mounted) _fail(context.l10n.voiceRecordFailed);
    }
  }

  void _fail(String message) => setState(() {
        _stage = _Stage.failed;
        _error = message;
      });

  void _onLevel(Amplitude level) {
    if (_stage != _Stage.recording || !mounted) return;
    setState(() => _levels.add(Waveform.loudness(level.current)));
    if (_clock.elapsed >= VoiceRecorder.limit) unawaited(_finish());
  }

  Future<void> _pause() async {
    if (_stage != _Stage.recording) return;
    _clock.stop();
    setState(() => _stage = _Stage.paused);
    await _recorder.pause();
  }

  Future<void> _resume() async {
    if (_stage != _Stage.paused) return;
    await _recorder.resume();
    if (!mounted) return;
    _clock.start();
    setState(() => _stage = _Stage.recording);
  }

  bool get _capturing => _stage == _Stage.recording || _stage == _Stage.paused;

  /// Closes the file, to listen to it or to send it.
  Future<void> _finish() async {
    if (!_capturing) return;
    _clock.stop();
    setState(() => _stage = _Stage.preview);
    await _amplitude?.cancel();
    try {
      await _recorder.stop();
    } catch (error) {
      debugPrint('Voice recording not closed: $error');
    }
  }

  Future<void> _send() async {
    if (_busy) return;
    _busy = true;
    await _finish();
    await VoicePlayer.instance.stop();
    final bytes = await _file?.take();
    _file = null;
    if (!mounted) return;
    if (bytes == null || _clock.elapsed < const Duration(milliseconds: 300)) {
      _busy = false;
      return _fail(context.l10n.chatRecordingEmpty);
    }
    Navigator.of(context).pop(RecordedNote(
      name: 'voice.m4a',
      bytes: bytes,
      duration: _clock.elapsed,
      waveform: Waveform.encode(_levels),
    ));
  }

  bool _busy = false;

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    return SafeArea(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(16, 20, 16, 16),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            SizedBox(height: 56, child: Center(child: _content(scheme))),
            const SizedBox(height: 16),
            Row(
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              children: [
                IconButton(
                  tooltip: l10n.voiceDiscard,
                  onPressed: () => Navigator.of(context).pop(),
                  icon: const Icon(Icons.delete_outline_rounded),
                  color: scheme.error,
                ),
                if (_capturing) ...[
                  IconButton(
                    tooltip: _stage == _Stage.paused
                        ? l10n.voiceResume
                        : l10n.voicePause,
                    onPressed: _stage == _Stage.paused ? _resume : _pause,
                    icon: Icon(_stage == _Stage.paused
                        ? Icons.mic_rounded
                        : Icons.pause_rounded),
                  ),
                  IconButton(
                    tooltip: l10n.voiceListen,
                    onPressed: _finish,
                    icon: const Icon(Icons.stop_rounded),
                  ),
                ],
                IconButton.filled(
                  tooltip: l10n.chatSendNote,
                  onPressed:
                      _capturing || _stage == _Stage.preview ? _send : null,
                  icon: const Icon(Icons.send_rounded),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }

  Widget _content(ColorScheme scheme) {
    final file = _file;
    switch (_stage) {
      case _Stage.failed:
        return Text(_error ?? '', style: TextStyle(color: scheme.error));
      case _Stage.starting:
        return const CircularProgressIndicator();
      case _Stage.preview:
        if (file == null) return const SizedBox.shrink();
        return VoiceTile(
          url: Uri.file(file.path).toString(),
          duration: _clock.elapsed,
          waveform: Waveform.encode(_levels),
        );
      case _Stage.recording || _Stage.paused:
        // The last seconds, moving to the left.
        const shown = 60;
        final last = _levels.sublist(max(0, _levels.length - shown));
        return Row(
          children: [
            Icon(Icons.fiber_manual_record_rounded,
                size: 14,
                color: _stage == _Stage.recording
                    ? Colors.redAccent
                    : scheme.outline),
            const SizedBox(width: 8),
            Text(
              callClock(_clock.elapsed),
              style:
                  const TextStyle(fontFeatures: [FontFeature.tabularFigures()]),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: SizedBox(
                height: 40,
                child: WaveformView(
                  levels: [
                    ...List.filled(shown - last.length, 0.0),
                    ...last,
                  ],
                  color: scheme.primary,
                ),
              ),
            ),
          ],
        );
    }
  }
}
