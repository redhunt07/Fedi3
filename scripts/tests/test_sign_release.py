#!/usr/bin/env python3
"""Exercise the release signature with temporary keys."""
import base64
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts'))
import sign_release  # noqa: E402


def new_key(folder: Path, name: str) -> tuple[Path, bytes]:
    path = folder / name
    subprocess.run(['openssl', 'genpkey', '-algorithm', 'ed25519', '-out', str(path)],
                   check=True, capture_output=True)
    public = subprocess.run(['openssl', 'pkey', '-in', str(path), '-pubout', '-outform', 'DER'],
                            check=True, capture_output=True).stdout
    path.chmod(0o600)
    return path, public[-32:]


class SignRelease(unittest.TestCase):
    def test_signature_covers_key_version_and_checksums(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            private, public = new_key(folder, 'main')
            _, stranger = new_key(folder, 'other')
            checksums = folder / 'checksums.txt'
            checksums.write_text('0' * 64 + '  package\n')
            with mock.patch.object(sign_release, 'app_keys', return_value=[public]):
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

    def test_refuses_an_unknown_or_exposed_key(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            private, public = new_key(folder, 'key')
            checksums = folder / 'checksums.txt'
            checksums.write_text('0' * 64 + '  package\n')
            with self.assertRaisesRegex(ValueError, 'does not know'):
                sign_release.sign('v1.2.3', checksums, private)
            private.chmod(0o644)
            with mock.patch.object(sign_release, 'app_keys', return_value=[public]), \
                    self.assertRaisesRegex(ValueError, 'chmod 600'):
                sign_release.sign('v1.2.3', checksums, private)


class FakeGitHub:
    """Answers the few `gh` calls of a publication."""

    def __init__(self, built: str):
        self.built = built.encode()
        self.assets = {'package': 'a' * 64, 'checksums.txt': hashlib.sha256(self.built).hexdigest()}
        self.draft = True
        self.runs = [{'id': 7}]
        self.signature = b''

    def __call__(self, *args: str) -> str:
        if args[0] == 'api' and '/releases?' in args[1]:
            return json.dumps([{'tag_name': 'v1.2.3', 'draft': self.draft, 'target_commitish': 'c' * 40,
                                'assets': [{'name': n, 'digest': f'sha256:{d}'} for n, d in self.assets.items()]}])
        if args[0] == 'api':
            assert 'head_sha=' + 'c' * 40 in args[1] and 'status=success' in args[1]
            return json.dumps({'workflow_runs': self.runs})
        if args[:2] == ('run', 'download'):
            (Path(args[-1]) / 'checksums.txt').write_bytes(self.built)
        elif args[:2] == ('release', 'upload'):
            self.signature = Path(args[3]).read_bytes()
            self.assets['checksums.txt.sig'] = hashlib.sha256(self.signature).hexdigest()
        elif args[:2] == ('release', 'edit'):
            assert '--draft=false' in args
            self.draft = False
        else:
            raise AssertionError(args)
        return ''


class Publish(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.key, public = new_key(Path(folder.name), 'key')
        self.github = FakeGitHub('a' * 64 + '  package\n')
        for name, value in [('gh', self.github), ('app_keys', lambda: [public])]:
            patch = mock.patch.object(sign_release, name, value)
            patch.start()
            self.addCleanup(patch.stop)
        self.public = public

    def test_signs_what_ci_built_and_publishes_it(self):
        sign_release.publish('v1.2.3', self.key)
        self.assertFalse(self.github.draft)
        with tempfile.TemporaryDirectory() as work:
            checksums = Path(work) / 'checksums.txt'
            checksums.write_bytes(self.github.built)
            self.assertTrue(sign_release.verify(
                'v1.2.3', checksums, base64.b64decode(self.github.signature), [self.public]))

    def test_a_changed_draft_stays_private_and_unsigned(self):
        changes = [
            lambda g: g.assets.update(package='b' * 64),
            lambda g: g.assets.update({'checksums.txt': 'b' * 64}),
            lambda g: g.assets.update(extra='b' * 64),
            lambda g: g.assets.pop('package'),
            lambda g: g.runs.clear(),
        ]
        for change in changes:
            github = FakeGitHub('a' * 64 + '  package\n')
            change(github)
            with mock.patch.object(sign_release, 'gh', github), self.assertRaises(ValueError):
                sign_release.publish('v1.2.3', self.key)
            self.assertTrue(github.draft)
            self.assertEqual(github.signature, b'')

    def test_a_public_release_is_never_touched(self):
        self.github.draft = False
        with self.assertRaisesRegex(ValueError, 'no single draft'):
            sign_release.publish('v1.2.3', self.key)


if __name__ == '__main__':
    unittest.main()
