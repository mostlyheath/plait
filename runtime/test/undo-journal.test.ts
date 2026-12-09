import assert from 'node:assert/strict';
import fs, { chmod, mkdir, readFile, rename, rm, symlink, writeFile } from 'node:fs/promises';
import { syncBuiltinESMExports } from 'node:module';
import { join } from 'node:path';
import { test, type TestContext } from 'node:test';
import { RETENTION_MS } from '../src/records.ts';
import { Runtime } from '../src/runtime.ts';
import { models } from './support/record-runtime.ts';
import { until } from './support/host.ts';
import { setup } from './support/safety.ts';
import { hostExecutable } from '../src/host-process.ts';

async function fixture(t: TestContext) {
  const { root, base } = await setup(t);
  const directory = join(base, 'store');
  await mkdir(directory);
  const open = async (duringRecovery?: (host: Runtime) => void) => {
    const host = new Runtime(directory, models(), new Set(['faux']));
    await host.recover();
    duringRecovery?.(host);
    await host.records.settled(root);
    await host.records.prune();
    return host;
  };
  let host = await open();
  t.after(() => host.close());
  const created = await host.reply({ op: 'create_thread', protocol_version: 5, checkout: root,
    provider: 'faux', model_id: 'faux-1', request_id: 'create' }) as any;
  assert.ok(created.ok, JSON.stringify(created));
  const thread = created.result.thread.id;
  const file = join(root, 'note');
  await writeFile(file, 'before');
  const before = await host.records.before(thread, 'run', root);
  await writeFile(file, 'after');
  await host.records.after(before);
  const target = String(host.records.page(thread).records[0].id);
  const undo = (id: string, leaveChanged = false, record = target) => host.reply({ op: 'undo_turn', protocol_version: 5,
    thread_id: thread, record_id: record, request_id: id, leave_changed: leaveChanged }) as Promise<any>;
  const operation = (id: string) => host.store.db.prepare('SELECT * FROM undo_operations WHERE thread=? AND request_id=?').get(thread, id);
  const journal = (id: string) => join(directory, 'records', `undo-${operation(id)!.record_id}.json`);
  const page = () => host.records.page(thread).records;
  const reopen = async (duringRecovery?: (host: Runtime) => void) => { await host.close(); host = await open(duringRecovery); };
  // Stop at the crash boundary: the helper has finished but SQLite cannot index its result.
  const interrupt = async (id: string, at: 'before' | 'target' = 'before') => {
    host.store.db.exec(`CREATE TEMP TRIGGER interrupt_undo BEFORE UPDATE OF state ON records
      WHEN ${at === 'before' ? "OLD.kind='before'" : "NEW.state='undone'"} BEGIN SELECT RAISE(ABORT, 'interrupted'); END`);
    try { assert.equal((await undo(id)).ok, false); }
    finally { host.store.db.exec('DROP TRIGGER interrupt_undo'); }
    assert.equal(await readFile(file, 'utf8'), 'before');
    assert.equal(JSON.parse(await readFile(journal(id), 'utf8')).state, 'undone');
    return String(operation(id)!.record_id);
  };
  return { root, base, file, thread, target, undo, operation, journal, page, reopen, interrupt,
    get host() { return host; } };
}

function failJournalRead(t: TestContext, matches: (path: string) => boolean) {
  const read = fs.readFile;
  const fault = t.mock.method(fs, 'readFile', (...args: Parameters<typeof read>) => {
    if (typeof args[0] === 'string' && matches(args[0])) throw Object.assign(new Error('journal read failed'), { code: 'EIO' });
    return read(...args);
  });
  syncBuiltinESMExports();
  return () => { fault.mock.restore(); syncBuiltinESMExports(); };
}

test('an interruption at the target update rolls back the entire Undo acceptance', async t => {
  const h = await fixture(t);
  const id = await h.interrupt('undo', 'target');
  const pair = () => h.host.store.db.prepare('SELECT state,commit_id FROM records WHERE thread=? AND run_request=? ORDER BY rowid')
    .all(h.thread, 'undo').map(row => [row.state, row.commit_id]);
  assert.deepEqual(pair(), [['recording', null], ['recording', null]]);
  assert.equal(h.operation('undo')!.result, null);
  assert.equal(h.page().find(r => r.id === h.target)?.state, 'ready');
  assert.deepEqual(h.page().find(r => r.id === id)?.paths, []);

  await writeFile(h.file, 'later work');
  await h.reopen();
  const completed = pair();
  assert.deepEqual(completed.map(([state]) => state), ['ready', 'ready']);
  assert.ok(completed.every(([, commit]) => commit));
  assert.equal(h.page().find(r => r.id === id)?.paths_total, 1);
  assert.equal(h.page().find(r => r.id === h.target)?.state, 'undone');
  assert.equal((await h.undo('undo')).result?.record_id, id);
  assert.equal(await readFile(h.file, 'utf8'), 'later work');
});

