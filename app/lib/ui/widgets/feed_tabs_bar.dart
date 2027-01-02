/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/gen/app_localizations.dart';
import '../../l10n/l10n_ext.dart';
import '../../state/followed_feeds.dart';
import '../theme/ui_tokens.dart';

IconData feedTabIcon(FeedTab tab) => switch (tab) {
      HomeTab() => Icons.home_rounded,
      TagTab() => Icons.tag_rounded,
      ListTab() => Icons.people_alt_outlined,
      NewsTab() => Icons.rss_feed_rounded,
    };

String feedTabLabel(AppLocalizations l, FeedTab tab) => switch (tab) {
      HomeTab() => l.feedTabHome,
      TagTab(:final tag) => tag,
      ListTab(:final list) => list.title,
      NewsTab() => l.newsTitle,
    };

/// The tabs above the feed: Home, then one for each list and followed hashtag.
/// It scrolls sideways and keeps the chosen tab in view.
class FeedTabsBar extends StatefulWidget implements PreferredSizeWidget {
  const FeedTabsBar({
    super.key,
    required this.tabs,
    required this.selected,
    required this.onSelect,
    required this.onManage,
    this.newsUnread = 0,
  });

  static const double height = 46;

  /// Articles still to read, shown on the tab of the news.
  final int newsUnread;

  final List<FeedTab> tabs;
  final FeedTab selected;
  final ValueChanged<FeedTab> onSelect;
  final VoidCallback onManage;

  @override
  Size get preferredSize => const Size.fromHeight(height);

  @override
  State<FeedTabsBar> createState() => _FeedTabsBarState();
}

class _FeedTabsBarState extends State<FeedTabsBar> {
  final _selectedKey = GlobalKey();

  @override
  void initState() {
    super.initState();
    _showSelected();
  }

  @override
  void didUpdateWidget(covariant FeedTabsBar oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.selected.key != widget.selected.key) _showSelected();
  }

  /// Moves only this bar: the posts below stay where the reader left them.
  void _showSelected() {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      final pill = _selectedKey.currentContext;
      final box = pill?.findRenderObject();
      if (pill == null || box == null) return;
      Scrollable.of(pill).position.ensureVisible(
            box,
            alignment: 0.5,
            duration: UiTokens.motionBase,
            curve: Curves.easeOutCubic,
          );
    });
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    return SizedBox(
      height: FeedTabsBar.height,
      child: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: UiTokens.contentMaxWidth),
          child: Row(
            children: [
              Expanded(
                // Few enough to build them all: the chosen one can then be
                // brought into view wherever it is.
                child: SingleChildScrollView(
                  scrollDirection: Axis.horizontal,
                  padding: const EdgeInsets.fromLTRB(12, 5, 4, 7),
                  child: Row(
                    children: [
                      for (final (index, tab) in widget.tabs.indexed) ...[
                        if (index > 0) const SizedBox(width: 8),
                        FeedPill(
                          key: tab.key == widget.selected.key
                              ? _selectedKey
                              : ValueKey(tab.key),
                          icon: feedTabIcon(tab),
                          label: feedTabLabel(l, tab),
                          selected: tab.key == widget.selected.key,
                          count: tab is NewsTab ? widget.newsUnread : 0,
                          onTap: () => widget.onSelect(tab),
                        ),
                      ],
                    ],
                  ),
                ),
              ),
              IconButton(
                tooltip: l.feedsManage,
                visualDensity: VisualDensity.compact,
                onPressed: widget.onManage,
                icon: const Icon(Icons.edit_outlined, size: 20),
              ),
              const SizedBox(width: 6),
            ],
          ),
        ),
      ),
    );
  }
}

/// A rounded choice of a row of tabs or filters, with what is new in it.
class FeedPill extends StatelessWidget {
  const FeedPill({
    super.key,
    required this.icon,
    required this.label,
    required this.selected,
    required this.onTap,
    this.count = 0,
  });

  final IconData icon;
  final String label;
  final bool selected;
  final VoidCallback onTap;

  /// Shown beside the label when it is not zero.
  final int count;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final color = selected ? scheme.onPrimary : scheme.onSurfaceVariant;
    return Semantics(
      button: true,
      selected: selected,
      child: AnimatedContainer(
        duration: UiTokens.motionFast,
        height: 34,
        decoration: BoxDecoration(
          color: selected ? scheme.primary : scheme.surfaceContainerHighest,
          borderRadius: BorderRadius.circular(UiTokens.radiusPill),
          border: Border.all(
            color: selected ? scheme.primary : scheme.outlineVariant,
          ),
        ),
        child: Material(
          type: MaterialType.transparency,
          child: InkWell(
            borderRadius: BorderRadius.circular(UiTokens.radiusPill),
            onTap: onTap,
            child: Padding(
              padding: const EdgeInsets.fromLTRB(10, 0, 14, 0),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Icon(icon, size: 17, color: color),
                  const SizedBox(width: 6),
                  ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 160),
                    child: Text(
                      label,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        color: color,
                        fontSize: UiTokens.textMeta,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ),
                  if (count > 0) ...[
                    const SizedBox(width: 6),
                    Container(
                      padding: const EdgeInsets.symmetric(
                          horizontal: 6, vertical: 1),
                      decoration: BoxDecoration(
                        color: selected
                            ? scheme.onPrimary.withAlpha(46)
                            : scheme.primaryContainer,
                        borderRadius:
                            BorderRadius.circular(UiTokens.radiusPill),
                      ),
                      child: Text(
                        count > 99 ? '99+' : '$count',
                        style: TextStyle(
                          color: selected ? scheme.onPrimary : scheme.primary,
                          fontSize: UiTokens.textBadge,
                          fontWeight: FontWeight.w700,
                        ),
                      ),
                    ),
                  ],
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
