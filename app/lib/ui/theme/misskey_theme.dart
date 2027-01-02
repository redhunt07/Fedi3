/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import 'page_transitions.dart';
import 'ui_tokens.dart';

/// Fedi3 "Aurora" theme.
///
/// The class name is kept for compatibility with existing imports; the visual
/// language lives here and in [UiTokens]. Every component that appears on more
/// than one screen gets its look from here, so screens stay consistent without
/// local styling.
class MisskeyTheme {
  static ThemeData dark(
      {Color? accent, Color? onAccent, VisualDensity? density}) {
    final primary = accent ?? const Color(0xFF8B7DFF);
    final scheme = ColorScheme.dark(
      primary: primary,
      primaryContainer: Color.alphaBlend(
          primary.withAlpha(46), const Color(UiTokens.darkSurface)),
      onPrimaryContainer: const Color(UiTokens.darkText),
      secondary: const Color(UiTokens.brandCyan),
      secondaryContainer: const Color(0xFF123A44),
      onSecondaryContainer: const Color(0xFFCFF7FF),
      tertiary: const Color(UiTokens.brandPink),
      surface: const Color(UiTokens.darkSurface),
      surfaceContainerLowest: const Color(UiTokens.darkBg),
      surfaceContainerLow: const Color(UiTokens.darkBg),
      surfaceContainer: const Color(UiTokens.darkSurface),
      surfaceContainerHigh: const Color(UiTokens.darkSurfaceAlt),
      surfaceContainerHighest: const Color(UiTokens.darkSurfaceAlt),
      onPrimary: onAccent ?? Colors.white,
      onSecondary: const Color(0xFF04121A),
      onSurface: const Color(UiTokens.darkText),
      onSurfaceVariant: const Color(UiTokens.darkMuted),
      outline: const Color(0xFF353A48),
      outlineVariant: const Color(UiTokens.darkBorder),
      error: const Color(0xFFFF6B81),
      onError: const Color(0xFF1A0509),
      errorContainer: const Color(0xFF3B1219),
      onErrorContainer: const Color(0xFFFFD9DE),
      inverseSurface: const Color(UiTokens.darkText),
      onInverseSurface: const Color(UiTokens.darkBg),
      shadow: Colors.black,
      scrim: Colors.black,
    );
    return _build(
      scheme: scheme,
      background: const Color(UiTokens.darkBg),
      card: const Color(UiTokens.darkSurface),
      density: density,
      brightness: Brightness.dark,
    );
  }

  static ThemeData light(
      {Color? accent, Color? onAccent, VisualDensity? density}) {
    final primary = accent ?? const Color(UiTokens.brandVioletDeep);
    final scheme = ColorScheme.light(
      primary: primary,
      primaryContainer: Color.alphaBlend(
          primary.withAlpha(28), const Color(UiTokens.lightSurface)),
      onPrimaryContainer: const Color(UiTokens.lightText),
      secondary: const Color(0xFF0891B2),
      secondaryContainer: const Color(0xFFD7F4FA),
      onSecondaryContainer: const Color(0xFF07343F),
      tertiary: const Color(0xFFDB2777),
      surface: const Color(UiTokens.lightSurface),
      surfaceContainerLowest: const Color(UiTokens.lightSurface),
      surfaceContainerLow: const Color(UiTokens.lightBg),
      surfaceContainer: const Color(UiTokens.lightSurface),
      surfaceContainerHigh: const Color(UiTokens.lightSurfaceAlt),
      surfaceContainerHighest: const Color(UiTokens.lightSurfaceAlt),
      onPrimary: onAccent ?? Colors.white,
      onSecondary: Colors.white,
      onSurface: const Color(UiTokens.lightText),
      onSurfaceVariant: const Color(UiTokens.lightMuted),
      outline: const Color(0xFFCDD2DD),
      outlineVariant: const Color(UiTokens.lightBorder),
      error: const Color(0xFFD92D4B),
      onError: Colors.white,
      errorContainer: const Color(0xFFFFE4E8),
      onErrorContainer: const Color(0xFF5C0A1A),
      inverseSurface: const Color(UiTokens.darkSurfaceAlt),
      onInverseSurface: const Color(UiTokens.darkText),
      shadow: const Color(0xFF0B0D12),
      scrim: Colors.black,
    );
    return _build(
      scheme: scheme,
      background: const Color(UiTokens.lightBg),
      card: const Color(UiTokens.lightSurface),
      density: density,
      brightness: Brightness.light,
    );
  }

