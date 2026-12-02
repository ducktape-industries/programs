"""Focused tests for the opt-in setup's data and account transitions."""

import contextlib
import importlib.util
import io
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location('setup_agents', Path(__file__).with_name('setup.py'))
setup = importlib.util.module_from_spec(spec)
spec.loader.exec_module(setup)


class Network:
    def __init__(self, fail=None, ready=1):
        self.calls = []
        self.fail = fail
        self.ready = ready
        self.owner = {'account': 4}
        self.manager = 4
        self.chunks = []

    def query(self, program, value):
        self.calls.append(('query', program, value))
        if 'ready' in value:
            return {'ready': self.ready}
        if 'record' in value:
            return {'record': {'owner': self.owner, 'policy': 9}}
        if 'only_me' in value:
            return {'only_me': 9}
        if 'card' in value:
            return {'agent': {'configured': {'provided': {}}}}
        if 'get' in value:
            return {'account': {'control': {'program': {'manager': self.manager}}}}
        raise AssertionError(value)

    def op(self, program, value):
        self.calls.append(('op', program, value))
        name = next(iter(value))
        if name == self.fail:
            raise setup.SetupFailure(f'{name} refused')
        if name == 'commit':
            if value[name]['base'] is not None and self.fail == 'guarded_commit':
                raise setup.SetupFailure('files changed before the guard landed')
            return {'landed': 1, 'returned': {'sha256': '1' * 64}}
        if name == 'create_agent':
            return {'landed': 1, 'returned': 71}
        if name == 'set_manager':
            self.manager = value[name]['manager']
        if name == 'transfer':
            self.owner = value[name]['to']
        return {'landed': 1}

    def run(self, *args):
        self.calls.append(('run', args))
        self.chunks = [Path(path).read_bytes() for path in args[2:-3]]
        return '\n'.join(f'sha256:{i:064x}' for i in range(len(self.chunks))) + '\nbundle held'


class SetupTests(unittest.TestCase):
    def prepared(self):
        assets = Path(__file__).parent
        return setup.configurations('provider="local"\nmodel="chosen"\nmax_tokens=1',
                                    assets, '/shared/agents/default')

    def install(self, network):
        settings, rendered = self.prepared()
        manifest = {'root': '/shared/agents/default', 'chunk_size': 100,
                    'guard_key': list(b'guard-key')}
        with contextlib.redirect_stdout(io.StringIO()):
            chief = setup.install(network, settings, rendered, manifest)
        return chief, rendered

    def test_selected_set_creates_only_chief_and_hands_it_both_controls(self):
        network = Network()
        chief, rendered = self.install(network)
        self.assertEqual(chief, 71)
        self.assertEqual(network.owner, {'account': chief})
        operations = [(call[1], call[2]) for call in network.calls if call[0] == 'op']
        names = [next(iter(value)) for _, value in operations]
        self.assertEqual(names, ['commit', 'guard', 'relink', 'commit', 'create_agent', 'set_script',
                                 'set_manager', 'transfer'])
        creation = [value for _, value in operations if 'create_agent' in value]
        self.assertEqual(creation, [{'create_agent': {'name': 'chief'}}])
        self.assertEqual(operations[-2][1]['set_manager'], {'account': chief, 'manager': chief})
        self.assertEqual(b''.join(network.chunks), b''.join(content for _, content in rendered))
        self.assertEqual(sum(call[0] == 'run' for call in network.calls), 1)
        for path, content in rendered:
            self.assertIn(path.rsplit('/', 1)[-1], ('chief.md', 'tech.md', 'reviewer.md'))
            self.assertIn(b'model="chosen"', content)

    def test_an_unserved_provider_stops_before_upload_or_account_creation(self):
        network = Network(ready=0)
        with self.assertRaises(setup.SetupFailure):
            self.install(network)
        self.assertEqual(len(network.calls), 1)

    def test_existing_files_stop_before_account_creation(self):
        network = Network(fail='commit')
        with self.assertRaises(setup.SetupFailure):
            self.install(network)
        self.assertFalse(any('create_agent' in call[-1] for call in network.calls))

    def test_changed_files_before_the_guard_stop_before_account_creation(self):
        network = Network(fail='guarded_commit')
        with self.assertRaises(setup.SetupFailure):
            self.install(network)
        operations = [call[-1] for call in network.calls if call[0] == 'op']
        commits = [value['commit'] for value in operations if 'commit' in value]
        self.assertEqual(len(commits), 2)
        self.assertEqual(commits[1]['base'], {'sha256': '1' * 64})
        self.assertIn('relink', operations[-2])
        self.assertFalse(any('create_agent' in value for value in operations))

    def test_script_failure_does_not_transfer_or_self_manage(self):
        network = Network(fail='set_script')
        with self.assertRaises(setup.SetupFailure):
            self.install(network)
        self.assertFalse(any('set_manager' in call[-1] for call in network.calls))
        self.assertEqual(network.owner, {'account': 4})

    def test_chief_alone_keeps_a_single_conversation_and_the_settings_cannot_name_it(self):
        def fronts(rendered):
            return {path.rsplit('/', 1)[-1]: setup.tomllib.loads(content.decode().split('+++')[1])
                    for path, content in rendered}
        _, rendered = self.prepared()
        read = fronts(rendered)
        self.assertIs(read['chief.md']['single_conversation'], True)
        self.assertNotIn('single_conversation', read['tech.md'])
        self.assertNotIn('single_conversation', read['reviewer.md'])
        for named in ('true', 'false'):
            with self.assertRaises(setup.SetupFailure):
                setup.configurations(f'provider="local"\nmodel="chosen"\nmax_tokens=1\nsingle_conversation={named}',
                                     Path(__file__).parent, '/shared/agents/default')

    def test_invalid_model_settings_are_rejected_locally(self):
        for front in ('model="a"', 'provider="a"\nmodel="b"\nmax_tokens=0'):
            with self.assertRaises(setup.SetupFailure):
                setup.configurations(front, Path(__file__).parent, '/root')


if __name__ == '__main__':
    unittest.main()
