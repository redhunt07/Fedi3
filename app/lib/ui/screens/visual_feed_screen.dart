/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:camera/camera.dart';
import 'package:file_selector/file_selector.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mime/mime.dart';

import '../../services/busy_activity.dart';
import '../../services/chat_outbox.dart';
import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../services/media_upload_service.dart';
import '../../state/app_state.dart';
import '../../utils/mfm_codec.dart';
import '../widgets/fedi_media_player.dart';
import '../widgets/video_progress.dart';
import '../utils/file_error.dart';
import '../theme/ui_tokens.dart';

/// Where the app has a camera of its own.
bool get canCapture =>
    defaultTargetPlatform == TargetPlatform.android ||
    defaultTargetPlatform == TargetPlatform.iOS;

/// Longest clip the capture button records. At [_videoBitrate] this stays
/// well under the upload limit.
const visualMaxRecording = Duration(seconds: 60);
const _videoBitrate = 2000000;

/// A video for a chat. Android makes it lighter before it is sent, so that
/// three minutes stay under the limit too.
Duration get _chatMaxRecording =>
    defaultTargetPlatform == TargetPlatform.android
        ? const Duration(minutes: 3)
        : visualMaxRecording;
const _chatVideoBitrate = 3000000;
const _audioBitrate = 96000;

/// What the camera of a chat gives back.
class ChatCapture {
  const ChatCapture(this.media, this.caption);
  final PickedMedia media;
  final String caption;
}

/// Story and reel composer, and the camera of the chats. It opens straight on the camera: tap the shutter
/// for a photo (stories), hold it to record a video, or pick from the
/// gallery. The capture is then shown full screen with a caption field and
/// a single share button.
class VisualComposer extends StatefulWidget {
  const VisualComposer({super.key, required this.appState, required this.kind});
  final AppState appState;

  /// Initial mode: 'story' or 'reel', or 'photo' or 'video' for a chat. The
  /// user can switch before capturing.
  final String kind;

  /// Takes a photo or a video for a chat. Null when it was closed.
  static Future<ChatCapture?> forChat(
          BuildContext context, AppState appState) =>
      Navigator.of(context, rootNavigator: true).push(
        MaterialPageRoute<ChatCapture>(
          fullscreenDialog: true,
          builder: (_) => VisualComposer(appState: appState, kind: 'photo'),
        ),
      );

  @override
  State<VisualComposer> createState() => _VisualComposerState();
}

