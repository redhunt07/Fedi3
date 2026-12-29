import 'package:flutter_zxing/flutter_zxing.dart';
import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import 'fedi3_ui.dart';

/// Live QR scanner for device pairing, contact verification and invites.
///
/// Backed by flutter_zxing (zxing-cpp compiled from source via FFI): no Google
/// ML Kit and no Play Services, so the camera scanner is fully free software on
/// every build. Keeps the contract the screens rely on: a camera preview that
/// reports the decoded text through [onCode], running only while [enabled].
class PairingScanner extends StatefulWidget {
  const PairingScanner(
      {super.key, required this.enabled, required this.onCode});
  final bool enabled;
  final ValueChanged<String> onCode;

  @override
  State<PairingScanner> createState() => _PairingScannerState();
}

class _PairingScannerState extends State<PairingScanner> {
  /// A code in view is reported again and again, this far apart, so that a
  /// screen that was busy at the first report still gets it.
  static const _reportEvery = Duration(milliseconds: 300);

  ScannerController? _controller;
  DateTime _lastReport = DateTime.fromMillisecondsSinceEpoch(0);

  ScannerController _newController() => ScannerController(
        formats: const {BarcodeFormat.qrCode},
        // Also rotated, inverted and small codes, as before.
        options: const ReaderOptions(),
        detection: DetectionMode.continuous,
        scanWindow: const ScanWindow.full(),
        autoZoom: false,
      );

  void _onDetect(BarcodeCapture capture) {
    final text = capture.barcode.text;
    if (text.isEmpty) return;
    final now = DateTime.now();
    if (now.difference(_lastReport) < _reportEvery) return;
    _lastReport = now;
    widget.onCode(text);
  }

  @override
  void dispose() {
    _controller?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    // The camera is open only while enabled: the screens turn the scanner off
    // to release it.
    if (!widget.enabled) {
      final old = _controller;
      _controller = null;
      if (old != null) {
        // After the frame: the preview that used it is still being removed.
        WidgetsBinding.instance.addPostFrameCallback((_) => old.dispose());
      }
      return const ColoredBox(color: Color(0xFF000000));
    }
    // Bare preview: no window, buttons or outlines, so the widget drops into
    // each screen's own layout.
    return BarcodeScanner(
      controller: _controller ??= _newController(),
      onDetect: _onDetect,
      overlayBuilder: (context, layout) => const SizedBox.shrink(),
      // In the colours of the app: the library's own card is a light one.
      errorBuilder: (context, error) => ColoredBox(
        color: Theme.of(context).colorScheme.surface,
        child: Center(
          child: SingleChildScrollView(
            child: EmptyState(
              icon: Icons.no_photography_outlined,
              title: context.l10n.scanCameraUnavailable,
              message: context.l10n.scanCameraUnavailableHint,
              action: OutlinedButton(
                onPressed: () => _controller?.start(),
                child: Text(context.l10n.retry),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
