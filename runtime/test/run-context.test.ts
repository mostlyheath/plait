import assert from 'node:assert/strict';
import { test } from 'node:test';
import { chmod, mkdir, mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { createModels } from '@earendil-works/pi-ai/models';
import { fauxProvider, fauxAssistantMessage, fauxToolCall } from '@earendil-works/pi-ai/providers/faux';
import { Runtime } from '../src/runtime.ts';
import { createPiTurn } from '../src/runner/pi-runner.ts';
import { acquireCheckout } from '../src/safety.ts';
import { loginEnvironment } from '../src/command/login-environment.ts';
import { HostError } from '../src/protocol.ts';
// hostRelease reads the same component.json as the host under test: empty for a
// development build, the packaged release in the installed-layout release check.
import { hostRelease, runEnvironment, runContextDetails, runContextOpening, MAX_RUN_CONTEXT_BYTES } from '../src/run-context.ts';
import type { RunContextFacts } from '../src/run-context.ts';
import { rootIdentity, runHeader } from '../src/safety.ts';
import { sandboxCommandPath, sandboxRunPath } from '../src/command/macos.ts';
import { setCommandPolicy } from '../src/command/policy.ts';
import { exec, setup } from './support/safety.ts';
import { claude, codex } from './support/record-runtime.ts';

const pause = () => new Promise(resolve => setTimeout(resolve, 20));
async function until(done: () => boolean | Promise<boolean>) {
  const end = Date.now() + 20_000;
  while (!await done()) { assert.ok(Date.now() < end, 'Timed out'); await pause(); }
}
// Select by name inside the child, so no other variable's value, even one
// containing a newline, reaches captured output or the test store.
const PRINT_PLAIT = `'${process.execPath}' -e 'for (const [k, v] of Object.entries(process.env)) if (k.startsWith("PLAIT_")) console.log(k + "=" + v)'`;
const plait = (env: NodeJS.ProcessEnv) => Object.fromEntries(Object.entries(env).filter(([key]) => key.startsWith('PLAIT_')));
const fromOutput = (output: string) => {
  const env: Record<string, string> = {};
  for (const line of output.split('\n')) {
    if (!line.startsWith('PLAIT_')) continue;
    const at = line.indexOf('=');
    if (at > 0) env[line.slice(0, at)] = line.slice(at + 1);
  }
  return env;
};
// Failure output must never contain a whole child environment.
function checkPlait(output: string, expected: Record<string, string>) {
  const actual = fromOutput(output);
  assert.deepEqual(Object.keys(actual).sort(), Object.keys(expected).sort(), `PLAIT_ names: ${Object.keys(actual).sort().join(', ')}`);
  for (const [name, value] of Object.entries(expected)) assert.equal(actual[name], value, `${name} had an unexpected value`);
}
const spoofs = {
  PLAIT_RUN: 'spoof', PLAIT_THREAD_ID: 'spoof', PLAIT_SOCKET: '/spoof.sock',
  PLAIT_STARTED_BY: 'spoof', PLAIT_RELEASE: 'spoof', PLAIT_HOST_EXE: '/spoof/host', PLAIT_LOGIN: 'spoof',
};

class FakeRuntime extends Runtime {
  override async resources() { return { skills: [], templates: [], problems: [], mcpServers: [], mcpEntries: new Map() }; }
}

async function pi(t: Parameters<typeof setup>[0], responses: Parameters<ReturnType<typeof fauxProvider>['setResponses']>[0]) {
  const { root, base } = await setup(t);
  const store = join(base, 'store');
  await mkdir(store, { mode: 0o700 });
  const models = createModels();
  const faux = fauxProvider({ tokensPerSecond: 1e8 });
  faux.setResponses(responses);
  models.setProvider(faux.provider);
  const runtime = new FakeRuntime(store, models, new Set(['faux']));
  t.after(() => runtime.close());
  return { root, base, store, runtime };
}

async function commit(root: string) {
  await exec('/usr/bin/git', ['-C', root, '-c', 'user.name=Test', '-c', 'user.email=test@invalid', '-c', 'commit.gpgsign=false', 'commit', '-q', '--allow-empty', '-m', 'base']);
}

const baseFacts = (harness: RunContextFacts['harness'], startedBy: RunContextFacts['startedBy'], plaitOnPath = false): RunContextFacts => ({
  threadId: '018f1b2c-3d4e-7f80-8a9b-0c1d2e3f4a5b',
  machine: 'test-machine.local',
  harness,
  release: '1.2.3',
  startedBy,
  plaitOnPath,
});

test('the command environment drops every PLAIT_ value before adding the fixed list', () => {
  const base = { PATH: '/usr/bin', HOME: '/home/person', ...spoofs, PLAIT: 'not-prefixed' };
  const pi = runEnvironment(base, { socket: '/tmp/host.sock', release: '1.2.3', threadId: 'thread-1', startedBy: 'message' });
  assert.deepEqual(plait(pi), {
    PLAIT_RUN: '1', PLAIT_THREAD_ID: 'thread-1', PLAIT_SOCKET: '/tmp/host.sock',
    PLAIT_STARTED_BY: 'message', PLAIT_RELEASE: '1.2.3',
  });
  assert.equal(pi.PATH, '/usr/bin');
  assert.equal(pi.HOME, '/home/person');
  assert.equal(pi.PLAIT, 'not-prefixed');
  assert.equal(base.PLAIT_THREAD_ID, 'spoof', 'the caller environment is not mutated');

  const shared = runEnvironment(base, { socket: '/tmp/host.sock', release: '' });
  assert.deepEqual(plait(shared), { PLAIT_RUN: '1', PLAIT_SOCKET: '/tmp/host.sock', PLAIT_RELEASE: '' });
  assert.equal('PLAIT_THREAD_ID' in shared, false);
  assert.equal('PLAIT_STARTED_BY' in shared, false);
});

test('the words name the thread, machine, harness, release, approval, origin, and plait on PATH', () => {
  const pi = baseFacts({ id: 'pi', approval: 'auto', commandPolicy: 'trusted' }, { kind: 'message' }, true);
  const opening = runContextOpening(pi);
  const details = runContextDetails(pi);
  assert.match(opening, /^Plait is a host that runs agents for a person, who reads the conversation in the Plait app, perhaps on another machine\./);
  assert.match(opening, /Thread ID: 018f1b2c-3d4e-7f80-8a9b-0c1d2e3f4a5b/);
  assert.match(opening, /Machine: test-machine\.local/);
  assert.match(opening, /Harness: Pi/);
  assert.match(opening, /Plait release: 1\.2\.3/);
  assert.match(details, /Approvals: auto\./);
  assert.match(details, /Command policy: trusted\./);
  assert.match(details, /Started by: message\./);
  assert.match(details, /Ask the person in the reply\./);
  assert.match(details, /plait.*plait --help/);

  const codex = runContextDetails(baseFacts(
    { id: 'codex', modeId: 'ask', mode: 'Ask', modeDetail: 'Codex asks when it needs more than its sandbox.' },
    { kind: 'automation', name: 'Nightly review' },
  ));
  assert.match(codex, /Harness|^/);
  assert.match(codex, /Approvals: Ask \(ask\) — Codex asks when it needs more than its sandbox\./);
  assert.doesNotMatch(codex, /Command policy/);
  assert.match(codex, /Started by: automation Nightly review\. No one may be watching, so finish without waiting on an answer and end with a summary of what was done\./);

  const claude = runContextDetails(baseFacts(
    { id: 'claude', modeId: 'accept_edits', mode: 'Accept edits', modeDetail: 'Claude Code edits files in this checkout without asking.' },
    { kind: 'message' },
  ));
  assert.match(claude, /Approvals: Accept edits \(accept_edits\)/);
  assert.doesNotMatch(claude, /Command policy/);
  assert.doesNotMatch(claude, /plait --help/);
});

test('the full host-supplied block stays below 2 KiB with long realistic values', async t => {
  const { root } = await setup(t);
  await commit(root);
  const facts: RunContextFacts = {
    threadId: 't'.repeat(64),
    machine: 'm'.repeat(64),
    release: 'r'.repeat(32),
    harness: { id: 'claude', modeId: 'x'.repeat(24), mode: 'y'.repeat(24), modeDetail: 'd'.repeat(112) },
    startedBy: { kind: 'automation', name: 'a'.repeat(64) },
    plaitOnPath: true,
  };
  for (const vcs of ['git', 'folder'] as const) {
    const header = await runHeader(root, vcs, facts);
    assert.ok(Buffer.byteLength(header) <= MAX_RUN_CONTEXT_BYTES, `${vcs}: ${Buffer.byteLength(header)}`);
    assert.match(header, /Started by: automation/);
    assert.match(header, /plait --help/);
  }
  const longFolder = await runHeader('/tmp/' + 'x'.repeat(4096), 'folder', facts);
  assert.ok(Buffer.byteLength(longFolder) <= MAX_RUN_CONTEXT_BYTES);
  assert.match(longFolder, /Plait run context/);
  const unicode = await runHeader(root, 'folder', { ...facts, machine: '🖥️'.repeat(100) });
  assert.ok(Buffer.byteLength(unicode) <= MAX_RUN_CONTEXT_BYTES);
  assert.doesNotMatch(unicode, /\uD83D\n/);
});

test('the worst-case block shortens only variable values and keeps long automation names distinct', async t => {
  const { base } = await setup(t);
  let deep = base;
  // Long, but the branch's ref file must stay under macOS's 1024-byte path limit.
  for (const part of ['a', 'b', 'c', 'd']) deep = join(deep, part.repeat(160));
  await mkdir(deep, { recursive: true });
  await exec('/usr/bin/git', ['init', '-q', deep]);
  await writeFile(join(deep, 'tracked.txt'), 'base\n');
  await exec('/usr/bin/git', ['-C', deep, 'add', '.']);
  await commit(deep);
  await exec('/usr/bin/git', ['-C', deep, 'checkout', '-q', '-b', 'b'.repeat(200)]);
  const common = 'Shared automation ' + 'n'.repeat(60);
  const facts = (name: string): RunContextFacts => ({
    threadId: 't'.repeat(64),
    machine: 'm'.repeat(64),
    release: 'r'.repeat(32),
    harness: { id: 'claude', modeId: 'x'.repeat(24), mode: 'y'.repeat(24), modeDetail: 'd'.repeat(112) },
    startedBy: { kind: 'automation', name },
    plaitOnPath: true,
  });
  const first = await runHeader(deep, 'git', facts(common + ' first'));
  const second = await runHeader(deep, 'git', facts(common + ' second'));
  // Whitespace normalization makes these names equal, so the suffix must hash
  // the original names to keep them distinct.
  const oneSpace = await runHeader(deep, 'git', facts('n'.repeat(64) + ' shared tail'));
  const twoSpaces = await runHeader(deep, 'git', facts('n'.repeat(64) + '  shared tail'));
  assert.ok(Buffer.byteLength(first) < MAX_RUN_CONTEXT_BYTES, String(Buffer.byteLength(first)));
  assert.ok(Buffer.byteLength(second) < MAX_RUN_CONTEXT_BYTES, String(Buffer.byteLength(second)));
  for (const required of ['Thread ID:', 'Machine:', 'Harness: Claude Code', 'Plait release:', 'Approvals:', 'Started by: automation',
    'Ask the person in the reply.', 'plait --help', 'Working directory:', 'Branch:', 'Base at run start:', 'Checkout:']) {
    assert.ok(first.includes(required), required);
  }
  assert.match(first, /Working directory: ".*…"/);
  assert.match(first, /Branch: ".*…"/);
  const firstName = first.split('\n').find(line => line.startsWith('Started by: automation'))!;
  const secondName = second.split('\n').find(line => line.startsWith('Started by: automation'))!;
  const oneSpaceName = oneSpace.split('\n').find(line => line.startsWith('Started by: automation'))!;
  const twoSpacesName = twoSpaces.split('\n').find(line => line.startsWith('Started by: automation'))!;
  assert.notEqual(firstName, secondName);
  assert.notEqual(oneSpaceName, twoSpacesName);
  assert.match(firstName, /…#[0-9a-f]{8}\. No one may be watching/);
  assert.match(secondName, /…#[0-9a-f]{8}\. No one may be watching/);
});

test('the sandbox PATH probe uses the bounded command preparation and never opens a FIFO', async t => {
  const { root, base } = await setup(t);
  const home = join(base, 'home');
  const standard = join(home, '.rustup', 'toolchains', '1.98.1-test', 'bin');
  const custom = join(home, '.rustup', 'toolchains', '1.99.0-test', 'bin');
  await mkdir(standard, { recursive: true });
  await mkdir(custom, { recursive: true });
  const previousHome = process.env.HOME;
  process.env.HOME = home;
  t.after(() => { if (previousHome === undefined) delete process.env.HOME; else process.env.HOME = previousHome; });
  let nodeDir: string;
  try { nodeDir = dirname(await realpath(process.execPath)); }
  catch { nodeDir = dirname(process.execPath); }
  const initial = await sandboxCommandPath(root, home, nodeDir);
  assert.equal(await sandboxRunPath(root), initial.path);
  assert.ok(initial.path.split(':').includes(standard));
  assert.equal(initial.toolchainRoot, dirname(standard));
  const config = join(root, 'rust-toolchain.toml');
  await writeFile(config, '[toolchain]\nchannel = "1.99.0"\n');
  const selected = await sandboxCommandPath(root, home, nodeDir);
  assert.equal(await sandboxRunPath(root), selected.path);
  assert.ok(selected.path.split(':').includes(custom));
  assert.ok(!selected.path.split(':').includes(standard));
  assert.equal(selected.toolchainRoot, dirname(custom));
  await rm(config);
  await exec('/usr/bin/mkfifo', [config]);
  const start = Date.now();
  await assert.rejects(sandboxRunPath(root), /regular file/);
  assert.ok(Date.now() - start < 2000, 'the probe did not block on the FIFO');
});

async function piEnvironment(t: Parameters<typeof setup>[0], policy: 'trusted' | 'sandboxed') {
  const previous = process.env.PLAIT_HOST_SPOOF;
  process.env.PLAIT_HOST_SPOOF = 'host-leak';
  t.after(async () => { if (previous === undefined) delete process.env.PLAIT_HOST_SPOOF; else process.env.PLAIT_HOST_SPOOF = previous; });
  const contexts: string[] = [];
  const h = await pi(t, [
    context => {
      contexts.push(JSON.stringify(context.messages));
      return fauxAssistantMessage([fauxToolCall('command', { command: PRINT_PLAIT }, { id: 'env' })], { stopReason: 'toolUse' });
    },
    fauxAssistantMessage('done'),
  ]);
  await commit(h.root);
  const identity = await rootIdentity(h.root);
  setCommandPolicy(h.runtime.store, h.root, identity, policy);
  const created: any = await h.runtime.reply({ protocol_version: 6, op: 'create_thread', checkout: h.root, request_id: 'c', harness: 'pi', provider: 'faux', model_id: 'faux-1' });
  assert.equal(created.ok, true, JSON.stringify(created));
  const id = created.result.thread.id as string;
  const submitted: any = await h.runtime.reply({ protocol_version: 6, op: 'submit', thread_id: id, request_id: 'r', text: 'show env', approval: 'auto' });
  assert.equal(submitted.ok, true, JSON.stringify(submitted));
  await until(() => h.runtime.snapshot(id).status === 'idle' && !h.runtime.sessions.has(id));
  const tool = h.runtime.snapshot(id).tools.find(tool => tool.name === 'command');
  assert.equal(tool?.status, 'done', JSON.stringify(h.runtime.snapshot(id).error));
  return { h, id, contexts, tool: tool! };
}

for (const policy of ['trusted', 'sandboxed'] as const) {
  test(`a ${policy} Pi command sees exactly the five run variables`, { skip: policy === 'sandboxed' && process.platform !== 'darwin' }, async t => {
    const { h, id, contexts, tool } = await piEnvironment(t, policy);
    assert.match(contexts[0], /Thread ID: /);
    assert.match(contexts[0], /Harness: Pi/);
    assert.match(contexts[0], /Approvals: auto/);
    assert.match(contexts[0], new RegExp(`Command policy: ${policy}`));
    checkPlait(tool.output, {
      PLAIT_RUN: '1', PLAIT_THREAD_ID: id, PLAIT_SOCKET: join(h.store, 'host.sock'),
      PLAIT_STARTED_BY: 'message', PLAIT_RELEASE: hostRelease(),
    });
  });
}

test('a Codex app-server gets only the shared run variables, not the thread or its origin', async t => {
  const h = await codex(t, 'turn', false, spoofs);
  const thread = await h.create();
  await h.submit(thread.id, 'run');
  await h.finish(thread.id);
  const frames = (await readFile(join(h.store, 'frames.jsonl'), 'utf8')).trim().split('\n').filter(Boolean).map(line => JSON.parse(line));
  const env = frames.filter(frame => frame.plait).at(-1)?.plait;
  assert.deepEqual(env, { PLAIT_RUN: '1', PLAIT_SOCKET: join(h.store, 'host.sock'), PLAIT_RELEASE: hostRelease() });
  const instructions = frames.find(frame => frame.method === 'thread/start')?.params.developerInstructions;
  assert.match(instructions, new RegExp(`Thread ID: ${thread.id}`));
  assert.match(instructions, /Harness: Codex/);
  assert.match(instructions, /Approvals: Ask \(ask\)/);
});

test('a Claude Code process gets all five run variables and the words name its mode', async t => {
  const h = await claude(t, 'turn', 'auto', spoofs);
  const thread = await h.create();
  await h.submit(thread.id, 'run');
  await h.idle(thread.id);
  const frames = (await readFile(join(h.store, 'claude-images.jsonl'), 'utf8')).trim().split('\n').filter(Boolean).map(line => JSON.parse(line));
  const env = frames.filter(frame => frame.plait && frame.argv?.includes('stream-json')).at(-1)?.plait;
  assert.deepEqual(env, {
    PLAIT_RUN: '1', PLAIT_THREAD_ID: thread.id, PLAIT_SOCKET: join(h.store, 'host.sock'),
    PLAIT_STARTED_BY: 'message', PLAIT_RELEASE: hostRelease(),
  });
});

test('an automation-started run names the automation and marks its command environment', async t => {
  const { root, base } = await setup(t);
  await commit(root);
  const store = join(base, 'store');
  await mkdir(store, { mode: 0o700 });
  const contexts: string[] = [];
  const models = createModels();
  const faux = fauxProvider({ tokensPerSecond: 1e8 });
  faux.setResponses([
    context => {
      contexts.push(JSON.stringify(context.messages));
      return fauxAssistantMessage([fauxToolCall('command', { command: PRINT_PLAIT }, { id: 'env' })], { stopReason: 'toolUse' });
    },
    fauxAssistantMessage('done'),
  ]);
  models.setProvider(faux.provider);
  const runtime = new FakeRuntime(store, models, new Set(['faux']));
  t.after(() => runtime.close());
  runtime.startBackground(async request => {
    const reply = await runtime.reply(request);
    if (reply.error) throw new HostError(reply.error.code, reply.error.message);
    return reply.result;
  });
  setCommandPolicy(runtime.store, root, await rootIdentity(root), 'trusted');
  const created = await runtime.handle({
    op: 'create_automation', request_id: 'create',
    definition: {
      name: 'Nightly review', instructions: 'Review recent changes',
      target: { kind: 'project', checkout: root },
      harness: 'pi', provider: 'faux', model_id: 'faux-1', approval: 'auto',
      command_policy: 'trusted', schedule: { kind: 'hourly', minute: 0, timeZone: 'UTC' },
    },
  }) as { automation: { id: string } };
  let saved: any;
  for (let attempt = 0; attempt < 1000; attempt++) {
    saved = await runtime.handle({ op: 'get_automation', id: created.automation.id });
    if (saved.automation.state !== 'preparing') break;
    await pause();
  }
  assert.equal(saved.automation.state, 'active', String(saved.automation.error));
  const thread = saved.automation.thread_id as string;
  const { occurrence } = await runtime.handle({ op: 'run_automation_now', id: created.automation.id, request_id: 'now' }) as { occurrence: { request_id: string } };
  assert.ok(occurrence.request_id);
  await until(() => contexts.length > 0);
  await until(() => runtime.snapshot(thread).status === 'idle' && !runtime.sessions.has(thread));
  assert.match(contexts[0], /Started by: automation Nightly review\. No one may be watching, so finish without waiting on an answer and end with a summary of what was done\./);
  const tool = runtime.snapshot(thread).tools.find(tool => tool.name === 'command');
  const env = Object.fromEntries(tool!.output.split('\n').filter(line => line.includes('=')).map(line => {
    const at = line.indexOf('=');
    return [line.slice(0, at), line.slice(at + 1)];
  }));
  assert.equal(plait(env).PLAIT_STARTED_BY, 'automation');
  assert.equal(plait(env).PLAIT_THREAD_ID, thread);
  // An old row has no origin columns; its durable automation occurrence still names it.
  runtime.store.db.prepare('UPDATE requests SET started_by=NULL, automation_name=NULL WHERE scope=? AND id=?').run(thread, occurrence.request_id);
  assert.deepEqual(runtime.store.requestOrigin(thread, occurrence.request_id), { kind: 'automation', name: 'Nightly review' });
  runtime.store.createRun('recovered-origin', thread, occurrence.request_id, 'pi');
  assert.deepEqual(runtime.store.origin('recovered-origin'), { kind: 'automation', name: 'Nightly review' });
  // Request IDs are unique only within a thread. A message in another thread
  // that reuses this occurrence's ID is still a message.
  runtime.store.db.prepare("INSERT INTO requests(scope,id,hash,result) VALUES ('other-thread',?,'hash','{}')").run(occurrence.request_id);
  assert.deepEqual(runtime.store.requestOrigin('other-thread', occurrence.request_id), { kind: 'message' });
});

test('a login shell cannot pass its own PLAIT_ values to a trusted command', async t => {
  const { base } = await setup(t);
  const shell = join(base, 'fake-shell');
  // The login-environment contract runs `<shell> -l -c <node command>`. Play
  // the shell, export hostile values, and let the real node command print them.
  await writeFile(shell, '#!/bin/sh\nexport PLAIT_RUN=spoof PLAIT_THREAD_ID=spoof PLAIT_SOCKET=/spoof PLAIT_STARTED_BY=spoof PLAIT_RELEASE=spoof PLAIT_LOGIN=spoof\neval "$3"\n');
  await chmod(shell, 0o755);
  const previous = process.env.PLAIT_HOST_SPOOF;
  process.env.PLAIT_HOST_SPOOF = 'host-leak';
  t.after(() => { if (previous === undefined) delete process.env.PLAIT_HOST_SPOOF; else process.env.PLAIT_HOST_SPOOF = previous; });
  const environment = await loginEnvironment({ home: base, shell, user: 'test' }, new AbortController().signal);
  assert.equal(environment.source, 'login-shell');
  assert.deepEqual(plait(environment.env), {});
  assert.equal(environment.env.PATH !== undefined, true);
});

test('Pi credential commands inherit no host-private variables, but keep ordinary ones', async t => {
  const { base } = await setup(t);
  const modulePath = resolve('node_modules/@earendil-works/pi-coding-agent/dist/core/resolve-config-value.js');
  const script = resolve('test/support/private-environment-child.ts');
  const env = {
    PATH: process.env.PATH, HOME: process.env.HOME,
    PLAIT_HOST_EXE: '/private/host', PLAIT_HOST_CACHE: '/private/cache',
    PLAIT_LOCK_FD: '3', PLAIT_NOTIFY_FD: '4', PLAIT_BACKGROUND_SOCKET: '/private/background.sock',
    PLAIT_RUNNER_STORE: '/private/store', PLAIT_RUNNER_ID: 'private-runner', PLAIT_RUNNER_FD_TEST: '5',
    PLAIT_TEST_PUBLIC: 'visible',
  };
  const { stdout } = await exec(process.execPath, [script, modulePath, script], { cwd: base, env });
  const observed = JSON.parse(stdout) as { credentialNames: string[]; publicValue: string | null; host: string | null };
  assert.deepEqual(observed.credentialNames, ['PLAIT_TEST_PUBLIC']);
  assert.equal(observed.publicValue, 'visible');
  assert.equal(observed.host, '/private/host');
});

test('a detached Pi runner gives its command the run environment and thread identity', async t => {
  const { root, base } = await setup(t);
  await commit(root);
  const store = join(base, 'store');
  await mkdir(store, { mode: 0o700 });
  const saved = { turns: process.env.PLAIT_RUNNER_TEST_TURNS, scenario: process.env.PLAIT_TEST_SCENARIO };
  process.env.PLAIT_RUNNER_TEST_TURNS = '1';
  process.env.PLAIT_TEST_SCENARIO = 'pi-script';
  t.after(() => {
    if (saved.turns === undefined) delete process.env.PLAIT_RUNNER_TEST_TURNS; else process.env.PLAIT_RUNNER_TEST_TURNS = saved.turns;
    if (saved.scenario === undefined) delete process.env.PLAIT_TEST_SCENARIO; else process.env.PLAIT_TEST_SCENARIO = saved.scenario;
  });
  await writeFile(join(store, 'pi-test-script.json'), JSON.stringify({
    steps: [{ tool: { name: 'command', args: { command: PRINT_PLAIT }, id: 'env' } }, { text: 'done' }],
    retry: { enabled: false, maxRetries: 0, baseDelayMs: 10 },
  }));
  const lease = await acquireCheckout(root, 'writer');
  let events = '';
  try {
    const result = await createPiTurn().start({
      kind: 'pi', thread_id: 'detached-thread', request_id: 'request', text: 'show env', checkout: root, vcs: 'git',
      model: { provider: 'faux', modelId: 'faux-1' }, approval_mode: 'auto', command_policy: 'trusted',
      root_identity: lease.identity, max_turns: 10, retry: { enabled: false, maxRetries: 0, baseDelayMs: 10 },
      machine: 'detached-machine', release: '9.8.7', socket: join(store, 'host.sock'),
      started_by: { kind: 'automation', name: 'Nightly review' },
    }, event => { events += JSON.stringify(event) + '\n'; }, new AbortController().signal, {
      store, lease,
      manifest: { run_id: 'run', thread_id: 'detached-thread', request_id: 'request', checkout: root, harness: 'pi', build_id: 'test' },
    });
    assert.deepEqual(result, { status: 'idle' });
  } finally { await lease.close(); }
  const live = events.split('\n').filter(Boolean).map(line => JSON.parse(line));
  const tool = live.flatMap(event => event.type === 'live' ? event.payload.tools ?? [] : [])
    .filter((tool: { name?: string }) => tool.name === 'command').at(-1);
  assert.ok(tool, 'the runner reported its command');
  checkPlait(tool.output, {
    PLAIT_RUN: '1', PLAIT_THREAD_ID: 'detached-thread', PLAIT_SOCKET: join(store, 'host.sock'),
    PLAIT_STARTED_BY: 'automation', PLAIT_RELEASE: '9.8.7',
  });
});

test('a RunnerSupervisor launch gives a detached Pi command exactly the five run variables', async t => {
  const { root, base } = await setup(t);
  await commit(root);
  const store = join(base, 'store');
  await mkdir(store, { mode: 0o700 });
  const names = ['PLAIT_DETACHED_RUNNERS', 'PLAIT_RUNNER_TEST_TURNS', 'PLAIT_TEST_SCENARIO', 'PLAIT_TEST_SCRIPT', 'PLAIT_HOST_SPOOF', 'PLAIT_RUNNER_STORE', 'PLAIT_RUNNER_ID'] as const;
  const saved = Object.fromEntries(names.map(name => [name, process.env[name]]));
  process.env.PLAIT_DETACHED_RUNNERS = '1';
  process.env.PLAIT_RUNNER_TEST_TURNS = '1';
  process.env.PLAIT_TEST_SCENARIO = 'pi-script';
  process.env.PLAIT_TEST_SCRIPT = join(store, 'pi-test-script.json');
  process.env.PLAIT_HOST_SPOOF = 'host-leak';
  process.env.PLAIT_RUNNER_STORE = '/host/private/store';
  process.env.PLAIT_RUNNER_ID = 'host-private-id';
  t.after(() => {
    for (const name of names) {
      const value = saved[name];
      if (value === undefined) delete process.env[name]; else process.env[name] = value;
    }
  });
  await writeFile(process.env.PLAIT_TEST_SCRIPT, JSON.stringify({
    steps: [{ tool: { name: 'command', args: { command: PRINT_PLAIT }, id: 'env' } }, { text: 'done' }],
    retry: { enabled: false, maxRetries: 0, baseDelayMs: 10 },
  }));
  const models = createModels();
  const faux = fauxProvider({ tokensPerSecond: 1e8 });
  faux.setResponses([fauxAssistantMessage('unused')]);
  models.setProvider(faux.provider);
  const runtime = new FakeRuntime(store, models, new Set(['faux']));
  t.after(() => runtime.close());
  setCommandPolicy(runtime.store, root, await rootIdentity(root), 'trusted');
  const created: any = await runtime.reply({ protocol_version: 6, op: 'create_thread', checkout: root, request_id: 'c', harness: 'pi', provider: 'faux', model_id: 'faux-1' });
  assert.equal(created.ok, true, JSON.stringify(created));
  const id = created.result.thread.id as string;
  const submitted: any = await runtime.reply({ protocol_version: 6, op: 'submit', thread_id: id, request_id: 'r', text: 'show env', approval: 'auto' });
  assert.equal(submitted.ok, true, JSON.stringify(submitted));
  await until(() => runtime.snapshot(id).status === 'idle' && !runtime.runnerSessions.has(id));
  const tool = runtime.snapshot(id).tools.find(tool => tool.name === 'command');
  assert.equal(tool?.status, 'done', JSON.stringify(runtime.snapshot(id).error));
  checkPlait(tool!.output, {
    PLAIT_RUN: '1', PLAIT_THREAD_ID: id, PLAIT_SOCKET: join(store, 'host.sock'),
    PLAIT_STARTED_BY: 'message', PLAIT_RELEASE: hostRelease(),
  });
});

test('constructing a Runtime leaves the process’s own PLAIT_ variables alone', async t => {
  // Only the host's entry points strip private values. A Runtime made inside
  // a test process must not remove what that process needs, such as
  // PLAIT_HOST_BINARY, which the installed-layout release check depends on.
  const before = { PLAIT_HOST_BINARY: process.env.PLAIT_HOST_BINARY, PLAIT_HOST_EXE: process.env.PLAIT_HOST_EXE };
  process.env.PLAIT_HOST_BINARY = '/kept/plait-host';
  process.env.PLAIT_HOST_EXE = '/kept/plait-host';
  t.after(() => {
    for (const [key, value] of Object.entries(before)) {
      if (value === undefined) delete process.env[key]; else process.env[key] = value;
    }
  });
  const directory = await realpath(await mkdtemp(join(tmpdir(), 'plait-runtime-env-')));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const runtime = new Runtime(directory, createModels(), new Set());
  try {
    assert.equal(process.env.PLAIT_HOST_BINARY, '/kept/plait-host');
    assert.equal(process.env.PLAIT_HOST_EXE, '/kept/plait-host');
  } finally { await runtime.close(); }
});
