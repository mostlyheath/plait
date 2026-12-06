// This check also runs in a copy of the tagged runtime for the rollback leg.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { createModels } from '@earendil-works/pi-ai/models';
import type { Snapshot, Summary } from '../../src/protocol.ts';
import { Runtime } from '../../src/runtime.ts';

export const fixtureTime = Date.UTC(2026, 0, 2);
const thread = 'review';
const checkout = '/tmp/plait-preview83-project';
const model = { provider: 'claude', model_id: 'default' };

function checkRecordContents(directory: string, after: string) {
  const patch = join(directory, 'turn.patch');
  try {
    execFileSync('git', ['--git-dir', join(directory, 'records/sha1'), 'diff', '--no-ext-diff', '--no-textconv',
      '--no-color', '--output', patch, 'refs/records/00000000-0000-4000-8000-000000000001', 'refs/records/' + after,
      '--', 'notes.txt'], { stdio: 'inherit' });
    assert.match(readFileSync(patch, 'utf8'), /^ First line\n\+Second line$/m);
  } finally { rmSync(patch, { force: true }); }
}

export async function visitHost(directory: string, stage: 'upgrade' | 'reopen' | 'rollback', tabs: Record<string, unknown>) {
  const edited = stage !== 'upgrade';
  const host = new Runtime(directory, createModels(), new Set());
  try {
    await host.recover();
    assert.deepEqual(await host.handle({ op: 'host_identity' }), { schema: 1, host_id: 'fixture-host', store: directory });
    const read = (op: string) => host.handle({ op, thread_id: thread, protocol_version: 7 });
    const title = edited ? 'Revised notes' : 'Review notes';
    const { threads } = await host.handle({ op: 'list_threads', protocol_version: 7 }) as { threads: Summary[] };
    assert.deepEqual(threads.map(t => [t.id, t.title]), [[thread, title]]);
    const { thread: snapshot } = await read('watch') as { thread: Snapshot };
    assert.equal(snapshot.checkout, checkout);
    assert.deepEqual(snapshot.model, model);
    assert.equal(snapshot.status, 'idle');
    assert.equal(snapshot.truncated, true);
    assert.deepEqual(snapshot.messages.map(m => m.text), ['Added a line.']);

    const history = await read('history') as { items: { id: string; role: string; text: string }[] };
    assert.deepEqual(history.items.map(m => [m.id, m.role, m.text]),
      [['request-first', 'user', 'Read the notes'], ['2-0', 'assistant', 'Added a line.']]);
    const waiters = host.store.waiters.line(checkout);
    assert.deepEqual(waiters.map(w => [w.thread_id, w.request_id, w.kind, w.state, w.approval]),
      [[thread, 'follow-up', 'follow_up', 'held', 'ask'], [thread, 'later', 'checkout', 'held', 'ask']]);
    assert.deepEqual(waiters.map(w => host.store.waitingInput(thread, w.request_id).text), ['Summarize the notes', 'Check the index']);
    assert.deepEqual(host.store.duplicate(thread, 'first', 'Read the notes'), { accepted: true });

    const { records } = await read('turn_records') as ReturnType<typeof host.records.page>;
    assert.equal(records.length, 1);
    assert.deepEqual(records[0].request_ids, ['first']);
    assert.equal(records[0].state, 'ready');
    assert.equal(records[0].outcome, 'finished');
    assert.deepEqual(records[0].paths, [{ path: 'notes.txt', change: 'modified', added: 1, removed: 0 }]);
    assert.equal(typeof records[0].id, 'string');
    checkRecordContents(directory, String(records[0].id));
    assert.deepEqual(host.store.defaultModel(), edited ? { ...model, model_id: 'large' } : model);

    const device = { device: 'fixture-device' };
    const expected = edited ? { ...tabs, active: 1 } : tabs;
    assert.deepEqual(await host.handle({ op: 'device_state_get', ...device }), {
      revision: edited ? 2 : 1, state: { tabs: expected },
    });

    if (!edited) {
      await host.handle({ op: 'rename_thread', thread_id: thread, protocol_version: 7, title: 'Revised notes' });
      host.store.setDefault({ ...model, model_id: 'large' });
      await host.handle({ op: 'device_state_set', ...device, revision: 1, state: { tabs: { ...tabs, active: 1 } } });
    }
    if (stage === 'rollback') {
      // The previous writer can still admit an input into the upgraded schema.
      host.store.enqueue('rollback-input', 'After rollback', { accepted: true }, { mode: 'follow_up', approval: 'ask' }, host.store.get(thread));
    }
  } finally { await host.close(); }
}
