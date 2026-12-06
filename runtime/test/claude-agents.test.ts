import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import test from 'node:test';
import type {
  SDKBackgroundTasksChangedMessage, SDKMessage, SDKTaskNotificationMessage, SDKTaskProgressMessage,
  SDKTaskStartedMessage, SDKTaskUpdatedMessage,
} from '@anthropic-ai/claude-agent-sdk';
import type { AgentOutput } from '@anthropic-ai/claude-agent-sdk/sdk-tools';
import { ClaudeAgents } from '../src/claude/agents.ts';
import { ClaudeTranscript } from '../src/claude/transcript.ts';

const session_id = randomUUID();
const run = 'request-first';
const usage = { tool_uses: 8, total_tokens: 19600, duration_ms: 22000 };
const system = () => ({ type: 'system' as const, uuid: randomUUID(), session_id });
const start = (task_id: string, fields: Partial<SDKTaskStartedMessage> = {}): SDKTaskStartedMessage =>
  ({ ...system(), subtype: 'task_started', task_id, task_type: 'local_agent', description: 'Investigate', ...fields });
const update = (task_id: string, patch: SDKTaskUpdatedMessage['patch'], run_id?: string): SDKTaskUpdatedMessage =>
  ({ ...system(), subtype: 'task_updated', task_id, run_id, patch });
const progress = (task_id: string, fields: Partial<SDKTaskProgressMessage> = {}): SDKTaskProgressMessage =>
  ({ ...system(), subtype: 'task_progress', task_id, description: 'Looking', usage, ...fields });
const end = (task_id: string, status: SDKTaskNotificationMessage['status'], fields: Partial<SDKTaskNotificationMessage> = {}): SDKTaskNotificationMessage =>
  ({ ...system(), subtype: 'task_notification', task_id, status, summary: 'Finished', output_file: '/output', ...fields });
const level = (tasks: SDKBackgroundTasksChangedMessage['tasks']): SDKBackgroundTasksChangedMessage =>
  ({ ...system(), subtype: 'background_tasks_changed', tasks });
const call = (id: string, name: string, input: object = {}) => ({ type: 'tool_use', id, name, input });
const assistant = (block: object, parent_tool_use_id: string | null = null) => ({
  type: 'assistant', session_id, uuid: randomUUID(), parent_tool_use_id,
  message: { id: 'msg', type: 'message', role: 'assistant', model: 'reported-parent-model', content: [block] },
});
const result = (id: string, tool_use_result: unknown, parent_tool_use_id: string | null = null, is_error = false) => ({
  type: 'user', session_id, uuid: randomUUID(), parent_tool_use_id, tool_use_result,
  message: { role: 'user', content: [{ type: 'tool_result', tool_use_id: id, content: 'Model-facing text with an ID trailer', is_error }] },
});
const report = (text: string): AgentOutput => ({
  status: 'completed', content: [{ type: 'text', text }], agentId: 'sdk-task', resolvedModel: 'ignored', prompt: 'Work',
  totalToolUseCount: 1, totalDurationMs: 2, totalTokens: 3,
  usage: { input_tokens: 2, output_tokens: 1, cache_creation_input_tokens: null, cache_read_input_tokens: null,
    server_tool_use: null, service_tier: null, cache_creation: null },
});

function fixture() {
  const transcript = new ClaudeTranscript([], 1);
  const tracker = new ClaudeAgents(run);
  const send = (message: object) => transcript.apply(message as SDKMessage, tracker);
  const list = () => tracker.list();
  const agent = () => list().agents[0];
  const detail = () => tracker.detail(agent().id)!;
  return { transcript, tracker, send, list, agent, detail };
}

