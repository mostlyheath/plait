// This check also runs in a copy of the tagged runtime for the rollback leg.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { createModels } from '@earendil-works/pi-ai/models';
import type { Snapshot, Summary } from '../../src/protocol.ts';
import { ExternalEntries, transcriptPath } from '../../src/external/entries.ts';
import { Runtime } from '../../src/runtime.ts';

export const fixtureTime = Date.UTC(2026, 0, 2);
const thread = 'review';
export const checkout = '/tmp/plait-preview83-project';
export const fingerprint = { roots: ['0123456789abcdef0123456789abcdef01234567'], remote: 'example.com/notes' };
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
    const expectedThreads = [
      ['codex-notes', 'codex notes', 'codex'], ['pi-notes', 'pi notes', 'pi'], [thread, title, 'claude'],
    ];
    if (edited) expectedThreads.push(['scheduled-review', 'Scheduled review', 'claude']);
    assert.deepEqual(threads.map(t => [t.id, t.title, t.harness]).sort(), expectedThreads);
    for (const harness of ['pi', 'codex']) {
      const { thread: other } = await host.handle({ op: 'watch', thread_id: harness + '-notes', protocol_version: 7 }) as { thread: Snapshot };
      assert.equal(other.checkout, checkout);
      assert.deepEqual(other.model, { provider: harness === 'pi' ? 'fixture' : 'codex', model_id: 'small' });
      assert.deepEqual(other.harness, { id: harness, version: null, mode: harness === 'pi' ? null : 'read_only', reported: null });
    }
    const projects = host.workspace.view().projects;
    assert.deepEqual(projects.map(p => [p.path, p.hidden, p.vcs]), [[checkout, false, 'git']]);
    assert.deepEqual(projects[0].fingerprint, edited ? fingerprint : undefined);
    const { thread: snapshot } = await read('watch') as { thread: Snapshot };
    assert.equal(snapshot.checkout, checkout);
    assert.deepEqual(snapshot.model, model);
    assert.equal(snapshot.status, 'idle');
    assert.equal(snapshot.truncated, true);
    assert.deepEqual(snapshot.harness, { id: 'claude', version: null, mode: null, reported: null });
    assert.deepEqual(snapshot.messages.map(m => [m.id, m.role, m.text]), [['2-0', 'assistant', 'Added a line.']]);
    // The checkout waiter is in the checkout line, separate from the thread's follow-up queue.
    assert.deepEqual(snapshot.queued, [{ id: 'request-follow-up', request_id: 'follow-up', text: 'Summarize the notes', mode: 'follow_up', approval: 'ask' }]);
    const transcript = new ExternalEntries(transcriptPath(directory, thread, 'claude'), { readOnly: true });
    try { assert.equal(transcript.thread(), 'external-review'); } finally { transcript.close(); }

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
      const scheduled = host.store.get('scheduled-review');
      assert.deepEqual(scheduled.messages.map(m => [m.id, m.role, m.text]), [['request-upgrade', 'user', 'Before rollback']]);
      host.store.enqueue('rollback-run', 'Continue the review', { accepted: true }, { mode: 'follow_up', approval: 'ask' }, scheduled);
      host.store.dequeue(host.store.waitingInput(scheduled.id, 'rollback-run'), scheduled);
      host.store.createRun('run-rollback', scheduled.id, 'rollback-run', 'claude');
      host.store.saveRunEvent('run-rollback', 1, scheduled, { finished: true, state: 'dead' });
      host.store.enqueue('rollback-input', 'After rollback', { accepted: true }, { mode: 'follow_up', approval: 'ask' }, host.store.get(thread));
    }
  } finally { await host.close(); }
}