test('recovering a readable terminal journal preserves a subsequent Redo', async t => {
  const h = await fixture(t);
  const id = await h.interrupt('undo'), journal = h.journal('undo');
  const terminal = await readFile(journal, 'utf8');
  // Recover the completed paths while the terminal result is still unknown.
  await writeFile(journal, JSON.stringify({ ...JSON.parse(terminal), state: 'applying', after: null }));
  await h.reopen();
  await until(async () => h.page().find(r => r.id === id), row => row?.state === 'ready');
  await writeFile(journal, terminal);
  const restore = failJournalRead(t, path => path === journal);
  try {
    await h.reopen();
    assert.equal((await h.undo('undo')).error?.code, 'undo_incomplete');
    assert.equal((await h.undo('redo', false, id)).result?.state, 'undone');
    assert.equal(await readFile(h.file, 'utf8'), 'after');
  } finally { restore(); }
  const redone = h.page().find(r => r.id === id);
  assert.equal(redone?.state, 'undone');
  await h.reopen();
  assert.deepEqual(h.page().find(r => r.id === id), redone);
  assert.equal((await h.undo('undo')).result?.record_id, id);
  assert.equal(await readFile(h.file, 'utf8'), 'after');
});

test('startup retains a pristine Undo pair when the records directory is missing', async t => {
  const h = await fixture(t);
  const id = await h.interrupt('undo');
  const states = () => h.host.store.db.prepare('SELECT state FROM records WHERE thread=? AND run_request=?')
    .all(h.thread, 'undo').map(row => row.state);
  assert.deepEqual(states(), ['recording', 'recording']);
  const records = join(h.base, 'store', 'records');
  await rename(records, records + '.saved');
  try {
    await h.reopen();
    assert.equal(h.operation('undo')?.record_id, id);
    assert.deepEqual(states(), ['failed', 'failed']);
    assert.equal((await h.undo('undo')).error?.code, 'undo_incomplete');
  } finally { await rename(records + '.saved', records); }
  await h.reopen();
  assert.equal((await h.undo('undo')).result?.record_id, id);
});

test('pruning an expired Undo retries a failed terminal journal unlink', async t => {
  const h = await fixture(t);
  const remove = fs.rm;
  const fault = t.mock.method(fs, 'rm', async (...args: Parameters<typeof remove>) => {
    if (String(args[0]).endsWith('.json') && args[0] === h.journal('undo'))
      throw Object.assign(new Error('unlink failed'), { code: 'EIO' });
    return remove(...args);
  });
  syncBuiltinESMExports();
  try { assert.equal((await h.undo('undo')).result?.state, 'undone'); }
  finally { fault.mock.restore(); syncBuiltinESMExports(); }
  const journal = h.journal('undo');
  assert.ok(fault.mock.calls.some(call => call.arguments[0] === journal));
  await h.host.records.prune();
  assert.equal(JSON.parse(await readFile(journal, 'utf8')).state, 'undone');
  await h.host.records.prune(Date.now() + RETENTION_MS + 1);
  await assert.rejects(readFile(journal), { code: 'ENOENT' });
  assert.equal((await h.undo('undo')).result?.state, 'undone');
});

