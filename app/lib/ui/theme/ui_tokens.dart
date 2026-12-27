/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

/// Design tokens for the Fedi3 client.
///
/// The visual language is "Aurora": calm neutral surfaces, a violet/cyan accent
/// pair, one bundled typeface (Inter), soft borders and generous radii. Keep values here instead of hardcoding
/// colors in widgets so the theme can evolve in one place.
class UiTokens {
  static const double desktopBreakpoint = 1000;
  static const double contentMaxWidth = 720;
  static const double rightSidebarWidth = 312;
  static const double railWidth = 84;
  static const double railWidthExpanded = 248;

  /// From this width the desktop sidebar shows labels next to the icons.
  static const double sidebarExpandBreakpoint = 1280;

  /// From this width the right sidebar (compose, notifications) is shown.
  static const double rightSidebarBreakpoint = 1180;

  static const double radiusCard = 20;
  static const double radiusCardSm = 14;
  static const double radiusInput = 14;
  static const double radiusSheet = 28;
  static const double radiusPill = 999;

  static const double padScreen = 20;
  static const double padCard = 16;
  static const double gapXs = 4;
  static const double gapSm = 8;
  static const double gapMd = 12;
  static const double gapLg = 20;
  static const double gapXl = 28;

  static const Duration motionFast = Duration(milliseconds: 140);
  static const Duration motionBase = Duration(milliseconds: 220);
  static const Duration motionSlow = Duration(milliseconds: 420);

  /// Below this width posts run edge to edge, without a card around them.
  static const double edgeToEdgeBreakpoint = 600;

  /// Reading text and secondary text of posts, messages and lists. Nothing the
  /// user has to read is smaller than [textCaption].
  static const double textBody = 15;
  static const double textMeta = 13;
  static const double textCaption = 12;

  // Brand accents. A user-selected accent overrides the primary color only.
  static const int brandViolet = 0xFF7C6CF6;
  static const int brandCyan = 0xFF22D3EE;
  static const int brandPink = 0xFFF471B5;

  /// Primary used on light surfaces: the brand violet darkened enough to keep
  /// 4.5:1 contrast for text and icons on white.
  static const int brandVioletDeep = 0xFF5B4BE0;

  // Dark surfaces: near-black with a faint cool tint, three elevation steps.
  static const int darkBg = 0xFF0B0C11;
  static const int darkSurface = 0xFF14161D;
  static const int darkSurfaceAlt = 0xFF1C1F28;
  static const int darkSurfaceHover = 0xFF181B23;
  static const int darkBorder = 0x17FFFFFF;
  static const int darkText = 0xFFF1F2F6;
  static const int darkMuted = 0xFF9BA1B0;

  // Light surfaces.
  static const int lightBg = 0xFFF4F5F8;
  static const int lightSurface = 0xFFFFFFFF;
  static const int lightSurfaceAlt = 0xFFECEEF3;
  static const int lightSurfaceHover = 0xFFF8F9FB;
  static const int lightBorder = 0x1A0B0D12;
  static const int lightText = 0xFF0F1117;
  static const int lightMuted = 0xFF5A6170;

  // Semantic colors shared by both themes.
  static const int success = 0xFF22C55E;
  static const int warning = 0xFFF59E0B;
  static const int like = 0xFFF43F5E;
  static const int boost = 0xFF10B981;

  /// App typeface, bundled in assets/fonts.
  static const String fontFamily = 'Inter';

  /// Gradient used for primary calls to action and the brand mark.
  static const List<int> auroraGradient = [brandViolet, brandCyan];
}
