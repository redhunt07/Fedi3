/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/gen/app_localizations.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/ui_prefs.dart';
import '../utils/app_sheet.dart';
import 'feed_order.dart';

/// Where the posts of the home feed come from. Each source is a feed the core
/// already pages on its own, so choosing one never hides posts that are only
/// further down.
enum FeedSource {
  all('unified', Icons.all_inclusive_rounded),
  following('home', Icons.people_alt_outlined),
  discover('discover', Icons.explore_outlined),
  fedi3('dht', Icons.hub_outlined),
  fediverse('federated', Icons.public_rounded);

  const FeedSource(this.timeline, this.icon);

  /// Name of the core timeline (`/_fedi3/timeline/<name>`).
  final String timeline;
  final IconData icon;

  String label(AppLocalizations l) => switch (this) {
        all => l.feedSourceAll,
        following => l.feedSourceFollowing,
        discover => l.feedSourceDiscover,
        fedi3 => l.feedSourceFedi3,
        fediverse => l.feedSourceFediverse,
      };

  String hint(AppLocalizations l) => switch (this) {
        all => l.feedSourceAllHint,
        following => l.feedSourceFollowingHint,
        discover => l.feedSourceDiscoverHint,
        fedi3 => l.feedSourceFedi3Hint,
        fediverse => l.feedSourceFediverseHint,
      };
}

/// Kind of post kept by the feed; more than one narrows it further.
enum FeedContent {
  media(Icons.photo_outlined),
  replies(Icons.reply_rounded),
  boosts(Icons.repeat_rounded),
  mentions(Icons.alternate_email_rounded);

  const FeedContent(this.icon);

  final IconData icon;

  String label(AppLocalizations l) => switch (this) {
        media => l.timelineFilterMedia,
        replies => l.timelineFilterReply,
        boosts => l.timelineFilterBoost,
        mentions => l.timelineFilterMention,
      };
}

@immutable
class FeedFilters {
  const FeedFilters({this.source = FeedSource.all, this.content = const {}});

  final FeedSource source;
  final Set<FeedContent> content;

  bool get isActive => source != FeedSource.all || content.isNotEmpty;

  FeedFilters withSource(FeedSource value) =>
      FeedFilters(source: value, content: content);

  FeedFilters toggle(FeedContent value) => FeedFilters(
        source: source,
        content: content.contains(value)
            ? content.difference({value})
            : content.union({value}),
      );
}

/// Opens the filter menu of the feed. Choosing a source closes it, like
/// switching timeline; the content filters can be combined before closing.
Future<void> showFeedFilters(
  BuildContext context, {
  required ValueNotifier<FeedFilters> filters,
  required FeedOrder order,
  required ValueChanged<FeedOrder> onOrder,
  required VoidCallback? onSync,
  required VoidCallback onFeeds,
}) {
  return showAppSheet<void>(
    context: context,
    showDragHandle: true,
    isScrollControlled: true,
    builder: (context) => ValueListenableBuilder<FeedFilters>(
      valueListenable: filters,
      builder: (context, value, _) {
        final l = context.l10n;
        final scheme = Theme.of(context).colorScheme;
        final text = Theme.of(context).textTheme;
        Widget section(String title) => Padding(
              padding: const EdgeInsets.fromLTRB(20, 12, 20, 4),
              child: Text(
                title,
                style: text.labelLarge?.copyWith(
                  color: scheme.onSurfaceVariant,
                  fontWeight: FontWeight.w700,
                ),
              ),
            );
        return SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(20, 0, 12, 0),
                child: Row(
                  children: [
                    Expanded(
                      child: Text(
                        l.timelineFiltersTitle,
                        style: text.titleMedium
                            ?.copyWith(fontWeight: FontWeight.w800),
                      ),
                    ),
                    TextButton(
                      onPressed: value.isActive
                          ? () => filters.value = const FeedFilters()
                          : null,
                      child: Text(l.feedFiltersReset),
                    ),
                  ],
                ),
              ),
              section(l.feedOrder),
              Padding(
                padding: const EdgeInsets.fromLTRB(20, 4, 20, 4),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    SegmentedButton<FeedOrder>(
                      showSelectedIcon: false,
                      segments: [
                        for (final value in FeedOrder.values)
                          ButtonSegment(
                            value: value,
                            icon: Icon(value.icon),
                            label: Text(value.label(l)),
                          ),
                      ],
                      selected: {order},
                      onSelectionChanged: (picked) {
                        Navigator.of(context).pop();
                        onOrder(picked.first);
                      },
                    ),
                    const SizedBox(height: 8),
                    Text(
                      order.hint(l),
                      style: text.bodySmall
                          ?.copyWith(color: scheme.onSurfaceVariant),
                    ),
                  ],
                ),
              ),
              section(l.feedFiltersSource),
              for (final source in FeedSource.values)
                ListTile(
                  selected: source == value.source,
                  leading: Icon(source.icon),
                  title: Text(
                    source.label(l),
                    style: const TextStyle(fontWeight: FontWeight.w600),
                  ),
                  subtitle: Text(source.hint(l)),
                  trailing: source == value.source
                      ? const Icon(Icons.check_rounded)
                      : null,
                  onTap: () {
                    filters.value = value.withSource(source);
                    Navigator.of(context).pop();
                  },
                ),
              section(l.feedFiltersContent),
              Padding(
                padding: const EdgeInsets.fromLTRB(20, 4, 20, 8),
                child: Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: [
                    for (final content in FeedContent.values)
                      FilterChip(
                        avatar: Icon(content.icon, size: 18),
                        showCheckmark: false,
                        label: Text(content.label(l)),
                        selected: value.content.contains(content),
                        onSelected: (_) =>
                            filters.value = value.toggle(content),
                      ),
                  ],
                ),
              ),
              const Divider(height: 1),
              ListTile(
                leading: const Icon(Icons.tag_rounded),
                title: Text(l.feedsTitle),
                subtitle: Text(l.feedsManage),
                trailing: const Icon(Icons.chevron_right_rounded),
                onTap: () {
                  Navigator.of(context).pop();
                  onFeeds();
                },
              ),
              ListTile(
                enabled: onSync != null,
                leading: const Icon(Icons.sync_rounded),
                title: Text(l.timelineRefreshTitle),
                subtitle: Text(l.timelineRefreshHint),
                onTap: () {
                  Navigator.of(context).pop();
                  onSync?.call();
                },
              ),
            ],
          ),
        );
      },
    ),
  );
}

/// The filters in use, above the posts, each with the button that removes it.
class ActiveFeedFilters extends StatelessWidget {
  const ActiveFeedFilters({super.key, required this.filters});

  final ValueNotifier<FeedFilters> filters;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final value = filters.value;
    if (!value.isActive) return const SizedBox.shrink();
    Widget chip(IconData icon, String label, FeedFilters without) => InputChip(
          avatar: Icon(icon, size: 18),
          label: Text(label),
          deleteButtonTooltipMessage: l.feedFiltersRemove,
          onDeleted: () => filters.value = without,
        );
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 4, 16, 8),
      child: Wrap(
        spacing: 8,
        runSpacing: 8,
        children: [
          if (value.source != FeedSource.all)
            chip(value.source.icon, value.source.label(l),
                value.withSource(FeedSource.all)),
          for (final content in value.content)
            chip(content.icon, content.label(l), value.toggle(content)),
        ],
      ),
    );
  }
}
