import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { setImmediate } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { validateAdmission } from '../src/admission.ts';
import { Automations } from '../src/automations/service.ts';
import { ClaudeAgents } from '../src/claude/agents.ts';
import type { Snapshot } from '../src/protocol.ts';
import { Store } from '../src/store.ts';
import { ThreadAgents } from '../src/thread-agents.ts';
import { Workspace } from '../src/workspace.ts';
import { checkout, fingerprint, fixtureTime, visitHost } from './support/preview-83.ts';
import { fixtureDirectory } from './support/temp.ts';

const scheduled = 'scheduled-review';
const definition = {
  name: 'Review notes', instructions: 'Read the changes', target: { kind: 'project', checkout },
  harness: 'claude', provider: 'claude', model_id: 'default', mode: 'ask', approval: 'ask', command_policy: 'trusted',
  schedule: { kind: 'hourly', minute: 15, timeZone: 'UTC' }, catch_up_ms: 0,
};

async function createAutomation(dir: string, store: Store) {
  // Script placement in the fixture's logical checkout, but commit the actual thread and receipt.
  const service = new Automations(dir, async request => {
    if (request.op === 'admission_info') return { busy: false };
    const placement = validateAdmission(request);
    assert.equal(placement.op, 'create_admitted_thread');
    const { checkout, harness, provider, model_id, mode, request_id } = placement;
    const thread: Snapshot = {
      id: scheduled, title: 'Scheduled review', checkout, model: { provider, model_id }, harness: { id: harness, version: null, mode },
      status: 'idle', messages: [], tools: [], live_text: '', pending_approval: null, error: null, truncated: false,
    };
    store.admit('create', request_id, placement, { thread }, thread, store.rootIdentity('review'), [], 'git');
    return { admission: { state: 'ready', thread_id: thread.id } };
  });
  try {
    assert.deepEqual(await service.handle({ op: 'list_automations' }), { automations: [] });
    const created = await service.handle({ op: 'create_automation', request_id: 'schedule-review', definition }) as { automation: { id: string } };
    return created.automation.id;
  } finally { await service.close(); }
}

function recordAgent(store: Store) {
  const agents = new ThreadAgents(store);
  const thread = store.get(scheduled);
  store.admit(scheduled, 'upgrade', 'Before rollback', { accepted: true }, thread);
  store.createRun('run-upgrade', scheduled, 'upgrade', 'claude');
  const recorder = agents.record(scheduled, 'request-upgrade', () => {});
  const tracker = new ClaudeAgents('request-upgrade', changes => recorder.update(changes));
  const common = { type: 'system', task_id: 'notes', session_id: 'scheduled-session' } as const;
  tracker.apply({ ...common, uuid: '00000000-0000-4000-8000-000000000003', subtype: 'task_started', task_type: 'local_agent', description: 'Inspect notes' });
  tracker.apply({ ...common, uuid: '00000000-0000-4000-8000-000000000004', subtype: 'task_notification', status: 'completed', summary: 'Checked notes', output_file: '' });
  agents.finish(scheduled);
  store.saveRunEvent('run-upgrade', 1, thread, { finished: true, state: 'dead' });
}

// Both .83 and the current writer supply consumed explicitly. Exercise the two
// fallback triggers with the shape of older writes, then restore the actual queue.
function checkConsumedTriggers(store: Store) {
  const db = store.db;
  const marker = db.prepare("SELECT consumed FROM requests WHERE scope='review' AND id=?");
  db.exec('SAVEPOINT older_request_writer');
  try {
    db.exec(`INSERT INTO requests(scope,id,hash,result,input)
      SELECT scope,'legacy-start',hash,result,input FROM requests WHERE scope='review' AND id='follow-up'`);
    assert.equal(marker.get('legacy-start')?.consumed, 'started');
    db.exec("UPDATE requests SET entry=3,state=NULL WHERE scope='review' AND id='follow-up'");
    assert.equal(marker.get('follow-up')?.consumed, 'steered');
  } finally { db.exec('ROLLBACK TO older_request_writer; RELEASE older_request_writer'); }
}

