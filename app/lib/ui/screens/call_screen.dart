/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/call/call_session.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../widgets/call/call_controls.dart';
import '../widgets/call/call_labels.dart';
import '../widgets/call/call_tile.dart';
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
        conferenceRoomId = null;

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

  static final ValueNotifier<bool> _visible = ValueNotifier(false);

  /// True while the call screen is open.
  static ValueListenable<bool> get visible => _visible;

  /// Opens [call], or the call that is already running: there is one at a time.
  static Future<void> open(BuildContext context, CallScreen call) {
    final running = CallSession.current.value;
    if (running != null && _visible.value) return Future.value();
    return Navigator.of(context, rootNavigator: true).push(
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
      // A banner already on the screen would cover the call controls.
      ScaffoldMessenger.of(context).hideCurrentSnackBar();
    });
    // Not in the middle of a build: the call bar listens too.
    if (widget.session == null) scheduleMicrotask(_session.start);
    if (_session.ended) _onChanged();
  }

  @override
  void dispose() {
    _closing?.cancel();
    _session.removeListener(_onChanged);
    if (!_minimized) scheduleMicrotask(_session.hangUp);
    WidgetsBinding.instance
        .addPostFrameCallback((_) => CallScreen._visible.value = false);
    super.dispose();
  }

  void _onChanged() {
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
        onPopInvokedWithResult: (didPop, _) => _minimized = didPop,
        child: Theme(
          data: ThemeData(
            brightness: Brightness.dark,
            colorScheme: ColorScheme.fromSeed(
              seedColor: Theme.of(context).colorScheme.primary,
              brightness: Brightness.dark,
            ),
          ),
          child: ListenableBuilder(
            listenable: _session,
            builder: (context, _) => _screen(context),
          ),
        ),
      );

  Widget _screen(BuildContext context) => Scaffold(
        backgroundColor: const Color(UiTokens.darkBg),
        appBar: AppBar(
          backgroundColor: const Color(UiTokens.darkBg),
          title: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(_session.title,
                  maxLines: 1, overflow: TextOverflow.ellipsis),
              CallStatusText(
                session: _session,
                style: const TextStyle(fontSize: 12, color: Colors.white70),
              ),
              if (_session.isConference) const _ConferenceBadge(),
            ],
          ),
          actions: [
            IconButton(
              tooltip: context.l10n.statsTitle,
              isSelected: _statsVisible,
              onPressed: () => setState(() => _statsVisible = !_statsVisible),
              icon: const Icon(Icons.query_stats_rounded),
            ),
          ],
        ),
        body: Column(
          children: [
            if (_statsVisible)
              Padding(
                padding: const EdgeInsets.fromLTRB(12, 8, 12, 0),
                child: Align(
                  alignment: Alignment.centerLeft,
                  // What this device receives, the route (direct, NAT or
                  // TURN) and the delay.
                  child: MediaStatsPanel(
                    read: () => _stats.collect(_session.connections.toList()),
                  ),
                ),
              ),
            if (_session.phase == CallPhase.reconnecting) _reconnecting(),
            Expanded(
              child: Padding(
                padding: const EdgeInsets.all(12),
                child: Stack(
                  fit: StackFit.expand,
                  children: [
                    if (_session.alone)
                      _waiting(context)
                    else
                      CallStage(people: _session.participants),
                    if (_showsPreview)
                      Positioned(right: 8, bottom: 8, child: _preview()),
                  ],
                ),
              ),
            ),
            if (!_session.ended)
              SafeArea(top: false, child: CallControls(session: _session)),
          ],
        ),
      );

  Widget _reconnecting() => MaterialBanner(
        backgroundColor: const Color(0xFF5B4300),
        dividerColor: Colors.transparent,
        content: Text(context.l10n.callReconnecting,
            style: const TextStyle(color: Colors.white)),
        actions: [
          TextButton.icon(
            onPressed: _session.retry,
            icon: const Icon(Icons.refresh_rounded, size: 18),
            label: Text(context.l10n.networkErrorRetry),
          ),
        ],
      );

  bool get _showsPreview =>
      !_session.ended && (_session.media.cameraOn || _session.media.sharing);

  Widget _preview() {
    final media = _session.media;
    return ClipRRect(
      borderRadius: BorderRadius.circular(12),
      child: ColoredBox(
        color: Colors.black,
        child: SizedBox(
          width: 110,
          height: media.sharing || !_portrait ? 74 : 146,
          child: RTCVideoView(
            media.renderer,
            // Like a mirror, but only the user's own face: a text on the
            // screen or behind the phone must stay readable.
            mirror: media.frontCamera && !media.sharing,
            objectFit: RTCVideoViewObjectFit.RTCVideoViewObjectFitContain,
          ),
        ),
      ),
    );
  }

  bool get _portrait =>
      MediaQuery.orientationOf(context) == Orientation.portrait;

  Widget _waiting(BuildContext context) {
    final accent = Theme.of(context).colorScheme.primary;
    return Center(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          CircleAvatar(
            radius: 46,
            backgroundColor: accent.withAlpha(35),
            child: Icon(
              _session.mediaType == 'video'
                  ? Icons.videocam_rounded
                  : Icons.call_rounded,
              color: accent,
              size: 34,
            ),
          ),
          const SizedBox(height: 12),
          CallStatusText(
            session: _session,
            style: const TextStyle(color: Colors.white70),
          ),
          if (_session.failure != null)
            Padding(
              padding: const EdgeInsets.only(top: 8),
              child: Text(
                context.l10n.callMicrophoneHint,
                textAlign: TextAlign.center,
                style: const TextStyle(color: Colors.white54, fontSize: 12),
              ),
            ),
        ],
      ),
    );
  }
}

class _ConferenceBadge extends StatelessWidget {
  const _ConferenceBadge();

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.only(top: 2),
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
                style: const TextStyle(fontSize: 10, color: Colors.amberAccent),
              ),
            ),
          ],
        ),
      );
}
