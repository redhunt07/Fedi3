/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/relay_admin_api.dart';
import '../theme/ui_tokens.dart';
import '../utils/time_ago.dart';
import 'fedi3_ui.dart';
import 'network_error_card.dart';

/// Loads a list, reloads it after each change and shows its errors.
mixin _RelayList<W extends StatefulWidget> on State<W> {
  List<Map<String, dynamic>>? items;
  String? error;
  bool busy = false;

  Future<List<Map<String, dynamic>>> fetch();

  @override
  void initState() {
    super.initState();
    reload();
  }

  Future<void> reload() => run(() async {});

  Future<void> run(Future<void> Function() change) async {
    setState(() {
      busy = true;
      error = null;
    });
    try {
      await change();
      final next = await fetch();
      if (mounted) setState(() => items = next);
    } catch (e) {
      if (mounted) setState(() => error = e.toString());
    } finally {
      if (mounted) setState(() => busy = false);
    }
  }

  Widget list({
    required IconData emptyIcon,
    required String emptyText,
    required Widget Function(Map<String, dynamic> item) row,
    List<Widget> header = const [],
  }) {
    final items = this.items;
    if (items == null && error == null) {
      return const Center(child: CircularProgressIndicator());
    }
    return RefreshIndicator(
      onRefresh: reload,
      child: LayoutBuilder(
        builder: (context, box) => ListView(
          padding: EdgeInsets.symmetric(
            vertical: 16,
            horizontal:
                math.max(16, (box.maxWidth - UiTokens.contentMaxWidth) / 2),
          ),
          children: [
            if (error != null)
              NetworkErrorCard(message: error, onRetry: reload, compact: true),
            ...header,
            if (items != null && items.isEmpty)
              Padding(
                padding: const EdgeInsets.only(top: 32),
                child: EmptyState(icon: emptyIcon, title: emptyText),
              ),
            for (final item in items ?? const <Map<String, dynamic>>[])
              Padding(
                padding: const EdgeInsets.only(bottom: 10),
                child: row(item),
              ),
          ],
        ),
      ),
    );
  }
}

/// Reports by the users of the relay: what was reported, why, and what to do.
class RelayReportsTab extends StatefulWidget {
  const RelayReportsTab({
    super.key,
    required this.api,
    required this.onOpenProfile,
  });

  final RelayAdminApi api;
  final void Function(String actor) onOpenProfile;

  @override
  State<RelayReportsTab> createState() => _RelayReportsTabState();
}

class _RelayReportsTabState extends State<RelayReportsTab> with _RelayList {
  bool _resolved = false;

  @override
  Future<List<Map<String, dynamic>>> fetch() =>
      widget.api.listReports(resolved: _resolved);

  Future<void> _block(Map<String, dynamic> report) => run(() async {
        await widget.api.addBlock(
          kind: 'actor',
          value: report['target'].toString(),
          reason: report['comment']?.toString(),
        );
        await widget.api.resolveReport(report['id'].toString());
      });

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    return list(
      emptyIcon: Icons.verified_user_outlined,
      emptyText: _resolved ? l.relayReportsNoneClosed : l.relayReportsNone,
      header: [
        Padding(
          padding: const EdgeInsets.only(bottom: 14),
          child: SegmentedButton<bool>(
            showSelectedIcon: false,
            segments: [
              ButtonSegment(value: false, label: Text(l.relayReportsOpen)),
              ButtonSegment(value: true, label: Text(l.relayReportsClosed)),
            ],
            selected: {_resolved},
            onSelectionChanged: (value) {
              _resolved = value.first;
              reload();
            },
          ),
        ),
      ],
      row: _report,
    );
  }

  Widget _report(Map<String, dynamic> report) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final target = report['target']?.toString() ?? '';
    final comment = report['comment']?.toString() ?? '';
    final objects = report['objects'];
    final created = DateTime.fromMillisecondsSinceEpoch(
        (report['created_at_ms'] as num?)?.toInt() ?? 0);
    return GlassPanel(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(target,
              style: const TextStyle(fontWeight: FontWeight.w700),
              maxLines: 2,
              overflow: TextOverflow.ellipsis),
          const SizedBox(height: 4),
          Text(
            l.relayReportBy(report['reporter']?.toString() ?? '',
                formatTimeAgo(context, created)),
            style: TextStyle(
                color: scheme.onSurfaceVariant, fontSize: UiTokens.textCaption),
          ),
          if (comment.isNotEmpty) ...[
            const SizedBox(height: 10),
            Text(comment),
          ],
          if (objects is List)
            for (final object in objects)
              Padding(
                padding: const EdgeInsets.only(top: 6),
                child: SelectableText(object.toString(),
                    style: TextStyle(
                        color: scheme.primary, fontSize: UiTokens.textCaption)),
              ),
          const SizedBox(height: 10),
          Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              OutlinedButton(
                onPressed: () => widget.onOpenProfile(target),
                child: Text(l.reelsViewProfile),
              ),
              if (!_resolved) ...[
                OutlinedButton(
                  style:
                      OutlinedButton.styleFrom(foregroundColor: scheme.error),
                  onPressed: busy ? null : () => _block(report),
                  child: Text(l.relayReportBlock),
                ),
                FilledButton(
                  onPressed: busy
                      ? null
                      : () => run(() =>
                          widget.api.resolveReport(report['id'].toString())),
                  child: Text(l.relayReportClose),
                ),
              ],
            ],
          ),
        ],
      ),
    );
  }
}

