import 'package:flutter_zxing/flutter_zxing.dart';
import 'package:material_ui/material_ui.dart';

/// Live QR scanner for device pairing, contact verification and invites.
///
/// Backed by flutter_zxing (zxing-cpp compiled from source via FFI): no Google
/// ML Kit and no Play Services, so the camera scanner is fully free software on
/// every build. Keeps the contract the screens rely on: a camera preview that
/// reports the decoded text through [onCode], running only while [enabled].
class PairingScanner extends StatelessWidget {
  const PairingScanner(
      {super.key, required this.enabled, required this.onCode});
  final bool enabled;
  final ValueChanged<String> onCode;

  @override
  Widget build(BuildContext context) {
    // Mount the camera only while enabled; unmounting releases it, matching the
    // previous start()/stop() behaviour the screens drive via `enabled`.
    if (!enabled) {
      return const ColoredBox(color: Color(0xFF000000));
    }
    return ReaderWidget(
      codeFormat: Format.qrCode,
      tryHarder: true,
      tryInverted: true,
      // Bare preview, as before: no flashlight/gallery/toggle buttons or overlay
      // so the widget drops cleanly into each screen's existing layout.
      showScannerOverlay: false,
      showFlashlight: false,
      showToggleCamera: false,
      showGallery: false,
      scanDelay: const Duration(milliseconds: 300),
      onScan: (code) {
        final text = code.text;
        if (code.isValid && text != null && text.isNotEmpty) {
          onCode(text);
        }
      },
    );
  }
}
