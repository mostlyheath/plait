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
  assert.equal(agent().note, null);
  assert.equal(agent().task, 'Investigated sources');
  assert.equal(detail().steps_total, usage.tool_uses);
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
  send(start(id, { run_id: 'run-9' }));
  const first = agent();
  send(start(id, { run_id: 'run-9', description: 'Duplicate' }));
  assert.deepEqual(list().agents, [first]);
  send(update(id, { status: 'pending' }, 'run-9'));
  assert.equal(agent().state, 'starting');
  send(update(id, { status: 'paused' }, 'run-9'));
  assert.equal(agent().state, 'paused');
  assert.equal(list().running, 0);
  send(update(id, { status: 'running' }, 'run-9'));
  send(end(id, 'failed', { run_id: 'run-9' }));
  send(update(id, { status: 'running' }, 'run-9'));
  send(start(id, { run_id: 'run-10' }));
  send(start(id, { run_id: 'run-9' }));
  send(update(id, { status: 'completed' }, 'run-9'));
  send(end(id, 'failed', { run_id: 'run-9' }));
  send(progress(id, { run_id: 'run-9' }));
  assert.equal(list().agents[1].state, 'running');
  assert.equal(list().agents[1].steps, null);
  assert.notEqual(first.id, list().agents[1].id);
  send(update(id, { status: 'killed' }, 'run-10'));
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

for (const [command, harness] of [
  ['codex exec work', 'codex'], ["'/my tools/pi' -p 'x && y'", 'pi'], ['/bin/claude "explain this"', 'claude'],
  ['bash wrap.sh', null], ['env codex exec x', null], ['VAR=x codex', null], ['VAR=/bin/codex', null],
  ['claude-code', null], ['codex $(whoami)', null], ['codex "`whoami`"', null], ['codex <(echo x)', null],
  ['pi | cat', null], ['pi; make', null], ['pi\nmake', null], ['codex exec ' + 'x'.repeat(20000) + ' && make', null],
  [String.raw`\c\o\d\e\x exec`, 'codex'], ['VAR+=x codex', null], ['codex/', null], ['', null], [' \t ', null],
  ['claude -p url#auth', 'claude'], ['codex exec fix#123', 'codex'], ['pi done!', 'pi'],
  ['pi #comment', null], ['pi !word', null], ['! claude', null], ['#path/codex', null],
  ['codex \t', 'codex'], ['pi\n', 'pi'], ['pi\r\n', null], ['pi -p word\r\n', 'pi'], ['claude -p x \t\n \t', 'claude'], ['pi\n\n', null],
  ['codex exec work 2>&1', null], ['codex <input', null], ['codex \\\n exec', null], ['"codex\\\n" exec', null],
  ['codex "wrapped\\\nargument"', null],
] as const) {
  test(`command harness for ${JSON.stringify(command).slice(0, 80)} is ${harness}`, () => {
    const { send, agent } = fixture();
    send(assistant(call('call', 'Bash', { command })));
    send(start('shell', { task_type: 'local_bash', is_backgrounded: true, tool_use_id: 'call' }));
    assert.equal(agent().harness, harness);
  });
}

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
  send(result('launch', report(char.repeat(3000) + 'Z')));
  send(end('bounded', 'completed', { summary: 'prefix' + char.repeat(520) }));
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
  send(result('agent-call', report('Duplicate report')));
  assert.equal(detail().result, null);
  send(end('agent-without-call', 'completed', { tool_use_id: 'agent-call' }));
  assert.equal(detail().result, 'Completed before notification');
  assert.equal(list().agents.length, 1);
  assert.equal(detail().agent.call, 'agent-call');
});

const backgroundEntry = (task_id: string) => ({ task_id, task_type: 'local_agent', description: 'Working' });
function startedAgent() {
  const f = fixture();
  f.send(start('agent', { tool_use_id: 'launch' }));
  return f;
}

