#!/usr/bin/env python3
"""Sign and publish a client release from the maintainer's computer.

CI prepares a draft release. `publish` compares the files of the draft with the
checksums kept by the CI run that built them, signs those checksums with a key
that never leaves this computer, and makes the release public.

The signed text starts with the release tag, so that the files of an old
release cannot be offered again as a newer one. The app holds the public keys.
"""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
KEYS_FILE = ROOT / 'app/lib/services/release_keys.dart'
DEFAULT_KEY = Path.home() / '.local/share/fedi3-release/update-signing-main.pem'
REPO = 'redhunt07/Fedi3'
ARTIFACT = 'Fedi3-checksums'
SIGNATURE = 'checksums.txt.sig'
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


def sign(tag: str, checksums: Path, key: Path) -> bytes:
    if key.stat().st_mode & 0o077:
        raise ValueError('Only its owner may read the release key: chmod 600')
    with tempfile.TemporaryDirectory() as work:
        text, out = (Path(work) / n for n in ('text', 'sig'))
        text.write_bytes(message(tag, checksums.read_bytes()))
        done = openssl('-sign', '-rawin', '-inkey', str(key),
                       '-in', str(text), '-out', str(out))
        if done.returncode != 0:
            raise ValueError('The release key cannot sign')
        signature = out.read_bytes()
    if not verify(tag, checksums, signature, app_keys()):
        raise ValueError('The app does not know this release key')
    return signature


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


def gh(*args: str) -> str:
    done = subprocess.run(['gh', *args], capture_output=True, text=True)
    if done.returncode != 0:
        raise ValueError(f'gh {args[0]} failed: {done.stderr.strip()}')
    return done.stdout


def find_draft(tag: str) -> dict:
    releases = json.loads(gh('api', f'repos/{REPO}/releases?per_page=30'))
    found = [r for r in releases if r['tag_name'] == tag]
    if len(found) != 1 or not found[0]['draft']:
        raise ValueError(f'There is no single draft of {tag}')
    if not re.fullmatch(r'[0-9a-f]{40}', found[0]['target_commitish']):
        raise ValueError('The draft does not name its commit')
    return found[0]


def check_assets(draft: dict, expected: dict[str, str]) -> None:
    assets = {a['name']: a.get('digest') for a in draft['assets']}
    if assets != {name: f'sha256:{digest}' for name, digest in expected.items()}:
        raise ValueError('The files of the draft are not the ones CI built')


def publish(tag: str, key: Path) -> None:
    message(tag, b'')
    draft = find_draft(tag)
    commit = draft['target_commitish']
    runs = json.loads(gh(
        'api', f'repos/{REPO}/actions/workflows/ci.yml/runs'
        f'?branch=codex/release/{tag}&head_sha={commit}&event=push&status=success'))
    if not runs['workflow_runs']:
        raise ValueError('No successful CI run built this draft')
    run = str(runs['workflow_runs'][0]['id'])
    with tempfile.TemporaryDirectory() as work:
        gh('run', 'download', run, '--repo', REPO, '--name', ARTIFACT, '--dir', work)
        checksums = Path(work) / 'checksums.txt'
        content = checksums.read_bytes()
        expected = {}
        for line in content.decode().splitlines():
            digest, name = re.fullmatch(r'([0-9a-f]{64})  (\S+)', line).groups()
            expected[name] = digest
        expected['checksums.txt'] = hashlib.sha256(content).hexdigest()
        # A signature left by an interrupted attempt is replaced below.
        draft['assets'] = [a for a in draft['assets'] if a['name'] != SIGNATURE]
        check_assets(draft, expected)

        signature = Path(work) / SIGNATURE
        signature.write_bytes(base64.b64encode(sign(tag, checksums, key)) + b'\n')
        gh('release', 'upload', tag, str(signature), '--repo', REPO, '--clobber')
        expected[SIGNATURE] = hashlib.sha256(signature.read_bytes()).hexdigest()
        check_assets(find_draft(tag), expected)
    gh('release', 'edit', tag, '--repo', REPO, '--draft=false', '--latest')
    print(f'{tag} is signed and public ({commit[:7]}, CI run {run})')


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    actions = parser.add_subparsers(dest='action', required=True)
    publishing = actions.add_parser('publish', help='sign the draft made by CI and publish it')
    publishing.add_argument('tag')
    publishing.add_argument('--key', type=Path, default=DEFAULT_KEY)
    checking = actions.add_parser('verify', help='check downloaded checksums')
    checking.add_argument('tag')
    checking.add_argument('checksums', type=Path)
    args = parser.parse_args()
    try:
        if args.action == 'publish':
            publish(args.tag, args.key)
            return 0
        signature = base64.b64decode(
            args.checksums.with_name(SIGNATURE).read_bytes())
        if not verify(args.tag, args.checksums, signature, app_keys()):
            raise ValueError('No key of the app accepts this signature')
        print(f'Signature of {args.tag} accepted')
        return 0
    except (OSError, ValueError, AttributeError) as error:
        print(f'Stopped: {error}', file=sys.stderr)
        return 1


if __name__ == '__main__':
    sys.exit(main())
