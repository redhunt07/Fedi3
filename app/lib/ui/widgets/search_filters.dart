/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/gen/app_localizations.dart';
import '../../l10n/l10n_ext.dart';
import '../utils/app_sheet.dart';

/// Where a search looks. The network is this device plus the relay of the
/// account, which exchanges the public posts with the other relays.
enum SearchScope {
  network('all', Icons.hub_outlined),
  device('local', Icons.smartphone_rounded);

  const SearchScope(this.source, this.icon);

  /// Value of the `source` parameter of the core.
  final String source;
  final IconData icon;

  String label(AppLocalizations l) => switch (this) {
        network => l.searchScopeNetwork,
        device => l.searchScopeDevice,
      };

  String hint(AppLocalizations l) => switch (this) {
        network => l.searchScopeNetworkHint,
        device => l.searchScopeDeviceHint,
      };
}

/// What a post found must carry.
enum SearchContent {
  media('media', Icons.photo_outlined),
  links('link', Icons.link_rounded),
  polls('poll', Icons.poll_outlined);

  const SearchContent(this.has, this.icon);

  /// Value of the `has:` filter of the core.
  final String has;
  final IconData icon;

  String label(AppLocalizations l) => switch (this) {
        media => l.searchContentMedia,
        links => l.searchContentLinks,
        polls => l.searchContentPolls,
      };
}

/// How far back a search goes.
enum SearchPeriod {
  any(null),
  day(Duration(days: 1)),
  week(Duration(days: 7)),
  month(Duration(days: 30)),
  year(Duration(days: 365));

  const SearchPeriod(this.length);

  final Duration? length;

  String label(AppLocalizations l) => switch (this) {
        any => l.searchPeriodAny,
        day => l.searchPeriodDay,
        week => l.searchPeriodWeek,
        month => l.searchPeriodMonth,
        year => l.searchPeriodYear,
      };
}

@immutable
class SearchFilters {
  const SearchFilters({
    this.scope = SearchScope.network,
    this.from = '',
    this.content = const {},
    this.period = SearchPeriod.any,
  });

  final SearchScope scope;

  /// Account whose posts are searched: `name` or `name@server`, without `@`.
  final String from;
  final Set<SearchContent> content;
  final SearchPeriod period;

  bool get isActive =>
      scope != SearchScope.network ||
      from.isNotEmpty ||
      content.isNotEmpty ||
      period != SearchPeriod.any;

  SearchFilters copyWith({
    SearchScope? scope,
    String? from,
    Set<SearchContent>? content,
    SearchPeriod? period,
  }) =>
      SearchFilters(
        scope: scope ?? this.scope,
        from: from ?? this.from,
        content: content ?? this.content,
        period: period ?? this.period,
      );

  SearchFilters toggle(SearchContent value) => copyWith(
        content: content.contains(value)
            ? content.difference({value})
            : content.union({value}),
      );

  /// The account as the core reads it: a name with nothing that would start
  /// another filter.
  static String cleanFrom(String typed) => typed
      .trim()
      .replaceAll(RegExp(r'\s+'), '')
      .replaceFirst(RegExp('^@+'), '');

  /// The filters in the words of the search, as a person could type them.
  String operators(DateTime now) {
    final start =
        period.length == null ? null : now.toUtc().subtract(period.length!);
    String two(int n) => n.toString().padLeft(2, '0');
    return [
      if (from.isNotEmpty) 'from:$from',
      for (final kind in SearchContent.values)
        if (content.contains(kind)) 'has:${kind.has}',
      if (start != null)
        'after:${start.year}-${two(start.month)}-${two(start.day)}',
    ].join(' ');
  }
}

/// Opens the filters of the search. They apply as they are chosen.
Future<void> showSearchFilters(
  BuildContext context, {
  required ValueNotifier<SearchFilters> filters,
}) {
  return showAppSheet<void>(
    context: context,
    showDragHandle: true,
    isScrollControlled: true,
    builder: (context) => _SearchFiltersSheet(filters: filters),
  );
}

class _SearchFiltersSheet extends StatefulWidget {
  const _SearchFiltersSheet({required this.filters});

  final ValueNotifier<SearchFilters> filters;

  @override
  State<_SearchFiltersSheet> createState() => _SearchFiltersSheetState();
}

