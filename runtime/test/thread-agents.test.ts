import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { test } from 'node:test';
import type { SDKMessage, SDKUserMessage } from '@anthropic-ai/claude-agent-sdk';
import { ClaudeRun } from '../src/claude/run.ts';
import { InteractiveApproval } from '../src/approval.ts';
import type { QueryFunction } from '../src/claude/sdk.ts';
import { ClaudeAgents } from '../src/claude/agents.ts';
import { ExternalEntries, transcriptPath } from '../src/external/entries.ts';
import type { Snapshot } from '../src/protocol.ts';
import { Runtime } from '../src/runtime.ts';
import { FULL_BOUND } from '../src/transcript.ts';
import { fixtureDirectory } from './support/temp.ts';
import { createModels } from '@earendil-works/pi-ai/models';
import { delay, exec, request, setup, until } from './support/host.ts';
import { stream } from './support/stream.ts';

type Context = { after(fn: () => Promise<void>): void };
type Request = Record<string, unknown>;
const directory = () => fixtureDirectory(join(tmpdir(), 'plait-agents-'));
async function saved(t: Context) {
  const dir = await directory();
  await exec('/usr/bin/git', ['init', '-q', dir]);
  const original: Snapshot = { id: 'thread', checkout: dir, title: 'Test', updated_at: 10, created_at: 9,
    model: { provider: 'claude', model_id: 'default' }, harness: { id: 'claude', version: null },
    status: 'idle', messages: [], tools: [{ id: 'call', name: 'Agent', status: 'done', input: '{}', output: '' }],
    live_text: '', truncated: false, pending_approval: null, error: null };
  const old = new DatabaseSync(join(dir, 'host.sqlite'));
  old.exec('CREATE TABLE threads(id TEXT PRIMARY KEY,snapshot TEXT NOT NULL)');
  old.prepare('INSERT INTO threads VALUES(?,?)').run('thread', JSON.stringify(original));
  old.close();
  const entries = new ExternalEntries(transcriptPath(dir, 'thread', 'claude'));
  entries.append([{ id: 1, kind: 'message', model: [{ role: 'assistant', content: [{ type: 'toolCall', id: 'call', name: 'Agent', arguments: {} }] }] }]);
  entries.close();
  const runtime = new Runtime(dir, createModels(), new Set());
  t.after(() => runtime.close());
  const read = (req: Request): Promise<any> => runtime.handle(req);
  return { runtime, read, dir };
}

function reporter(runtime: Runtime, request = 'first') {
  runtime.store.createRun(request, 'thread', request, 'claude');
  const events: boolean[] = [];
  const recorder = runtime.agents.record('thread', `request-${request}`, summary => events.push(summary));
  const tracker = new ClaudeAgents(`request-${request}`, changes => recorder.update(changes));
  const send = (msg: object) => tracker.apply(msg as SDKMessage);
  const system = (subtype: string, task_id: string, rest: object) => send({ type: 'system', subtype, task_id, ...rest });
  return {
    events, send,
    start: (task: string, rest = {}) => system('task_started', task, { task_type: 'local_agent', description: task, ...rest }),
    progress: (task: string, n: number) => system('task_progress', task, { last_tool_name: 'Read', usage: { tool_uses: n, total_tokens: n * 4, duration_ms: n } }),
    end: (task: string) => system('task_notification', task, { status: 'completed', summary: 'Done' }),
    close() { tracker.processEnded(); runtime.agents.finish('thread'); },
  };
}

async function totals(runtime: Runtime) {
  const result = await runtime.handle({ op: 'watch_threads_queue', include_agents: true }) as { threads: import('../src/protocol.ts').Summary[] };
  return result.threads[0].agents;
}

