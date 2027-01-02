/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/call/call_media.dart';
import '../../services/call/call_platform.dart';
import '../../services/call/call_session.dart';
import '../../state/app_state.dart';
import '../theme/misskey_theme.dart';
import '../theme/ui_tokens.dart';
import '../widgets/call/call_controls.dart';
import '../widgets/call/call_labels.dart';
import '../widgets/call/call_layer.dart';
import '../widgets/call/call_person.dart';
import '../widgets/call/call_tile.dart';
import '../widgets/call/corner_tile.dart';
import '../widgets/live/media_stats.dart';

/// Shows a [CallSession]. Going back leaves the call running behind the call
/// bar; only the red button, or closing the app, ends it.
class CallScreen extends StatefulWidget {
  const CallScreen({
    super.key,
    required AppState this.appState,
    required this.threadId,
    required this.title,
    required this.mediaType,
    this.isGroup = false,
    this.incoming = false,
    this.callId,
    this.remoteActor,
    this.conference = false,
    this.conferenceRoomId,
    this.peerActor = '',
  }) : session = null;

  /// Goes back to a call that is already running.
  CallScreen.resume({super.key, required CallSession this.session})
      : appState = null,
        threadId = session.threadId,
        title = session.title,
        mediaType = session.mediaType,
        isGroup = session.isGroup,
        incoming = session.incoming,
        callId = session.callId,
        remoteActor = session.remoteActor,
        conference = session.isConference,
        conferenceRoomId = null,
        peerActor = '';

  final CallSession? session;
  final AppState? appState;
  final String threadId;
  final String title;

  /// `audio` or `video`.
  final String mediaType;
  final bool isGroup;
  final bool incoming;
  final String? callId;
  final String? remoteActor;

  /// The invitation came from a conference: its host forwards the media.
  final bool conference;
  final String? conferenceRoomId;

  /// Who is called, to show the picture before the answer. Empty in a group.
  final String peerActor;

  static final ValueNotifier<bool> _visible = ValueNotifier(false);

  /// True while the call screen is open.
  static ValueListenable<bool> get visible => _visible;

  /// Opens [call], or the call that is already running: there is one at a time.
  static Future<void> open(BuildContext context, CallScreen call) {
    final running = CallSession.current.value;
    if (running != null && _visible.value) return Future.value();
    return CallLayer.push(
      context,
      MaterialPageRoute<void>(
        builder: (_) =>
            running == null ? call : CallScreen.resume(session: running),
      ),
    );
  }

  @override
  State<CallScreen> createState() => _CallScreenState();
}

class _CallScreenState extends State<CallScreen> {
  late final CallSession _session;
  final WebRtcStatsCollector _stats = WebRtcStatsCollector(sending: false);
  bool _statsVisible = false;
  bool _minimized = false;

  /// The bars, out of the way of a video until the next tap.
  bool _barsShown = true;
  Timer? _hideBars;
  static const _barsTime = Duration(seconds: 5);
  Timer? _closing;

