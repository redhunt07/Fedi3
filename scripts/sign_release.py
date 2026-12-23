#!/usr/bin/env python3
"""Sign the checksums of a client release, or check their signature.

The signed text starts with the release tag, so that the files of an old
release cannot be offered again as a newer one. The app holds the public keys.
"""
import argparse
import base64
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
KEYS_FILE = ROOT / 'app/lib/services/release_keys.dart'
# SubjectPublicKeyInfo of a raw Ed25519 key.
SPKI_PREFIX = bytes.fromhex('302a300506032b6570032100')


def message(tag: str, checksums: bytes) -> bytes:
    if not re.fullmatch(r'v\d+\.\d+\.\d+', tag):
        raise ValueError('Invalid release tag')
    return f'fedi3-release {tag}\n'.encode() + checksums


def app_keys() -> list[bytes]:
    keys = [base64.b64decode(k) for k in
            re.findall(r"'([A-Za-z0-9+/]{43}=)'", KEYS_FILE.read_text())]
    if not keys:
        raise ValueError('The app has no release keys')
    return keys


def openssl(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(['openssl', 'pkeyutl', *args], capture_output=True)


def sign(tag: str, checksums: Path, private_key: str) -> bytes:
    with tempfile.TemporaryDirectory() as work:
        key, text, out = (Path(work) / n for n in ('key', 'text', 'sig'))
        key.touch(mode=0o600)
        key.write_text(private_key.strip() + '\n')
        text.write_bytes(message(tag, checksums.read_bytes()))
        done = openssl('-sign', '-rawin', '-inkey', str(key),
                       '-in', str(text), '-out', str(out))
        if done.returncode != 0:
            raise ValueError('The release key cannot sign')
        return out.read_bytes()


def verify(tag: str, checksums: Path, signature: bytes, keys: list[bytes]) -> bool:
    with tempfile.TemporaryDirectory() as work:
        key, text, sig = (Path(work) / n for n in ('key', 'text', 'sig'))
        text.write_bytes(message(tag, checksums.read_bytes()))
        sig.write_bytes(signature)
        for raw in keys:
            key.write_bytes(SPKI_PREFIX + raw)
            if openssl('-verify', '-rawin', '-pubin', '-keyform', 'DER',
                       '-inkey', str(key), '-in', str(text),
                       '-sigfile', str(sig)).returncode == 0:
                return True
    return False


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['sign', 'verify'])
    parser.add_argument('tag')
    parser.add_argument('checksums', type=Path)
    args = parser.parse_args()
    target = args.checksums.with_name(args.checksums.name + '.sig')
    if args.action == 'sign':
        private_key = os.environ.get('UPDATE_SIGNING_KEY', '')
        if not private_key.strip():
            print('UPDATE_SIGNING_KEY is required', file=sys.stderr)
            return 1
        target.write_bytes(
            base64.b64encode(sign(args.tag, args.checksums, private_key)) + b'\n')
    signature = base64.b64decode(target.read_bytes())
    if not verify(args.tag, args.checksums, signature, app_keys()):
        print('No key of the app accepts this signature', file=sys.stderr)
        return 1
    print(f'Signature of {args.tag} accepted')
    return 0


if __name__ == '__main__':
    sys.exit(main())
