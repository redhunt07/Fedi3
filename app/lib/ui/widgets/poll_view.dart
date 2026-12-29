/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/poll.dart';
import '../theme/ui_tokens.dart';

/// The poll of a post: the options to choose from, then the results.
///
/// The results show after a vote, when the poll has ended, on the polls of the
/// account itself and when the reader asks for them. A vote cannot be changed,
/// so it is sent with a button and never by the tap on an option.
class PollView extends StatefulWidget {
  const PollView({
    super.key,
    required this.noteId,
    required this.poll,
    required this.own,
    required this.api,
  });

  final String noteId;
  final Poll poll;

  /// The account wrote the poll: it reads the results and does not vote.
  final bool own;

  /// Null when the core is not running: the poll can only be read.
  final CoreApi? api;

  @override
  State<PollView> createState() => _PollViewState();
}

class _PollViewState extends State<PollView> {
  final _chosen = <String>{};
  bool _peek = false;
  bool _busy = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    PollUpdates.changes.addListener(_changed);
  }

  @override
  void dispose() {
    PollUpdates.changes.removeListener(_changed);
    super.dispose();
  }

  void _changed() {
    if (mounted) setState(() {});
  }

  Poll get _poll => PollUpdates.latest(widget.noteId, widget.poll);

  bool get _canVote =>
      !widget.own && !_poll.voted && !_poll.ended && widget.api != null;

  Future<void> _run(Future<Poll?> Function(CoreApi api) action,
      String Function() failure) async {
    final api = widget.api;
    if (api == null || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final poll = await action(api);
      if (poll != null) PollUpdates.set(widget.noteId, poll);
      if (mounted) setState(() => _peek = false);
    } on CoreApiException {
      if (mounted) setState(() => _error = failure());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  void _vote() {
    final l10n = context.l10n;
    _run((api) => api.votePoll(widget.noteId, _chosen.toList()),
        () => l10n.pollVoteFailed);
  }

  void _refresh() {
    final l10n = context.l10n;
    _run((api) => api.refreshPoll(widget.noteId), () => l10n.pollRefreshFailed);
  }

  void _toggle(String name) => setState(() {
        if (_poll.multiple) {
          _chosen.contains(name) ? _chosen.remove(name) : _chosen.add(name);
        } else {
          _chosen
            ..clear()
            ..add(name);
        }
      });

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final poll = _poll;
    final voting = _canVote && !_peek;
    final most = poll.options.fold(0, (m, o) => o.votes > m ? o.votes : m);
    final meta =
        TextStyle(fontSize: UiTokens.textMeta, color: scheme.onSurfaceVariant);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final option in poll.options)
          Padding(
            padding: const EdgeInsets.only(bottom: 6),
            child: voting
                ? _Choice(
                    label: option.name,
                    multiple: poll.multiple,
                    selected: _chosen.contains(option.name),
                    onTap: _busy ? null : () => _toggle(option.name),
                  )
                : _Result(
                    label: option.name,
                    share: poll.share(option),
                    mine: poll.ownVotes.contains(option.name),
                    leading: most > 0 && option.votes == most,
                  ),
          ),
        if (voting && poll.multiple)
          Padding(
            padding: const EdgeInsets.only(bottom: 4),
            child: Text(l10n.pollMultipleHint, style: meta),
          ),
        Row(
          children: [
            Expanded(
              child: Text(
                [
                  l10n.pollVotes(poll.participants),
                  // Also for who cannot vote: the author, or after the end.
                  if (poll.multiple) l10n.pollMultiple,
                  _ending(context, poll),
                ].join(' · '),
                style: meta,
              ),
            ),
            if (_busy)
              const Padding(
                padding: EdgeInsets.symmetric(horizontal: 12),
                child: SizedBox(
                    width: 16,
                    height: 16,
                    child: CircularProgressIndicator(strokeWidth: 2)),
              )
            else if (voting) ...[
              TextButton(
                onPressed: () => setState(() => _peek = true),
                child: Text(l10n.pollShowResults),
              ),
              const SizedBox(width: 4),
              FilledButton(
                onPressed: _chosen.isEmpty ? null : _vote,
                style: FilledButton.styleFrom(
                    minimumSize: const Size(0, 36),
                    padding: const EdgeInsets.symmetric(horizontal: 18)),
                child: Text(l10n.pollVote),
              ),
            ] else ...[
              if (_canVote)
                TextButton(
                  onPressed: () => setState(() => _peek = false),
                  child: Text(l10n.pollBackToVote),
                ),
              if (!widget.own && widget.api != null)
                IconButton(
                  tooltip: l10n.pollRefresh,
                  visualDensity: VisualDensity.compact,
                  color: scheme.onSurfaceVariant,
                  onPressed: _refresh,
                  icon: const Icon(Icons.refresh_rounded, size: 20),
                ),
            ],
          ],
        ),
        if (_error case final error?)
          Padding(
            padding: const EdgeInsets.only(top: 2),
            child: Text(error,
                style: TextStyle(
                    fontSize: UiTokens.textCaption, color: scheme.error)),
          ),
      ],
    );
  }

  static String _ending(BuildContext context, Poll poll) {
    final l10n = context.l10n;
    final end = poll.endsAt;
    if (poll.ended) return l10n.pollEnded;
    if (end == null) return l10n.pollOpen;
    final left = end.difference(DateTime.now());
    if (left.inDays >= 1) return l10n.pollEndsInDays(left.inDays);
    if (left.inHours >= 1) return l10n.pollEndsInHours(left.inHours);
    return l10n.pollEndsInMinutes(left.inMinutes < 1 ? 1 : left.inMinutes);
  }
}