const thread_id = 'thread';
const page = { op: 'thread_agents', thread_id };
const reads: Request[] = [];
for (const protocol_version of [3, 4, 5, 6, 7]) {
  for (const op of ['watch', 'history', 'list_threads', 'watch_threads'])
    reads.push({ op, protocol_version, ...(['watch', 'history'].includes(op) ? { thread_id } : {}) });
}
reads.push({ op: 'list_threads_queue' }, { op: 'watch_threads_queue' });

test('all negotiated agent views preserve the bytes of unnegotiated reads and writes', async t => {
  const { runtime, read, dir } = await saved(t);
  assert.ok((await read({ op: 'host_info' })).capabilities.includes('thread_agents_v1'));
  assert.deepEqual(await read(page), { schema: 1, agents: [], before: null, revision: 0, dropped: 0 });
  for (const req of reads) {
    const opted = await read({ ...req, include_agents: true });
    if (opted.threads) assert.equal(opted.threads[0].agents, null);
    else assert.deepEqual([(opted.thread ?? opted).agents, (opted.thread ?? opted).agents_truncated], [[], false]);
  }
  const writes = [{ op: 'rename_thread', thread_id, protocol_version: 7, title: 'Test' },
    { op: 'archive_thread', thread_id, archived: false, protocol_version: 4 },
    { op: 'pin_thread', thread_id, pinned: false }];
  const legacy = [1, 2].flatMap(protocol_version => [
    { op: 'watch', protocol_version, thread_id }, { op: 'list_threads', protocol_version, checkout: dir }]);
  const requests = [...writes, ...legacy, ...reads];
  const baseline = await Promise.all(requests.map(async req => JSON.stringify(await read(req))));
  const run = reporter(runtime);
  run.start('parent', { tool_use_id: 'call', prompt: 'Inspect the parser' });
  run.start('child', { parent_task_id: 'parent' });
  run.start('shell', { task_type: 'local_bash', is_backgrounded: true });
  const latest = await read({ ...page, run: 'latest' });
  assert.deepEqual(latest.agents.map((a: any) => a.task), ['parent', 'child', 'shell']);
  assert.equal(latest.agents[1].parent, latest.agents[0].id);
  const all = [latest.agents[0].id, latest.agents[1].id, latest.agents[2].id];
  for (const [index, req] of requests.entries()) {
    assert.equal(JSON.stringify(await read(req)), baseline[index], JSON.stringify(req));
    if (index < writes.length + legacy.length) continue;
    assert.equal(JSON.stringify(await read({ ...req, include_agents: false })), baseline[index]);
    const opted = await read({ ...req, include_agents: true });
    if (opted.threads) {
      assert.deepEqual(opted.threads[0].agents, { running: 2, commands: 1, revision: 4 });
    } else {
      const view = opted.thread ?? opted;
      assert.equal(view.agents_truncated, false);
      assert.deepEqual(view.agents.map((a: any) => a.id), opted.thread ? all : all.slice(0, 2));
      assert.equal(view.agents[0].call, (view.tools ?? view.items)[0].id);
    }
    assert.equal((await runtime.reply({ ...req, include_agents: 1 })).error?.code, 'invalid_request');
  }
  for (const req of [...writes, ...legacy])
    assert.equal((await runtime.reply({ ...req, include_agents: true })).error?.code, 'invalid_request');
  assert.equal('agents' in runtime.store.get(thread_id), false);
  const newest = await read({ ...page, limit: 2 });
  assert.deepEqual(newest.agents.map((a: any) => a.id), all.slice(1));
  const oldest = await read({ ...page, before: newest.before, limit: 2 });
  assert.deepEqual([oldest.before, oldest.agents.map((a: any) => a.id)], [null, all.slice(0, 1)]);
  for (const extra of [{ run: 'latest', limit: 1 }, { run: 'latest', before: newest.before }, { run: 'first' },
    { protocol_version: 3 }, { typo: true }, { limit: 0 }, { limit: 101 }, { before: 'bad' }])
    assert.equal((await runtime.reply({ ...page, ...extra })).error?.code, 'invalid_request');
  const detail = { op: 'thread_agent', thread_id, agent_id: all[0] };
  assert.equal((await read(detail)).prompt, 'Inspect the parser');
  assert.deepEqual(await read({ ...detail, agent_id: all[2] }), {
    schema: 1, agent: latest.agents[2], prompt: null, result: null, steps: [], steps_total: null });
  for (const req of [{ ...page, thread_id: 'missing' }, { ...detail, thread_id: 'missing' }, { ...detail, agent_id: 'missing' }])
    assert.equal((await runtime.reply(req)).error?.code, 'not_found');
  assert.equal((await runtime.reply({ ...detail, protocol_version: 3 })).error?.code, 'invalid_request');
  run.close();
  const prev = (await read(page)).revision;
  runtime.store.createRun('next', thread_id, 'second', 'claude');
  assert.deepEqual(await read({ ...page, run: 'latest' }), { schema: 1, agents: [], revision: prev + 1, before: null, dropped: 0 });
  runtime.store.save({ ...runtime.store.get(thread_id), id: 'pi', harness: undefined });
  const pi = await read({ op: 'watch', thread_id: 'pi', protocol_version: 3, include_agents: true });
  assert.deepEqual([pi.thread.agents, pi.thread.agents_truncated], [[], false]);
  assert.equal((await read({ op: 'list_threads_queue', include_agents: true })).threads.find((s: any) => s.id === 'pi').agents, null);
});