test('start, own tool frames and reported end produce the host fields without entering the conversation', () => {
  const { transcript, send, list, agent, detail } = fixture();
  const before = Date.now();
  send(assistant(call('launch', 'Agent', { prompt: 'Different from the task event' })));
  send(start('sdk-task', { tool_use_id: 'launch', prompt: 'Find the bug', subagent_type: 'Explore', is_backgrounded: false }));
  const { id, started_at } = agent();
  assert.match(id, /^[\da-f-]{36}$/);
  assert.ok(before <= started_at && started_at <= Date.now());
  assert.deepEqual(list(), { running: 1, commands: 0, dropped: 0, agents: [{
    id, run, kind: 'agent', state: 'running', task: 'Investigate', started_at, ended_at: null, call: 'launch',
    parent: null, name: 'Explore', background: false, model: null, effort: null, harness: null,
    doing: null, note: null, steps: null, tokens: null, elapsed_ms: null,
  }] });
  assert.equal(detail().prompt, 'Find the bug');
  const view = transcript.view();
  send(progress('sdk-task', { last_tool_name: 'Read' }));
  assert.deepEqual(agent().doing, { name: 'read', target: null });
  assert.deepEqual(detail().steps, []);
  send({ type: 'stream_event', session_id, uuid: randomUUID(), parent_tool_use_id: 'launch',
    event: { type: 'content_block_start', index: 0, content_block: call('read', 'Read') } });
  assert.equal(detail().steps[0].status, 'running');
  send(assistant(call('read', 'Read', { file_path: 'src/main.rs' }), 'launch'));
  send(result('read', {}, 'launch'));
  assert.deepEqual(detail().steps, [{ name: 'read', target: 'src/main.rs', status: 'done' }]);
  assert.deepEqual(agent().doing, { name: 'read', target: 'src/main.rs' });
  assert.deepEqual(transcript.view(), view);
  send(result('launch', report('Found the bug')));
  assert.equal(agent().state, 'running');
  assert.equal(detail().result, null);
  send(update('sdk-task', { description: 'Investigated sources', status: 'completed', end_time: 1 }));
  assert.equal(detail().result, 'Found the bug');
  assert.equal(agent().doing, null);
  const ended_at = agent().ended_at!;
  assert.ok(started_at <= ended_at && ended_at <= Date.now());
  send(end('sdk-task', 'completed', { usage: { ...usage, tool_uses: 10 }, summary: 'All done' }));
  send(progress('sdk-task', { last_tool_name: 'Write' }));
  send(update('sdk-task', { status: 'running' }));
  assert.equal(agent().ended_at, ended_at);
  assert.equal(agent().state, 'completed');
  assert.equal(agent().note, 'All done');
  assert.equal(agent().task, 'Investigated sources');
  assert.equal(detail().steps_total, 10);
  assert.equal(agent().tokens, 19600);
  assert.equal(agent().elapsed_ms, 22000);
  assert.ok(!JSON.stringify(detail()).includes('sdk-task'));
});

test('states, ends and repeats remain scoped to the run of the SDK task', () => {
  const { send, tracker, list, agent } = fixture();
  send(end('unseen', 'failed'));
  send(progress('unseen'));
  send(update('unseen', { status: 'completed', is_backgrounded: true }));
  assert.deepEqual(list().agents, []);
  const id = 'private-task';
  send(start(id, { run_id: 'r2' }));
  const first = agent();
  send(start(id, { run_id: 'r2', description: 'Duplicate' }));
  send(start(id, { run_id: 'r1' }));
  assert.deepEqual(list().agents, [first]);
  send(update(id, { status: 'pending' }, 'r2'));
  assert.equal(agent().state, 'starting');
  send(update(id, { status: 'paused' }, 'r2'));
  assert.equal(agent().state, 'paused');
  assert.equal(list().running, 0);
  send(update(id, { status: 'running' }, 'r2'));
  send(end(id, 'failed', { run_id: 'r2' }));
  send(update(id, { status: 'running' }, 'r2'));
  send(start(id, { run_id: 'r3' }));
  send(update(id, { status: 'completed' }, 'r2'));
  send(end(id, 'failed', { run_id: 'r2' }));
  send(progress(id, { run_id: 'r2' }));
  assert.equal(list().agents[1].state, 'running');
  assert.equal(list().agents[1].steps, null);
  assert.notEqual(first.id, list().agents[1].id);
  send(update(id, { status: 'killed' }, 'r3'));
  send(start('legacy'));
  send(start('legacy', { description: 'Repeated without run_id' }));
  send(end('legacy', 'stopped'));
  tracker.processEnded();
  assert.deepEqual(list().agents.map(agent => agent.state), ['failed', 'stopped', 'stopped']);
});

