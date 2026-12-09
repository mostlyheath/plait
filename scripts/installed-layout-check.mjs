import { spawnSync } from 'node:child_process';
import { copyFile, cp, mkdir, mkdtemp, rm, symlink, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { installedFixture } from './installed-fixture.mjs';

const root = resolve(import.meta.dirname, '..');
const base = await mkdtemp(join(tmpdir(), 'plait-installed-layout-'));
try {
  const runtime = join(base, 'Host Release', 'runtime');
  await mkdir(runtime, { recursive: true });
  for (const name of ['src', 'package.json', 'node_modules']) {
    await cp(join(root, 'runtime', name), join(runtime, name), { recursive: true, verbatimSymlinks: true });
  }
  const fixture = await installedFixture(runtime, base);
  // A packaged host: outside target/, beside a component.json that names a
  // release. Tests that assume an untagged development build, or that lose
  // PLAIT_HOST_BINARY and fall back to target/debug, fail here as they do in
  // the release build's installed check.
  const built = resolve(process.env.PLAIT_HOST_BINARY ?? join(root, 'target/debug/plait-host'));
  const host = join(base, 'Host Release', 'bin', 'plait-host');
  await mkdir(join(base, 'Host Release', 'bin'), { recursive: true });
  await copyFile(built, host);
  // A packaged host runs its own bin/node and the runtime copied above.
  await symlink(process.execPath, join(base, 'Host Release', 'bin', 'node'));
  await writeFile(join(base, 'Host Release', 'component.json'), JSON.stringify({
    schema_version: 1, component: 'host', protocol_version: 1,
    release: '0.0.0-installed-check', build_id: 'installed-check',
  }));
  // thread-agents starts a host on a fixture scenario that loads test support, which the
  // installed copy of the fixture must find from outside runtime/test.
  const result = spawnSync(process.execPath, ['--test', 'test/host-unicode.test.ts', 'test/thread-agents.test.ts',
    'test/run-context.test.ts', 'test/host-drain.test.ts'], {
    cwd: join(root, 'runtime'), stdio: 'inherit',
    env: { ...process.env, PLAIT_TEST_RUNTIME: fixture,
      PLAIT_HOST_BINARY: host },
  });
  if (result.error) throw result.error;
  process.exitCode = result.status ?? 1;
} finally {
  await rm(base, { recursive: true, force: true });
}