test('progress coalesces, checkpoints the latest 20 steps, and recovers a lost reporter once', async t => {
  const { runtime, read } = await saved(t);
  const run = reporter(runtime);
  const summary = async () => (await read({ op: 'watch_threads_queue', include_agents: true })).threads[0].agents;
  const snapshot = async () => (await read({ op: 'watch', thread_id, protocol_version: 3, include_agents: true })).thread;
  run.start('parent');
  assert.deepEqual(await summary(), { running: 1, commands: 0, revision: 2 });
  run.send({ type: 'system', subtype: 'task_progress', task_id: 'parent', tool_use_id: 'call', last_tool_name: 'Read' });
  const linked = await read({ op: 'history', thread_id, protocol_version: 7, include_agents: true });
  assert.equal(linked.agents[0].call, 'call');
  for (let i = 1; i <= 22; i++) {
    run.send({ type: 'assistant', parent_tool_use_id: 'call', message: { content: [
      { type: 'tool_use', id: `s${i}`, name: 'Read', input: { file_path: `a${i}` } }] } });
    run.progress('parent', i);
  }
  run.send({ type: 'user', parent_tool_use_id: 'call', message: { content: [
    { type: 'tool_result', tool_use_id: 's3' }, { type: 'tool_result', tool_use_id: 's4', is_error: true }] } });
  assert.equal((await snapshot()).agents[0].steps, null);
  assert.deepEqual(run.events, [true]);
  await delay(300);
  const [agent] = (await snapshot()).agents;
  assert.deepEqual([agent.steps, agent.tokens, agent.elapsed_ms, agent.doing], [22, 88, 22, { name: 'read', target: null }]);
  assert.deepEqual(run.events, [true, false]);
  assert.deepEqual(await summary(), { running: 1, commands: 0, revision: 2 });
  await delay(750);
  const copy = await directory();
  runtime.store.db.prepare('VACUUM INTO ?').run(join(copy, 'host.sqlite'));
  const reopen = () => new Runtime(copy, createModels(), new Set());
  const detail = { op: 'thread_agent', thread_id, agent_id: agent.id };
  const recovered = reopen();
  try {
    const d = await recovered.handle(detail) as any;
    assert.deepEqual([d.agent.state, d.agent.doing, d.agent.ended_at, d.steps_total], ['unknown', null, null, 22]);
    assert.equal(d.steps.length, 20);
    assert.deepEqual([d.steps[0].target, d.steps.at(-1).target], ['a3', 'a22']);
    assert.deepEqual(d.steps.map((s: any) => s.status), ['done', 'error', ...Array(18).fill('interrupted')]);
    assert.deepEqual(await totals(recovered), { running: 0, commands: 0, revision: 3 });
  } finally { await recovered.close(); }
  const again = reopen();
  try { assert.equal((await totals(again))?.revision, 3); } finally { await again.close(); }
  run.end('parent');
  assert.deepEqual(await summary(), { running: 0, commands: 0, revision: 3 });
  assert.equal((await read(detail)).agent.state, 'completed');
  const row = runtime.store.db.prepare('SELECT agent FROM thread_agents WHERE thread=? AND id=?').get(thread_id, agent.id)!;
  assert.equal('doing' in JSON.parse(String(row.agent)), false);
  run.close();
});

