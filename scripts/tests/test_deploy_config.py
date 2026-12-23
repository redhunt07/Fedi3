#!/usr/bin/env python3
"""Validate Compose contracts without reading production dotenv files."""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import yaml

ROOT = Path(__file__).resolve().parents[2]


def main():
    with tempfile.TemporaryDirectory(prefix='fedi3-compose-test-') as name:
        stage = Path(name)
        files = ['docker-compose.yml', 'deploy/turn/docker-compose.yml',
                 'deploy/p2p_infra/docker-compose.yml']
        for file in files:
            target = stage / file
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(ROOT / file, target)
        values = (ROOT / '.env.example').read_text()
        # Contract checks need every service visible regardless of the mode
        # selected in the template.
        values = re.sub(r'(?m)^COMPOSE_PROFILES=.*$',
                        'COMPOSE_PROFILES=relay,p2p,caddy,turn,search', values)
        values += ('\nFEDI3_DOMAIN=relay.example.invalid\nTURN_EXTERNAL_IP=198.51.100.1\n'
                   'FEDI3_NTFY_DOMAIN=ntfy.example.invalid\n'
                   'FEDI3_PUSH_DOMAIN=push.example.invalid\n')
        (stage / '.env').write_text(values)
        env = {k: v for k, v in os.environ.items()
               if not k.startswith(('FEDI3_', 'TURN_', 'P2P_', 'POSTGRES_', 'MEILI_'))}

        def config(file, profiles=None, overrides=None):
            # Explicit test dotenv + isolated project dir: no production secrets.
            call_env = dict(env)
            call_env.update(overrides or {})
            if profiles is not None:
                call_env['COMPOSE_PROFILES'] = profiles
            result = subprocess.run(['docker', 'compose', '--project-directory', str(stage),
                                     '--env-file', str(stage / '.env'), '-f', str(stage / file),
                                     'config', '--format', 'json'],
                                    env=call_env, capture_output=True, text=True, check=True)
            return json.loads(result.stdout)['services']

        assert set(config(files[0], 'p2p')) == {'p2p_infra'}
        assert set(config(files[0], 'relay')) == {'relay', 'postgres', 'dragonfly'}
        assert set(config(files[0], 'caddy')) == {'caddy'}
        assert set(config(files[0], 'relay,p2p,caddy')) == {
            'relay', 'postgres', 'dragonfly', 'p2p_infra', 'caddy'}
        root = config(files[0])
        # Caddy must receive the hostnames used by its optional push site blocks.
        caddy = root['caddy']['environment']
        assert caddy['FEDI3_NTFY_DOMAIN'] == 'ntfy.example.invalid'
        assert caddy['FEDI3_PUSH_DOMAIN'] == 'push.example.invalid'
        defaults = config(files[0], 'caddy', {
            'FEDI3_NTFY_DOMAIN': '', 'FEDI3_PUSH_DOMAIN': '',
        })['caddy']['environment']
        assert defaults['FEDI3_NTFY_DOMAIN'] == 'http://ntfy.invalid'
        assert defaults['FEDI3_PUSH_DOMAIN'] == 'http://push.invalid'
        relay = root['relay']['environment']
        pg = root['postgres']['environment']
        assert relay['FEDI3_RELAY_DB_URL'] == ''
        assert relay['FEDI3_RELAY_PG_PASSWORD'] == pg['POSTGRES_PASSWORD']
        assert relay['FEDI3_RELAY_PG_USER'] == pg['POSTGRES_USER']
        assert relay['FEDI3_RELAY_PG_DB'] == pg['POSTGRES_DB']
        turn = config(files[1])['coturn']
        # The turn entrypoint is a shell that reads its settings from the
        # container environment at runtime, so the contract is the exact env
        # key set plus the external IP reaching the command through env
        # substitution (the literal value no longer appears in the command).
        turn_env = {'TURN_PORT', 'TURN_SECRET', 'TURN_REALM', 'TURN_EXTERNAL_IP',
                    'TURN_EXTERNAL_HOST', 'TURN_PRIVATE_IP',
                    'TURN_MIN_PORT', 'TURN_MAX_PORT', 'TURN_USER', 'TURN_PASS'}
        for service in (root['turn'], turn):
            assert not service['image'].endswith(':latest')
            assert set(service['environment']) == turn_env
            assert service['environment']['TURN_EXTERNAL_IP'] == '198.51.100.1'
            assert str(service['mem_limit']) not in ('0', '') and service['healthcheck']['test']
            assert service['init'] is True
            command = ' '.join(service['command'])
            assert '--external-ip' in command and 'TURN_EXTERNAL_IP' in command
            assert '--denied-peer-ip' in command and '--no-tcp-relay' in command
        p2p = config(files[2])['fedi3_p2p_infra']
        for key in ['FEDI3_P2P_EXTERNAL_ADDR', 'FEDI3_P2P_PEER_ID_FILE',
                    'FEDI3_P2P_RELAY_MAX_CIRCUITS', 'FEDI3_P2P_RELAY_MAX_CIRCUITS_PER_PEER',
                    'FEDI3_P2P_RELAY_MAX_CIRCUIT_BYTES', 'FEDI3_P2P_RELAY_MAX_CIRCUIT_SECS']:
            assert root['p2p_infra']['environment'][key] == p2p['environment'][key]
        assert p2p['healthcheck']['test'][-1] == '--healthcheck'
        assert p2p['stop_grace_period'] in ('15s', 15_000_000_000)

    class UniqueLoader(yaml.SafeLoader):
        pass

    def unique_mapping(loader, node, deep=False):
        result = {}
        for key_node, value_node in node.value:
            key = loader.construct_object(key_node, deep=deep)
            if key in result:
                raise ValueError('Duplicate YAML key: ' + str(key))
            result[key] = loader.construct_object(value_node, deep=deep)
        return result

    UniqueLoader.add_constructor(yaml.resolver.BaseResolver.DEFAULT_MAPPING_TAG, unique_mapping)
    spec = yaml.load((ROOT / 'docs/openapi.yaml').read_text(), Loader=UniqueLoader)
    normalized = [re.sub(r'\{[^}]+\}', '{}', path) for path in spec['paths']]
    assert len(normalized) == len(set(normalized)), 'Ambiguous OpenAPI path templates'

    def check_refs(value):
        if isinstance(value, dict):
            ref = value.get('$ref')
            if ref and ref.startswith('#/'):
                target = spec
                for part in ref[2:].split('/'):
                    target = target[part.replace('~1', '/').replace('~0', '~')]
            for child in value.values():
                check_refs(child)
        elif isinstance(value, list):
            for child in value:
                check_refs(child)

    check_refs(spec)
    # Client-token routes in the spec must match the core allowlist (client_auth.rs).
    subprocess.run(
        [sys.executable, str(ROOT / 'scripts/check_openapi_client_scopes.py')], check=True
    )
    print('Compose credentials/health/limits and OpenAPI contracts passed')


if __name__ == '__main__':
    main()
