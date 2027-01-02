/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:flutter_widget_from_html_core/flutter_widget_from_html_core.dart';
import 'package:intl/intl.dart';
import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../model/profile_content.dart';
import '../../services/actor_repository.dart';
import '../theme/ui_tokens.dart';
import '../utils/html_links.dart';
import '../utils/open_url.dart';
import '../utils/post_layout.dart';
import 'avatar_frame.dart';
import 'fedi3_ui.dart';
import 'profile_name.dart';
import 'status_avatar.dart';
import 'network_picture.dart';

/// Cover of a profile with the picture across its edge.
class ProfileCover extends StatelessWidget {
  const ProfileCover({
    super.key,
    required this.coverUrl,
    required this.avatar,
    this.cover,
    this.actions,
    this.rounded = false,
  });

  final String coverUrl;

  /// Instead of the picture at [coverUrl].
  final Widget? cover;
  final Widget avatar;

  /// Beside the picture, below the cover.
  final Widget? actions;

  /// In the column of a wide window.
  final bool rounded;

  static const avatarSize = 96.0;

  /// Part of the picture that stands below the cover.
  static const strip = 58.0;

  static double coverHeight(BuildContext context, double width) =>
      MediaQuery.viewPaddingOf(context).top +
      (width / 3).clamp(130.0, 240.0).toDouble();

  @override
  Widget build(BuildContext context) => LayoutBuilder(
        builder: (context, constraints) {
          final height = coverHeight(context, constraints.maxWidth);
          return SizedBox(
            height: height + strip,
            child: Stack(
              // The frame of the picture can come out of it.
              clipBehavior: Clip.none,
              children: [
                Positioned(
                  left: 0,
                  right: 0,
                  top: 0,
                  height: height,
                  child: ClipRRect(
                    borderRadius: rounded
                        ? const BorderRadius.vertical(
                            bottom: Radius.circular(UiTokens.radiusCard))
                        : BorderRadius.zero,
                    child: cover ?? CoverImage(url: coverUrl),
                  ),
                ),
                Positioned(
                  left: 16,
                  bottom: 0,
                  child: Container(
                    padding: const EdgeInsets.all(4),
                    decoration: BoxDecoration(
                      shape: BoxShape.circle,
                      color: postBackground(context),
                    ),
                    child: avatar,
                  ),
                ),
                if (actions != null)
                  Positioned(
                    left: 16 + avatarSize + 20,
                    right: 16,
                    bottom: 0,
                    height: strip - 4,
                    child:
                        Align(alignment: Alignment.centerRight, child: actions),
                  ),
              ],
            ),
          );
        },
      );
}

/// Bar over a [ProfileCover]: clear at first, solid with the name when the
/// cover has scrolled away. It alone is built again while scrolling.
class ProfileBar extends StatelessWidget {
  const ProfileBar({
    super.key,
    required this.scroll,
    required this.solidAt,
    required this.side,
    required this.title,
    required this.actions,
  });

  final ScrollController scroll;

  /// Distance after which nothing of the cover is left.
  final double solidAt;

  /// Space on both sides of the readable column of a wide window.
  final double side;
  final String title;
  final List<Widget> actions;