test('create_thread, stop, configure_thread and stored_thread return snapshots without agent fields', async t => {
  const { runtime, read, dir } = await saved(t);
  runtime.startBackground(read);
  t.mock.method(runtime.claude, 'model', async () => ({ id: 'default', levels: ['off'] }));
  const run = reporter(runtime);
  run.start('parent');
  const requests = [
    { op: 'create_thread', checkout: dir, provider: 'claude', model_id: 'default', harness: 'claude', request_id: 'create' },
    { op: 'stop', thread_id }, { op: 'configure_thread', thread_id, mode: 'ask' }, { op: 'stored_thread', thread_id },
  ];
  for (const request of requests) {
    const req = { ...request, protocol_version: 7 };
    const { thread } = await read(req);
    assert.ok(!('agents' in thread) && !('agents_truncated' in thread), request.op);
    for (const include_agents of [true, false]) {
      assert.equal((await runtime.reply({ ...req, include_agents })).error?.code, 'invalid_request', request.op);
    }
  }
  run.close();
});

test('an empty latest run still lists unfinished agents from earlier runs', async t => {
  const { runtime, read } = await saved(t);
  const run = reporter(runtime);
  run.start('ended'); run.end('ended');
  run.start('unfinished');
  const earlier = await read(page);
  runtime.store.createRun('empty', thread_id, 'empty', 'claude');
  assert.deepEqual(await read({ ...page, run: 'latest' }), {
    schema: 1, agents: [earlier.agents[1]], before: null, revision: earlier.revision + 1, dropped: 0,
  });
  run.close();
});

test('history exposes the latest step only while its agent is running', async t => {
  const { runtime, read } = await saved(t);
  const run = reporter(runtime);
  run.start('parent', { tool_use_id: 'call' });
  run.progress('parent', 1);
  for (const [status, state] of [['pending', 'starting'], ['paused', 'paused'], ['running', 'running']]) {
    run.send({ type: 'system', subtype: 'task_updated', task_id: 'parent', patch: { status } });
    const { agents: [agent] } = await read({ op: 'history', thread_id, protocol_version: 7, include_agents: true });
    assert.equal(agent.state, state);
    assert.deepEqual(agent.doing, state === 'running' ? { name: 'read', target: null } : null);
  }
  run.close();
});

