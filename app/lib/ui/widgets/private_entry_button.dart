/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../services/core_event_stream.dart';
import '../../state/app_state.dart';
import '../screens/private_screen.dart';

/// Opens the posts for friends and the private communities, and counts the
/// ones that arrived since they were last opened.
class PrivateEntryButton extends StatefulWidget {
  const PrivateEntryButton({super.key, required this.appState});

  final AppState appState;

  @override
  State<PrivateEntryButton> createState() => _PrivateEntryButtonState();
}

class _PrivateEntryButtonState extends State<PrivateEntryButton> {
  StreamSubscription<CoreEvent>? _stream;
  Timer? _debounce;
  int _unread = 0;

  @override
  void initState() {
    super.initState();
    _count();
    final cfg = widget.appState.config;
    if (cfg != null) {
      _stream = CoreEventStream(config: cfg)
          .stream(kind: 'chat', reconnect: true)
          .listen((event) {
        if (event.activityType != 'post') return;
        _debounce?.cancel();
        _debounce = Timer(const Duration(milliseconds: 400), _count);
      }, onError: (_) {});
    }
  }

  @override
  void dispose() {
    _debounce?.cancel();
    _stream?.cancel();
    super.dispose();
  }

  Future<void> _count() async {
    final cfg = widget.appState.config;
    if (cfg == null || !widget.appState.isRunning) return;
    try {
      final unread = await CoreApi(config: cfg).fetchPrivateUnread();
      if (mounted && unread != _unread) setState(() => _unread = unread);
    } catch (_) {
      // The count stays as it was until the next post.
    }
  }

  Future<void> _open() async {
    setState(() => _unread = 0);
    await Navigator.of(context).push(MaterialPageRoute<void>(
        builder: (_) => PrivateScreen(appState: widget.appState)));
    await _count();
  }

  @override
  Widget build(BuildContext context) {
    return IconButton(
      tooltip: context.l10n.privateTooltip,
      onPressed: _open,
      icon: Badge(
        isLabelVisible: _unread > 0,
        label: Text(_unread > 99 ? '99+' : '$_unread'),
        child: const Icon(Icons.lock_outline_rounded, size: 26),
      ),
    );
  }
}
