/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../status_avatar.dart';

/// Picture of a conversation. Without one, the initial on a colour that is
/// always the same for that name, so that the list is easy to scan.
class ChatAvatar extends StatelessWidget {
  const ChatAvatar({
    super.key,
    required this.name,
    this.imageUrl = '',
    this.group = false,
    this.size = 52,
    this.statusKey,
  });

  final String name;
  final String imageUrl;
  final bool group;
  final double size;

  /// The person whose presence is shown.
  final String? statusKey;

  static const _palettes = <List<Color>>[
    [Color(0xFF7C6CF6), Color(0xFF22D3EE)],
    [Color(0xFFF472B6), Color(0xFFFB923C)],
    [Color(0xFF34D399), Color(0xFF22D3EE)],
    [Color(0xFFF59E0B), Color(0xFFEF4444)],
    [Color(0xFF60A5FA), Color(0xFF818CF8)],
    [Color(0xFFA78BFA), Color(0xFFF472B6)],
  ];

  static int _index(String name) =>
      name.codeUnits.fold<int>(0, (a, b) => a + b) % _palettes.length;

  /// The colour of [name] as text: readable on both themes.
  static Color nameColor(BuildContext context, String name) {
    final hue = HSLColor.fromColor(_palettes[_index(name.trim())].first).hue;
    final dark = Theme.of(context).brightness == Brightness.dark;
    return HSLColor.fromAHSL(1, hue, 0.7, dark ? 0.75 : 0.36).toColor();
  }

  @override
  Widget build(BuildContext context) => StatusAvatar(
        imageUrl: imageUrl,
        size: size,
        showStatus: statusKey != null,
        statusKey: statusKey,
        fallback: _initial(),
      );

  Widget _initial() {
    final label = name.trim();
    return Container(
      width: size,
      height: size,
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        gradient: LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: _palettes[_index(label)],
        ),
      ),
      alignment: Alignment.center,
      child: group
          ? Icon(Icons.group_rounded, color: Colors.white, size: size * 0.46)
          : Text(
              label.isEmpty ? '?' : label.characters.first.toUpperCase(),
              textScaler: TextScaler.noScaling,
              style: TextStyle(
                color: Colors.white,
                fontWeight: FontWeight.w700,
                fontSize: size * 0.38,
              ),
            ),
    );
  }
}