test('overflow counts every dropped agent once and snapshot truncation keeps unfinished agents first', async t => {
  const { runtime, read } = await saved(t);
  const first = reporter(runtime);
  first.start('old', { tool_use_id: 'call' }); first.end('old'); first.close();
  const next = reporter(runtime, 'next');
  for (let i = 0; i < 66; i++) next.start(`child-${i}`);
  next.start('child-64');
  const latest = await read({ ...page, run: 'latest' });
  assert.deepEqual([latest.agents.length, latest.dropped, (await totals(runtime))?.running], [64, 2, 66]);
  const snap = await read({ op: 'watch', thread_id, protocol_version: 7, include_agents: true });
  assert.deepEqual([snap.thread.agents, snap.thread.agents_truncated], [latest.agents, true]);
  const heavy = runtime.store.get(thread_id);
  heavy.messages = Array.from({ length: 100 }, (_, i) => ({ id: `m${i}`, role: 'assistant', text: 't'.repeat(4000), reasoning: 'r'.repeat(3700) }));
  runtime.store.save(heavy);
  const bounded = await read({ op: 'watch', thread_id, protocol_version: 7, include_agents: true });
  assert.ok(Buffer.byteLength(JSON.stringify(bounded.thread)) <= 768 * 1024);
  assert.equal(bounded.thread.agents_truncated, true);
  assert.ok(bounded.thread.agents.length < 64);
  assert.deepEqual(bounded.thread.agents, latest.agents.slice(0, bounded.thread.agents.length));
  assert.deepEqual(bounded.thread.messages, (await read({ op: 'watch', thread_id, protocol_version: 7 })).thread.messages);
  next.end('child-64');
  assert.equal((await totals(runtime))?.running, 65);
  next.close();
  reporter(runtime, 'empty').close();
  assert.equal((await read({ ...page, run: 'latest' })).dropped, 0);
  assert.equal((await read({ ...page, limit: 1 })).dropped, 2);
});

test('a watch at the snapshot bound preserves the entire negotiated snapshot', async t => {
  const { runtime, read } = await saved(t);
  const watch = { op: 'watch', thread_id, protocol_version: 7 };
  const heavy = runtime.store.get(thread_id);
  heavy.messages = Array.from({ length: 100 }, (_, i) => ({ id: `m${i}`, role: 'assistant', text: 't'.repeat(4000) }));
  runtime.store.save(heavy);
  let remaining = FULL_BOUND - Buffer.byteLength(JSON.stringify((await read(watch)).thread));
  for (const message of heavy.messages) {
    message.reasoning = 'r'.repeat(Math.min(4096, remaining));
    remaining -= message.reasoning.length;
  }
  runtime.store.save(heavy);
  const { thread } = await read(watch);
  assert.equal(Buffer.byteLength(JSON.stringify(thread)), FULL_BOUND);
  const opted = () => read({ ...watch, include_agents: true });
  assert.deepEqual((await opted()).thread, { ...thread, agents: [], agents_truncated: false });
  const run = reporter(runtime);
  run.start('parent');
  assert.deepEqual((await opted()).thread, { ...thread, agents: [], agents_truncated: true });
  run.close();
});

test('agent families count toward history paging and truncation leaves earlier content readable', async t => {
  const { runtime, read, dir } = await saved(t);
  const entries = new DatabaseSync(transcriptPath(dir, thread_id, 'claude'));
  // The previous writer inserts conversation entries positionally, including after this upgrade.
  const text = 'Find the missing frames.'.repeat(100);
  const output = 'Found a dropped frame.'.repeat(100);
  entries.prepare('INSERT INTO entries VALUES(?,?)').run(2, JSON.stringify([{ role: 'assistant', content: [
    { type: 'text', text }, { type: 'toolCall', id: 'second', name: 'Agent', arguments: { prompt: text } }] },
    { role: 'toolResult', toolCallId: 'second', content: output }]));
  entries.close();
  const history = { op: 'history', thread_id, protocol_version: 7 };
  const before = await read(history);
  const large = '🙂'.repeat(200);
  for (let i = 0; i < 7; i++) {
    const run = reporter(runtime, `r${i}`);
    run.start('parent', { description: large, tool_use_id: i === 0 ? 'call' : 'second' });
    for (let j = 0; j < 63; j++) {
      const task_id = `child${j}`;
      run.start(task_id, { description: large, parent_task_id: 'parent' });
      run.send({ type: 'system', subtype: 'task_notification', task_id, status: 'completed', summary: '🙂'.repeat(90) });
    }
    run.close();
  }
  assert.deepEqual(await read(history), before);
  const newest = await read({ ...history, include_agents: true });
  assert.deepEqual(newest.items, before.items.slice(1));
  assert.equal(newest.agents.length, 6 * 64);
  assert.equal(newest.agents_truncated, false);
  const older = await read({ ...history, include_agents: true, before: newest.before });
  assert.deepEqual(older.items, before.items.slice(0, 1));
  assert.equal(older.agents.length, 64);

  // A single conversation entry can have more family data than a frame.
  const note = '🙂'.repeat(512);
  for (let i = 0; i < 4; i++) {
    const next = reporter(runtime, `large${i}`);
    next.start('parent', { tool_use_id: 'second' });
    for (let j = 0; j < 63; j++) {
      const task_id = `child${j}`;
      next.start(task_id, { description: large, parent_task_id: 'parent' });
      next.send({ type: 'system', subtype: 'task_notification', task_id, status: 'completed', summary: note });
    }
    next.close();
  }
  const truncated = await read({ ...history, include_agents: true });
  assert.equal(truncated.agents_truncated, true);
  assert.ok(Buffer.byteLength(JSON.stringify(truncated)) < 1048576);
  assert.deepEqual(truncated.items, before.items.slice(1));
  assert.equal(truncated.items[0].text, text);
  assert.equal(truncated.items[1].output, output);
  assert.deepEqual(await read(history), before);
});