/// An option to choose.
class _Choice extends StatelessWidget {
  const _Choice({
    required this.label,
    required this.multiple,
    required this.selected,
    required this.onTap,
  });

  final String label;
  final bool multiple;
  final bool selected;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final radius = BorderRadius.circular(UiTokens.radiusInput);
    final icon = multiple
        ? (selected
            ? Icons.check_box_rounded
            : Icons.check_box_outline_blank_rounded)
        : (selected
            ? Icons.radio_button_checked_rounded
            : Icons.radio_button_unchecked_rounded);
    return Semantics(
      button: true,
      selected: selected,
      child: Material(
        color: selected ? scheme.primary.withAlpha(26) : Colors.transparent,
        shape: RoundedRectangleBorder(
          borderRadius: radius,
          side: BorderSide(
              color: selected ? scheme.primary : scheme.outlineVariant,
              width: selected ? 1.4 : 1),
        ),
        child: InkWell(
          borderRadius: radius,
          onTap: onTap,
          child: ConstrainedBox(
            constraints: const BoxConstraints(minHeight: 44),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
              child: Row(
                children: [
                  Icon(icon,
                      size: 20,
                      color:
                          selected ? scheme.primary : scheme.onSurfaceVariant),
                  const SizedBox(width: 10),
                  Expanded(
                    child: Text(label,
                        style: const TextStyle(fontSize: UiTokens.textBody)),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// An option with its share of the votes.
class _Result extends StatelessWidget {
  const _Result({
    required this.label,
    required this.share,
    required this.mine,
    required this.leading,
  });

  final String label;
  final double share;
  final bool mine;
  final bool leading;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final percent = (share * 100).round();
    final weight = leading ? FontWeight.w700 : FontWeight.w400;
    return Semantics(
      label:
          [label, '$percent%', if (mine) context.l10n.pollYourVote].join(', '),
      excludeSemantics: true,
      child: ClipRRect(
        borderRadius: BorderRadius.circular(UiTokens.radiusInput),
        child: Stack(
          children: [
            Positioned.fill(
              child: ColoredBox(
                  color: scheme.surfaceContainerHighest.withAlpha(150)),
            ),
            Positioned.fill(
              child: TweenAnimationBuilder<double>(
                tween: Tween(begin: 0, end: share),
                duration: UiTokens.motionSlow,
                curve: Curves.easeOutCubic,
                builder: (context, value, _) => FractionallySizedBox(
                  alignment: AlignmentDirectional.centerStart,
                  widthFactor: value,
                  child: ColoredBox(
                    color: scheme.primary.withAlpha(mine || leading ? 70 : 38),
                  ),
                ),
              ),
            ),
            ConstrainedBox(
              constraints: const BoxConstraints(minHeight: 44),
              child: Padding(
                padding:
                    const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                child: Row(
                  children: [
                    Expanded(
                      child: Text(label,
                          style: TextStyle(
                              fontSize: UiTokens.textBody, fontWeight: weight)),
                    ),
                    if (mine) ...[
                      const SizedBox(width: 8),
                      Icon(Icons.check_circle_rounded,
                          size: 18, color: scheme.primary),
                    ],
                    const SizedBox(width: 10),
                    Text('$percent%',
                        style: TextStyle(
                            fontSize: UiTokens.textBody, fontWeight: weight)),
                  ],
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
