#!/usr/bin/env python3
"""Opt in to the founding's default agents using the active network wallet."""

import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib


class SetupFailure(RuntimeError):
    pass


class Client:
    def __init__(self, command):
        self.command = command

    def run(self, *args):
        ran = subprocess.run([*self.command, *map(str, args)], capture_output=True, text=True)
        if ran.returncode:
            raise SetupFailure(ran.stderr.strip() or ran.stdout.strip())
        return ran.stdout

    def query(self, program, value):
        return json.loads(self.run('query', program, json.dumps(value), '--confirmed'))

    def op(self, program, value):
        return json.loads(self.run('op', program, json.dumps(value), '--land'))


def configurations(front, assets, root):
    settings = tomllib.loads(front)
    for name in ('provider', 'model'):
        if not isinstance(settings.get(name), str) or not settings[name].strip():
            raise SetupFailure(f'model settings require {name}')
    tokens = settings.get('max_tokens')
    if type(tokens) is not int or tokens <= 0:
        raise SetupFailure('max_tokens must be positive, as harness requires')
    if 'single_conversation' in settings:
        raise SetupFailure('single_conversation is set per agent by setup: chief keeps one, '
                           'tech and reviewer keep one per task; leave it out of the model settings')
    paths = {'chief': f'{root}/chief.md', 'tech': f'{root}/templates/tech.md',
             'reviewer': f'{root}/templates/reviewer.md'}
    fronts = {'chief': f'{front.strip()}\nsingle_conversation = true',
              'tech': front.strip(), 'reviewer': front.strip()}
    rendered = []
    for role, path in paths.items():
        body = (assets / f'{role}.md').read_text()
        if not body.strip():
            raise SetupFailure(f'{role} prompt is empty')
        rendered.append((path, f'+++\n{fronts[role]}\n+++\n\n{body}'.encode()))
    return settings, rendered


def upload(client, rendered, chunk_size):
    changes = []
    with tempfile.TemporaryDirectory() as temporary:
        chunks = []
        for path, content in rendered:
            names = []
            for start in range(0, len(content), chunk_size):
                name = Path(temporary) / str(len(chunks))
                name.write_bytes(content[start:start + chunk_size])
                names.append(len(chunks))
                chunks.append(name)
            changes.append((path, len(content), names))
        lines = client.run('blob', 'put', *chunks, '--kind', 'chunk', '--wait').splitlines()
        identifiers = []
        for line in lines[:len(chunks)]:
            kind, digest = line.split(':', 1)
            bytes.fromhex(digest)
            identifiers.append({kind: digest})
        if len(identifiers) != len(chunks):
            raise SetupFailure('blob upload did not return every chunk identifier')
    return [{'put': {'path': path, 'exec': False, 'meta': [],
                     'content': {'chunks': {'size': size,
                                           'chunks': [identifiers[i] for i in names]}}}}
            for path, size, names in changes]


def install(client, settings, rendered, manifest):
    provider = settings['provider']
    ready = client.query('ducktape-industries/model', {'ready': {'provider': provider}})
    if not ready['ready']:
        raise SetupFailure(f'add a ready {provider} account to this network\'s model pool first')
    changes = upload(client, rendered, manifest['chunk_size'])
    installed = client.op('ducktape-industries/files', {'commit': {'base': None,
                                               'message': 'Install selected default agents',
                                               'changes': changes}})['returned']
    client.op('ducktape-industries/files', {'guard': {'path': manifest['root']}})
    key = {'program': 'ducktape-industries/files', 'key': bytes(manifest['guard_key']).hex()}
    record = client.query('ownership', {'record': key})['record']
    only_me = client.query('ownership', {'only_me': {'owner': record['owner']}})['only_me']
    if only_me is None:
        raise SetupFailure('no immutable owner-only policy exists for the setup account')
    client.op('ownership', {'relink': {**key, 'policy': only_me}})
    client.op('ducktape-industries/files', {'commit': {'base': installed,
                                  'message': 'Confirm selected agents under their owner-only guard',
                                  'changes': changes}})
    chief = client.op('identity', {'create_agent': {'name': 'chief'}})['returned']
    print(f'chief account: {chief}', flush=True)
    client.op('identity', {'set_script': {'account': chief,
                                        'script': {'calls': 'ducktape-industries/harness',
                                                   'config': rendered[0][0]}}})
    card = client.query('ducktape-industries/harness', {'card': {'agent': chief}})['agent']
    if 'provided' not in card['configured']:
        raise SetupFailure(f"harness cannot run chief: {card['configured']}")
    client.op('identity', {'set_manager': {'account': chief, 'manager': chief}})
    client.op('ownership', {'transfer': {**key, 'to': {'account': chief}}})
    account = client.query('identity', {'get': {'number': chief}})['account']
    owner = client.query('ownership', {'record': key})['record']['owner']
    if account['control']['program']['manager'] != chief or owner != {'account': chief}:
        raise SetupFailure('setup readback did not confirm chief self-management and file ownership')
    return chief


def main(argv=None):
    parser = argparse.ArgumentParser(description=(
        'Select the default agent set. Chief will manage itself; only a validator vote '
        'can change its manager or standing or add a signing key.'))
    parser.add_argument('--config', type=Path, required=True, help='network-local harness TOML settings')
    parser.add_argument('--workspace', type=Path)
    parser.add_argument('--node')
    parser.add_argument('--ducktape', default='ducktape')
    args = parser.parse_args(argv)
    command = [args.ducktape]
    if args.workspace:
        command += ['--workspace', str(args.workspace)]
    if args.node:
        command += ['--node', args.node]
    try:
        assets = Path(__file__).resolve().parent
        manifest = json.loads((assets / 'manifest.json').read_text())
        settings, rendered = configurations(args.config.read_text(), assets, manifest['root'])
        print('Selecting default agents: chief will manage itself; validator governance remains.', flush=True)
        chief = install(Client(command), settings, rendered, manifest)
        print(f'Ready: chief #{chief}. Worker templates: {manifest["root"]}/templates/')
        return 0
    except (SetupFailure, OSError, ValueError) as error:
        print(f'default agents: {error}\nSetup stopped without retrying. Inspect landed operations before recovery.', file=sys.stderr)
        return 1


if __name__ == '__main__':
    sys.exit(main())
