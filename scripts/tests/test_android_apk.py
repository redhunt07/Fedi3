#!/usr/bin/env python3
"""Regression tests for ABI/ELF package validation."""
import struct
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from verify_android_apk import ABI, REQUIRED, verify


class AndroidApkTest(unittest.TestCase):
    def make_apk(self, path, abi, *, omit=None, machine=None, other=None):
        elf_class, elf_machine = ABI[abi]
        header = bytearray(20)
        header[:6] = b"\x7fELF" + bytes([elf_class, 1])
        struct.pack_into("<H", header, 18, machine or elf_machine)
        with zipfile.ZipFile(path, "w") as archive:
            for name in REQUIRED - {omit}:
                archive.writestr(f"lib/{abi}/{name}", header)
            if other:
                archive.writestr(f"lib/{other}/libapp.so", header)

    def test_complete_arm32(self):
        with tempfile.TemporaryDirectory() as tmp:
            apk = Path(tmp) / "app.apk"
            self.make_apk(apk, "armeabi-v7a")
            verify(apk, "armeabi-v7a")

    def test_reject_missing_core(self):
        with tempfile.TemporaryDirectory() as tmp:
            apk = Path(tmp) / "app.apk"
            self.make_apk(apk, "armeabi-v7a", omit="libfedi3_core.so")
            with self.assertRaisesRegex(ValueError, "Missing native libraries"):
                verify(apk, "armeabi-v7a")

    def test_reject_wrong_elf(self):
        with tempfile.TemporaryDirectory() as tmp:
            apk = Path(tmp) / "app.apk"
            self.make_apk(apk, "armeabi-v7a", machine=183)
            with self.assertRaisesRegex(ValueError, "Incorrect ELF"):
                verify(apk, "armeabi-v7a")

    def test_reject_mixed_abis(self):
        with tempfile.TemporaryDirectory() as tmp:
            apk = Path(tmp) / "app.apk"
            self.make_apk(apk, "armeabi-v7a", other="arm64-v8a")
            with self.assertRaisesRegex(ValueError, "Native ABIs"):
                verify(apk, "armeabi-v7a")


if __name__ == "__main__":
    unittest.main()