  static ThemeData _build({
    required ColorScheme scheme,
    required Color background,
    required Color card,
    required Brightness brightness,
    VisualDensity? density,
  }) {
    final base = ThemeData(
      useMaterial3: true,
      brightness: brightness,
      colorScheme: scheme,
      fontFamily: UiTokens.fontFamily,
      visualDensity: density ?? VisualDensity.standard,
    );
    final text = _textTheme(base.textTheme, scheme);
    final isDark = brightness == Brightness.dark;
    final border = isDark
        ? const Color(UiTokens.darkBorder)
        : const Color(UiTokens.lightBorder);
    final selectedTint = scheme.primary.withAlpha(isDark ? 36 : 26);
    final pill = RoundedRectangleBorder(
      borderRadius: BorderRadius.circular(UiTokens.radiusPill),
    );

    return base.copyWith(
      scaffoldBackgroundColor: background,
      canvasColor: background,
      textTheme: text,
      primaryTextTheme: text,
      hoverColor: scheme.onSurface.withAlpha(isDark ? 10 : 8),
      highlightColor: scheme.primary.withAlpha(18),
      pageTransitionsTheme: appPageTransitions,
      appBarTheme: AppBarTheme(
        backgroundColor: background,
        foregroundColor: scheme.onSurface,
        surfaceTintColor: Colors.transparent,
        elevation: 0,
        scrolledUnderElevation: 0,
        centerTitle: false,
        toolbarHeight: 60,
        titleSpacing: UiTokens.padScreen,
        titleTextStyle: text.headlineSmall?.copyWith(
          fontWeight: FontWeight.w700,
          letterSpacing: -0.5,
        ),
        actionsIconTheme: IconThemeData(color: scheme.onSurface, size: 22),
      ),
      cardTheme: CardThemeData(
        color: card,
        surfaceTintColor: Colors.transparent,
        elevation: 0,
        margin: EdgeInsets.zero,
        clipBehavior: Clip.antiAlias,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(UiTokens.radiusCard),
          side: BorderSide(color: border, width: 1),
        ),
      ),
      dividerTheme: DividerThemeData(
        color: border,
        thickness: 1,
        space: 1,
      ),
      inputDecorationTheme: InputDecorationTheme(
        filled: true,
        fillColor: scheme.surfaceContainerHighest,
        hintStyle: text.bodyMedium?.copyWith(color: scheme.onSurfaceVariant),
        prefixIconColor: scheme.onSurfaceVariant,
        suffixIconColor: scheme.onSurfaceVariant,
        contentPadding: const EdgeInsets.symmetric(
            horizontal: UiTokens.padCard, vertical: 14),
        border: OutlineInputBorder(
          borderRadius: BorderRadius.circular(UiTokens.radiusInput),
          borderSide: BorderSide(color: border),
        ),
        enabledBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(UiTokens.radiusInput),
          borderSide: BorderSide(color: border),
        ),
        focusedBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(UiTokens.radiusInput),
          borderSide: BorderSide(color: scheme.primary, width: 1.6),
        ),
        errorBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(UiTokens.radiusInput),
          borderSide: BorderSide(color: scheme.error),
        ),
      ),
      filledButtonTheme: FilledButtonThemeData(
        style: FilledButton.styleFrom(
          backgroundColor: scheme.primary,
          foregroundColor: scheme.onPrimary,
          minimumSize: const Size(0, 46),
          padding: const EdgeInsets.symmetric(
              horizontal: UiTokens.gapLg, vertical: 12),
          shape: pill,
          textStyle: text.labelLarge?.copyWith(fontSize: UiTokens.textLabel),
        ),
      ),
      elevatedButtonTheme: ElevatedButtonThemeData(
        style: ElevatedButton.styleFrom(
          backgroundColor: scheme.surfaceContainerHigh,
          foregroundColor: scheme.onSurface,
          elevation: 0,
          minimumSize: const Size(0, 46),
          shape: pill,
          textStyle: text.labelLarge?.copyWith(fontSize: UiTokens.textLabel),
        ),
      ),
      outlinedButtonTheme: OutlinedButtonThemeData(
        style: OutlinedButton.styleFrom(
          foregroundColor: scheme.onSurface,
          minimumSize: const Size(0, 46),
          side: BorderSide(color: scheme.outline),
          padding: const EdgeInsets.symmetric(
              horizontal: UiTokens.gapLg, vertical: 12),
          shape: pill,
          textStyle: text.labelLarge?.copyWith(fontSize: UiTokens.textLabel),
        ),
      ),
      textButtonTheme: TextButtonThemeData(
        style: TextButton.styleFrom(
          foregroundColor: scheme.primary,
          shape: pill,
          textStyle: text.labelLarge,
        ),
      ),
      floatingActionButtonTheme: FloatingActionButtonThemeData(
        backgroundColor: scheme.primary,
        foregroundColor: scheme.onPrimary,
        elevation: 3,
        focusElevation: 4,
        hoverElevation: 6,
        highlightElevation: 2,
        shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(UiTokens.radiusCard)),
        extendedTextStyle:
            text.labelLarge?.copyWith(fontSize: UiTokens.textBody),
      ),
      chipTheme: ChipThemeData(
        backgroundColor: scheme.surfaceContainerHighest,
        selectedColor: scheme.primaryContainer,
        side: BorderSide(color: border),
        shape: pill,
        labelStyle: text.labelMedium,
        padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 2),
        showCheckmark: false,
      ),
      segmentedButtonTheme: SegmentedButtonThemeData(
        style: ButtonStyle(
          shape: WidgetStatePropertyAll(pill),
          side: WidgetStatePropertyAll(BorderSide(color: border)),
          textStyle: WidgetStatePropertyAll(text.labelMedium),
          backgroundColor: WidgetStateProperty.resolveWith((states) =>
              states.contains(WidgetState.selected)
                  ? scheme.primaryContainer
                  : Colors.transparent),
          foregroundColor: WidgetStateProperty.resolveWith((states) =>
              states.contains(WidgetState.selected)
                  ? scheme.onPrimaryContainer
                  : scheme.onSurfaceVariant),
        ),
      ),
      tabBarTheme: TabBarThemeData(
        labelColor: scheme.onSurface,
        unselectedLabelColor: scheme.onSurfaceVariant,
        labelStyle: text.titleSmall?.copyWith(fontSize: UiTokens.textLabel),
        unselectedLabelStyle: text.titleSmall?.copyWith(
            fontSize: UiTokens.textLabel, fontWeight: FontWeight.w500),
        indicatorColor: scheme.primary,
        indicatorSize: TabBarIndicatorSize.label,
        indicator: UnderlineTabIndicator(
          borderRadius: BorderRadius.circular(3),
          borderSide: BorderSide(color: scheme.primary, width: 3),
        ),
        dividerColor: border,
        overlayColor: WidgetStatePropertyAll(scheme.primary.withAlpha(14)),
        tabAlignment: TabAlignment.fill,
      ),
      navigationRailTheme: NavigationRailThemeData(
        backgroundColor: background,
        indicatorColor: selectedTint,
        selectedIconTheme: IconThemeData(color: scheme.primary),
        unselectedIconTheme: IconThemeData(color: scheme.onSurfaceVariant),
        selectedLabelTextStyle: text.labelMedium?.copyWith(
          color: scheme.onSurface,
          fontWeight: FontWeight.w700,
        ),
        unselectedLabelTextStyle:
            text.labelMedium?.copyWith(color: scheme.onSurfaceVariant),
      ),
      navigationBarTheme: NavigationBarThemeData(
        backgroundColor: isDark ? const Color(0xFF0F1116) : card,
        surfaceTintColor: Colors.transparent,
        elevation: 0,
        height: 62,
        // The filled icon marks the section: no pill to repaint behind it.
        indicatorColor: Colors.transparent,
        indicatorShape: pill,
        labelBehavior: NavigationDestinationLabelBehavior.alwaysShow,
        iconTheme: WidgetStateProperty.resolveWith((states) => IconThemeData(
              size: 26,
              color: states.contains(WidgetState.selected)
                  ? scheme.onSurface
                  : scheme.onSurfaceVariant,
            )),
        labelTextStyle: WidgetStateProperty.resolveWith(
            (states) => text.labelSmall?.copyWith(
                  fontSize: UiTokens.textCaption,
                  color: states.contains(WidgetState.selected)
                      ? scheme.onSurface
                      : scheme.onSurfaceVariant,
                  fontWeight: states.contains(WidgetState.selected)
                      ? FontWeight.w700
                      : FontWeight.w500,
                )),
      ),
      badgeTheme: BadgeThemeData(
        backgroundColor: scheme.error,
        textColor: Colors.white,
        textStyle: const TextStyle(
            fontFamily: UiTokens.fontFamily,
            fontSize: UiTokens.textBadge,
            fontWeight: FontWeight.w700,
            height: 1.1),
      ),
      snackBarTheme: SnackBarThemeData(
        backgroundColor: scheme.inverseSurface,
        contentTextStyle:
            text.bodyMedium?.copyWith(color: scheme.onInverseSurface),
        actionTextColor: isDark ? scheme.primary : const Color(0xFFB7AEFF),
        behavior: SnackBarBehavior.floating,
        elevation: 4,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
        ),
      ),
      dialogTheme: DialogThemeData(
        backgroundColor: card,
        surfaceTintColor: Colors.transparent,
        elevation: 8,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(UiTokens.radiusSheet),
        ),
        titleTextStyle: text.headlineSmall,
        contentTextStyle: text.bodyMedium,
      ),
      bottomSheetTheme: BottomSheetThemeData(
        backgroundColor: card,
        surfaceTintColor: Colors.transparent,
        modalBackgroundColor: card,
        showDragHandle: true,
        dragHandleColor: scheme.onSurfaceVariant.withAlpha(110),
        shape: const RoundedRectangleBorder(
          borderRadius:
              BorderRadius.vertical(top: Radius.circular(UiTokens.radiusSheet)),
        ),
      ),
      popupMenuTheme: PopupMenuThemeData(
        color: scheme.surfaceContainerHigh,
        surfaceTintColor: Colors.transparent,
        // A soft lift: on the dark theme a deep shadow reads as a black frame.
        elevation: 3,
        textStyle: text.bodyMedium,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
          side: BorderSide(color: border),
        ),
      ),
      menuTheme: MenuThemeData(
        style: MenuStyle(
          backgroundColor: WidgetStatePropertyAll(scheme.surfaceContainerHigh),
          surfaceTintColor: const WidgetStatePropertyAll(Colors.transparent),
          shape: WidgetStatePropertyAll(RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
            side: BorderSide(color: border),
          )),
        ),
      ),
      tooltipTheme: TooltipThemeData(
        decoration: BoxDecoration(
          color: scheme.inverseSurface,
          borderRadius: BorderRadius.circular(UiTokens.radiusSm),
        ),
        textStyle: text.bodySmall?.copyWith(
            color: scheme.onInverseSurface, fontWeight: FontWeight.w500),
        waitDuration: const Duration(milliseconds: 450),
      ),
      iconButtonTheme: IconButtonThemeData(
        style: IconButton.styleFrom(
          foregroundColor: scheme.onSurfaceVariant,
          highlightColor: scheme.primary.withAlpha(20),
        ),
      ),
      switchTheme: SwitchThemeData(
        thumbColor: WidgetStateProperty.resolveWith((states) =>
            states.contains(WidgetState.selected) ? Colors.white : null),
        trackOutlineColor: WidgetStateProperty.resolveWith((states) =>
            states.contains(WidgetState.selected)
                ? Colors.transparent
                : scheme.outline),
      ),
      progressIndicatorTheme: ProgressIndicatorThemeData(
        color: scheme.primary,
        linearTrackColor: scheme.primary.withAlpha(30),
        circularTrackColor: Colors.transparent,
      ),
      listTileTheme: ListTileThemeData(
        iconColor: scheme.onSurfaceVariant,
        textColor: scheme.onSurface,
        titleTextStyle: text.titleMedium?.copyWith(fontWeight: FontWeight.w600),
        subtitleTextStyle:
            text.bodySmall?.copyWith(color: scheme.onSurfaceVariant),
        contentPadding: const EdgeInsets.symmetric(horizontal: 16),
        minVerticalPadding: 10,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
        ),
      ),
      expansionTileTheme: ExpansionTileThemeData(
        shape: const Border(),
        collapsedShape: const Border(),
        iconColor: scheme.onSurfaceVariant,
        collapsedIconColor: scheme.onSurfaceVariant,
      ),
      scrollbarTheme: ScrollbarThemeData(
        thickness: const WidgetStatePropertyAll(6),
        radius: const Radius.circular(UiTokens.radiusSm),
        thumbColor:
            WidgetStatePropertyAll(scheme.onSurfaceVariant.withAlpha(90)),
      ),
    );
  }

  static TextTheme _textTheme(TextTheme base, ColorScheme scheme) {
    TextStyle t(TextStyle? s,
        {double? size, FontWeight? weight, double? spacing, double? height}) {
      return (s ?? const TextStyle()).copyWith(
        fontFamily: UiTokens.fontFamily,
        color: scheme.onSurface,
        fontSize: size,
        fontWeight: weight,
        letterSpacing: spacing,
        height: height,
      );
    }

    return base.copyWith(
      displayLarge: t(base.displayLarge,
          size: 44, weight: FontWeight.w700, spacing: -1.4, height: 1.1),
      displayMedium: t(base.displayMedium,
          size: 36, weight: FontWeight.w700, spacing: -1.1, height: 1.12),
      displaySmall: t(base.displaySmall,
          size: 30, weight: FontWeight.w700, spacing: -0.9, height: 1.15),
      headlineLarge: t(base.headlineLarge,
          size: 28, weight: FontWeight.w700, spacing: -0.6, height: 1.2),
      headlineMedium: t(base.headlineMedium,
          size: UiTokens.textDisplay,
          weight: FontWeight.w700,
          spacing: -0.5,
          height: 1.22),
      headlineSmall: t(base.headlineSmall,
          size: UiTokens.textHeading,
          weight: FontWeight.w700,
          spacing: -0.4,
          height: 1.25),
      titleLarge: t(base.titleLarge,
          size: UiTokens.textSection,
          weight: FontWeight.w700,
          spacing: -0.3,
          height: 1.3),
      titleMedium: t(base.titleMedium,
          size: UiTokens.textTitle,
          weight: FontWeight.w600,
          spacing: -0.1,
          height: 1.35),
      titleSmall: t(base.titleSmall,
          size: UiTokens.textLabel, weight: FontWeight.w600, height: 1.35),
      bodyLarge: t(base.bodyLarge,
          size: UiTokens.textTitle, height: 1.5, spacing: -0.1),
      bodyMedium: t(base.bodyMedium,
          size: UiTokens.textBody, height: 1.5, spacing: -0.05),
      bodySmall:
          t(base.bodySmall, size: UiTokens.textMeta, height: 1.4).copyWith(
        color: scheme.onSurfaceVariant,
      ),
      labelLarge:
          t(base.labelLarge, size: UiTokens.textLabel, weight: FontWeight.w600),
      labelMedium: t(base.labelMedium,
          size: UiTokens.textCaption, weight: FontWeight.w600),
      labelSmall:
          t(base.labelSmall, size: UiTokens.textBadge, weight: FontWeight.w600),
    );
  }
}
