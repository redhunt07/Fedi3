/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../services/instance_repository.dart';
import '../theme/ui_tokens.dart';

/// Label and color of a fediverse platform.
class PlatformStyle {
  const PlatformStyle(this.label, this.color);

  final String label;
  final Color color;

  static const Color _unknown = Color(0xFF64748B);

  static const Map<String, PlatformStyle> known = {
    'fedi3': PlatformStyle('Fedi3', Color(UiTokens.brandCyan)),
    'mastodon': PlatformStyle('Mastodon', Color(0xFF595AFF)),
    'hometown': PlatformStyle('Hometown', Color(0xFF3F7D5C)),
    'misskey': PlatformStyle('Misskey', Color(0xFF86B300)),
    'sharkey': PlatformStyle('Sharkey', Color(0xFF1877B0)),
    'cherrypick': PlatformStyle('CherryPick', Color(0xFFFFA9C3)),
    'firefish': PlatformStyle('Firefish', Color(0xFFF07A5B)),
    'calckey': PlatformStyle('Calckey', Color(0xFF31748F)),
    'foundkey': PlatformStyle('FoundKey', Color(0xFF4E9A06)),
    'iceshrimp': PlatformStyle('Iceshrimp', Color(0xFF7FB2F0)),
    'iceshrimp.net': PlatformStyle('Iceshrimp.NET', Color(0xFF7FB2F0)),
    'pleroma': PlatformStyle('Pleroma', Color(0xFFFBA457)),
    'akkoma': PlatformStyle('Akkoma', Color(0xFF7B4FB5)),
    'pixelfed': PlatformStyle('Pixelfed', Color(0xFFD6246E)),
    'loops': PlatformStyle('Loops', Color(0xFFFF4D6D)),
    'peertube': PlatformStyle('PeerTube', Color(0xFFF1680D)),
    'owncast': PlatformStyle('Owncast', Color(0xFF5A67D8)),
    'friendica': PlatformStyle('Friendica', Color(0xFFFFC019)),
    'hubzilla': PlatformStyle('Hubzilla', Color(0xFF43488A)),
    'gotosocial': PlatformStyle('GoToSocial', Color(0xFFDF8958)),
    'lemmy': PlatformStyle('Lemmy', Color(0xFF14854F)),
    'piefed': PlatformStyle('PieFed', Color(0xFF0E7490)),
    'mbin': PlatformStyle('Mbin', Color(0xFF7E3AF2)),
    'kbin': PlatformStyle('Kbin', Color(0xFF7E3AF2)),
    'wordpress': PlatformStyle('WordPress', Color(0xFF21759B)),
    'ghost': PlatformStyle('Ghost', Color(0xFF30CF43)),
    'writefreely': PlatformStyle('WriteFreely', Color(0xFF5AC4EE)),
    'plume': PlatformStyle('Plume', Color(0xFF7765E3)),
    'bookwyrm': PlatformStyle('BookWyrm', Color(0xFF00608A)),
    'funkwhale': PlatformStyle('Funkwhale', Color(0xFF009FE3)),
    'mobilizon': PlatformStyle('Mobilizon', Color(0xFFFFD599)),
    'nextcloud': PlatformStyle('Nextcloud', Color(0xFF0082C9)),
    'diaspora': PlatformStyle('diaspora*', Color(0xFF3F4A54)),
    'mitra': PlatformStyle('Mitra', Color(0xFFB45309)),
    'snac': PlatformStyle('snac', Color(0xFF8D6E63)),
    'hollo': PlatformStyle('Hollo', Color(0xFFFACC15)),
    'takahe': PlatformStyle('Takahē', Color(0xFF26323C)),
    'discourse': PlatformStyle('Discourse', Color(0xFFE45735)),
    'flipboard': PlatformStyle('Flipboard', Color(0xFFE12828)),
  };

  /// A platform that is not in the list keeps its own name on a neutral color.
  static PlatformStyle of(String software) =>
      known[software] ??
      PlatformStyle(
        software.isEmpty
            ? software
            : software[0].toUpperCase() + software.substring(1),
        _unknown,
      );

  /// Black or white, whichever reads better on [color].
  Color get onColor {
    // Both give the same contrast at this luminance (WCAG 2 formula).
    return color.computeLuminance() > 0.179 ? Colors.black : Colors.white;
  }
}

/// Two-part badge with the platform of a server and its name, in the color of
/// the platform. It takes no space until the platform is known.
class InstanceBadge extends StatefulWidget {
  const InstanceBadge({
    super.key,
    required this.actorUrl,
    this.isFedi3 = false,
  });

  final String actorUrl;

  /// The account is known to be on Fedi3, also when its relay is unreachable.
  final bool isFedi3;

  @override
  State<InstanceBadge> createState() => _InstanceBadgeState();
}

class _InstanceBadgeState extends State<InstanceBadge> {
  InstanceInfo? _info;

  @override
  void initState() {
    super.initState();
    _resolve();
  }

  @override
  void didUpdateWidget(covariant InstanceBadge oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.actorUrl != widget.actorUrl) _resolve();
  }

  Future<void> _resolve() async {
    final url = widget.actorUrl;
    _info = InstanceRepository.instance.peek(url);
    final info = await InstanceRepository.instance.lookup(url);
    if (!mounted || url != widget.actorUrl || identical(info, _info)) return;
    setState(() => _info = info);
  }

  @override
  Widget build(BuildContext context) {
    final host = Uri.tryParse(widget.actorUrl.trim())?.host ?? '';
    final info = _info ??
        (widget.isFedi3 && host.isNotEmpty
            ? InstanceInfo(host: host, software: 'fedi3')
            : null);
    if (info == null) return const SizedBox.shrink();

    final style = PlatformStyle.of(info.software);
    // Every Fedi3 relay gives the same generic name, and some servers keep the
    // name of the software: the host says more.
    final generic = info.software == 'fedi3' ||
        info.name.isEmpty ||
        info.name.toLowerCase() == style.label.toLowerCase();
    final name = generic ? info.host : info.name;
    final scheme = Theme.of(context).colorScheme;
    const text = TextStyle(fontSize: UiTokens.textBadge, height: 1.2);
    const padding = EdgeInsets.symmetric(horizontal: 7, vertical: 3);

    return Tooltip(
      message: [
        [style.label, info.version].where((s) => s.isNotEmpty).join(' '),
        if (!generic) info.name,
        info.host,
      ].join('\n'),
      child: Container(
        clipBehavior: Clip.antiAlias,
        decoration: BoxDecoration(
          color: Color.alphaBlend(style.color.withAlpha(36), scheme.surface),
          borderRadius: BorderRadius.circular(UiTokens.radiusSm),
        ),
        foregroundDecoration: BoxDecoration(
          borderRadius: BorderRadius.circular(UiTokens.radiusSm),
          border: Border.all(color: style.color.withAlpha(150)),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Container(
              color: style.color,
              padding: padding,
              child: Text(
                style.label,
                maxLines: 1,
                style: text.copyWith(
                    color: style.onColor, fontWeight: FontWeight.w700),
              ),
            ),
            Flexible(
              child: Padding(
                padding: padding,
                child: Text(
                  name,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: text.copyWith(
                      color: scheme.onSurface, fontWeight: FontWeight.w500),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