test('ClaudeRun persists its report and the loss of its command reporter using conversation IDs', async t => {
  const { runtime, dir, read } = await saved(t);
  const snapshot = runtime.store.get(thread_id);
  runtime.store.admit(thread_id, 'one', 'Investigate', {}, snapshot);
  runtime.store.createRun('one', thread_id, 'one', 'claude');
  const recorder = runtime.agents.record(thread_id, 'request-one', () => {});
  const entries = new ExternalEntries(transcriptPath(dir, thread_id, 'claude'));
  const query = (({ prompt }: Parameters<QueryFunction>[0]) => ({
    initializationResult: async () => ({}), close() {},
    async *[Symbol.asyncIterator]() {
      const sent = await (prompt as AsyncIterable<SDKUserMessage>)[Symbol.asyncIterator]().next();
      yield { type: 'user', uuid: sent.value.uuid, isReplay: true };
      yield { type: 'assistant', message: { content: [
        { type: 'tool_use', id: 'explore', name: 'Agent', input: {} },
        { type: 'tool_use', id: 'shell', name: 'Bash', input: { command: 'ls' } }] } };
      yield { type: 'system', subtype: 'task_started', task_id: 'a', task_type: 'local_agent', description: 'Look', prompt: 'Inspect', tool_use_id: 'explore' };
      yield { type: 'system', subtype: 'task_started', task_id: 'b', task_type: 'local_bash', description: 'List', is_backgrounded: true, tool_use_id: 'shell' };
      yield { type: 'system', subtype: 'task_notification', task_id: 'a', status: 'completed', summary: 'Done' };
      for (const text of ['Found it', 'Duplicate report']) {
        yield { type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: 'explore', content: 'Report' }] },
          tool_use_result: { status: 'completed', content: [{ type: 'text', text }] } };
      }
      yield { type: 'result', subtype: 'success' };
    },
  })) as unknown as QueryFunction;
  const run = new ClaudeRun({
    snapshot, mode: 'ask', model: 'default', level: undefined, entries, approvals: new InteractiveApproval(snapshot, () => {}),
    launch: { sdk: { query }, env: {}, install: { state: 'ready', path: 'fake', version: '2.1.326', message: 'ready' } },
    signal: new AbortController().signal, dirty: undefined, agentsChanged: changes => recorder.update(changes),
    inputs: () => runtime.store.inputs(thread_id), place: (id, entry) => runtime.store.place(thread_id, id, entry),
    persist: head => runtime.store.save(snapshot, head), publish() {}, changed() {}, initialized() {}, opened() {},
  });
  try { await run.run('one', 'Investigate'); } finally { runtime.agents.finish(thread_id); entries.close(); }
  const done = await read({ ...page, run: 'latest' });
  assert.deepEqual(done.agents.map((a: any) => [a.kind, a.state, a.doing]), [['agent', 'completed', null], ['command', 'unknown', null]]);
  const detail = await read({ op: 'thread_agent', thread_id, agent_id: done.agents[0].id });
  assert.deepEqual([detail.prompt, detail.result, detail.steps_total], ['Inspect', 'Found it', null]);
  const history = await read({ op: 'history', thread_id, protocol_version: 7, include_agents: true });
  assert.deepEqual(history.agents, done.agents);
  for (const agent of done.agents) {
    assert.ok(snapshot.tools.some(tool => tool.id === agent.call));
    assert.ok(snapshot.messages.some(msg => msg.id === agent.run));
    assert.ok(history.items.some((item: any) => item.type === 'tool' && item.id === agent.call));
    assert.ok(history.items.some((item: any) => item.type === 'message' && item.id === agent.run));
  }
});