async function writeUpgrade(dir: string) {
  const store = new Store(dir);
  try {
    const id = await createAutomation(dir, store);
    recordAgent(store);
    checkConsumedTriggers(store);
    store.save(store.get('review'), 0, true);
    // Supply the checkout observation. Workspace performs the normal async write.
    const workspace = new Workspace(store, () => {}, async () => ({ vcs: 'git', fingerprint }));
    await setImmediate();
    assert.deepEqual(workspace.view().projects[0].fingerprint, fingerprint);
    return id;
  } finally { store.close(); }
}

async function checkUpgrade(dir: string, id: string, rolledBack: boolean) {
  const store = new Store(dir);
  const service = new Automations(dir, async () => assert.fail('Reading an automation requested placement'));
  try {
    const { automation } = await service.handle({ op: 'get_automation', id }) as { automation: { state: string; definition: unknown; thread_id: string } };
    assert.equal(automation.state, 'active');
    assert.deepEqual(automation.definition, definition);
    const thread = store.get(automation.thread_id);
    assert.equal(thread.id, scheduled);
    const messages = [['request-upgrade', 'user', 'Before rollback']];
    if (rolledBack) messages.push(['request-rollback-run', 'user', 'Continue the review']);
    assert.deepEqual(thread.messages.map(m => [m.id, m.role, m.text]), messages);
    assert.deepEqual(store.summaries({ pinnedOnly: true, limit: 10, archived: false }).threads.map(t => t.id), ['review']);
    assert.deepEqual(new Workspace(store, () => {}).view().projects[0].fingerprint, fingerprint);
    const agents = new ThreadAgents(store);
    const saved = agents.page(scheduled, false, 10);
    assert.deepEqual(saved.agents.map(a => [a.run, a.task, a.state]), [['request-upgrade', 'Inspect notes', 'completed']]);
    // A run started by either writer advances the agent_run_started trigger.
    const latest = agents.page(scheduled, true, 10);
    assert.deepEqual(latest.agents, rolledBack ? [] : saved.agents);
    assert.equal(store.db.prepare('SELECT latest FROM thread_agent_totals WHERE thread=?').get(scheduled)?.latest,
      rolledBack ? 'request-rollback-run' : 'request-upgrade');
    const consumed = store.db.prepare('SELECT consumed FROM requests WHERE scope=? AND id=?');
    assert.equal(consumed.get(scheduled, 'upgrade')?.consumed, 'started');
    if (rolledBack) {
      assert.equal(consumed.get(scheduled, 'rollback-run')?.consumed, 'started');
      assert.equal(store.waitingInput('review', 'rollback-input').text, 'After rollback');
    }
  } finally { await service.close(); store.close(); }
}

test('preview.83 host state survives an upgrade and resave', async t => {
  const fixture = fileURLToPath(new URL('../../tests/fixtures/preview-83/', import.meta.url));
  const dir = await fixtureDirectory(join(tmpdir(), 'plait-upgrade-'));
  execFileSync('tar', ['-xzf', join(fixture, 'host.tar.gz'), '-C', dir], { stdio: 'inherit' });
  t.mock.method(Date, 'now', () => fixtureTime);
  const file = join(fixture, 'desktop/tabs.json');
  const tabs = JSON.parse(await readFile(file, 'utf8'));
  await visitHost(dir, 'upgrade', tabs);
  const id = await writeUpgrade(dir);
  await visitHost(dir, 'reopen', tabs);
  await checkUpgrade(dir, id, false);
  const previous = process.env.PLAIT_PREVIEW_83;
  if (previous) {
    execFileSync(process.execPath, [join(previous, 'runtime/read-host.mjs'), dir, file], { stdio: 'inherit' });
    await checkUpgrade(dir, id, true);
  }
});
