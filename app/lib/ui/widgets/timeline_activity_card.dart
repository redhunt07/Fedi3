/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/note_models.dart';
import '../../state/app_state.dart';
import '../../state/moderation_store.dart';
import 'note_card.dart';
import '../theme/ui_tokens.dart';

class TimelineActivityCard extends StatefulWidget {
  const TimelineActivityCard({
    super.key,
    required this.appState,
    required this.activity,
    this.showHidden = false,
  });

  final AppState appState;
  final Map<String, dynamic> activity;

  /// Show the posts of a muted or blocked account: its own profile does.
  final bool showHidden;

  @override
  State<TimelineActivityCard> createState() => _TimelineActivityCardState();
}

class _TimelineActivityCardState extends State<TimelineActivityCard> {
  Map<String, dynamic>? _activity;
  bool _hydrating = false;

  @override
  void initState() {
    super.initState();
    _activity = widget.activity;
    _hydrateIfNeeded();
  }

  @override
  void didUpdateWidget(covariant TimelineActivityCard oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.activity != widget.activity) {
      _activity = widget.activity;
      _hydrateIfNeeded();
    }
  }

  Future<void> _hydrateIfNeeded() async {
    final a = _activity;
    if (a == null) return;
    final obj = a['object'];
    if (obj is! String) return;
    final url = obj.trim();
    if (url.isEmpty) return;

    setState(() => _hydrating = true);
    try {
      final api = CoreApi(config: widget.appState.config!);
      final cached = await api.fetchCachedObject(url);
      if (!mounted) return;
      if (cached == null) return;
      setState(() {
        _activity = {...a, 'object': cached};
      });
    } catch (_) {
      // best-effort
    } finally {
      if (mounted) setState(() => _hydrating = false);
    }
  }

  @override
  Widget build(BuildContext context) => widget.showHidden
      ? _card(context)
      : ListenableBuilder(
          listenable: ModerationStore.instance,
          builder: (context, _) =>
              _hidden ? const SizedBox.shrink() : _card(context),
        );

  bool get _hidden {
    final a = _activity ?? widget.activity;
    final store = ModerationStore.instance;
    final object = a['object'];
    final author = object is Map ? postAuthor(object['attributedTo']) : null;
    if ([a['actor'], author].whereType<String>().any(store.hides)) return true;
    // A muted word never hides the user's own posts.
    return object is Map && author != _me && store.hidesPost(object);
  }

  String get _me {
    final config = widget.appState.config;
    if (config == null) return '';
    final base = config.publicBaseUrl.trim().replaceAll(RegExp(r'/$'), '');
    return '$base/users/${config.username.trim()}';
  }

  Widget _card(BuildContext context) {
    final a = _activity ?? widget.activity;
    final item = TimelineItem.tryFromActivity(a);

    // Stories, reels and live announcements have their own places; an empty live announcement otherwise rendered as an unsupported item.
    final note = item?.note;
    if (note?.isVisual ?? false) {
      return const SizedBox.shrink();
    }

    // A boost whose post did not arrive, or cannot be read, has nothing to show but addresses.
    if (item == null && a['type'] == 'Announce' && a['object'] is String) {
      return const SizedBox.shrink();
    }

    if (item == null) {
      final type = (a['type'] as String?)?.trim() ?? '';
      final actor = (a['actor'] as String?)?.trim() ?? '';
      final obj = a['object'];
      final objType =
          (obj is Map) ? (obj['type'] as String?)?.trim() ?? '' : '';
      var objId = '';
      if (obj is String) {
        objId = obj.trim();
      } else if (obj is Map) {
        objId = (obj['id'] as String?)?.trim() ??
            (obj['url'] as String?)?.trim() ??
            '';
      }
      return Card(
        child: Padding(
          padding: const EdgeInsets.all(12),
          child: Row(
            children: [
              if (_hydrating)
                const SizedBox(
                    width: 18,
                    height: 18,
                    child: CircularProgressIndicator(strokeWidth: 2)),
              if (_hydrating) const SizedBox(width: 10),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      type.isNotEmpty ? type : context.l10n.activityUnsupported,
                      style: const TextStyle(fontWeight: FontWeight.w700),
                    ),
                    if (objType.isNotEmpty)
                      Text(objType,
                          style:
                              const TextStyle(fontSize: UiTokens.textCaption)),
                    if (actor.isNotEmpty)
                      Text(actor,
                          style:
                              const TextStyle(fontSize: UiTokens.textCaption)),
                    if (objId.isNotEmpty)
                      Text(objId,
                          style:
                              const TextStyle(fontSize: UiTokens.textCaption)),
                    Align(
                      alignment: Alignment.centerLeft,
                      child: TextButton(
                        onPressed: () {
                          final raw =
                              const JsonEncoder.withIndent('  ').convert(a);
                          showDialog<void>(
                            context: context,
                            builder: (context) => AlertDialog(
                              title: Text(context.l10n.activityViewRaw),
                              content: SizedBox(
                                width: 520,
                                child: SingleChildScrollView(
                                    child: SelectableText(raw)),
                              ),
                            ),
                          );
                        },
                        child: Text(context.l10n.activityViewRaw),
                      ),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      );
    }

    return RepaintBoundary(
      child: NoteCard(
        appState: widget.appState,
        item: item,
        showRawFallback: true,
        rawActivity: a,
      ),
    );
  }
}
