#!/usr/bin/env python3
"""Exercise the release signature with temporary keys."""
import base64
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts'))
import sign_release  # noqa: E402


def new_key(folder: Path, name: str) -> tuple[str, bytes]:
    path = folder / name
    subprocess.run(['openssl', 'genpkey', '-algorithm', 'ed25519', '-out', str(path)],
                   check=True, capture_output=True)
    public = subprocess.run(['openssl', 'pkey', '-in', str(path), '-pubout', '-outform', 'DER'],
                            check=True, capture_output=True).stdout
    return path.read_text(), public[-32:]


class SignRelease(unittest.TestCase):
    def test_signature_covers_key_version_and_checksums(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            private, public = new_key(folder, 'main')
            _, stranger = new_key(folder, 'other')
            checksums = folder / 'checksums.txt'
            checksums.write_text('0' * 64 + '  package\n')
            signature = sign_release.sign('v1.2.3', checksums, private)
            self.assertEqual(len(signature), 64)
            verify = sign_release.verify
            self.assertTrue(verify('v1.2.3', checksums, signature, [stranger, public]))
            self.assertFalse(verify('v1.2.3', checksums, signature, [stranger]))
            self.assertFalse(verify('v1.2.4', checksums, signature, [public]))
            checksums.write_text('1' * 64 + '  package\n')
            self.assertFalse(verify('v1.2.3', checksums, signature, [public]))

    def test_the_app_carries_a_main_and_a_backup_key(self):
        keys = sign_release.app_keys()
        self.assertEqual(len(set(keys)), 2)
        self.assertEqual({len(key) for key in keys}, {32})

    def test_a_missing_or_unknown_key_stops_the_release(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            private, _ = new_key(folder, 'unknown')
            checksums = folder / 'checksums.txt'
            checksums.write_text('0' * 64 + '  package\n')
            for key in ['', private]:
                done = subprocess.run(
                    [sys.executable, str(ROOT / 'scripts/sign_release.py'), 'sign', 'v1.2.3',
                     str(checksums)], capture_output=True, env={'PATH': '/usr/bin:/bin',
                                                                'UPDATE_SIGNING_KEY': key})
                self.assertEqual(done.returncode, 1)
                self.assertNotIn(b'PRIVATE', done.stdout + done.stderr)


if __name__ == '__main__':
    unittest.main()
