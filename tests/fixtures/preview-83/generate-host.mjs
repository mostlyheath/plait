// Run from the tagged runtime alongside src/ and its locked packages.
import { execFileSync } from 'node:child_process';
import { closeSync, mkdirSync, openSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { createModels } from '@earendil-works/pi-ai/models';
import { Store } from './src/store.ts';
import { Runtime } from './src/runtime.ts';
import { rootIdentity } from './src/safety.ts';
import { ExternalEntries, transcriptPath } from './src/external/entries.ts';

const [store, tabs] = process.argv.slice(2);
const checkout = '/tmp/plait-preview83-project';
mkdirSync(store, { mode: 0o700 });
mkdirSync(checkout, { mode: 0o700 }); // Refuse an existing checkout.
try {
  execFileSync('git', ['init', '--quiet', '-b', 'main', checkout], { stdio: 'inherit' });
  writeFileSync(join(checkout, 'notes.txt'), 'First line\n');
  // Model an immediate upgrade regardless of when the test runs (records expire).
  Date.now = () => Date.UTC(2026, 0, 2);
  const seed = new Store(store);
  seed.setSetting('review_host_id', 'fixture-host');
  seed.close();
  const host = new Runtime(store, createModels(), new Set());
  try {
    const model = { provider: 'claude', model_id: 'default' };
    const thread = { id: 'review', checkout, title: 'Review notes', model,
      harness: { id: 'claude', version: null }, status: 'idle',
      messages: [], tools: [], live_text: '', truncated: false, pending_approval: null, error: null };
    for (const harness of ['pi', 'codex']) {
      const other = { ...thread, id: harness + '-notes', title: harness + ' notes',
        model: { provider: harness === 'pi' ? 'fixture' : 'codex', model_id: 'small' },
        harness: harness === 'pi' ? undefined : { id: harness, version: null, mode: 'read_only' } };
      host.store.admit('create', 'create-' + harness, [checkout, harness], { thread: other }, other, await rootIdentity(checkout), [], 'git');
    }
    await host.handle({ op: 'workspace_import', device: 'fixture-device', projects: [checkout], hidden: [], worktrees: [], seen: [] });
    host.store.setDefault(model);
    host.store.admit(thread.id, 'first', 'Read the notes', { accepted: true }, thread, await rootIdentity(checkout), [], 'git');
    host.store.place(thread.id, 'first', 1);
    host.store.createRun('run-1', thread.id, 'first', 'claude');
    // Feed the tagged host's real captures into the detached runner's indexer.
    function capture(kind, id, before) {
      const input = join(store, 'capture-in'), output = join(store, 'capture-out');
      writeFileSync(input, JSON.stringify({ checkout, store, id, before: before?.made.commit }));
      const reader = openSync(input, 'r'), writer = openSync(output, 'w');
      try { execFileSync(process.env.PLAIT_HOST_EXE, ['record'], { stdio: [reader, writer, 'inherit'] }); }
      finally { closeSync(reader); closeSync(writer); }
      const made = JSON.parse(readFileSync(output, 'utf8'));
      rmSync(input); rmSync(output);
      host.records.indexRunnerRecord(kind, { thread_id: thread.id, request_id: 'first', checkout, id, made, state: 'ready', before: before?.id });
      return { id, made };
    }
    const before = capture('before', '00000000-0000-4000-8000-000000000001');
    writeFileSync(join(checkout, 'notes.txt'), 'First line\nSecond line\n');
    capture('after', '00000000-0000-4000-8000-000000000002', before);
    const transcript = new ExternalEntries(transcriptPath(store, thread.id, 'claude'));
    transcript.setThread('external-review');
    transcript.append([
      { id: 1, kind: 'message', model: [{ role: 'user', content: 'Read the notes' }] },
      { id: 2, kind: 'message', model: [{ role: 'assistant', content: [{ type: 'text', text: 'Added a line.' }] }] },
    ]);
    transcript.close();
    // The older user message must be read from history, beyond the watch snapshot.
    thread.truncated = true;
    thread.messages = [{ id: '2-0', role: 'assistant', text: 'Added a line.' }];
    host.store.saveRunEvent('run-1', 2, thread, { head: 2, finished: true, state: 'dead' });
    host.store.enqueue('follow-up', 'Summarize the notes', { accepted: true }, { mode: 'follow_up', approval: 'ask' }, thread);
    host.store.enqueue('later', 'Check the index', { accepted: true }, { mode: 'follow_up', approval: 'ask' }, thread, [], true);
    await host.handle({ op: 'device_state_set', device: 'fixture-device', revision: 0,
      state: { tabs: JSON.parse(readFileSync(tabs, 'utf8')) } });
  } finally { await host.close(); }
} finally { rmSync(checkout, { recursive: true }); }