test('a journal read error preserves an applied Undo until recovery can index it', async t => {
  const h = await fixture(t);
  const id = await h.interrupt('undo');
  await writeFile(h.file, 'after');
  const other = await h.interrupt('other');
  await writeFile(h.file, 'later work');
  const journal = h.journal('undo');
  const restore = failJournalRead(t, path => path === journal);
  try {
    await h.reopen();
    assert.equal(h.page().find(r => r.id === id)?.state, 'failed',
      'a journal read error must preserve the interrupted Undo record');
    assert.equal((await h.undo('undo')).error?.code, 'undo_incomplete');
    assert.equal((await h.undo('undo', true)).error?.code, 'conflict');
    assert.equal((await h.undo('other')).result?.record_id, other, 'one unreadable journal must not stop later recovery');
  } finally { restore(); }

  // Once uncertainty has been observed, even a later missing journal cannot release the ID.
  await rename(journal, journal + '.saved');
  await h.reopen();
  assert.equal((await h.undo('undo')).error?.code, 'undo_incomplete');
  await rename(journal + '.saved', journal);
  await h.reopen();
  assert.equal((await h.undo('undo')).result?.record_id, id);
  assert.equal(await readFile(h.file, 'utf8'), 'later work');
});

test('live Undo with a lost helper reply and unreadable journal reports possible effects', async t => {
  const h = await fixture(t);
  const host = hostExecutable()!;
  await symlink(host, join(h.base, 'host'));
  const wrapper = join(h.base, 'lose-reply');
  await writeFile(wrapper, `#!/bin/sh
dir="$(dirname "$0")"
if [ "$1" != undo ]; then exec "$dir/host" "$@"; fi
"$dir/host" "$@" >/dev/null || exit $?
cat "$dir/reply"
`, { mode: 0o700 });
  const restore = failJournalRead(t, path => path.endsWith('.json') && path.includes('/records/undo-'));
  const remove = fs.rm;
  const cleanup = t.mock.method(fs, 'rm', async (...args: Parameters<typeof remove>) => {
    if (String(args[0]).endsWith('.paths')) throw Object.assign(new Error('unlink failed'), { code: 'EIO' });
    return remove(...args);
  });
  syncBuiltinESMExports();
  process.env.PLAIT_HOST_EXE = wrapper;
  try {
    const reply = await h.undo('live');
    assert.equal(await readFile(h.file, 'utf8'), 'before');
    assert.equal(reply.error?.code, 'undo_incomplete');
    assert.doesNotMatch(reply.error.message, /no files were changed/i);
  } finally { process.env.PLAIT_HOST_EXE = host; cleanup.mock.restore(); restore(); }
  const id = h.operation('live')!.record_id;
  await writeFile(h.file, 'after');
  assert.equal((await h.undo('live')).error?.code, 'undo_incomplete');
  await h.reopen();
  assert.equal((await h.undo('live')).result?.record_id, id);
  assert.equal(await readFile(h.file, 'utf8'), 'after');

  // Even a zero exit with a JSON null reply must consult the real journal.
  await writeFile(join(h.base, 'reply'), 'null');
  process.env.PLAIT_HOST_EXE = wrapper;
  try { assert.equal((await h.undo('bad-reply')).result?.state, 'undone'); }
  finally { process.env.PLAIT_HOST_EXE = host; }
  assert.equal(await readFile(h.file, 'utf8'), 'before');
});

test('malformed journals cannot release an ID, publish a partial record, or claim zero writes', async t => {
  const h = await fixture(t);
  const id = await h.interrupt('undo'), file = h.journal('undo');
  const original = await readFile(file, 'utf8'), saved = JSON.parse(original);
  const invalidUtf8 = Buffer.from(original);
  invalidUtf8[invalidUtf8.indexOf(saved.before.object_format)] = 0xff;
  const damaged = [invalidUtf8, '{', 'null', '{"state":"blocked"}',
    JSON.stringify({ ...saved, state: 'blocked', after: null }),
    JSON.stringify({ ...saved, state: 'incomplete', error: 'interrupted', applied: 0, applied_paths: [] }),
    JSON.stringify({ ...saved, after: { ...saved.after, paths: [{ path: 'note' }] } })];
  for (const bytes of damaged) {
    await writeFile(file, bytes);
    await h.reopen();
    assert.equal(h.page().find(r => r.id === id)?.state, 'failed');
    assert.equal((await h.undo('undo')).error?.code, 'undo_incomplete');
    assert.deepEqual(await readFile(file), Buffer.from(bytes));
  }
  await writeFile(file, original);
  await h.reopen();
  assert.equal((await h.undo('undo')).result?.record_id, id);
});