class _VisualComposerState extends State<VisualComposer>
    with BusyScreen, WidgetsBindingObserver, SingleTickerProviderStateMixin {
  final _caption = TextEditingController();
  late String _kind = widget.kind;
  late final bool _chat = widget.kind == 'photo' || widget.kind == 'video';
  late final Duration _maxRecording =
      _chat ? _chatMaxRecording : visualMaxRecording;

  // Camera stage.
  List<CameraDescription> _cameras = const [];
  CameraController? _camera;
  int _cameraIndex = 0;
  FlashMode _flash = FlashMode.off;
  bool _cameraStarting = false;
  String? _cameraError;
  bool _recording = false;
  bool _holdRecording = false;
  bool _holdActive = false;
  bool _stoppingRecording = false;
  late final AnimationController _recordProgress =
      AnimationController(vsync: this, duration: _maxRecording)
        ..addStatusListener((status) {
          if (status == AnimationStatus.completed) unawaited(_stopRecording());
        });

  // Review stage.
  XFile? _file;
  bool _ownFile = false;
  String? _mediaId;
  bool _sensitive = false;
  bool _busy = false;
  String? _error;

  /// A tap takes a photo.
  bool get _story => _kind == 'story' || _kind == 'photo';

  String get _mime {
    final file = _file;
    if (file == null) return '';
    return lookupMimeType(file.name) ?? file.mimeType ?? '';
  }

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    unawaited(_startCamera());
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _recordProgress.dispose();
    final camera = _camera;
    _camera = null;
    unawaited(camera?.dispose());
    _caption.dispose();
    _deleteOwnFile();
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    // The camera is a shared device: release it in the background and take
    // it back on return, as the platform plugins expect.
    if (state == AppLifecycleState.inactive ||
        state == AppLifecycleState.paused) {
      if (_recording) unawaited(_stopRecording(discard: true));
      final camera = _camera;
      _camera = null;
      if (camera != null) {
        if (mounted) setState(() {});
        unawaited(camera.dispose());
      }
    } else if (state == AppLifecycleState.resumed && _file == null) {
      unawaited(_startCamera());
    }
  }

  void _deleteOwnFile() {
    final file = _file;
    if (file != null && _ownFile) {
      unawaited(
          File(file.path).delete().then<void>((_) {}, onError: (Object _) {}));
    }
  }

  Future<void> _startCamera() async {
    if (!canCapture || _cameraStarting || _camera != null) return;
    _cameraStarting = true;
    try {
      if (_cameras.isEmpty) _cameras = await availableCameras();
      if (_cameras.isEmpty) throw CameraException('NoCamera', null);
      // Back camera first, like the system camera app.
      if (_cameraIndex >= _cameras.length) _cameraIndex = 0;
      final controller = CameraController(
        _cameras[_cameraIndex],
        _chat ? ResolutionPreset.veryHigh : ResolutionPreset.high,
        videoBitrate: _chat ? _chatVideoBitrate : _videoBitrate,
        audioBitrate: _audioBitrate,
      );
      await controller.initialize();
      if (!mounted || _file != null) {
        await controller.dispose();
        return;
      }
      try {
        await controller.lockCaptureOrientation(DeviceOrientation.portraitUp);
      } on CameraException {
        // Orientation lock is best effort.
      }
      try {
        await controller.setFlashMode(_flash);
      } on CameraException {
        // Front cameras usually have no flash.
      }
      setState(() {
        _camera = controller;
        _cameraError = null;
      });
    } on CameraException catch (e) {
      if (!mounted) return;
      final l = context.l10n;
      setState(() => _cameraError = switch (e.code) {
            'CameraAccessDenied' ||
            'CameraAccessDeniedWithoutPrompt' ||
            'CameraAccessRestricted' ||
            'AudioAccessDenied' ||
            'AudioAccessDeniedWithoutPrompt' ||
            'AudioAccessRestricted' =>
              l.visualCameraDenied,
            _ => l.visualCameraUnavailable,
          });
    } catch (_) {
      if (mounted) {
        setState(() => _cameraError = context.l10n.visualCameraUnavailable);
      }
    } finally {
      _cameraStarting = false;
    }
  }

  Future<void> _flipCamera() async {
    if (_cameras.length < 2 || _recording || _cameraStarting) return;
    final old = _camera;
    setState(() {
      _camera = null;
      _cameraIndex = (_cameraIndex + 1) % _cameras.length;
    });
    await old?.dispose();
    await _startCamera();
  }

  Future<void> _toggleFlash() async {
    final camera = _camera;
    if (camera == null) return;
    final next = _flash == FlashMode.off ? FlashMode.always : FlashMode.off;
    try {
      await camera.setFlashMode(next);
      if (mounted) setState(() => _flash = next);
    } on CameraException {
      // No flash on this lens.
    }
  }

  Future<void> _takePhoto() async {
    final camera = _camera;
    if (camera == null || _recording || camera.value.isTakingPicture) return;
    try {
      unawaited(HapticFeedback.lightImpact());
      final file = await camera.takePicture();
      _useCapture(file, own: true);
    } on CameraException catch (e) {
      if (mounted) setState(() => _error = e.description ?? e.code);
    }
  }

  Future<void> _startRecording({required bool hold}) async {
    final camera = _camera;
    if (camera == null || _recording || camera.value.isRecordingVideo) return;
    try {
      await camera.startVideoRecording();
      unawaited(HapticFeedback.mediumImpact());
      if (!mounted) return;
      setState(() {
        _recording = true;
        _holdRecording = hold;
        _error = null;
      });
      _recordProgress.forward(from: 0);
      // The finger may have lifted while the recorder was starting.
      if (hold && !_holdActive) unawaited(_stopRecording());
    } on CameraException catch (e) {
      if (mounted) setState(() => _error = e.description ?? e.code);
    }
  }

  Future<void> _stopRecording({bool discard = false}) async {
    final camera = _camera;
    if (!_recording || _stoppingRecording || camera == null) return;
    _stoppingRecording = true;
    _recordProgress.stop();
    try {
      final file = await camera.stopVideoRecording();
      if (discard || !mounted) {
        unawaited(File(file.path)
            .delete()
            .then<void>((_) {}, onError: (Object _) {}));
      } else {
        _useCapture(file, own: true);
      }
    } on CameraException catch (e) {
      if (mounted) setState(() => _error = e.description ?? e.code);
    } finally {
      _stoppingRecording = false;
      _recording = false;
      _holdRecording = false;
      if (mounted) setState(() {});
    }
  }

  void _onShutterTap() {
    if (_recording) {
      unawaited(_stopRecording());
    } else if (_story) {
      unawaited(_takePhoto());
    } else {
      // Reels are video only: a tap starts a hands-free recording.
      unawaited(_startRecording(hold: false));
    }
  }

  Future<void> _pickFromGallery() async {
    if (_busy || _recording || !canCapture) return;
    try {
      final file = await openFile(acceptedTypeGroups: [
        XTypeGroup(label: 'Media', mimeTypes: [
          if (_story || _chat) 'image/*',
          'video/*',
        ], uniformTypeIdentifiers: [
          if (_story || _chat) 'public.image',
          'public.movie',
        ]),
      ]);
      if (file == null || !mounted) return;
      _useCapture(file, own: false);
    } catch (e) {
      if (mounted) {
        setState(() => _error = fileErrorText(context, e) ?? e.toString());
      }
    }
  }

  void _useCapture(XFile file, {required bool own}) {
    if (!mounted) return;
    final mime = lookupMimeType(file.name) ?? file.mimeType ?? '';
    if (!mime.startsWith('video/') &&
        !((_story || _chat) && mime.startsWith('image/'))) {
      if (own) {
        unawaited(File(file.path)
            .delete()
            .then<void>((_) {}, onError: (Object _) {}));
      }
      setState(() => _error = context.l10n.fileErrUnsupported);
      return;
    }
    _deleteOwnFile();
    final camera = _camera;
    setState(() {
      _file = file;
      _ownFile = own;
      _mediaId = null;
      _error = null;
      _camera = null;
    });
    // Free the sensor while the capture is reviewed.
    unawaited(camera?.dispose());
  }

  void _retake() {
    if (_busy) return;
    _deleteOwnFile();
    setState(() {
      _file = null;
      _ownFile = false;
      _mediaId = null;
      _error = null;
    });
    unawaited(_startCamera());
  }

  Future<void> _sendToChat() async {
    final file = _file;
    if (_busy || file == null) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final bytes = await file.readAsBytes();
      if (!mounted) return;
      // The chat uploads it, and keeps it when that fails.
      Navigator.of(context).pop(ChatCapture(
          PickedMedia(name: file.name, bytes: bytes), _caption.text.trim()));
    } catch (e) {
      if (mounted) {
        setState(() {
          _busy = false;
          _error = fileErrorText(context, e) ?? e.toString();
        });
      }
    }
  }

  Future<void> _publish() async {
    if (_chat) return _sendToChat();
    final file = _file;
    final cfg = widget.appState.config;
    if (!canCapture ||
        _busy ||
        file == null ||
        cfg == null ||
        !widget.appState.isRunning) {
      return;
    }
    FocusScope.of(context).unfocus();
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final api = CoreApi(config: cfg);
      if (_mediaId == null) {
        final result = await MediaUploadService.upload(api,
            bytes: await file.readAsBytes(), filename: file.name);
        _mediaId = result['id'] as String?;
      }
      if (_mediaId == null || _mediaId!.isEmpty) {
        throw StateError('Missing media ID');
      }
      await api.postNote(
        content: MfmCodec.toHtml(_caption.text.trim()),
        public: true,
        mediaIds: [_mediaId!],
        sensitive: _sensitive,
        visualKind: _kind,
      );
      if (mounted) {
        setState(() => _busy = false);
        Navigator.of(context).pop(true);
      }
    } catch (e) {
      if (mounted) {
        setState(() => _error = fileErrorText(context, e) ?? e.toString());
      }
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    return AnnotatedRegion<SystemUiOverlayStyle>(
      value: SystemUiOverlayStyle.light,
      child: PopScope(
        canPop: !_busy && _file == null && !_recording,
        onPopInvokedWithResult: (didPop, _) {
          if (didPop) return;
          if (_recording) {
            unawaited(_stopRecording(discard: true));
          } else if (_file != null) {
            _retake();
          }
        },
        child: Theme(
          data: ThemeData.dark(useMaterial3: true),
          child: Scaffold(
            backgroundColor: Colors.black,
            resizeToAvoidBottomInset: _file != null,
            body: _file == null ? _buildCamera(context) : _buildReview(context),
          ),
        ),
      ),
    );
  }

  Widget _buildCamera(BuildContext context) {
    final l = context.l10n;
    final camera = _camera;
    final ready = camera != null && camera.value.isInitialized;
    return Stack(
      fit: StackFit.expand,
      children: [
        // Rounded 9:16 viewfinder, filled edge to edge like the final story.
        SafeArea(
          bottom: false,
          child: Padding(
            padding: const EdgeInsets.only(bottom: 132),
            child: ClipRRect(
              borderRadius: BorderRadius.circular(UiTokens.radiusCard),
              child: ColoredBox(
                color: const Color(0xFF111111),
                child: ready
                    ? GestureDetector(
                        behavior: HitTestBehavior.opaque,
                        onDoubleTap: _flipCamera,
                        child: _CoverPreview(controller: camera),
                      )
                    : Center(
                        child: _cameraError == null
                            ? (canCapture
                                ? const CircularProgressIndicator(
                                    color: Colors.white54, strokeWidth: 2)
                                : _CameraMessage(
                                    text: l.visualCameraUnavailable))
                            : _CameraMessage(
                                text: _cameraError!,
                                action: l.visualCameraRetry,
                                onAction: () {
                                  setState(() => _cameraError = null);
                                  unawaited(_startCamera());
                                },
                              ),
                      ),
              ),
            ),
          ),
        ),
        // Top bar: close and flash.
        SafeArea(
          child: Container(
            // The stack gives it the whole screen.
            alignment: Alignment.topCenter,
            padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 4),
            child: Row(
              children: [
                _RoundIcon(
                  icon: Icons.close_rounded,
                  tooltip: MaterialLocalizations.of(context).closeButtonTooltip,
                  onPressed: _recording
                      ? null
                      : () => Navigator.of(context).maybePop(),
                ),
                const Spacer(),
                if (_recording)
                  AnimatedBuilder(
                    animation: _recordProgress,
                    builder: (context, _) => _RecordingBadge(
                      elapsed: _maxRecording * _recordProgress.value,
                    ),
                  ),
                const Spacer(),
                _RoundIcon(
                  icon: _flash == FlashMode.off
                      ? Icons.flash_off_rounded
                      : Icons.flash_on_rounded,
                  tooltip: l.visualFlash,
                  onPressed: ready && !_recording ? _toggleFlash : null,
                ),
              ],
            ),
          ),
        ),
        if (_error != null)
          Positioned(
            left: 16,
            right: 16,
            bottom: 210,
            child: _ErrorPill(text: _error!),
          ),
        // Bottom controls: gallery, shutter, flip, then the mode switch.
        Positioned(
          left: 0,
          right: 0,
          bottom: 0,
          child: SafeArea(
            top: false,
            child: Padding(
              padding: const EdgeInsets.fromLTRB(24, 0, 24, 8),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Row(
                    mainAxisAlignment: MainAxisAlignment.spaceBetween,
                    children: [
                      _RoundIcon(
                        icon: Icons.photo_library_outlined,
                        tooltip: l.visualPickGallery,
                        size: 48,
                        onPressed:
                            _recording || !canCapture ? null : _pickFromGallery,
                      ),
                      _Shutter(
                        recording: _recording,
                        videoOnly: !_story,
                        progress: _recordProgress,
                        enabled: ready,
                        onTap: _onShutterTap,
                        onHoldStart: () {
                          _holdActive = true;
                          unawaited(_startRecording(hold: true));
                        },
                        onHoldEnd: () {
                          _holdActive = false;
                          if (_holdRecording) unawaited(_stopRecording());
                        },
                      ),
                      _RoundIcon(
                        icon: Icons.flip_camera_ios_outlined,
                        tooltip: l.visualFlipCamera,
                        size: 48,
                        onPressed: ready && _cameras.length > 1 && !_recording
                            ? _flipCamera
                            : null,
                      ),
                    ],
                  ),
                  const SizedBox(height: 10),
                  Text(
                    _story ? l.visualShutterHintStory : l.visualShutterHintReel,
                    style: const TextStyle(
                        color: Colors.white70, fontSize: UiTokens.textCaption),
                  ),
                  const SizedBox(height: 10),
                  _ModeSwitch(
                    story: _story,
                    enabled: !_recording,
                    storyLabel: _chat ? l.chatCameraPhoto : l.createStory,
                    reelLabel: _chat ? l.chatCameraVideo : l.createReel,
                    onChanged: (story) =>
                        setState(() => _kind = switch (story) {
                              true => _chat ? 'photo' : 'story',
                              false => _chat ? 'video' : 'reel',
                            }),
                  ),
                ],
              ),
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildReview(BuildContext context) {
    final l = context.l10n;
    final file = _file!;
    final image = _mime.startsWith('image/');
    // A chat shows the whole picture, a story fills the screen.
    final fit = _chat ? BoxFit.contain : BoxFit.cover;
    return Stack(
      fit: StackFit.expand,
      children: [
        SafeArea(
          bottom: false,
          child: Padding(
            padding: const EdgeInsets.only(bottom: 132),
            child: ClipRRect(
              borderRadius: BorderRadius.circular(UiTokens.radiusCard),
              child: image
                  ? Image.file(File(file.path),
                      fit: fit,
                      errorBuilder: (context, _, __) => Center(
                            child: Padding(
                              padding: const EdgeInsets.all(24),
                              child: Text(context.l10n.fileErrUnsupported,
                                  textAlign: TextAlign.center,
                                  style: const TextStyle(color: Colors.white)),
                            ),
                          ))
                  : FediMediaPlayer(
                      url: file.path,
                      autoplay: true,
                      loop: true,
                      showControls: false,
                      fit: fit,
                    ),
            ),
          ),
        ),
        SafeArea(
          child: Container(
            // The stack gives it the whole screen.
            alignment: Alignment.topCenter,
            padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 4),
            child: Row(
              children: [
                _RoundIcon(
                  icon: Icons.arrow_back_rounded,
                  tooltip: l.visualRetake,
                  onPressed: _busy ? null : _retake,
                ),
                const Spacer(),
                if (!_chat)
                  _RoundIcon(
                    icon: _sensitive
                        ? Icons.visibility_off_rounded
                        : Icons.visibility_outlined,
                    tooltip: l.composeSensitiveMediaTitle,
                    selected: _sensitive,
                    onPressed: _busy
                        ? null
                        : () => setState(() => _sensitive = !_sensitive),
                  ),
              ],
            ),
          ),
        ),
        Positioned(
          left: 0,
          right: 0,
          bottom: 0,
          child: SafeArea(
            top: false,
            child: Padding(
              padding: const EdgeInsets.fromLTRB(12, 8, 12, 12),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (_error != null) ...[
                    _ErrorPill(text: _error!),
                    const SizedBox(height: 8),
                  ],
                  const VideoProgress(color: Colors.white),
                  TextField(
                    controller: _caption,
                    enabled: !_busy,
                    minLines: 1,
                    maxLines: 3,
                    textCapitalization: TextCapitalization.sentences,
                    style: const TextStyle(color: Colors.white),
                    decoration: InputDecoration(
                      hintText: l.visualCaption,
                      hintStyle: const TextStyle(color: Colors.white60),
                      filled: true,
                      fillColor: Colors.white.withValues(alpha: 0.12),
                      contentPadding: const EdgeInsets.symmetric(
                          horizontal: 18, vertical: 12),
                      border: OutlineInputBorder(
                        borderRadius:
                            BorderRadius.circular(UiTokens.radiusCard),
                        borderSide: BorderSide.none,
                      ),
                    ),
                  ),
                  const SizedBox(height: 10),
                  Row(
                    children: [
                      Expanded(
                        child: Text(
                          _chat
                              ? ''
                              : _story
                                  ? l.visualStoryPublicHint
                                  : l.visualReelPublicHint,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(
                              color: Colors.white60,
                              fontSize: UiTokens.textCaption),
                        ),
                      ),
                      const SizedBox(width: 12),
                      FilledButton(
                        onPressed: _busy ? null : _publish,
                        style: FilledButton.styleFrom(
                          backgroundColor: Colors.white,
                          foregroundColor: Colors.black,
                          minimumSize: const Size(0, 44),
                          padding: const EdgeInsets.symmetric(horizontal: 20),
                          shape: const StadiumBorder(),
                        ),
                        child: _busy
                            ? const SizedBox(
                                width: 18,
                                height: 18,
                                child: CircularProgressIndicator(
                                    strokeWidth: 2, color: Colors.black),
                              )
                            : Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  Text(_chat
                                      ? l.chatCameraSend
                                      : _story
                                          ? l.visualShareStory
                                          : l.visualShareReel),
                                  const SizedBox(width: 6),
                                  Icon(
                                      _chat
                                          ? Icons.send_rounded
                                          : Icons.arrow_forward_rounded,
                                      size: 18),
                                ],
                              ),
                      ),
                    ],
                  ),
                ],
              ),
            ),
          ),
        ),
      ],
    );
  }
}