test('nested agent and command link to the host parent ID and have no conversation call', () => {
  const { send, list, tracker } = fixture();
  send(start('sdk-outer', { tool_use_id: 'outer-launch' }));
  send(assistant(call('inner-launch', 'Agent'), 'outer-launch'));
  send(start('sdk-inner', { tool_use_id: 'inner-launch', parent_task_id: 'sdk-outer' }));
  send(assistant(call('nested-bash', 'Bash', { command: 'pi -p test' }), 'inner-launch'));
  send(start('sdk-shell', { tool_use_id: 'nested-bash', task_type: 'local_bash', is_backgrounded: true, parent_task_id: 'sdk-inner' }));
  const [outer, inner, shell] = list().agents;
  assert.deepEqual([inner.parent, shell.parent], [outer.id, inner.id]);
  assert.deepEqual([inner.call, shell.call, shell.harness], [null, null, 'pi']);
  send(result('inner-launch', { status: 'async_launched', agentId: 'sdk-inner', prompt: 'Work', outputFile: '/output' }, 'outer-launch'));
  send(end('sdk-inner', 'completed'));
  assert.equal(tracker.detail(inner.id)?.result, null);
  send(end('sdk-outer', 'completed'));
  send(result('outer-launch', report('Late report')));
  assert.equal(tracker.detail(outer.id)?.result, 'Late report');
});

test('only a started background shell qualifies, including a foreground shell later backgrounded', () => {
  const { send, list, agent, detail } = fixture();
  send(assistant(call('bash', 'Bash', { command: '/bin/codex exec "read code"' })));
  send(start('sdk-shell', { task_type: 'local_bash', description: 'Wrapped command', tool_use_id: 'bash', is_backgrounded: false, prompt: 'ignored' }));
  assert.deepEqual(list().agents, []);
  send(update('sdk-shell', { is_backgrounded: true }));
  assert.deepEqual([agent().kind, agent().background, agent().call, agent().task, agent().harness],
    ['command', true, 'bash', '/bin/codex exec "read code"', 'codex']);
  send(update('sdk-shell', { description: 'Another description' }));
  send(result('bash', report('Never a command result')));
  send(end('sdk-shell', 'completed'));
  assert.equal(agent().task, '/bin/codex exec "read code"');
  assert.deepEqual([detail().prompt, detail().result, detail().steps], [null, null, []]);
  send(start('no-call', { task_type: 'local_bash', description: 'claude -p x', is_backgrounded: true }));
  assert.equal(list().agents[1].harness, null);
  send(start('late-call', { task_type: 'local_bash', tool_use_id: 'late-bash', is_backgrounded: true }));
  send(assistant(call('late-bash', 'Bash', { command: 'bash wrap.sh' })));
  assert.deepEqual([list().agents[2].task, list().agents[2].harness], ['bash wrap.sh', null]);
});

test('harness uses the entire tied Bash command, only when it is one literal invocation', () => {
  const { send, list } = fixture();
  const cases = new Map<string, string | null>([
    ['codex exec work', 'codex'], ["'/my tools/pi' -p 'x && y'", 'pi'], ['/bin/claude "explain this"', 'claude'],
    ['bash wrap.sh', null], ['env codex exec x', null], ['VAR=x codex', null], ['VAR=/bin/codex', null],
    ['claude-code', null], ['codex $(whoami)', null], ['codex "`whoami`"', null], ['codex <(echo x)', null],
    ['pi | cat', null], ['pi; make', null], ['pi\nmake', null], ['codex exec ' + 'x'.repeat(20000) + ' && make', null],
  ]);
  let i = 0;
  for (const [command, harness] of cases) {
    const callId = 'bash' + i++;
    send(assistant(call(callId, 'Bash', { command })));
    send(start('shell' + i, { task_type: 'local_bash', is_backgrounded: true, description: 'codex exec', tool_use_id: callId }));
    assert.equal(list().agents.at(-1)?.harness, harness, command);
  }
});