for (const status of ['completed', 'failed', 'stopped', 'unknown'] as const) {
  test(`only unanswered steps are interrupted when an agent becomes ${status}`, () => {
    const { send, detail, tracker } = startedAgent();
    for (const id of ['done', 'error', 'pending', 'another']) send(assistant(call(id, 'Read'), 'launch'));
    send(result('done', {}, 'launch'));
    send(result('error', {}, 'launch', true));
    if (status === 'unknown') tracker.processEnded();
    else send(end('agent', status));
    assert.deepEqual(detail().steps.map(step => step.status), ['done', 'error', 'interrupted', 'interrupted']);
  });
}

for (const [started, other] of [['named', undefined], [undefined, 'named']] as const) {
  test(`${started ?? 'unnamed'} run ignores events from a ${other ?? 'legacy'} run`, () => {
    const { send, detail } = fixture();
    send(start('same', { run_id: started }));
    const before = detail();
    send(update('same', { description: 'late' }, other));
    send(progress('same', { run_id: other }));
    send(end('same', 'failed', { run_id: other }));
    assert.deepEqual(detail(), before);
  });
}

for (const [type, name, content, is_error, status] of [
  ['web_search_tool_result', 'web_search', [], undefined, 'done'],
  ['web_search_tool_result', 'web_search', { error_code: 'unavailable' }, undefined, 'error'],
  ['web_fetch_tool_result', 'web_fetch', { type: 'web_fetch_result' }, undefined, 'done'],
  ['web_fetch_tool_result', 'web_fetch', { error_code: 'unavailable' }, undefined, 'error'],
  ['mcp_tool_result', 'lookup', [], true, 'error'],
  ['mcp_tool_result', 'lookup', [], false, 'done'],
  ['mcp_tool_result', 'lookup', [], 'false', 'done'],
] as const) {
  test(`${type} with ${JSON.stringify(is_error ?? content)} closes the agent step as ${status}`, () => {
    const { send, detail } = startedAgent();
    send(assistant({ type: type === 'mcp_tool_result' ? 'mcp_tool_use' : 'server_tool_use', id: 'step', name, input: {} }, 'launch'));
    send(assistant({ type, tool_use_id: 'step', content, is_error }, 'launch'));
    assert.deepEqual(detail().steps, [{ name, target: null, status }]);
  });
}

for (const status of ['failed', 'stopped', 'unknown'] as const) {
  test(`a structured report stays absent when an agent ends ${status}`, () => {
    const { send, detail, tracker } = startedAgent();
    send(result('launch', report('answer')));
    if (status === 'unknown') tracker.processEnded();
    else send(end('agent', status));
    assert.equal(detail().result, null);
  });
}

test('a remote launch receipt supplies no result', () => {
  const { send, detail } = startedAgent();
  send(result('launch', { status: 'remote_launched', content: [{ type: 'text', text: 'Receipt' }] }));
  send(end('agent', 'completed'));
  assert.equal(detail().result, null);
});

test('an errored tool result supplies no structured report', () => {
  const { send, detail } = startedAgent();
  send(result('launch', report('Not an answer'), null, true));
  send(end('agent', 'completed'));
  assert.equal(detail().result, null);
});

test('an envelope with multiple tool results supplies no structured report', () => {
  const { send, detail } = startedAgent();
  const frame = result('launch', report('Ambiguous'));
  frame.message.content.push(...result('other', {}).message.content);
  send(frame);
  send(end('agent', 'completed'));
  assert.equal(detail().result, null);
});

test('background membership can supply and replace a live parent and clears the conversation call', () => {
  const { send, list } = startedAgent();
  send(start('parent'));
  send(start('second'));
  for (const [index, parent_task_id] of ['parent', 'second'].entries()) {
    send(level([{ ...backgroundEntry('agent'), parent_task_id }]));
    const [child, ...parents] = list().agents;
    assert.deepEqual([child.parent, child.call], [parents[index].id, null]);
  }
});

test('a background membership report leaves an ended task intact', () => {
  const { send, detail } = startedAgent();
  send(start('parent'));
  send(end('agent', 'completed'));
  const before = detail();
  send(level([{ ...backgroundEntry('agent'), parent_task_id: 'parent' }]));
  send(level([{ ...backgroundEntry('agent'), ambient: true }]));
  assert.deepEqual(detail(), before);
});