test('only a pristine pair with a genuinely absent journal permits a preflight retry', async t => {
  const h = await fixture(t);
  // These are the rows committed before launching the helper in existing stores.
  const insert = h.host.store.db.prepare(`INSERT INTO records (id,thread,run_request,kind,checkout,before,state,created_at,undoes)
    VALUES (?,?,?,?,?,?,'recording',?,?)`);
  for (const request of ['preflight', 'dangling']) {
    const before = request + '-before', id = request + '-after';
    insert.run(before, h.thread, request, 'before', h.root, null, Date.now(), null);
    insert.run(id, h.thread, request, 'undo', h.root, before, Date.now(), h.target);
    h.host.store.db.prepare('INSERT INTO undo_operations VALUES (?,?,?,0,?,?,NULL)').run(h.thread, request, h.target, before, id);
  }
  await symlink('missing', h.journal('dangling'));
  await h.reopen();
  assert.equal(h.operation('preflight'), undefined);
  assert.equal((await h.undo('dangling')).error?.code, 'undo_incomplete');
  const records = join(h.base, 'store', 'records');
  await rename(records, records + '.saved');
  try {
    assert.equal((await h.undo('preflight')).error?.code, 'undo_failed', 'the helper never received a path list');
    assert.equal(h.operation('preflight'), undefined);
  } finally { await rename(records + '.saved', records); }
  assert.equal((await h.undo('preflight')).result?.state, 'undone');
});

test('cleanup confirmation and the next run cannot index an Undo whose journal check failed', async t => {
  const h = await fixture(t);
  const id = await h.interrupt('partial'), journal = h.journal('partial');
  const { before } = JSON.parse(await readFile(journal, 'utf8'));
  // An earlier host saved U0, then failed to capture U1 under its recovery lease.
  h.host.store.db.prepare("UPDATE records SET state='ready',commit_id=?,tree=? WHERE id=?")
    .run(before.commit, before.tree, h.operation('partial')!.before_id);
  h.host.store.db.prepare("UPDATE records SET state='failed',after_restart=1 WHERE id=?").run(id);
  const restore = failJournalRead(t, path => path === journal);
  try {
    await h.reopen(host => host.records.recoverCheckout(h.root));
    const next = await h.host.records.before(h.thread, 'next', h.root);
    await h.host.records.after(next);
    assert.equal(h.page().find(r => r.id === id)?.state, 'failed');
    assert.equal((await h.undo('partial')).error?.code, 'undo_incomplete');
  } finally { restore(); }
  await h.reopen();
  assert.equal((await h.undo('partial')).result?.record_id, id);
});

test('a ready partial Undo keeps its review paths and request ID when its journal disappears', async t => {
  const h = await fixture(t);
  const id = await h.interrupt('partial'), journal = h.journal('partial');
  const completed = JSON.parse(await readFile(journal, 'utf8'));
  // The last durable applying journal lists this restore. Recovery must capture U1 only for that path.
  await writeFile(journal, JSON.stringify({ ...completed, state: 'applying', after: null }));
  await writeFile(join(h.root, 'unrelated'), 'later work');
  await h.reopen();
  const partial = (await until(async () => h.page().find(r => r.id === id), row => row?.state === 'ready'))!;
  assert.equal(partial.after_restart, true);
  assert.deepEqual((partial.paths as { path: string }[]).map(p => p.path), ['note']);
  await rm(journal);
  await h.reopen();
  assert.deepEqual(h.page().find(r => r.id === id), partial);
  assert.equal((await h.undo('partial')).error?.code, 'undo_incomplete');
});

test('genuine blocked and terminal zero-write outcomes keep their existing retry behavior', async t => {
  const h = await fixture(t);
  await writeFile(h.file, 'later work');
  const blocked = (await h.undo('retry')).result;
  assert.equal(blocked?.state, 'blocked');
  assert.deepEqual(blocked.changed_since, ['note']);
  assert.equal(h.operation('retry'), undefined);
  await writeFile(h.file, 'after');
  await chmod(h.root, 0o555);
  try { assert.equal((await h.undo('retry')).error?.code, 'undo_no_effect'); }
  finally { await chmod(h.root, 0o755); }
  await rm(h.journal('retry'));
  await h.reopen();
  assert.equal((await h.undo('retry')).error?.code, 'undo_no_effect');
  assert.equal(await readFile(h.file, 'utf8'), 'after');
  const reply = (await h.undo('new')).result;
  assert.deepEqual(reply, { state: 'undone', changed_since: [], changed_since_total: 0,
    not_covered: [], not_covered_total: 0, record_id: h.operation('new')!.record_id, after_restart: false });
});