/// Accounts and servers that nobody on the relay hears from.
class RelayBlocksTab extends StatefulWidget {
  const RelayBlocksTab({super.key, required this.api});

  final RelayAdminApi api;

  @override
  State<RelayBlocksTab> createState() => _RelayBlocksTabState();
}

class _RelayBlocksTabState extends State<RelayBlocksTab> with _RelayList {
  final _value = TextEditingController();

  @override
  Future<List<Map<String, dynamic>>> fetch() => widget.api.listBlocks();

  @override
  void dispose() {
    _value.dispose();
    super.dispose();
  }

  void _add() {
    final value = _value.text.trim();
    if (value.isEmpty) return;
    // A profile address names an account, anything else a server.
    final uri = Uri.tryParse(value);
    final actor = uri != null &&
        uri.hasScheme &&
        uri.pathSegments.any((s) => s.isNotEmpty);
    final domain = uri != null && uri.host.isNotEmpty ? uri.host : value;
    run(() async {
      await widget.api.addBlock(
        kind: actor ? 'actor' : 'domain',
        value: actor ? value : domain,
      );
      _value.clear();
    });
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    return list(
      emptyIcon: Icons.block_rounded,
      emptyText: l.relayBlocksNone,
      header: [
        Text(l.relayBlocksHint,
            style: TextStyle(
                color: Theme.of(context).colorScheme.onSurfaceVariant)),
        const SizedBox(height: 10),
        Row(
          children: [
            Expanded(
              child: TextField(
                controller: _value,
                autocorrect: false,
                keyboardType: TextInputType.url,
                decoration: InputDecoration(hintText: l.relayBlocksField),
                onSubmitted: (_) => _add(),
              ),
            ),
            const SizedBox(width: 8),
            FilledButton(
              onPressed: busy ? null : _add,
              child: Text(l.accountBlockAction),
            ),
          ],
        ),
        const SizedBox(height: 16),
      ],
      row: (block) {
        final kind = block['kind']?.toString() ?? '';
        final value = block['value']?.toString() ?? '';
        final reason = block['reason']?.toString() ?? '';
        return GlassPanel(
          padding: EdgeInsets.zero,
          child: ListTile(
            leading: Icon(kind == 'domain'
                ? Icons.dns_outlined
                : Icons.person_off_outlined),
            title: Text(value, maxLines: 2, overflow: TextOverflow.ellipsis),
            subtitle: reason.isEmpty ? null : Text(reason),
            trailing: OutlinedButton(
              onPressed: busy
                  ? null
                  : () => run(
                      () => widget.api.removeBlock(kind: kind, value: value)),
              child: Text(l.accountUnblockAction),
            ),
          ),
        );
      },
    );
  }
}