test('a task cannot be its own parent at start or in a background report', () => {
  const { send, agent } = fixture();
  send(start('self', { parent_task_id: 'self', tool_use_id: 'launch' }));
  assert.equal(agent().parent, null);
  send(level([{ ...backgroundEntry('self'), parent_task_id: 'self' }]));
  assert.deepEqual([agent().parent, agent().call], [null, 'launch']);
});

test('a nested spawn without a parent ID has no conversation call', () => {
  const { send, agent } = fixture();
  send(start('inner', { spawn_depth: 2, tool_use_id: 'inner-call' }));
  assert.deepEqual([agent().parent, agent().call], [null, null]);
});

test('a launch marked only with agent_id has no conversation call', () => {
  const { send, agent } = fixture();
  send({ ...assistant(call('inner-call', 'Agent')), agent_id: 'parent' });
  send(start('inner', { tool_use_id: 'inner-call' }));
  assert.equal(agent().call, null);
});

test('an ambient notification removes a started agent and its detail', () => {
  const { send, agent, list, tracker } = startedAgent();
  const { id } = agent();
  send(end('agent', 'completed', { ambient: true }));
  assert.deepEqual(list(), { agents: [], running: 0, commands: 0, dropped: 0 });
  assert.equal(tracker.detail(id), null);
});

for (const foreground of [false, true]) {
  test(`hiding a parent clears the link on a ${foreground ? 'yet to be promoted shell' : 'recorded child'}`, () => {
    const { send, list } = startedAgent();
    send(start('child', { parent_task_id: 'agent', task_type: foreground ? 'local_bash' : 'local_agent' }));
    send(level([{ ...backgroundEntry('agent'), ambient: true }]));
    if (foreground) send(update('child', { is_backgrounded: true }));
    assert.deepEqual(list().agents.map(agent => agent.parent), [null]);
  });
}

test('a foreground shell that ended stays absent after late promotion', () => {
  const { send, list } = fixture();
  send(start('shell', { task_type: 'local_bash', is_backgrounded: false }));
  send(end('shell', 'completed'));
  send(update('shell', { is_backgrounded: true, description: 'Too late' }));
  assert.deepEqual(list(), { agents: [], running: 0, commands: 0, dropped: 0 });
});

test('the first terminal notification fixes the note and counts', () => {
  const { send, detail } = startedAgent();
  send(end('agent', 'completed', { usage, summary: 'First' }));
  const before = detail();
  assert.deepEqual([before.agent.note, before.agent.steps, before.agent.tokens, before.agent.elapsed_ms],
    ['First', usage.tool_uses, usage.total_tokens, usage.duration_ms]);
  send(end('agent', 'completed', { summary: 'Duplicate', usage: { tool_uses: 1, total_tokens: 2, duration_ms: 3 } }));
  send(end('agent', 'failed', { ambient: true }));
  assert.deepEqual(detail(), before);
});

test('a background flag stays unknown until a task reports it', () => {
  const { send, agent } = startedAgent();
  send(update('agent', { status: 'running' }));
  assert.equal(agent().background, null);
  send(update('agent', { is_backgrounded: true }));
  assert.equal(agent().background, true);
});

test('later events cannot reopen a closed tracker', () => {
  const { send, list, tracker } = startedAgent();
  tracker.processEnded();
  const before = list();
  send(start('new'));
  send(end('agent', 'completed'));
  assert.deepEqual(list(), before);
});

test('before the first drop, a foreground shell can take a slot freed before promotion', () => {
  const { send, list } = fixture();
  for (let i = 0; i < 64; i++) send(start(String(i)));
  send(assistant(call('bash', 'Bash', { command: 'pi -p work' })));
  send(start('foreground', { task_type: 'local_bash', tool_use_id: 'bash' }));
  send(end('0', 'completed', { ambient: true }));
  send(update('foreground', { is_backgrounded: true }));
  const { agents, dropped } = list();
  assert.deepEqual([agents.length, agents.at(-1)?.task, dropped], [64, 'pi -p work', 0]);
});