  static double heightOf(BuildContext context) =>
      MediaQuery.viewPaddingOf(context).top + kToolbarHeight;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: scroll,
        builder: (context, _) {
          final offset = scroll.hasClients ? scroll.offset : 0.0;
          final solid = ((offset - solidAt * 0.6) / (solidAt * 0.4))
              .clamp(0.0, 1.0)
              .toDouble();
          return _bar(context, solid);
        },
      );

  Widget _bar(BuildContext context, double solid) {
    final scheme = Theme.of(context).colorScheme;
    return SizedBox(
      height: heightOf(context),
      child: Stack(
        children: [
          Positioned.fill(
            child: IgnorePointer(
              ignoring: solid < 1,
              child: ColoredBox(
                  color: postBackground(context).withValues(alpha: solid)),
            ),
          ),
          Positioned(
            left: side + 4,
            right: side + 4,
            bottom: 0,
            height: kToolbarHeight,
            child: IconButtonTheme(
              data: IconButtonThemeData(
                style: IconButton.styleFrom(
                  foregroundColor:
                      Color.lerp(Colors.white, scheme.onSurface, solid),
                  // Readable on any picture.
                  backgroundColor:
                      Colors.black.withValues(alpha: 0.38 * (1 - solid)),
                ),
              ),
              child: Row(
                spacing: 6,
                children: [
                  if (Navigator.of(context).canPop()) const BackButton(),
                  Expanded(
                    child: solid == 0
                        ? const SizedBox.shrink()
                        : Padding(
                            padding: const EdgeInsets.only(left: 8),
                            child: Text(
                              title,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: Theme.of(context)
                                  .appBarTheme
                                  .titleTextStyle
                                  ?.copyWith(
                                      color: scheme.onSurface
                                          .withValues(alpha: solid)),
                            ),
                          ),
                  ),
                  ...actions,
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// Name, address, counters, description and fields of a profile.
class ProfileInfo extends StatelessWidget {
  const ProfileInfo({
    super.key,
    required this.profile,
    required this.followsYou,
    required this.followers,
    required this.following,
    required this.onFollowers,
    required this.onFollowing,
  });

  final ActorProfile profile;

  /// The person of the profile follows the account in use.
  final bool followsYou;
  final int? followers;
  final int? following;
  final VoidCallback? onFollowers;
  final VoidCallback? onFollowing;

  Future<void> _copyHandle(BuildContext context) async {
    final messenger = ScaffoldMessenger.of(context);
    final done = context.l10n.profileHandleCopied;
    await Clipboard.setData(ClipboardData(text: fullHandle(profile)));
    messenger.showSnackBar(SnackBar(content: Text(done)));
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    final link = _secondaryLink(profile);
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 8, 16, 12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          ProfileName(
            profile.displayName,
            look: profile.style,
            style: text.headlineSmall
                ?.copyWith(fontWeight: FontWeight.w800, letterSpacing: -0.3),
          ),
          Tooltip(
            message: context.l10n.profileCopyHandle,
            child: InkWell(
              borderRadius: BorderRadius.circular(UiTokens.radiusSm),
              onTap: () => _copyHandle(context),
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 3),
                child: Text(
                  fullHandle(profile),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                      color: scheme.onSurfaceVariant,
                      fontSize: UiTokens.textBody),
                ),
              ),
            ),
          ),
          if (followsYou)
            Padding(
              padding: const EdgeInsets.only(top: 4),
              child: PillTag(
                  label: context.l10n.profileFollowsYou,
                  icon: Icons.person_rounded),
            ),
          if (profile.summary.isNotEmpty) ...[
            const SizedBox(height: 10),
            HtmlWidget(
              ProfileContent.toHtml(profile.summary),
              customStylesBuilder: htmlLinkStyles(context),
              textStyle:
                  const TextStyle(fontSize: UiTokens.textBody, height: 1.4),
              onTapUrl: UrlPolicy.handleTap,
            ),
          ],
          if (link != null)
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: InkWell(
                onTap: () => UrlPolicy.handleTap(link),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(Icons.link_rounded, size: 18, color: scheme.primary),
                    const SizedBox(width: 6),
                    Flexible(
                      child: Text(
                        link.replaceFirst(RegExp(r'^https?://'), ''),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                            color: scheme.primary, fontSize: UiTokens.textMeta),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          if (followers != null || following != null)
            Padding(
              padding: const EdgeInsets.only(top: 8),
              child: Wrap(
                spacing: 20,
                children: [
                  if (followers != null)
                    _Counter(
                        value: followers!,
                        label: context.l10n.profileFollowers,
                        onTap: onFollowers),
                  if (following != null)
                    _Counter(
                        value: following!,
                        label: context.l10n.profileFollowing,
                        onTap: onFollowing),
                ],
              ),
            ),
          if (profile.fields.isNotEmpty) ...[
            const SizedBox(height: 8),
            for (final (index, field) in profile.fields.indexed) ...[
              if (index > 0) const Divider(height: 1),
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 8),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    SizedBox(
                      width: 112,
                      child: Text(
                        field.name,
                        style: TextStyle(
                            color: scheme.onSurfaceVariant,
                            fontSize: UiTokens.textMeta,
                            fontWeight: FontWeight.w600),
                      ),
                    ),
                    Expanded(
                      child: HtmlWidget(
                        ProfileContent.toHtml(field.value),
                        textStyle:
                            const TextStyle(fontSize: UiTokens.textLabel),
                        customStylesBuilder: (element) =>
                            element.localName == 'a'
                                ? {
                                    'color': _css(scheme.primary),
                                    'text-decoration': 'none',
                                  }
                                : null,
                        onTapUrl: UrlPolicy.handleTap,
                      ),
                    ),
                  ],
                ),
              ),
            ],
          ],
        ],
      ),
    );
  }

  static String _css(Color color) =>
      '#${(color.toARGB32() & 0xFFFFFF).toRadixString(16).padLeft(6, '0')}';
}

/// "248 Followers": the number first, the whole of it can be tapped.
class _Counter extends StatelessWidget {
  const _Counter(
      {required this.value, required this.label, required this.onTap});

  final int value;
  final String label;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final locale = Localizations.localeOf(context).toLanguageTag();
    final number = value < 10000
        ? NumberFormat.decimalPattern(locale).format(value)
        : NumberFormat.compact(locale: locale).format(value);
    return InkWell(
      borderRadius: BorderRadius.circular(UiTokens.radiusSm),
      onTap: onTap,
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 10),
        child: Text.rich(
          TextSpan(children: [
            TextSpan(
                text: number,
                style: const TextStyle(fontWeight: FontWeight.w800)),
            TextSpan(
                text: ' $label',
                style: TextStyle(color: scheme.onSurfaceVariant)),
          ]),
          style: const TextStyle(fontSize: UiTokens.textBody),
        ),
      ),
    );
  }
}