test('background membership replaces ambient flags, never starts or ends a task', () => {
  const { send, list, agent, tracker } = fixture();
  const task = { task_id: 'listed', task_type: 'local_agent', description: 'Listed' };
  send(level([{ ...task, ambient: true }]));
  send(level([task]));
  assert.deepEqual(list().agents, []);
  send(start('listed'));
  send(level([]));
  send(start('ignored', { ambient: true }));
  send(start('hidden-shell', { ambient: true, task_type: 'local_bash' }));
  send(update('hidden-shell', { is_backgrounded: true }));
  for (const task_type of ['local_monitor', 'local_workflow', 'mcp_task', undefined])
    send(start(String(task_type), { task_type, is_backgrounded: true }));
  assert.deepEqual(list().agents.map(a => a.state), ['running']);
  send(start('later-ambient'));
  send(level([{ ...task, task_id: 'later-ambient', ambient: true }]));
  send(level([]));
  send(update('listed', { status: 'paused' }));
  tracker.processEnded();
  assert.deepEqual([agent().state, agent().ended_at, agent().doing], ['unknown', null, null]);
  assert.equal(list().agents.length, 1);
  assert.equal(list().running, 0);
});

test('detail stays with the first 64, overflow still counts once and responds to state changes', () => {
  const { send, list, tracker } = fixture();
  for (let i = 0; i < 64; i++) send(start('kept' + i));
  send(start('overflow'));
  send(start('overflow'));
  send(start('plain', { task_type: 'local_bash', is_backgrounded: true }));
  send(start('harness', { task_type: 'local_bash', tool_use_id: 'bash', is_backgrounded: true }));
  send(assistant(call('bash', 'Bash', { command: 'codex exec work' })));
  const counts = () => { const { agents, ...counts } = list(); return counts; };
  assert.equal(list().agents.length, 64);
  assert.deepEqual(counts(), { dropped: 3, running: 66, commands: 1 });
  send(update('overflow', { status: 'paused' }));
  send(end('plain', 'completed'));
  send(end('harness', 'failed'));
  assert.deepEqual(counts(), { dropped: 3, running: 64, commands: 0 });
  tracker.processEnded();
  assert.deepEqual(counts(), { dropped: 3, running: 0, commands: 0 });
});

test('text limits use scalars for rows, UTF-16 for prompt and result, and only retain the latest 20 steps', () => {
  const { send, agent, detail } = fixture();
  const char = '🍋';
  send(start('bounded', { tool_use_id: 'launch', description: ' \na\t\x00  b\u0085' + char.repeat(220),
    subagent_type: char.repeat(65), prompt: 'A' + char.repeat(3000) }));
  assert.equal(agent().task, 'a b ' + char.repeat(196));
  assert.equal(agent().name, char.repeat(64));
  assert.equal(detail().prompt, 'A' + char.repeat(2047));
  for (let i = 0; i < 21; i++) {
    send(assistant(call('step' + i, char.repeat(70), { path: i + char.repeat(210) }), 'launch'));
    send(result('step' + i, {}, 'launch', i === 20));
  }
  const steps = detail().steps;
  assert.equal(steps.length, 20);
  assert.equal(steps[0].target, '1' + char.repeat(199));
  assert.deepEqual(steps[19], { name: char.repeat(64), target: '20' + char.repeat(198), status: 'error' });
  assert.equal(detail().steps_total, null);
  send(end('bounded', 'completed', { summary: 'prefix' + char.repeat(520) }));
  send(result('launch', report(char.repeat(3000) + 'Z')));
  assert.equal(agent().note, char.repeat(512));
  assert.equal(detail().result, char.repeat(2047) + 'Z');
});

test('list removal and a turn result leave a background task open for its later notification', () => {
  const { send, list, agent, tracker } = fixture();
  send(start('bg', { is_backgrounded: true }));
  send(level([{ task_id: 'bg', task_type: 'local_agent', description: 'Investigate' }]));
  send(level([]));
  send({ type: 'result', subtype: 'success', result: 'Parent turn ended', session_id, uuid: randomUUID(), queued_turn_count: 1 });
  assert.deepEqual([agent().state, agent().ended_at, list().running], ['running', null, 1]);
  send(end('bg', 'completed'));
  tracker.processEnded();
  assert.equal(agent().state, 'completed');
  assert.equal(list().running, 0);
});

test('a notification can supply the call ID after the structured result, without creating another agent', () => {
  const { send, list, detail } = fixture();
  send(assistant(call('agent-call', 'Agent')));
  send(start('agent-without-call'));
  send(result('agent-call', report('Completed before notification')));
  assert.equal(detail().result, null);
  send(end('agent-without-call', 'completed', { tool_use_id: 'agent-call' }));
  assert.equal(detail().result, 'Completed before notification');
  assert.equal(list().agents.length, 1);
  assert.equal(detail().agent.call, 'agent-call');
});
