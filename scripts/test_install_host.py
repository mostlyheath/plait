import hashlib
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile
import unittest

ROOT = Path(__file__).resolve().parent.parent
BUILD = '1.2.3-' + 'a' * 20
REVISION = 'b' * 40
TAG = 'v1.2.3-preview.1'


class HostInstallTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.home = self.root / 'home'
        self.home.mkdir()
        self.assets = self.root / 'assets'
        self.assets.mkdir()
        self.bin = self.root / 'bin'
        self.bin.mkdir()
        (self.bin / 'uname').write_text('#!/bin/sh\n[ "$1" = -s ] && echo Linux || echo "${TEST_ARCH:-x86_64}"\n')
        (self.bin / 'loginctl').write_text('#!/bin/sh\necho Linger=no\n')
        (self.bin / 'systemctl').write_text(
            '#!/bin/sh\necho "$*" >> "$HOME/systemctl-calls"\n'
            '[ "$2" = is-active ] && [ -n "${TEST_EXECSTART:-}" ] && exit 0\n'
            '[ "$2" = show ] && { echo "{ path=$TEST_EXECSTART ; }"; exit 0; }\n'
            '[ "$2" = is-active ] && exit 3\nexit 0\n')
        (self.bin / 'curl').write_text(
            '#!/bin/sh\nwhile [ "$#" -gt 0 ]; do\n'
            '  case "$1" in https://*) url=$1 ;; --output) shift; output=$1 ;; esac\n'
            '  shift\ndone\n'
            'case "$url" in\n'
            '  https://api.github.com/repos/mostlyheath/plait/*) asset=${url#*/mostlyheath/plait/} ;;\n'
            '  https://github.com/mostlyheath/plait/releases/download/*) asset=${url#*/plait/releases/} ;;\n'
            '  *) exit 1 ;;\nesac\ncp "$TEST_ASSETS/$asset" "$output"\n')
        for path in self.bin.iterdir():
            path.chmod(0o755)
        source = self.root / 'source' / BUILD
        (source / 'bin').mkdir(parents=True)
        host = source / 'bin/plait-host'
        host.write_text('#!/bin/sh\nprintf "%s\\n" "$@" >> "$HOME/calls"\n'
                        'if [ "$1" = install-service ]; then\n'
                        '  units="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"\n'
                        '  mkdir -p "$units"\n'
                        '  echo "[Service]" > "$units/plait-host.service"\n'
                        '  echo "ExecStart=\\"$0\\" run-user" >> "$units/plait-host.service"\n'
                        '  if [ -n "${TEST_READONLY_BIN:-}" ]; then chmod 555 "$HOME/.local/bin"; fi\n'
                        'fi\n'
                        '[ "$1" = active-runs ] && echo "${TEST_ACTIVE_RUNS:-0}"\nexit 0\n')
        host.chmod(0o755)
        cli = source / 'bin/plait'
        cli.write_text('#!/bin/sh\necho plait\n')
        cli.chmod(0o755)
        (source / 'bin/node').write_text('node')
        (source / 'runtime').mkdir()
        (source / 'component.json').write_text('{}')
        self.source = source
        self.name = f'Plait-Host-1.2.3-{REVISION[:12]}-linux-x86_64.tar.gz'
        self.release = self.assets / 'download' / TAG
        self.release.mkdir(parents=True)
        self.pack_release()
        (self.assets / 'releases?per_page=1').write_text(json.dumps([{'tag_name': TAG}]))
        self.script = ROOT / "scripts/install.sh"
        self.env = {**os.environ, 'HOME': str(self.home), 'USER': 'test',
                    'PATH': str(self.bin) + ':/usr/bin:/bin', 'TEST_ASSETS': str(self.assets)}
        self.env.pop('XDG_CONFIG_HOME', None)

    def pack_release(self):
        with tarfile.open(self.release / self.name, 'w:gz') as archive:
            archive.add(self.source, arcname=BUILD)
        self.digest = hashlib.sha256((self.release / self.name).read_bytes()).hexdigest()
        self.manifest = {'schema_version': 2, 'component': 'host', 'tag': TAG, 'build_id': BUILD,
                         'artifacts': {'linux-x86_64': {'name': self.name, 'sha256': self.digest}}}
        self.write_manifest()

    def write_manifest(self):
        (self.release / 'update-host-linux-x86_64.json').write_text(json.dumps(self.manifest))

    def run_install(self):
        return subprocess.run(['bash', str(self.script), '--host'], env=self.env,
                              text=True, capture_output=True)

    def test_success_and_repeat_keep_existing_release(self):
        result = self.run_install()
        self.assertEqual(result.returncode, 0, result.stderr)
        installed = self.home / '.local/share/plait-host/releases' / BUILD
        self.assertEqual((self.home / '.local/bin/plait-host').resolve(), installed / 'bin/plait-host')
        self.assertEqual((self.home / '.local/bin/plait').resolve(), installed / 'bin/plait')
        self.assertIn('publisher signature', result.stdout)
        self.assertIn('enable-linger', result.stdout)
        self.assertIn('not on PATH', result.stdout)
        (installed / 'marker').write_text('kept')
        result = self.run_install()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((installed / 'marker').read_text(), 'kept')
        self.assertEqual((self.home / 'calls').read_text().splitlines(), ['install-service'] * 2)

    def test_checksum_mismatch_preserves_existing_install(self):
        old = self.home / '.local/share/plait-host/releases/old'
        old.mkdir(parents=True)
        (old / 'marker').write_text('untouched')
        self.manifest['artifacts']['linux-x86_64']['sha256'] = '0' * 64
        self.write_manifest()
        result = self.run_install()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('checksum', result.stderr)
        self.assertEqual((old / 'marker').read_text(), 'untouched')
        self.assertFalse((old.parent / BUILD).exists())
        self.assertFalse((self.home / '.local/bin/plait-host').exists())

    def test_another_installed_build_is_left_to_the_updater(self):
        old = self.home / '.local/share/plait-host/releases' / ('1.2.2-' + 'c' * 20) / 'bin'
        old.mkdir(parents=True)
        (self.home / '.local/bin').mkdir(parents=True)
        (self.home / '.local/bin/plait-host').symlink_to(old / 'plait-host')
        result = self.run_install()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('plait-host update', result.stderr)
        self.assertFalse((old.parent.parent / BUILD).exists())

    def source_link(self):
        source = self.root / 'checkout/target/release/plait-host'
        source.parent.mkdir(parents=True)
        source.write_text('source')
        link = self.home / '.local/bin/plait-host'
        link.parent.mkdir(parents=True)
        link.symlink_to(source)
        return link, source

    def test_source_migration_restarts_services(self):
        link, source = self.source_link()
        self.env['TEST_EXECSTART'] = str(source)
        tailnet = self.home / '.config/systemd/user/plait-host-tailnet.service'
        tailnet.parent.mkdir(parents=True)
        tailnet.write_text('[Service]\nExecStart="/source/plait-host" serve --tailnet\n')
        result = self.run_install()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(link.resolve(), self.home / '.local/share/plait-host/releases' / BUILD / 'bin/plait-host')
        self.assertEqual(
            (self.home / '.local/bin/plait').resolve(),
            self.home / '.local/share/plait-host/releases' / BUILD / 'bin/plait',
        )
        calls = (self.home / 'systemctl-calls').read_text()
        self.assertIn('--user restart plait-host.service', calls)
        self.assertIn('--user try-restart plait-host-tailnet.service', calls)
        self.assertIn(str(link.resolve()), tailnet.read_text())
        self.assertIn('data in ~/.local/share/plait was kept', result.stdout)

    def test_source_migration_leaves_disabled_listener_stopped(self):
        link, _ = self.source_link()
        config = self.root / 'custom config'
        self.env['XDG_CONFIG_HOME'] = str(config)
        tailnet = config / 'systemd/user/plait-host-tailnet.service'
        tailnet.parent.mkdir(parents=True)
        original = (b'[Service]\r\nExecStart=/unused\r\nExecStart=\r\n'
                    b'  ExecStart = "/source host/plait-host" serve --store "/my store"\t--tailnet --port 8123\r\n'
                    b'Restart=no\r\n')
        tailnet.write_bytes(original)
        result = self.run_install()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(tailnet.read_bytes(), original.replace(b'/source host/plait-host', os.fsencode(link.resolve())))
        self.assertNotIn('--tailnet', (self.home / 'calls').read_text())
        self.assertEqual((self.home / 'systemctl-calls').read_text().splitlines(), [
            '--user is-active --quiet plait-host.service',
            '--user restart plait-host.service',
            '--user daemon-reload',
            '--user try-restart plait-host-tailnet.service',
        ])

    def test_source_migration_warns_and_skips_ambiguous_listener(self):
        link, source = self.source_link()
        listener = self.home / '.config/systemd/user/plait-host-tailnet.service'
        listener.parent.mkdir(parents=True)
        original = b'[Service]\nExecStart=/old/plait-host serve --tailnet\nExecStart=/custom\n'
        listener.write_bytes(original)
        result = self.run_install()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('Warning:', result.stderr)
        self.assertNotEqual(link.resolve(), source)
        self.assertEqual(listener.read_bytes(), original)
        self.assertNotIn('try-restart', (self.home / 'systemctl-calls').read_text())

    def test_source_migration_refuses_linked_listener(self):
        self.source_link()
        target = self.home / 'personal.service'
        original = b'[Service]\nExecStart=/old/plait-host serve --tailnet\n'
        target.write_bytes(original)
        listener = self.home / '.config/systemd/user/plait-host-tailnet.service'
        listener.parent.mkdir(parents=True)
        listener.symlink_to(target)
        result = self.run_install()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('Warning:', result.stderr)
        self.assertEqual(listener.readlink(), target)
        self.assertEqual(target.read_bytes(), original)
        self.assertNotIn('try-restart', (self.home / 'systemctl-calls').read_text())

    def test_source_migration_preserves_mask(self):
        self.source_link()
        listener = self.home / '.config/systemd/user/plait-host-tailnet.service'
        listener.parent.mkdir(parents=True)
        listener.symlink_to('/dev/null')
        result = self.run_install()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(os.readlink(listener), '/dev/null')
        self.assertNotIn('--tailnet', (self.home / 'calls').read_text())
        self.assertNotIn('plait-host-tailnet.service', (self.home / 'systemctl-calls').read_text())

    def test_source_migration_refuses_active_runs(self):
        link, source = self.source_link()
        self.env['TEST_ACTIVE_RUNS'] = '2'
        result = self.run_install()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('2 active runs', result.stderr)
        self.assertEqual(link.resolve(), source)
        self.assertNotIn('restart', (self.home / 'systemctl-calls').read_text())

    def test_running_source_service_without_link_is_migrated(self):
        self.env['TEST_EXECSTART'] = str(self.root / 'checkout/target/release/plait-host')
        result = self.run_install()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('--user restart plait-host.service', (self.home / 'systemctl-calls').read_text())

    def test_unsupported_architecture(self):
        self.env['TEST_ARCH'] = 'riscv64'
        result = self.run_install()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('x86_64 and arm64', result.stderr)
        self.assertFalse((self.home / '.local').exists())

    def test_older_package_without_plait_handles_existing_links(self):
        (self.source / 'bin/plait').unlink()
        self.pack_release()
        bin_dir = self.home / '.local/bin'
        bin_dir.mkdir(parents=True)
        # A symlink pointing into our releases dir is removed so it never dangles.
        stale = self.home / '.local/share/plait-host/releases' / ('1.2.2-' + 'c' * 20) / 'bin/plait'
        (bin_dir / 'plait').symlink_to(stale)
        result = self.run_install()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(
            (bin_dir / 'plait-host').resolve(),
            self.home / '.local/share/plait-host/releases' / BUILD / 'bin/plait-host',
        )
        self.assertFalse((bin_dir / 'plait').exists() or (bin_dir / 'plait').is_symlink())

        # A symlink pointing outside our releases dir is left untouched.
        foreign = self.root / 'other/plait'
        (bin_dir / 'plait').symlink_to(foreign)
        result = self.run_install()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((bin_dir / 'plait').readlink(), foreign)

        # A regular file at ~/.local/bin/plait is left untouched.
        (bin_dir / 'plait').unlink()
        (bin_dir / 'plait').write_text('custom binary')
        result = self.run_install()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((bin_dir / 'plait').read_text(), 'custom binary')

    def test_foreign_plait_is_left_untouched_with_warning(self):
        bin_dir = self.home / '.local/bin'
        bin_dir.mkdir(parents=True)
        expected_host = self.home / '.local/share/plait-host/releases' / BUILD / 'bin/plait-host'

        # Regular file is left untouched and prints a warning without failing install.
        (bin_dir / 'plait').write_text('custom binary')
        result = self.run_install()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((bin_dir / 'plait-host').resolve(), expected_host)
        self.assertEqual((bin_dir / 'plait').read_text(), 'custom binary')
        self.assertIn('Warning:', result.stderr)

        # Foreign symlink is left untouched and prints a warning.
        (bin_dir / 'plait').unlink()
        foreign = self.root / 'other/plait'
        (bin_dir / 'plait').symlink_to(foreign)
        result = self.run_install()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((bin_dir / 'plait').readlink(), foreign)
        self.assertIn('Warning:', result.stderr)

        # Directory at ~/.local/bin/plait is left untouched and prints a warning.
        (bin_dir / 'plait').unlink()
        (bin_dir / 'plait').mkdir()
        result = self.run_install()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue((bin_dir / 'plait').is_dir())
        self.assertIn('Warning:', result.stderr)

    def test_relative_plait_link_into_releases_is_replaced(self):
        bin_dir = self.home / '.local/bin'
        bin_dir.mkdir(parents=True)
        (bin_dir / 'plait').symlink_to('../share/plait-host/releases/1.2.2-' + 'c' * 20 + '/bin/plait')
        result = self.run_install()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(
            (bin_dir / 'plait').resolve(),
            self.home / '.local/share/plait-host/releases' / BUILD / 'bin/plait',
        )
        self.assertNotIn('Warning:', result.stderr)

    def test_plait_link_failure_warns_without_failing_install(self):
        if os.geteuid() == 0:
            self.skipTest('root ignores directory write bits')
        bin_dir = self.home / '.local/bin'
        self.addCleanup(lambda: bin_dir.chmod(0o755) if bin_dir.exists() else None)
        self.env['TEST_READONLY_BIN'] = '1'
        result = self.run_install()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(
            (bin_dir / 'plait-host').resolve(),
            self.home / '.local/share/plait-host/releases' / BUILD / 'bin/plait-host',
        )
        self.assertFalse((bin_dir / 'plait').exists() or (bin_dir / 'plait').is_symlink())
        self.assertIn('Warning:', result.stderr)
        self.assertEqual((self.home / 'calls').read_text().splitlines(), ['install-service'])


if __name__ == '__main__':
    unittest.main()
