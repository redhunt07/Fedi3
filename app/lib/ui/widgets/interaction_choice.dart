/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/gen/app_localizations.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/interaction.dart';
import '../theme/ui_tokens.dart';
import '../utils/app_sheet.dart';

/// Who can reply to a post and who can quote it, as chosen for a new post.
typedef InteractionChoice = ({
  InteractionAudience reply,
  InteractionAudience quote
});

const openInteraction = (
  reply: InteractionAudience.everyone,
  quote: InteractionAudience.everyone,
);

String replyAudienceLabel(AppLocalizations l10n, InteractionAudience who) =>
    switch (who) {
      InteractionAudience.everyone => l10n.interactionEveryone,
      InteractionAudience.followers => l10n.interactionFollowers,
      InteractionAudience.limited => l10n.interactionMentioned,
    };

String quoteAudienceLabel(AppLocalizations l10n, InteractionAudience who) =>
    switch (who) {
      InteractionAudience.everyone => l10n.interactionEveryone,
      InteractionAudience.followers => l10n.interactionFollowers,
      InteractionAudience.limited => l10n.interactionNobody,
    };

/// One line that says a choice that is not "everyone", or null.
String? interactionSummary(AppLocalizations l10n, InteractionChoice choice,
    {bool withQuote = true}) {
  final parts = [
    if (choice.reply != InteractionAudience.everyone)
      l10n.interactionReplySummary(replyAudienceLabel(l10n, choice.reply)),
    if (withQuote && choice.quote != InteractionAudience.everyone)
      l10n.interactionQuoteSummary(quoteAudienceLabel(l10n, choice.quote)),
  ];
  return parts.isEmpty ? null : parts.join(' · ');
}

/// Lets the author choose who can reply and, with [withQuote], who can quote.
/// Each tap is told to [onChanged]; the sheet stays open for the other choice.
Future<void> showInteractionSheet(
  BuildContext context, {
  required InteractionChoice initial,
  required ValueChanged<InteractionChoice> onChanged,
  bool withQuote = true,
}) {
  var choice = initial;
  return showAppSheet<void>(
    context: context,
    showDragHandle: true,
    isScrollControlled: true,
    builder: (context) => StatefulBuilder(builder: (context, setState) {
      final l10n = context.l10n;
      void choose(InteractionChoice next) {
        setState(() => choice = next);
        onChanged(next);
      }

      Widget title(String text) => Padding(
            padding: const EdgeInsets.fromLTRB(24, 8, 24, 4),
            child: Text(text,
                style: Theme.of(context)
                    .textTheme
                    .titleMedium
                    ?.copyWith(fontWeight: FontWeight.w700)),
          );
      Widget option(IconData icon, String label, String hint, bool chosen,
              VoidCallback onTap) =>
          ListTile(
            contentPadding: const EdgeInsets.symmetric(horizontal: 24),
            leading: Icon(icon),
            title: Text(label),
            subtitle: Text(hint),
            selected: chosen,
            trailing: chosen ? const Icon(Icons.check_rounded) : null,
            onTap: onTap,
          );
      const icons = {
        InteractionAudience.everyone: Icons.public_rounded,
        InteractionAudience.followers: Icons.group_outlined,
      };
      return SafeArea(
        child: ListView(
          shrinkWrap: true,
          children: [
            title(l10n.interactionReplyTitle),
            for (final who in InteractionAudience.values)
              option(
                icons[who] ?? Icons.alternate_email_rounded,
                replyAudienceLabel(l10n, who),
                switch (who) {
                  InteractionAudience.everyone =>
                    l10n.interactionReplyEveryoneHint,
                  InteractionAudience.followers =>
                    l10n.interactionReplyFollowersHint,
                  InteractionAudience.limited =>
                    l10n.interactionReplyMentionedHint,
                },
                choice.reply == who,
                () => choose((reply: who, quote: choice.quote)),
              ),
            if (withQuote) ...[
              const Divider(height: 24),
              title(l10n.interactionQuoteTitle),
              for (final who in InteractionAudience.values)
                option(
                  icons[who] ?? Icons.block_rounded,
                  quoteAudienceLabel(l10n, who),
                  switch (who) {
                    InteractionAudience.everyone =>
                      l10n.interactionQuoteEveryoneHint,
                    InteractionAudience.followers =>
                      l10n.interactionQuoteFollowersHint,
                    InteractionAudience.limited =>
                      l10n.interactionQuoteNobodyHint,
                  },
                  choice.quote == who,
                  () => choose((reply: choice.reply, quote: who)),
                ),
            ],
            Padding(
              padding: const EdgeInsets.fromLTRB(24, 8, 24, 12),
              child: Text(
                l10n.interactionLimitsNote,
                style: TextStyle(
                    fontSize: UiTokens.textCaption,
                    color: Theme.of(context).colorScheme.onSurfaceVariant),
              ),
            ),
          ],
        ),
      );
    }),
  );
}
