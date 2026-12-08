import assert from 'node:assert/strict';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test, type TestContext } from 'node:test';
import { setImmediate as tick } from 'node:timers/promises';
import { fixtureDirectory } from './support/temp.ts';
import './support/safety.ts';
import { Providers } from '../src/providers.ts';
import { piProviders } from '../src/pi-providers.ts';
import { Runtime } from '../src/runtime.ts';
import { RunnerRegistry } from '../src/runner/registry.ts';
import { RunnerSupervisor } from '../src/runner/supervisor.ts';
import type { Snapshot } from '../src/protocol.ts';

const address = 'http://127.0.0.1:39001/v1';
const moved = { op: 'update_endpoint', id: 'lab', base_url: 'http://127.0.0.1:39002/v1', key: 'new-key' };
const remove = { op: 'remove_endpoint', id: 'lab' };
const busy = { code: 'busy', message: 'A run is using this endpoint. Wait for it to finish or stop it, then change the address.' };
const choice = { provider: 'lab', model_id: 'small' };

function barrier() {
  let release!: () => void;
  const promise = new Promise<void>(resolve => { release = resolve; });
  return { promise, release };
}

async function fixture(t: TestContext) {
  const root = await fixtureDirectory(join(tmpdir(), 'plait-endpoint-busy-'));
  const agent = join(root, 'agent'), checkout = join(root, 'checkout'), store = join(root, 'store');
  for (const dir of [agent, checkout, store]) await mkdir(dir, { mode: 0o700 });
  const models = join(agent, 'models.json'), auth = join(agent, 'auth.json');
  await writeFile(models, JSON.stringify({ providers: { lab: { baseUrl: address, apiKey: 'none',
    api: 'openai-completions', models: [{ id: 'small' }, { id: 'other', baseUrl: 'http://127.0.0.1:39003/v1' }] } } }));
  await writeFile(auth, JSON.stringify({ lab: { type: 'api_key', key: 'original-key' } }), { mode: 0o600 });
  const source = piProviders(agent, async () => ({}));
  const registry = await source.load();
  const runtime = new Runtime(store, registry.models, registry.authenticated);
  runtime.providers = new Providers(runtime, source, registry);
  runtime.retry.enabled = false;
  t.mock.method(runtime, 'resources', async () => ({ skills: [], templates: [], problems: [] }));
  t.after(() => runtime.close());
  const { thread } = await runtime.handle({ op: 'create_thread', request_id: 'create', checkout, ...choice }) as { thread: Snapshot };
  const reply = (input: unknown) => runtime.reply(input);
  const files = () => Promise.all([readFile(models, 'utf8'), readFile(auth, 'utf8')]);
  return { runtime, source, thread, reply, files };
}

test('an active Pi run protects its endpoint and model origins until it finishes', {
  timeout: 30000, skip: process.env.PLAIT_DETACHED_RUNNERS === '1' && 'The model request is held in this process.',
}, async t => {
  const f = await fixture(t);
  const started = barrier(), finish = barrier();
  t.mock.method(globalThis, 'fetch', async () => {
    started.release();
    await finish.promise;
    return new Response(null, { status: 401 });
  });
  await f.runtime.submit(f.thread.id, 'send', 'Hello');
  const done = f.runtime.sessions.get(f.thread.id)!.finished!;
  try {
    await Promise.race([started.promise, done]);
    assert.equal(f.runtime.snapshot(f.thread.id).status, 'running');
    const before = await f.files();
    for (const edit of [moved, remove, { op: 'update_endpoint', id: 'lab', model_ids: ['small'], key: 'new-key' }]) {
      assert.deepEqual((await f.reply(edit)).error, busy);
      assert.deepEqual(await f.files(), before);
    }
    assert.equal((await f.reply({ op: 'update_endpoint', id: 'lab', base_url: address + '/path', key: 'rotated-key' })).ok, true);
    const [models, auth] = await f.files();
    assert.equal(JSON.parse(models).providers.lab.baseUrl, address + '/path');
    assert.equal(JSON.parse(auth).lab.key, 'rotated-key');
  } finally { finish.release(); await done; }
  assert.equal((await f.reply(moved)).ok, true);
  const [models, auth] = await f.files();
  assert.equal(JSON.parse(models).providers.lab.baseUrl, moved.base_url);
  assert.equal(JSON.parse(auth).lab.key, moved.key);
});

