#!/usr/bin/env python3
"""F-Droid source-transform hook (no-op).

Historically this removed ``mobile_scanner`` (Google ML Kit) and replaced the QR
scanner with a manual paste-the-link field for F-Droid-style builds. The app now
uses ``flutter_zxing`` (zxing-cpp compiled from source) for QR scanning on every
build, so no ML Kit is present and no F-Droid-specific source transform is
needed. Kept as a no-op so existing build recipes that call it keep working.
"""
import argparse
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument('--root', type=Path, default=Path(__file__).resolve().parents[1])
parser.parse_args()
print('prepare_fdroid: nothing to do (QR scanner is already ML-Kit-free via flutter_zxing).')