test('overflow remains in effect after both a dropped and a recorded task become ambient', () => {
  const { send, list } = fixture();
  send(start('foreground', { task_type: 'local_bash' }));
  for (let i = 0; i < 65; i++) send(start(String(i)));
  send(level(['0', '64'].map(id => ({ ...backgroundEntry(id), ambient: true }))));
  send(update('foreground', { is_backgrounded: true }));
  send(start('later'));
  const { agents, ...counts } = list();
  assert.equal(agents.length, 63);
  assert.deepEqual(counts, { dropped: 2, running: 64, commands: 1 });
});

test('a Bash result releases its command when no task claimed the call', () => {
  const { send, agent } = fixture();
  send(assistant(call('bash', 'Bash', { command: 'codex exec' })));
  send(result('bash', {}));
  send(start('later', { tool_use_id: 'bash', task_type: 'local_bash', is_backgrounded: true }));
  assert.deepEqual([agent().task, agent().harness], ['Investigate', null]);
});

test('unknown and dropped task IDs have no detail', () => {
  const { send, tracker } = fixture();
  assert.equal(tracker.detail('absent'), null);
  for (let i = 0; i < 64; i++) send(start(String(i)));
  send(start('overflow'));
  assert.equal(tracker.detail('overflow'), null);
  assert.equal(tracker.list().agents.length, 64);
});

test('list and detail return independent copies of the agent and steps', () => {
  const { send, list, detail } = startedAgent();
  send(assistant(call('r', 'Read', { file_path: 'a' }), 'launch'));
  const before = detail();
  list().agents[0].doing!.target = 'elsewhere';
  detail().agent.task = '';
  detail().steps[0].status = 'error';
  assert.deepEqual(detail(), before);
});

test('usage counts must be nonnegative safe integers', () => {
  const { send, agent } = startedAgent();
  send(progress('agent', { usage: { tool_uses: -1, total_tokens: 1.5, duration_ms: Number.MAX_SAFE_INTEGER + 1 } }));
  assert.deepEqual([agent().steps, agent().tokens, agent().elapsed_ms], [null, null, null]);
});

test('partial and malformed usage preserve the last valid count for each field', () => {
  const { send, agent } = startedAgent();
  send(progress('agent'));
  send({ ...progress('agent'), usage: 'invalid' });
  send({ ...end('agent', 'completed'), usage: { tool_uses: 0, duration_ms: -1 } });
  assert.deepEqual([agent().steps, agent().tokens, agent().elapsed_ms], [0, usage.total_tokens, usage.duration_ms]);
});

test('empty optional text is reported as null', () => {
  const { send, detail } = fixture();
  send(start('agent', { tool_use_id: 'launch', subagent_type: ' ', prompt: '' }));
  send(assistant(call('b', 'Bash', { command: '\n \x01 ' }), 'launch'));
  send(result('launch', report('')));
  send(end('agent', 'completed', { summary: '' }));
  const { agent, prompt, result: answer, steps } = detail();
  assert.deepEqual([agent.name, prompt, answer, agent.note, steps[0].target], [null, null, null, null, null]);
});

test('a nonboolean background value neither populates the field nor promotes a shell', () => {
  const { send, list } = fixture();
  send({ ...start('shell', { task_type: 'local_bash' }), is_backgrounded: 'false' });
  send({ ...start('agent'), is_backgrounded: 'true' });
  assert.deepEqual(list().agents.map(agent => agent.background), [null]);
});

test('invalid array members are skipped while adjacent valid reports are processed', () => {
  const { send, detail } = startedAgent();
  const frame = assistant(call('r', 'Read'), 'launch');
  send({ ...frame, message: { content: [null, frame.message.content[0], { type: 'mcp_tool_result' }] } });
  send({ ...result('r', {}, 'launch'), message: { content: [null, { type: 'tool_result' }, { type: 'tool_result', tool_use_id: 'r' }] } });
  send(start('parent'));
  send({ ...level([]), tasks: [null, { ...backgroundEntry('agent'), parent_task_id: 'parent' }] });
  assert.equal(detail().steps[0].status, 'done');
  assert.ok(detail().agent.parent);
});