test('naming holds the endpoint until its call settles or is cancelled, and a saved check until it settles', async t => {
  const f = await fixture(t);
  const naming = barrier(), endName = barrier(), checking = barrier(), endCheck = barrier();
  t.mock.method(f.runtime.models, 'completeSimple', async () => {
    naming.release();
    await endName.promise;
    throw new Error('Naming failed');
  });
  t.mock.method(globalThis, 'fetch', async () => {
    checking.release();
    await endCheck.promise;
    return Response.json({ data: [] });
  });
  f.runtime.naming.handle({ op: 'set_thread_naming', enabled: true, model: choice });
  f.runtime.store.admit(f.thread.id, 'first', 'Name this thread', {}, f.thread);
  f.runtime.naming.accepted(f.thread.id, 'first', 'Name this thread');
  await naming.promise;
  const check = f.reply({ op: 'check_endpoint', id: 'lab' });
  try {
    await checking.promise;
    assert.deepEqual((await f.reply(moved)).error, busy);
    endCheck.release();
    assert.equal((await check).ok, true);
    // Naming still holds it; cancelling the job aborts its call and releases the endpoint, even
    // though the mocked call never settles on its own.
    assert.deepEqual((await f.reply(remove)).error, busy);
    await f.runtime.naming.close();
    await tick();
    assert.equal((await f.reply(remove)).ok, true);
  } finally { endCheck.release(); endName.release(); }
});

test('recovering a live detached run restores protection for its provider', async t => {
  const f = await fixture(t);
  const runners = new RunnerRegistry(f.runtime.directory);
  const lock = await runners.acquire('live');
  try {
    await runners.writeManifest({ run_id: 'live', thread_id: f.thread.id, request_id: 'send',
      checkout: f.thread.checkout, harness: 'pi', build_id: 'test' });
    t.mock.method(RunnerSupervisor.prototype, 'attach', async () => {});
    await f.runtime.recover();
    assert.deepEqual((await f.reply(moved)).error, busy);
    assert.deepEqual((await f.reply(remove)).error, busy);
  } finally { await lock.close(); }
});

test('a saved check that starts during a move uses the new registry and key', async t => {
  const f = await fixture(t);
  const reloading = barrier(), publish = barrier();
  const load = f.source.load.bind(f.source);
  t.mock.method(f.source, 'load', async (...args: Parameters<typeof load>) => {
    reloading.release(); await publish.promise; return load(...args);
  }, { times: 1 });
  const requests: [string, string | null][] = [];
  const checking = barrier(), finish = barrier();
  t.mock.method(globalThis, 'fetch', async (url: string, init: RequestInit) => {
    requests.push([url, new Headers(init.headers).get('authorization')]);
    checking.release(); await finish.promise;
    return Response.json({ data: [] });
  });
  const edit = f.reply(moved);
  await reloading.promise;
  const check = f.reply({ op: 'check_endpoint', id: 'lab' });
  try {
    await tick();
    assert.deepEqual(requests, []);
    publish.release();
    assert.equal((await edit).ok, true);
    await checking.promise;
    assert.deepEqual(requests, [[moved.base_url + '/models', 'Bearer new-key']]);
    assert.deepEqual((await f.reply(remove)).error, busy);
  } finally { publish.release(); finish.release(); }
  assert.equal((await check).ok, true);
  assert.equal((await f.reply(remove)).ok, true);
});
