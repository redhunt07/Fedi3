/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:audioplayers/audioplayers.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:path_provider/path_provider.dart';
import 'package:record/record.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/audio_devices.dart';
import '../../state/app_state.dart';
import '../widgets/settings_group.dart';
import '../widgets/skeleton.dart';
import '../theme/ui_tokens.dart';

/// Desktop audio routing for calls.
///
/// The same WebRTC audio device module used by [CallScreen] enumerates and
/// applies the devices here, so the microphone and speaker a user tests are the
/// ones a call opens. Linux playback uses `paplay --device` to reach the chosen
/// sink without changing the system-wide default.
class AudioSettingsScreen extends StatefulWidget {
  const AudioSettingsScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<AudioSettingsScreen> createState() => _AudioSettingsScreenState();
}

class _AudioSettingsScreenState extends State<AudioSettingsScreen> {
  final AudioRecorder _recorder = AudioRecorder();
  // audioplayers_linux throws a C++ exception when GStreamer cannot create its
  // elements, which Dart cannot catch. Linux plays through paplay instead, the
  // same fallback SoundService uses.
  final AudioPlayer? _player = Platform.isLinux ? null : AudioPlayer();
  List<AudioDeviceOption> _inputs = const [];
  List<AudioDeviceOption> _outputs = const [];
  bool _loading = true;
  bool _testingMic = false;
  bool _playing = false;
  double _level = 0;
  String? _error;
  Timer? _micTimer;
  StreamSubscription<Amplitude>? _ampSub;
  String? _micPath;
  bool _usedDefaultMic = false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => _load());
  }

  @override
  void dispose() {
    _micTimer?.cancel();
    _ampSub?.cancel();
    _recorder.dispose();
    _player?.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    setState(() {
      _loading = true;
      _error = null;
    });
    await AudioDevices.ensureLabels();
    final inputs = await AudioDevices.inputs();
    final outputs = await AudioDevices.outputs();
    if (!mounted) return;
    setState(() {
      _inputs = inputs;
      _outputs = outputs;
      _loading = false;
    });
  }

  Future<void> _setInput(String id) async {
    await widget.appState.updatePrefs(
      (current) => current.copyWith(audioInputDeviceId: id),
    );
    try {
      // An empty selection means "system default": the native bridge keeps the
      // previously chosen device, so resolve and apply the current default.
      final effective = id.isEmpty ? await AudioDevices.defaultInputId() : id;
      if (effective != null) await AudioDevices.selectInput(effective);
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    }
    if (mounted) setState(() {});
  }

  Future<void> _setOutput(String id) async {
    await widget.appState.updatePrefs(
      (current) => current.copyWith(audioOutputDeviceId: id),
    );
    try {
      final effective = id.isEmpty ? await AudioDevices.defaultOutputId() : id;
      if (effective != null) await AudioDevices.selectOutput(effective);
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    }
    if (mounted) setState(() {});
  }

  Future<void> _startMicTest() async {
    if (_testingMic) {
      await _stopMicTest(playBack: true);
      return;
    }
    _micTimer?.cancel();
    final prefs = widget.appState.prefs;
    final selectedId = prefs.audioInputDeviceId;
    AudioDeviceOption? selected;
    for (final device in _inputs) {
      if (device.id == selectedId) {
        selected = device;
        break;
      }
    }
    try {
      final dir = await getTemporaryDirectory();
      _micPath =
          '${dir.path}/fedi3_mic_test_${DateTime.now().millisecondsSinceEpoch}.wav';
      // The WebRTC id is a friendly description on Linux; parecord needs the
      // technical source name, so resolve it before recording.
      final recordId = selectedId.isEmpty
          ? null
          : await AudioDevices.pulseDeviceName(selectedId, input: true);
      final config = RecordConfig(
        encoder: AudioEncoder.wav,
        sampleRate: 48000,
        numChannels: 1,
        device: recordId == null
            ? null
            : InputDevice(id: recordId, label: selected?.label ?? recordId),
      );
      _usedDefaultMic = false;
      try {
        await _recorder.start(config, path: _micPath!);
      } catch (_) {
        // The recorder may not expose the WebRTC id; the default device still
        // proves that audio capture works on this machine.
        _usedDefaultMic = true;
        await _recorder.start(
          const RecordConfig(
            encoder: AudioEncoder.wav,
            sampleRate: 48000,
            numChannels: 1,
          ),
          path: _micPath!,
        );
      }
      await _ampSub?.cancel();
      _ampSub = _recorder
          .onAmplitudeChanged(const Duration(milliseconds: 120))
          .listen(
        (amplitude) {
          if (!mounted) return;
          // dBFS: -60 is silence, 0 is full scale.
          final normalized = ((amplitude.current + 60) / 60).clamp(0.0, 1.0);
          setState(() => _level = normalized.toDouble());
        },
        onError: (_) {},
      );
      if (!mounted) return;
      setState(() {
        _testingMic = true;
        _error = null;
        _level = 0;
      });
      _micTimer = Timer(const Duration(seconds: 5), () {
        unawaited(_stopMicTest(playBack: true));
      });
    } catch (e) {
      if (mounted) {
        setState(() {
          _testingMic = false;
          _error = e.toString();
        });
      }
    }
  }

  Future<void> _stopMicTest({required bool playBack}) async {
    _micTimer?.cancel();
    _micTimer = null;
    await _ampSub?.cancel();
    _ampSub = null;
    String? path;
    try {
      path = await _recorder.stop();
    } catch (_) {}
    final result = path ?? _micPath;
    if (mounted) {
      setState(() {
        _testingMic = false;
        _level = 0;
      });
    }
    if (playBack && result != null) {
      await _playFile(result);
    }
  }

  Future<void> _testOutput() async {
    final prefs = widget.appState.prefs;
    if (prefs.audioOutputDeviceId.isNotEmpty) {
      try {
        await AudioDevices.selectOutput(prefs.audioOutputDeviceId);
      } catch (e) {
        if (mounted) setState(() => _error = e.toString());
      }
    }
    try {
      final data = await rootBundle.load('assets/sounds/call.wav');
      final dir = await getTemporaryDirectory();
      final path = '${dir.path}/fedi3_output_test.wav';
      await File(path).writeAsBytes(data.buffer.asUint8List(), flush: true);
      await _playFile(path);
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    }
  }

  Future<void> _playFile(String path) async {
    final sink = widget.appState.prefs.audioOutputDeviceId;
    if (mounted) setState(() => _playing = true);
    try {
      if (Platform.isLinux) {
        // The stored id is the WebRTC friendly name; paplay needs the sink name.
        final sinkName =
            await AudioDevices.pulseDeviceName(sink, input: false) ?? sink;
        if (!await _playLinux(path, sinkName)) {
          throw 'paplay/pw-play could not play the test audio';
        }
      } else {
        final player = _player;
        if (player == null) throw 'audio playback is unavailable';
        await player.stop();
        await player.play(DeviceFileSource(path));
      }
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    } finally {
      if (mounted) setState(() => _playing = false);
    }
  }

  /// Plays [path] on the selected sink without changing the system default.
  ///
  /// Returns false when neither PulseAudio nor PipeWire command is available.
  Future<bool> _playLinux(String path, String sink) async {
    final commands = <List<String>>[
      ['paplay', if (sink.isNotEmpty) '--device=$sink', path],
      ['pw-play', if (sink.isNotEmpty) '--target=$sink', path],
    ];
    for (final command in commands) {
      try {
        final result = await Process.run(command.first, command.sublist(1));
        if (result.exitCode == 0) return true;
      } on ProcessException {
        // The command is not installed; try the next player.
      }
    }
    return false;
  }

  /// The devices to choose from. One that was unplugged stays in the list, so
  /// that it is clear why another one is used.
  Map<String, String> _options(List<AudioDeviceOption> devices, String chosen) {
    final options = {
      '': context.l10n.audioSystemDefault,
      for (final device in devices) device.id: device.label,
    };
    options.putIfAbsent(chosen, () => context.l10n.audioDeviceMissing);
    return options;
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final prefs = widget.appState.prefs;
    final scheme = Theme.of(context).colorScheme;
    String hint(List<AudioDeviceOption> devices, List<String> lines) =>
        [if (devices.isEmpty) l10n.audioNoDevices, ...lines].join('\n');
    return Scaffold(
      appBar: AppBar(
        title: Text(l10n.audioSettingsTitle),
        actions: [
          IconButton(
            tooltip: l10n.audioRefresh,
            onPressed: _loading ? null : _load,
            icon: const Icon(Icons.refresh_rounded),
          ),
        ],
      ),
      body: SettingsPage(
        children: [
          if (_error != null)
            Padding(
              padding: const EdgeInsets.fromLTRB(4, 0, 4, 16),
              child: Text(_error!, style: TextStyle(color: scheme.error)),
            ),
          if (_loading)
            Skeleton.rows()
          else ...[
            SettingsGroup(
              hint: hint(_inputs, [
                if (_usedDefaultMic && _testingMic) l10n.audioDefaultMicHint,
                l10n.audioTestMicHint,
              ]),
              children: [
                SettingsChoice<String>(
                  icon: Icons.mic_none_rounded,
                  title: l10n.audioInputTitle,
                  value: prefs.audioInputDeviceId,
                  options: _options(_inputs, prefs.audioInputDeviceId),
                  onChanged: _setInput,
                ),
                SettingsRow(
                  icon: _testingMic
                      ? Icons.stop_circle_outlined
                      : Icons.fiber_manual_record_outlined,
                  title: _testingMic ? l10n.audioStopTest : l10n.audioTestMic,
                  trailing: !_testingMic
                      ? null
                      : SizedBox(
                          width: 140,
                          child: LinearProgressIndicator(
                            value: _level,
                            minHeight: 8,
                            borderRadius: BorderRadius.circular(4),
                            backgroundColor: scheme.primary.withAlpha(30),
                          ),
                        ),
                  onTap: _startMicTest,
                ),
              ],
            ),
            SettingsGroup(
              hint: hint(_outputs,
                  [l10n.audioTestOutputHint, l10n.audioScreenShareHint]),
              children: [
                SettingsChoice<String>(
                  icon: Icons.headphones_rounded,
                  title: l10n.audioOutputTitle,
                  value: prefs.audioOutputDeviceId,
                  options: _options(_outputs, prefs.audioOutputDeviceId),
                  onChanged: _setOutput,
                ),
                SettingsRow(
                  icon: _playing
                      ? Icons.graphic_eq_rounded
                      : Icons.volume_up_outlined,
                  title: l10n.audioTestOutput,
                  onTap: _playing ? null : _testOutput,
                ),
              ],
            ),
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 4),
              child: Text(
                l10n.audioAppliedHint,
                style: TextStyle(
                    color: scheme.onSurfaceVariant,
                    fontSize: UiTokens.textMeta),
              ),
            ),
          ],
        ],
      ),
    );
  }
}
