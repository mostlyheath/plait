import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { Automations } from '../src/automations/service.ts';
import { Store } from '../src/store.ts';
import { fixtureTime, visitHost } from './support/preview-83.ts';
import { fixtureDirectory } from './support/temp.ts';

test('preview.83 host state survives an upgrade and resave', async t => {
  const fixture = fileURLToPath(new URL('../../tests/fixtures/preview-83/', import.meta.url));
  const dir = await fixtureDirectory(join(tmpdir(), 'plait-upgrade-'));
  execFileSync('tar', ['-xzf', join(fixture, 'host.tar.gz'), '-C', dir], { stdio: 'inherit' });
  t.mock.method(Date, 'now', () => fixtureTime);
  const file = join(fixture, 'desktop/tabs.json');
  const tabs = JSON.parse(await readFile(file, 'utf8'));
  await visitHost(dir, 'upgrade', tabs);

  // Automations first shipped after .83. Keep a new definition through a rollback.
  const definition = {
    name: 'Review notes', instructions: 'Read the changes', target: { kind: 'project', checkout: '/tmp/plait-preview83-project' },
    harness: 'pi', provider: 'fixture', model_id: 'small', approval: 'ask', command_policy: 'trusted',
    schedule: { kind: 'hourly', minute: 15, timeZone: 'UTC' }, catch_up_ms: 0,
  };
  const open = () => new Automations(dir, async request => {
    if (request.op === 'admission_info') return { busy: false };
    assert.equal(request.op, 'create_admitted_thread');
    return { admission: { state: 'ready', thread_id: 'scheduled-review' } };
  });
  const service = open();
  let id: string;
  try {
    assert.deepEqual(await service.handle({ op: 'list_automations' }), { automations: [] });
    const created = await service.handle({ op: 'create_automation', request_id: 'schedule-review', definition }) as { automation: { id: string } };
    id = created.automation.id;
  } finally { await service.close(); }

  await visitHost(dir, 'reopen', tabs);
  const previous = process.env.PLAIT_PREVIEW_83;
  if (previous) {
    execFileSync(process.execPath, [join(previous, 'runtime/read-host.mjs'), dir, file], { stdio: 'inherit' });
    const store = new Store(dir);
    try { assert.equal(store.waitingInput('review', 'rollback-input').text, 'After rollback'); }
    finally { store.close(); }
  }
  const reopened = open();
  try {
    const { automation } = await reopened.handle({ op: 'get_automation', id }) as { automation: { state: string; definition: unknown; thread_id: string } };
    assert.equal(automation.state, 'active');
    assert.equal(automation.thread_id, 'scheduled-review');
    assert.deepEqual(automation.definition, definition);
  } finally { await reopened.close(); }
});
