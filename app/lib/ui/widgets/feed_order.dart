/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:intl/intl.dart';
import 'package:material_ui/material_ui.dart';

import '../../l10n/gen/app_localizations.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/ui_prefs.dart';
import '../utils/app_sheet.dart';

extension FeedOrderText on FeedOrder {
  IconData get icon => switch (this) {
        FeedOrder.highlights => Icons.local_fire_department_outlined,
        FeedOrder.recent => Icons.schedule_rounded,
      };

  String label(AppLocalizations l) => switch (this) {
        FeedOrder.highlights => l.feedOrderHighlights,
        FeedOrder.recent => l.feedOrderRecent,
      };

  String hint(AppLocalizations l) => switch (this) {
        FeedOrder.highlights => l.feedOrderHighlightsHint,
        FeedOrder.recent => l.feedOrderRecentHint,
      };
}

/// The two orders, one under the other: neither is hidden or pushed.
class FeedOrderTiles extends StatelessWidget {
  const FeedOrderTiles({super.key, required this.value, required this.onPick});

  final FeedOrder value;
  final ValueChanged<FeedOrder> onPick;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        for (final order in FeedOrder.values)
          ListTile(
            selected: order == value,
            leading: Icon(order.icon),
            title: Text(
              order.label(l),
              style: const TextStyle(fontWeight: FontWeight.w600),
            ),
            subtitle: Text(order.hint(l)),
            trailing: order == value ? const Icon(Icons.check_rounded) : null,
            onTap: () => onPick(order),
          ),
      ],
    );
  }
}

/// Asks in which order to show the posts.
Future<FeedOrder?> showFeedOrder(BuildContext context, FeedOrder value) =>
    showAppSheet<FeedOrder>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (context) => SingleChildScrollView(
        child: FeedOrderTiles(
          value: value,
          onPick: (order) => Navigator.of(context).pop(order),
        ),
      ),
    );

/// Whether the core said why [activity] is in its place.
bool hasRankReasons(Map<String, dynamic>? activity) =>
    activity?['fedi3Rank'] is Map;

/// Says which reasons moved a post up or down, and by how many hours.
Future<void> showRankReasons(
    BuildContext context, Map<String, dynamic> activity) {
  final rank = activity['fedi3Rank'];
  if (rank is! Map) return Future.value();
  final l = context.l10n;
  final number =
      NumberFormat('+0.#;-0.#', Localizations.localeOf(context).toString());
  double hours(String key) => (rank[key] as num?)?.toDouble() ?? 0;
  final reasons = [
    (Icons.person_add_alt_rounded, l.rankFollowed, hours('followed')),
    (
      Icons.local_fire_department_outlined,
      l.rankPopularity,
      hours('popularity')
    ),
    (Icons.reply_rounded, l.rankReply, hours('reply')),
    (Icons.dynamic_feed_rounded, l.rankBurst, hours('burst')),
  ].where((reason) => reason.$3.abs() >= 0.05);
  return showAppSheet<void>(
    context: context,
    showDragHandle: true,
    isScrollControlled: true,
    builder: (context) {
      final scheme = Theme.of(context).colorScheme;
      final text = Theme.of(context).textTheme;
      return SingleChildScrollView(
        padding: const EdgeInsets.only(bottom: 16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          mainAxisSize: MainAxisSize.min,
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(20, 0, 20, 8),
              child: Text(
                l.rankWhy,
                style: text.titleMedium?.copyWith(fontWeight: FontWeight.w800),
              ),
            ),
            ListTile(
              leading: const Icon(Icons.schedule_rounded),
              title: Text(l.rankTime),
            ),
            if (rank['trial'] == true)
              ListTile(
                leading: const Icon(Icons.casino_outlined),
                title: Text(l.rankTrial),
              ),
            for (final (icon, label, value) in reasons)
              ListTile(
                leading: Icon(icon),
                title: Text(label),
                trailing: Text(
                  l.rankHours(number.format(value)),
                  style: text.titleSmall?.copyWith(
                    color: value > 0 ? scheme.primary : scheme.onSurfaceVariant,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ),
            Padding(
              padding: const EdgeInsets.fromLTRB(20, 8, 20, 0),
              child: Text(
                l.rankPrivacy,
                style: text.bodySmall?.copyWith(color: scheme.onSurfaceVariant),
              ),
            ),
          ],
        ),
      );
    },
  );
}