/// The picture of the account, which opens large.
class ProfileAvatar extends StatelessWidget {
  const ProfileAvatar({super.key, required this.profile, this.onTap});

  final ActorProfile profile;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) => GestureDetector(
        onTap: profile.iconUrl.trim().isEmpty ? null : onTap,
        child: AvatarFrameView(
          style: profile.style,
          size: ProfileCover.avatarSize,
          animate: true,
          child: StatusAvatar(
            imageUrl: profile.iconUrl,
            size: ProfileCover.avatarSize,
            animate: true,
            showStatus: true,
            statusKey: profile.statusKey,
          ),
        ),
      );
}

/// The picture that an account chose for its page. It stands still while the
/// page scrolls over it, and is veiled where there is something to read.
class ProfileBackdrop extends StatelessWidget {
  const ProfileBackdrop({super.key, required this.url, required this.side});

  final String url;

  /// Space on both sides of the readable column of a wide window, where the
  /// picture is shown as it is.
  final double side;

  /// Keeps the contrast of the text over any picture.
  static const veil = 0.86;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
        builder: (context, box) => Stack(
          fit: StackFit.expand,
          children: [
            // Alone in its layer: a new frame does not draw the page again.
            RepaintBoundary(
              child: networkPicture(
                url,
                fit: BoxFit.cover,
                excludeFromSemantics: true,
                gaplessPlayback: true,
                cacheWidth: math.min(
                    1600,
                    (box.maxWidth * MediaQuery.devicePixelRatioOf(context))
                        .round()),
                errorBuilder: (_, __, ___) => const SizedBox.shrink(),
              ),
            ),
            Positioned(
              left: side,
              right: side,
              top: 0,
              bottom: 0,
              child: ColoredBox(
                  color: postBackground(context).withValues(alpha: veil)),
            ),
          ],
        ),
      );
}

/// Hides what scrolls under the part of the header that stays, [height] tall:
/// over a [ProfileBackdrop] the header is clear.
class BelowHeader extends CustomClipper<Rect> {
  const BelowHeader(this.height);

  final double height;

  @override
  Rect getClip(Size size) =>
      Rect.fromLTRB(0, math.min(height, size.height), size.width, size.height);

  @override
  bool shouldReclip(BelowHeader oldClipper) => oldClipper.height != height;
}

/// The cover, or the colors of Fedi3 without one.
class CoverImage extends StatelessWidget {
  const CoverImage({super.key, required this.url});

  final String url;

  @override
  Widget build(BuildContext context) {
    final fallback = CustomPaint(
      painter: _CoverPainter(primary: Theme.of(context).colorScheme.primary),
      child: const SizedBox.expand(),
    );
    if (url.trim().isEmpty) return fallback;
    return LayoutBuilder(
      builder: (context, constraints) => networkPicture(
        url,
        width: double.infinity,
        height: double.infinity,
        fit: BoxFit.cover,
        cacheWidth: math.min(
            1600,
            (constraints.maxWidth * MediaQuery.devicePixelRatioOf(context))
                .round()),
        frameBuilder: (context, child, frame, sync) =>
            frame == null && !sync ? fallback : child,
        errorBuilder: (_, __, ___) => fallback,
      ),
    );
  }
}

class _CoverPainter extends CustomPainter {
  const _CoverPainter({required this.primary});

  final Color primary;

  @override
  void paint(Canvas canvas, Size size) {
    final rect = Offset.zero & size;
    canvas.drawRect(
      rect,
      Paint()
        ..shader = const LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: [
            Color(UiTokens.brandViolet),
            Color(0xFF5B8DF6),
            Color(UiTokens.brandCyan),
          ],
        ).createShader(rect),
    );
    // Soft lights as gradients: they cost less than a blur.
    void glow(double x, double y, double radius, Color color) {
      final at = Offset(size.width * x, size.height * y);
      final r = size.height * radius;
      canvas.drawCircle(
        at,
        r,
        Paint()
          ..shader = RadialGradient(colors: [color, color.withAlpha(0)])
              .createShader(Rect.fromCircle(center: at, radius: r)),
      );
    }

    glow(0.22, 0.25, 0.8, Colors.white.withAlpha(60));
    glow(0.82, 0.78, 0.9, Colors.white.withAlpha(60));
    glow(0.62, 0.18, 0.6, primary.withAlpha(110));
  }

  @override
  bool shouldRepaint(_CoverPainter oldDelegate) =>
      oldDelegate.primary != primary;
}

/// Full Fediverse handle (`@user@host`) for a profile.
String fullHandle(ActorProfile profile) {
  final username = profile.preferredUsername;
  final host = Uri.tryParse(profile.id)?.host ?? '';
  if (username.isEmpty) return profile.id;
  return host.isEmpty ? '@$username' : '@$username@$host';
}

/// The profile URL, shown only when it is not already implied by the handle.
String? _secondaryLink(ActorProfile profile) {
  final url = profile.url.trim();
  return url.isEmpty || url == profile.id ? null : url;
}