  @override
  void initState() {
    super.initState();
    _session = widget.session ??
        CallSession(
          appState: widget.appState!,
          threadId: widget.threadId,
          title: widget.title,
          mediaType: widget.mediaType,
          isGroup: widget.isGroup,
          incoming: widget.incoming,
          callId: widget.callId,
          remoteActor: widget.remoteActor,
          conference: widget.conference,
          conferenceRoomId: widget.conferenceRoomId,
        );
    _session.addListener(_onChanged);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      CallScreen._visible.value = true;
      _showOnLock(ModalRoute.of(context)?.animation);
      // A banner already on the screen would cover the call controls.
      ScaffoldMessenger.of(context).hideCurrentSnackBar();
    });
    // Not in the middle of a build: the call bar listens too.
    if (widget.session == null) scheduleMicrotask(_session.start);
    if (_session.ended) _onChanged();
  }

  /// The page below must not be seen above the lock screen of the phone.
  void _showOnLock(Animation<double>? opening) {
    if (opening == null || opening.isCompleted) {
      unawaited(CallPlatform.showOnLock());
      return;
    }
    opening.addStatusListener((status) {
      if (status.isCompleted) unawaited(CallPlatform.showOnLock());
    });
  }

  void _onPop(bool didPop) {
    _minimized = didPop;
    if (didPop) unawaited(CallPlatform.leaveLock());
  }

  @override
  void dispose() {
    _closing?.cancel();
    _hideBars?.cancel();
    _session.removeListener(_onChanged);
    if (!_minimized) scheduleMicrotask(_session.hangUp);
    WidgetsBinding.instance
        .addPostFrameCallback((_) => CallScreen._visible.value = false);
    super.dispose();
  }

  /// Only a picture is worth more space, and only of somebody who is there.
  bool get _canHideBars =>
      _session.phase == CallPhase.connected &&
      !_statsVisible &&
      _session.participants.any((person) => person.showsVideo) &&
      !MediaQuery.accessibleNavigationOf(context);

  bool get _barsHidden => !_barsShown && _canHideBars;

  void _showBars() {
    _hideBars?.cancel();
    _hideBars = Timer(_barsTime, () {
      if (mounted && _canHideBars) setState(() => _barsShown = false);
    });
    if (!_barsShown) setState(() => _barsShown = true);
  }

  /// With more people the tap goes on, to choose who is large.
  bool _onStageTap() {
    if (_barsHidden) {
      _showBars();
      return true;
    }
    if (_session.participants.length > 1 || !_canHideBars) {
      _showBars();
      return false;
    }
    _hideBars?.cancel();
    setState(() => _barsShown = false);
    return true;
  }

  void _onChanged() {
    // The first picture starts the countdown.
    if (mounted && _barsShown && !(_hideBars?.isActive ?? false)) {
      if (_canHideBars) _showBars();
    }
    if (!mounted || !_session.ended || _closing != null) return;
    // Long enough to read why the call ended, unless the user ended it here.
    final wait =
        _session.endedHere ? Duration.zero : const Duration(milliseconds: 1800);
    _closing = Timer(wait, () {
      if (mounted) Navigator.of(context).maybePop();
    });
  }

  @override
  Widget build(BuildContext context) => PopScope(
        onPopInvokedWithResult: (didPop, _) => _onPop(didPop),
        child: Theme(
          data:
              MisskeyTheme.dark(accent: Theme.of(context).colorScheme.primary),
          child: ListenableBuilder(
            listenable: _session,
            builder: (context, _) => _screen(context),
          ),
        ),
      );

  Widget _screen(BuildContext context) {
    final safe = MediaQuery.paddingOf(context);
    final hidden = _barsHidden;
    final people = _session.participants;
    // One picture fills the screen behind the bars, more of them stay between.
    final whole = people.length == 1 && people.first.showsVideo;
    final bars = hidden
        ? safe
        : EdgeInsets.fromLTRB(safe.left, safe.top + 60, safe.right,
            safe.bottom + CallControls.height);
    return Scaffold(
      backgroundColor: whole ? Colors.black : const Color(UiTokens.darkBg),
      body: MouseRegion(
        onHover: (_) {
          if (_barsHidden) _showBars();
        },
        child: Stack(
          fit: StackFit.expand,
          children: [
            if (!whole) const DecoratedBox(decoration: callBackdrop),
            Padding(
              padding: whole
                  ? EdgeInsets.zero
                  : bars + const EdgeInsets.symmetric(horizontal: 8),
              child: _session.alone
                  ? _waiting(context)
                  : CallStage(people: people, onTap: _onStageTap),
            ),
            if (_showsPreview)
              CornerTile(
                margin: bars + const EdgeInsets.all(12),
                child: _preview(),
              ),
            Align(
              alignment: Alignment.topCenter,
              child: _SlidingBar(
                hidden: hidden,
                away: const Offset(0, -1),
                child: _topBar(context, shaded: whole),
              ),
            ),
            if (!_session.ended)
              Align(
                alignment: Alignment.bottomCenter,
                child: _SlidingBar(
                  hidden: hidden,
                  away: const Offset(0, 1),
                  child: Listener(
                    // Using the buttons keeps them there.
                    onPointerDown: (_) => _showBars(),
                    child: SafeArea(
                        top: false, child: CallControls(session: _session)),
                  ),
                ),
              ),
          ],
        ),
      ),
    );
  }

  Widget _topBar(BuildContext context, {required bool shaded}) => DecoratedBox(
        // The text stays readable on a light picture.
        decoration: BoxDecoration(
          gradient: shaded
              ? const LinearGradient(
                  begin: Alignment.topCenter,
                  end: Alignment.bottomCenter,
                  colors: [Color(0x99000000), Color(0x00000000)],
                )
              : null,
        ),
        child: SafeArea(
          bottom: false,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              SizedBox(
                height: 60,
                child: Row(
                  children: [
                    const SizedBox(width: 4),
                    const BackButton(color: Colors.white),
                    const SizedBox(width: 4),
                    Expanded(
                      child: Column(
                        mainAxisAlignment: MainAxisAlignment.center,
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            _session.title,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: const TextStyle(
                                fontSize: UiTokens.textSection,
                                fontWeight: FontWeight.w700,
                                color: Colors.white),
                          ),
                          Row(
                            children: [
                              Flexible(
                                child: CallStatusText(
                                  session: _session,
                                  style: const TextStyle(
                                      fontSize: UiTokens.textMeta,
                                      color: Colors.white70),
                                ),
                              ),
                              if (_session.isConference) ...[
                                const SizedBox(width: 8),
                                const Flexible(child: _ConferenceBadge()),
                              ],
                            ],
                          ),
                        ],
                      ),
                    ),
                    IconButton(
                      tooltip: context.l10n.statsTitle,
                      isSelected: _statsVisible,
                      color: Colors.white70,
                      onPressed: () {
                        setState(() => _statsVisible = !_statsVisible);
                        _showBars();
                      },
                      icon: const Icon(Icons.query_stats_rounded),
                    ),
                    const SizedBox(width: 4),
                  ],
                ),
              ),
              if (_session.phase == CallPhase.reconnecting) _reconnecting(),
              if (_statsVisible)
                Padding(
                  padding: const EdgeInsets.fromLTRB(12, 8, 12, 0),
                  // What this device receives, the route (direct, NAT or
                  // TURN) and the delay.
                  child: MediaStatsPanel(
                    read: () => _stats.collect(_session.connections.toList()),
                  ),
                ),
            ],
          ),
        ),
      );

  Widget _reconnecting() => Container(
        margin: const EdgeInsets.symmetric(horizontal: 12),
        padding: const EdgeInsets.fromLTRB(16, 2, 6, 2),
        decoration: BoxDecoration(
          color: const Color(0xFF5B4300),
          borderRadius: BorderRadius.circular(UiTokens.radiusCard),
        ),
        child: Row(
          children: [
            Expanded(
              child: Text(context.l10n.callReconnecting,
                  style: const TextStyle(color: Colors.white)),
            ),
            TextButton.icon(
              onPressed: _session.retry,
              icon: const Icon(Icons.refresh_rounded, size: 18),
              label: Text(context.l10n.networkErrorRetry),
            ),
          ],
        ),
      );

  bool get _showsPreview =>
      !_session.ended && (_session.media.cameraOn || _session.media.sharing);

  Widget _preview() {
    final media = _session.media;
    return ClipRRect(
      borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
      child: ColoredBox(
        color: Colors.black,
        child: ValueListenableBuilder(
          valueListenable: media.renderer,
          builder: (context, value, _) {
            final portrait =
                MediaQuery.orientationOf(context) == Orientation.portrait;
            // The shape of the picture: nothing is cut and nothing is empty.
            final ratio = value.width > 0 && value.height > 0
                ? value.aspectRatio.clamp(0.5, 2.0)
                : portrait && !media.sharing
                    ? 0.75
                    : 1.5;
            return SizedBox(
              width: ratio < 1 ? 108 : 148,
              height: (ratio < 1 ? 108 : 148) / ratio,
              child: Stack(
                fit: StackFit.expand,
                children: [
                  RTCVideoView(
                    media.renderer,
                    // Like a mirror, but only the user's own face: a text on
                    // the screen or behind the phone must stay readable.
                    mirror: media.frontCamera && !media.sharing,
                    objectFit:
                        RTCVideoViewObjectFit.RTCVideoViewObjectFitContain,
                  ),
                  if (callOnMobile && media.cameraOn)
                    Align(
                      alignment: Alignment.bottomRight,
                      child: SwitchCameraButton(session: _session),
                    ),
                ],
              ),
            );
          },
        ),
      ),
    );
  }

  Widget _waiting(BuildContext context) => Center(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(16),
          child: CallPerson(
            actor: _session.isGroup
                ? ''
                : _session.remoteActor ?? widget.peerActor,
            name: _session.title,
            builder: (context, name, imageUrl) => Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                CallAvatar(
                  name: name,
                  imageUrl: imageUrl,
                  group: _session.isGroup,
                  ringing: _session.phase == CallPhase.ringing,
                ),
                const SizedBox(height: 14),
                Text(
                  name,
                  textAlign: TextAlign.center,
                  style: const TextStyle(
                      fontSize: UiTokens.textDisplay,
                      fontWeight: FontWeight.w700,
                      color: Colors.white),
                ),
                const SizedBox(height: 6),
                CallStatusText(
                  session: _session,
                  style: const TextStyle(
                      fontSize: UiTokens.textTitle, color: Colors.white70),
                ),
                if (_session.failure != null)
                  Padding(
                    padding: const EdgeInsets.only(top: 10),
                    child: Text(
                      context.l10n.callMicrophoneHint,
                      textAlign: TextAlign.center,
                      style: const TextStyle(
                          color: Colors.white60, fontSize: UiTokens.textLabel),
                    ),
                  ),
              ],
            ),
          ),
        ),
      );
}

/// Moves a bar out of the screen, where it cannot be touched.
class _SlidingBar extends StatelessWidget {
  const _SlidingBar(
      {required this.hidden, required this.away, required this.child});

  final bool hidden;
  final Offset away;
  final Widget child;

  @override
  Widget build(BuildContext context) => ExcludeFocus(
        excluding: hidden,
        child: IgnorePointer(
          ignoring: hidden,
          child: AnimatedSlide(
            offset: hidden ? away : Offset.zero,
            duration: const Duration(milliseconds: 220),
            curve: Curves.easeOutCubic,
            child: child,
          ),
        ),
      );
}

class _ConferenceBadge extends StatelessWidget {
  const _ConferenceBadge();

  @override
  Widget build(BuildContext context) => Padding(
        padding: EdgeInsets.zero,
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            const Icon(Icons.hub_rounded, size: 12, color: Colors.amberAccent),
            const SizedBox(width: 4),
            Flexible(
              child: Text(
                context.l10n.conferenceBadge,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(
                    fontSize: UiTokens.textCaption, color: Colors.amberAccent),
              ),
            ),
          ],
        ),
      );
}