/// Camera preview scaled to cover its box without stretching.
class _CoverPreview extends StatelessWidget {
  const _CoverPreview({required this.controller});
  final CameraController controller;

  @override
  Widget build(BuildContext context) {
    // previewSize is reported in landscape; the UI is locked to portrait.
    final size = controller.value.previewSize;
    if (size == null) return CameraPreview(controller);
    return FittedBox(
      fit: BoxFit.cover,
      clipBehavior: Clip.hardEdge,
      child: SizedBox(
        width: size.height,
        height: size.width,
        child: CameraPreview(controller),
      ),
    );
  }
}

class _Shutter extends StatelessWidget {
  const _Shutter({
    required this.recording,
    required this.videoOnly,
    required this.progress,
    required this.enabled,
    required this.onTap,
    required this.onHoldStart,
    required this.onHoldEnd,
  });

  final bool recording;
  final bool videoOnly;
  final Animation<double> progress;
  final bool enabled;
  final VoidCallback onTap;
  final VoidCallback onHoldStart;
  final VoidCallback onHoldEnd;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    return Semantics(
      button: true,
      enabled: enabled,
      label: recording
          ? l.visualStopRecording
          : (videoOnly ? l.visualRecordVideo : l.visualTakePhoto),
      child: GestureDetector(
        onTap: enabled ? onTap : null,
        onLongPressStart: enabled ? (_) => onHoldStart() : null,
        onLongPressEnd: enabled ? (_) => onHoldEnd() : null,
        child: AnimatedScale(
          scale: recording ? 1.18 : 1,
          duration: const Duration(milliseconds: 180),
          curve: Curves.easeOut,
          child: SizedBox(
            width: 82,
            height: 82,
            child: AnimatedBuilder(
              animation: progress,
              builder: (context, _) => CustomPaint(
                painter: _ShutterRingPainter(
                  progress: recording ? progress.value : 0,
                  enabled: enabled,
                ),
                child: Center(
                  child: AnimatedContainer(
                    duration: const Duration(milliseconds: 180),
                    width: recording ? 30 : 64,
                    height: recording ? 30 : 64,
                    decoration: BoxDecoration(
                      color: recording || videoOnly
                          ? const Color(UiTokens.like)
                          : Colors.white.withValues(alpha: enabled ? 1 : 0.4),
                      borderRadius: BorderRadius.circular(recording ? 8 : 32),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _ShutterRingPainter extends CustomPainter {
  _ShutterRingPainter({required this.progress, required this.enabled});
  final double progress;
  final bool enabled;

  @override
  void paint(Canvas canvas, Size size) {
    final center = size.center(Offset.zero);
    final radius = size.width / 2 - 3;
    canvas.drawCircle(
      center,
      radius,
      Paint()
        ..color = Colors.white.withValues(alpha: enabled ? 0.9 : 0.35)
        ..style = PaintingStyle.stroke
        ..strokeWidth = 4,
    );
    if (progress > 0) {
      canvas.drawArc(
        Rect.fromCircle(center: center, radius: radius),
        -1.5708,
        6.28318 * progress,
        false,
        Paint()
          ..shader = const SweepGradient(colors: [
            Color(0xFFFEDA75),
            Color(0xFFFA7E1E),
            Color(0xFFD62976),
            Color(0xFF962FBF),
            Color(0xFFFEDA75),
          ]).createShader(Rect.fromCircle(center: center, radius: radius))
          ..style = PaintingStyle.stroke
          ..strokeCap = StrokeCap.round
          ..strokeWidth = 5,
      );
    }
  }

  @override
  bool shouldRepaint(_ShutterRingPainter old) =>
      old.progress != progress || old.enabled != enabled;
}

class _ModeSwitch extends StatelessWidget {
  const _ModeSwitch({
    required this.story,
    required this.enabled,
    required this.storyLabel,
    required this.reelLabel,
    required this.onChanged,
  });

  final bool story;
  final bool enabled;
  final String storyLabel;
  final String reelLabel;
  final ValueChanged<bool> onChanged;

  @override
  Widget build(BuildContext context) {
    Widget tab(String label, bool value) {
      final selected = story == value;
      return Semantics(
        button: true,
        selected: selected,
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: enabled && !selected ? () => onChanged(value) : null,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 160),
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 7),
            decoration: BoxDecoration(
              color: selected ? Colors.white : Colors.transparent,
              borderRadius: BorderRadius.circular(UiTokens.radiusCard),
            ),
            child: Text(
              label.toUpperCase(),
              style: TextStyle(
                color: selected ? Colors.black : Colors.white70,
                fontWeight: FontWeight.w700,
                fontSize: UiTokens.textCaption,
                letterSpacing: 0.6,
              ),
            ),
          ),
        ),
      );
    }

    return GestureDetector(
      // Swipe left or right to change mode.
      onHorizontalDragEnd: enabled
          ? (details) {
              final v = details.primaryVelocity ?? 0;
              if (v < -200 && story) onChanged(false);
              if (v > 200 && !story) onChanged(true);
            }
          : null,
      child: Container(
        padding: const EdgeInsets.all(3),
        decoration: BoxDecoration(
          color: Colors.white.withValues(alpha: 0.12),
          borderRadius: BorderRadius.circular(UiTokens.radiusPill),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [tab(storyLabel, true), tab(reelLabel, false)],
        ),
      ),
    );
  }
}

class _RoundIcon extends StatelessWidget {
  const _RoundIcon({
    required this.icon,
    required this.tooltip,
    required this.onPressed,
    this.size = 44,
    this.selected = false,
  });

  final IconData icon;
  final String tooltip;
  final VoidCallback? onPressed;
  final double size;
  final bool selected;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      width: size,
      height: size,
      child: IconButton(
        tooltip: tooltip,
        onPressed: onPressed,
        padding: EdgeInsets.zero,
        style: IconButton.styleFrom(
          backgroundColor:
              selected ? Colors.white : Colors.black.withValues(alpha: 0.35),
          foregroundColor: selected ? Colors.black : Colors.white,
          disabledForegroundColor: Colors.white30,
          disabledBackgroundColor: Colors.black.withValues(alpha: 0.2),
        ),
        icon: Icon(icon, size: size * 0.5),
      ),
    );
  }
}

class _RecordingBadge extends StatelessWidget {
  const _RecordingBadge({required this.elapsed});
  final Duration elapsed;

  @override
  Widget build(BuildContext context) {
    final s = elapsed.inSeconds;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
      decoration: BoxDecoration(
        color: const Color(UiTokens.like),
        borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
      ),
      child: Text(
        '${s ~/ 60}:${(s % 60).toString().padLeft(2, '0')}',
        style: const TextStyle(
          color: Colors.white,
          fontWeight: FontWeight.w700,
          fontFeatures: [FontFeature.tabularFigures()],
        ),
      ),
    );
  }
}

class _CameraMessage extends StatelessWidget {
  const _CameraMessage({required this.text, this.action, this.onAction});
  final String text;
  final String? action;
  final VoidCallback? onAction;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.all(32),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          const Icon(Icons.no_photography_outlined,
              color: Colors.white54, size: 44),
          const SizedBox(height: 12),
          Text(text,
              textAlign: TextAlign.center,
              style: const TextStyle(color: Colors.white70)),
          if (action != null) ...[
            const SizedBox(height: 12),
            OutlinedButton(onPressed: onAction, child: Text(action!)),
          ],
        ],
      ),
    );
  }
}

class _ErrorPill extends StatelessWidget {
  const _ErrorPill({required this.text});
  final String text;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
      decoration: BoxDecoration(
        color: const Color(0xE6B3261E),
        borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
      ),
      child: Text(text,
          textAlign: TextAlign.center,
          maxLines: 3,
          overflow: TextOverflow.ellipsis,
          style: const TextStyle(
              color: Colors.white, fontSize: UiTokens.textMeta)),
    );
  }
}
