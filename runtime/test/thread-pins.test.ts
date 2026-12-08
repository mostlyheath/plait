import assert from 'node:assert/strict';
import { rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { test } from 'node:test';
import { createModels } from '@earendil-works/pi-ai/models';
import { Runtime } from '../src/runtime.ts';
import type { Snapshot, Summary } from '../src/protocol.ts';
import { fixtureDirectory } from './support/temp.ts';

test('pins migrate, survive a restart, and publish on both watches without changing activity', async t => {
  const directory = await fixtureDirectory(join(tmpdir(), 'plait-pins-'));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const old = new DatabaseSync(join(directory, 'host.sqlite'));
  old.exec('CREATE TABLE threads(id TEXT PRIMARY KEY, snapshot TEXT NOT NULL)');
  const original: Snapshot = { id: 'first', checkout: '/repo', model: { provider: 'faux', model_id: 'm' },
    messages: [], tools: [], status: 'idle', updated_at: 10, live_text: '', pending_approval: null, error: null, truncated: false };
  old.prepare('INSERT INTO threads VALUES (?,?)').run(original.id, JSON.stringify(original));
  old.close();
  const open = () => new Runtime(directory, createModels(), new Set());
  let runtime = open();
  t.after(() => runtime.close());
  const call = async (request: Record<string, unknown>) =>
    (await runtime.handle(JSON.parse(JSON.stringify(request))) as { thread: Snapshot }).thread;
  const pin = (pinned: boolean, thread_id = original.id) => call({ op: 'pin_thread', thread_id, pinned });
  const archive = (archived: boolean) => call({ op: 'archive_thread', thread_id: original.id, archived, protocol_version: 3, include_pins: true });
  const watch = (include_pins = true) => call({ op: 'watch', thread_id: original.id, protocol_version: 7, include_pins });
  const listing = async (op: string, pins: boolean) => (await runtime.handle({
    op, ...(op.endsWith('_queue') ? {} : { protocol_version: 3 }), include_pins: pins,
  }) as { threads: Summary[] }).threads;
  assert.equal((await watch()).pinned, false);
  const events: string[] = [];
  runtime.subscribe(id => events.push(id));
  const pinned = await pin(true);
  assert.equal(pinned.pinned, true);
  assert.ok(Number.isSafeInteger(pinned.pinned_at));
  assert.deepEqual(events, [original.id, '#']);
  assert.equal((await pin(true)).pinned_at, pinned.pinned_at);
  runtime.store.save({ ...original, id: 'second' });
  assert.ok((await pin(true, 'second')).pinned_at! > pinned.pinned_at!);
  runtime.store.save(original); // A late run event carries the pre-pin snapshot.
  await runtime.close();
  runtime = open();
  assert.equal((await watch()).pinned_at, pinned.pinned_at);
  assert.equal((await watch()).updated_at, 10);
  assert.equal('pinned' in await watch(false), false);
  for (const op of ['list_threads', 'watch_threads', 'list_threads_queue', 'watch_threads_queue']) {
    const listed = (await listing(op, true)).find(t => t.id === original.id)!;
    assert.equal(listed.pinned, true);
    assert.equal(listed.pinned_at, pinned.pinned_at);
    assert.equal('pinned' in (await listing(op, false))[0], false);
  }
  assert.equal((await pin(false)).pinned, false);
  const only = await runtime.handle({ op: 'list_threads', protocol_version: 3, include_pins: true, pinned_only: true }) as { threads: Summary[] };
  assert.deepEqual(only.threads.map(thread => thread.id), ['second']);
  assert.equal((await watch()).pinned_at, undefined);
  // Bring a pin change outside the newest activity page to live windows.
  for (let i = 0; i < 201; ++i) runtime.store.save({ ...original, id: `idle-${i}`, updated_at: 1000 + i });
  assert.equal((await listing('watch_threads', false)).some(t => t.id === original.id), false);
  await pin(true);
  assert.equal((await listing('watch_threads', true)).find(t => t.id === original.id)?.pinned, true);
  assert.equal((await archive(true)).pinned, false);
  await assert.rejects(pin(true), /Unarchive/);
  assert.equal((await archive(false)).pinned_at, undefined);
  for (const extra of [{ pinned: 1 }, { protocol_version: 7 }, { typo: true }]) {
    assert.equal((await runtime.reply({ op: 'pin_thread', pinned: true, thread_id: original.id, ...extra })).error?.code, 'invalid_request');
  }
});