test('socket watches preserve each subscription opt-in on initial and later frames', async t => {
  const f = await setup(t, 'thread-agents', false, false);
  const create = await request(f.store, { op: 'create_thread', checkout: f.repo, protocol_version: 4,
    harness: 'claude', provider: 'claude', model_id: 'default', mode: 'ask', request_id: 'create' });
  assert.ok(create.ok, JSON.stringify(create));
  const id = create.result.thread.id;
  const watches: { op: string; include: boolean; frames: any[] }[] = [];
  for (const op of ['watch', 'watch_threads', 'watch_threads_queue']) for (const include of [false, true]) {
    const req = { op, ...(include ? { include_agents: true } : {}), ...(op === 'watch_threads_queue' ? {} : { protocol_version: 7 }),
      ...(op === 'watch' ? { thread_id: id } : {}) };
    const { frames, socket } = stream<any>(f.store, req);
    t.after(async () => { socket.destroy(); });
    watches.push({ frames, op, include });
    await until(async () => frames.length, n => n === 1);
  }
  assert.ok((await f.submit(id)).ok);
  const asked = await until(() => f.watch(id), s => !!s.pending_approval);
  for (const { frames, op } of watches) {
    await until(async () => frames.at(-1), frame => !!(op === 'watch' ? frame.thread : frame.threads?.[0])?.pending_approval);
  }
  assert.ok((await f.approve(id, asked.pending_approval!.id, true)).ok);
  await until(async () => JSON.parse(await readFile(join(f.store, `${id}.settled`), 'utf8')), marker => marker.status === 'idle');
  const rename = await request(f.store, { op: 'rename_thread', protocol_version: 7, thread_id: id, title: 'Reviewed' });
  assert.ok(rename.ok);
  assert.equal('agents' in rename.result.thread, false);
  for (const { frames, op, include } of watches) {
    const target = (frame: any) => op === 'watch' ? (frame.result ?? frame).thread : (frame.result ?? frame).threads[0];
    await until(async () => frames.at(-1), frame => frames.length > 1 && target(frame)?.title === 'Reviewed');
    for (const frame of frames) {
      const row = target(frame);
      assert.equal('agents' in row, include);
      assert.equal('agents_truncated' in row, include && op === 'watch');
    }
    if (include) {
      assert.ok(frames.some(frame => op === 'watch' ? target(frame).agents.length : target(frame).agents?.running));
      const legacy = watches.find(w => w.op === op && !w.include)!.frames;
      for (const i of [0, -1]) {
        const projected = JSON.stringify(frames.at(i), (key, value) => ['agents', 'agents_truncated'].includes(key) ? undefined : value);
        assert.equal(JSON.stringify(legacy.at(i)), projected);
      }
    }
  }
});