class _SearchFiltersSheetState extends State<_SearchFiltersSheet> {
  late final _from = TextEditingController(text: widget.filters.value.from);

  @override
  void dispose() {
    _from.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final filters = widget.filters;
    return ValueListenableBuilder<SearchFilters>(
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
          padding:
              EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(context).bottom),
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
                          ? () {
                              _from.clear();
                              filters.value = const SearchFilters();
                            }
                          : null,
                      child: Text(l.feedFiltersReset),
                    ),
                  ],
                ),
              ),
              section(l.searchSourceTitle),
              for (final scope in SearchScope.values)
                ListTile(
                  selected: scope == value.scope,
                  leading: Icon(scope.icon),
                  title: Text(
                    scope.label(l),
                    style: const TextStyle(fontWeight: FontWeight.w600),
                  ),
                  subtitle: Text(scope.hint(l)),
                  trailing: scope == value.scope
                      ? const Icon(Icons.check_rounded)
                      : null,
                  onTap: () =>
                      filters.value = filters.value.copyWith(scope: scope),
                ),
              section(l.searchFromTitle),
              Padding(
                padding: const EdgeInsets.fromLTRB(20, 4, 20, 4),
                child: TextField(
                  controller: _from,
                  autocorrect: false,
                  enableSuggestions: false,
                  textInputAction: TextInputAction.done,
                  decoration: InputDecoration(
                    hintText: l.searchFromHint,
                    prefixIcon: const Icon(Icons.alternate_email_rounded),
                  ),
                  onChanged: (typed) => filters.value = filters.value
                      .copyWith(from: SearchFilters.cleanFrom(typed)),
                ),
              ),
              section(l.feedFiltersContent),
              Padding(
                padding: const EdgeInsets.fromLTRB(20, 4, 20, 4),
                child: Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: [
                    for (final content in SearchContent.values)
                      FilterChip(
                        avatar: Icon(content.icon, size: 18),
                        showCheckmark: false,
                        label: Text(content.label(l)),
                        selected: value.content.contains(content),
                        onSelected: (_) =>
                            filters.value = filters.value.toggle(content),
                      ),
                  ],
                ),
              ),
              section(l.searchPeriodTitle),
              Padding(
                padding: const EdgeInsets.fromLTRB(20, 4, 20, 8),
                child: Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: [
                    for (final period in SearchPeriod.values)
                      ChoiceChip(
                        showCheckmark: false,
                        label: Text(period.label(l)),
                        selected: value.period == period,
                        onSelected: (_) => filters.value =
                            filters.value.copyWith(period: period),
                      ),
                  ],
                ),
              ),
              const Divider(height: 1),
              Padding(
                padding: const EdgeInsets.fromLTRB(20, 12, 20, 16),
                child: Text(
                  l.searchTips,
                  style:
                      text.bodySmall?.copyWith(color: scheme.onSurfaceVariant),
                ),
              ),
            ],
          ),
        );
      },
    );
  }
}

/// The filters in use, above the results, each with the button that removes it.
class ActiveSearchFilters extends StatelessWidget {
  const ActiveSearchFilters({super.key, required this.filters});

  final ValueNotifier<SearchFilters> filters;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final value = filters.value;
    if (!value.isActive) return const SizedBox.shrink();
    Widget chip(IconData icon, String label, SearchFilters without) =>
        InputChip(
          avatar: Icon(icon, size: 18),
          label: Text(label),
          deleteButtonTooltipMessage: l.feedFiltersRemove,
          onDeleted: () => filters.value = without,
        );
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
      child: Align(
        alignment: AlignmentDirectional.centerStart,
        child: Wrap(
          spacing: 8,
          runSpacing: 8,
          children: [
            if (value.scope != SearchScope.network)
              chip(value.scope.icon, value.scope.label(l),
                  value.copyWith(scope: SearchScope.network)),
            if (value.from.isNotEmpty)
              chip(Icons.alternate_email_rounded, value.from,
                  value.copyWith(from: '')),
            for (final content in value.content)
              chip(content.icon, content.label(l), value.toggle(content)),
            if (value.period != SearchPeriod.any)
              chip(Icons.schedule_rounded, value.period.label(l),
                  value.copyWith(period: SearchPeriod.any)),
          ],
        ),
      ),
    );
  }
}
