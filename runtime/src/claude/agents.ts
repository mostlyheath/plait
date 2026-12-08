// Task and call IDs belong to this SDK process. Only host agent IDs leave the tracker.
import { randomUUID } from 'node:crypto';
import type {
  SDKBackgroundTasksChangedMessage, SDKMessage, SDKTaskNotificationMessage, SDKTaskProgressMessage,
  SDKTaskStartedMessage, SDKTaskUpdatedMessage,
} from '@anthropic-ai/claude-agent-sdk';
import { clipHead, clipTail } from '../text.ts';
import { toolCall } from './tool-call.ts';

type Kind = 'agent' | 'command';
type State = 'starting' | 'running' | 'paused' | 'completed' | 'failed' | 'stopped' | 'unknown';
type Harness = 'pi' | 'codex' | 'claude' | null;
type Doing = { name: string; target: string | null };
type Step = Doing & { status: 'running' | 'done' | 'error' | 'interrupted' };
export type Agent = {
  id: string; kind: Kind; state: State; task: string; run: string; started_at: number; ended_at: number | null;
  call: string | null; parent: string | null; name: string | null; doing: Doing | null; note: string | null;
  model: null; effort: null; steps: number | null; tokens: number | null; elapsed_ms: number | null;
  background: boolean | null; harness: Harness;
};
export type AgentDetail = { agent: Agent; prompt: string | null; result: string | null; steps: Step[]; steps_total: number | null };
type Counts = { running: number; commands: number; dropped: number };
export type AgentChanges = { details: AgentDetail[]; removed: string[]; counts?: Counts };
type Detail = {
  parentTaskId?: string;
  agent: Agent; prompt: string | null; result: string | null;
  steps: (Step & { callId: string })[];
};
type Task = {
  runId?: string; kind: Kind; state: State; harness: Harness; detail?: Detail;
  callId?: string; nested: boolean; hasCommand: boolean; hidden: boolean;
};
type Launch = { nested: boolean; bash?: { text?: string; harness?: Harness }; result?: string };
const DETAIL_LIMIT = 64;
type Block = Record<string, unknown>;
const object = (value: unknown): value is Block => typeof value === 'object' && value !== null;
const active = (state: State) => state === 'running' || state === 'starting';
const ended = (state: State) => !active(state) && state !== 'paused';

function bounded(value: string, limit: number, tail = false) {
  // Each scalar takes at most two code units. Slice before expanding a large payload.
  const chars = Array.from(tail ? clipTail(value, 2 * limit) : clipHead(value, 2 * limit));
  return (tail ? chars.slice(-limit) : chars.slice(0, limit)).join('').replace(/\p{Cs}/gu, '\uFFFD');
}

function oneLine(value: string) {
  return bounded(value.replace(/\p{White_Space}/gu, ' ').replace(/\p{Cc}/gu, '').replace(/ +/g, ' ').trim(), 200);
}

// Match the entire command before clipping. Refuse redirections and backslash-newline continuations.
function commandHarness(command: string): Harness {
  const words = /[ \t]+|\r?\n[ \t]*|[#!]+|[^ \t\r\n'"\\$`;&|<>(){}*?!\[\]#\x00]+|'[^'\x00]*'|"(?:[^"$`\\\x00]|\\(?!\r?\n)[^\x00])*"|\\[^\r\n\x00]/gy;
  let program = '';
  let first = true;
  let inWord = false;
  while (words.lastIndex < command.length) {
    const part = words.exec(command)?.[0];
    if (!part) return null;
    if (/^[ \t]/.test(part)) {
      if (inWord) first = false;
      inWord = false;
      continue;
    }
    if (part[0] === '\n' || part[0] === '\r') {
      // In Bash a CR touching the executable is part of its name.
      if (words.lastIndex !== command.length || (first && part[0] === '\r')) return null;
      break;
    }
    if (!inWord && (part[0] === '#' || part[0] === '!')) return null;
    inWord = true;
    if (first) {
      if (part[0] === '"') program += part.slice(1, -1).replace(/\\(["\\$`])/g, '$1');
      else if (part[0] === "'") program += part.slice(1, -1);
      else program += part[0] === '\\' ? part.slice(1) : part;
    }
  }
  if (/^[A-Za-z_][A-Za-z0-9_]*\+?=/.test(program)) return null;
  const name = program.split('/').at(-1);
  return name === 'pi' || name === 'codex' || name === 'claude' ? name : null;
}

function preview(name: string, input: Block): Doing {
  const call = toolCall(name, input);
  const args = call.arguments as Block;
  const target = args.path ?? args.command ?? args.url ?? args.query ?? (Object.keys(args).length ? JSON.stringify(args) : null);
  return { name: bounded(call.name, 64), target: typeof target === 'string' ? oneLine(target) || null : null };
}

function textOrNull(value: string) {
  return value.trim() ? value : null;
}

function count(value: unknown): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;
}

function applyUsage(agent: Agent, usage: unknown) {
  if (!object(usage)) return;
  if (count(usage.tool_uses)) agent.steps = usage.tool_uses;
  if (count(usage.total_tokens)) agent.tokens = usage.total_tokens;
  if (count(usage.duration_ms)) agent.elapsed_ms = usage.duration_ms;
}

export class ClaudeAgents {
  private readonly run: string;
  // Older CLIs omit run_id on every event. Never join an unversioned event to a named run.
  private readonly latest = new Map<string, Task>();
  private readonly seenRuns = new Map<string, Set<string>>();
  private readonly unnamed = new Map<string, Task>();
  private readonly byCall = new Map<string, Task>();
  private readonly launches = new Map<string, Launch>();
  private readonly recorded = new Set<Task>();
  private readonly dropped = new Set<Task>();
  private readonly ambient = new Map<string, string | undefined>();
  private overflowed = false;
  private closed = false;

  private readonly changed?: (changes: AgentChanges) => void;
  private readonly touched = new Set<Task>();
  private removed: string[] = [];
  private recount = false;

  constructor(run: string, changed?: (changes: AgentChanges) => void) { this.run = run; this.changed = changed; }

  private touch(task: Task) { if (this.changed) this.touched.add(task); }

  private publish() {
    if (!this.changed || (!this.touched.size && !this.removed.length && !this.recount)) return;
    const details = [...this.touched].filter(task => this.recorded.has(task)).map(task => this.readDetail(task));
    this.changed({ details, removed: this.removed, counts: this.recount ? this.counts() : undefined });
    this.touched.clear();
    this.removed = [];
    this.recount = false;
  }

  list() {
    const agents = Array.from(this.recorded, task => structuredClone(task.detail!.agent));
    return { agents, ...this.counts() };
  }

  private counts() {
    let running = 0, commands = 0;
    for (const tasks of [this.recorded, this.dropped]) for (const task of tasks) {
      if (!active(task.state)) continue;
      if (task.kind === 'agent' || task.harness) running++;
      else commands++;
    }
    return { dropped: this.dropped.size, running, commands };
  }

  detail(id: string) {
    for (const task of this.recorded) if (task.detail!.agent.id === id) return this.readDetail(task);
    return null;
  }

  private readDetail(task: Task): AgentDetail {
    const detail = task.detail!;
    const steps = detail.steps.map(({ name, target, status }) => ({ name, target, status }));
    return { agent: structuredClone(detail.agent), prompt: detail.prompt,
      result: task.state === 'completed' ? detail.result : null, steps, steps_total: detail.agent.steps };
  }

  processEnded() {
    this.closed = true;
    for (const tasks of [this.recorded, this.dropped]) for (const task of tasks) this.state(task, 'unknown');
    this.publish();
    this.latest.clear();
    this.seenRuns.clear();
    this.unnamed.clear();
    this.byCall.clear();
    this.launches.clear();
    this.ambient.clear();
  }

  apply(message: SDKMessage) {
    if (this.closed) return;
    switch (message.type) {
      case 'system':
        switch (message.subtype) {
          case 'background_tasks_changed': this.background(message.tasks); break;
          case 'task_started': this.start(message); break;
          case 'task_updated': this.update(message); break;
          case 'task_progress': this.progress(message); break;
          case 'task_notification': this.notification(message); break;
        }
        break;
      case 'stream_event':
        if (message.parent_tool_use_id && message.event?.type === 'content_block_start')
          this.tool(message.event.content_block, message.parent_tool_use_id);
        break;
      case 'assistant':
        this.assistant(message);
        break;
      case 'user':
        this.userResults(message.message?.content, message.parent_tool_use_id, message.tool_use_result);
        break;
    }
    this.publish();
  }

  private assistant(message: Extract<SDKMessage, { type: 'assistant' }>) {
    if (!Array.isArray(message.message?.content)) return;
    for (const block of message.message.content) {
      if (!object(block)) continue;
      if (block.type === 'web_search_tool_result' || block.type === 'web_fetch_tool_result' || block.type === 'mcp_tool_result') {
        if (typeof block.tool_use_id !== 'string') continue;
        const error = block.type === 'mcp_tool_result' ? block.is_error === true : object(block.content) && 'error_code' in block.content;
        this.stepResult(message.parent_tool_use_id, block.tool_use_id, error);
      } else this.tool(block, message.parent_tool_use_id, message.agent_id != null);
    }
  }

  private userResults(content: unknown, parent: string | null, output: unknown) {
    if (!Array.isArray(content)) return;
    const results = content.filter(block => object(block) && block.type === 'tool_result');
    for (const block of results) {
      const callId = block.tool_use_id;
      if (typeof callId !== 'string') continue;
      if (this.launches.get(callId)?.bash) this.launches.delete(callId);
      // The envelope's structured output belongs to a call only when the result is unambiguous.
      else if (results.length === 1 && !block.is_error) this.report(callId, output);
      this.stepResult(parent, callId, block.is_error === true);
    }
  }

  private background(entries: SDKBackgroundTasksChangedMessage['tasks']) {
    // The level may precede a start. Absence from its replacement never reports an end.
    if (!Array.isArray(entries)) return;
    this.ambient.clear();
    for (const entry of entries) {
      if (!object(entry) || typeof entry.task_id !== 'string') continue;
      const task = this.lookup(entry.task_id, entry.run_id);
      if (task && ended(task.state)) continue;
      if (entry.ambient === true) {
        this.ambient.set(entry.task_id, entry.run_id);
        this.hide(task);
      } else if (task?.detail && entry.parent_task_id !== entry.task_id) {
        this.touch(task);
        const detail = task.detail;
        if (entry.parent_task_id !== detail.parentTaskId || !detail.agent.parent) {
          detail.parentTaskId = entry.parent_task_id;
          detail.agent.parent = this.parentId(entry.parent_task_id);
        }
        if (entry.parent_task_id) {
          task.nested = true;
          detail.agent.call = null;
        }
      }
    }
  }

  private progress(message: SDKTaskProgressMessage) {
    const task = this.lookup(message.task_id, message.run_id);
    if (!task || ended(task.state)) return;
    this.touch(task);
    this.bind(task, message.tool_use_id);
    const agent = task.detail?.agent;
    if (!agent) return;
    applyUsage(agent, message.usage);
    if (task.kind === 'agent' && typeof message.last_tool_name === 'string' && message.last_tool_name.trim())
      agent.doing = { name: bounded(toolCall(message.last_tool_name, {}).name, 64), target: null };
  }

  private notification(message: SDKTaskNotificationMessage) {
    const task = this.lookup(message.task_id, message.run_id);
    if (!task || ended(task.state)) return;
    if (message.ambient === true) { this.hide(task); return; }
    if (!['completed', 'failed', 'stopped'].includes(message.status)) return;
    this.bind(task, message.tool_use_id);
    this.state(task, message.status);
    const agent = task.detail?.agent;
    if (agent) {
      if (typeof message.summary === 'string') agent.note = textOrNull(bounded(message.summary, 512, true));
      applyUsage(agent, message.usage);
    }
  }

  private lookup(id: string, runId?: string) {
    const task = (runId === undefined ? this.unnamed : this.latest).get(id);
    return task && !task.hidden && task.runId === runId ? task : undefined;
  }

  private parentId(id?: string) {
    if (!id) return null;
    const parent = this.latest.get(id) ?? this.unnamed.get(id);
    return parent?.kind === 'agent' ? parent.detail?.agent.id ?? null : null;
  }

  private start(message: SDKTaskStartedMessage) {
    const { task_id: id, run_id: runId } = message;
    const index = runId === undefined ? this.unnamed : this.latest;
    const previous = index.get(id);
    if (typeof id !== 'string' || typeof message.description !== 'string') return;
    if (message.task_type !== 'local_agent' && message.task_type !== 'local_bash') return;
    if (runId === undefined) {
      if (previous) return;
    } else {
      const seen = this.seenRuns.get(id) ?? new Set<string>();
      if (seen.has(runId)) return;
      seen.add(runId);
      this.seenRuns.set(id, seen);
    }
    // A completed agent can still receive its report through its own call.
    if (previous?.callId && previous.state !== 'completed') this.byCall.delete(previous.callId);
    const kind = message.task_type === 'local_agent' ? 'agent' : 'command';
    const parentTaskId = message.parent_task_id === id ? undefined : message.parent_task_id;
    const task: Task = { kind, state: 'running', runId, harness: null, hasCommand: false, hidden: false,
      nested: !!parentTaskId || (message.spawn_depth ?? 0) > 1 };
    index.set(id, task);
    if (message.ambient === true || (this.ambient.has(id) && this.ambient.get(id) === runId)) { task.hidden = true; return; }
    const includeNow = kind === 'agent' || message.is_backgrounded === true;
    // A foreground shell does not compete for a slot until it is promoted.
    if (!this.overflowed && (!includeNow || this.recorded.size < DETAIL_LIMIT)) {
      task.detail = {
        parentTaskId,
        agent: {
          id: randomUUID(), kind, state: 'running', task: oneLine(message.description), run: this.run, started_at: Date.now(),
          ended_at: null, call: null, parent: this.parentId(parentTaskId),
          name: kind === 'agent' && typeof message.subagent_type === 'string' ? textOrNull(bounded(message.subagent_type, 64)) : null,
          doing: null, note: null, model: null, effort: null, steps: null, tokens: null, elapsed_ms: null,
          background: typeof message.is_backgrounded === 'boolean' ? message.is_backgrounded : null, harness: null,
        },
        prompt: kind === 'agent' && typeof message.prompt === 'string' ? textOrNull(clipHead(message.prompt, 4096)) : null,
        result: null, steps: [],
      };
    }
    this.bind(task, message.tool_use_id);
    if (includeNow) this.include(task);
  }

  private include(task: Task) {
    if (this.recorded.has(task) || this.dropped.has(task)) return;
    this.touch(task);
    this.recount = true;
    if (task.detail && !this.overflowed && this.recorded.size < DETAIL_LIMIT) this.recorded.add(task);
    else {
      this.overflowed = true;
      delete task.detail;
      this.dropped.add(task);
    }
  }

  private hide(task?: Task) {
    if (!task) return;
    const id = task.detail?.agent.id;
    this.recount = true;
    if (this.changed && id && this.recorded.has(task)) this.removed.push(id);
    if (id) {
      // The indexes also hold foreground shells that can still be promoted.
      for (const tasks of [this.recorded, this.latest.values(), this.unnamed.values()]) {
        for (const child of tasks) {
          if (child.detail?.agent.parent === id) { child.detail.agent.parent = null; this.touch(child); }
        }
      }
    }
    task.hidden = true;
    this.recorded.delete(task);
    this.dropped.delete(task);
    delete task.detail;
    if (task.callId) this.byCall.delete(task.callId);
  }

  private update(message: SDKTaskUpdatedMessage) {
    const task = this.lookup(message.task_id, message.run_id);
    if (!task || ended(task.state) || !object(message.patch)) return;
    this.touch(task);
    const patch = message.patch;
    if (typeof patch.is_backgrounded === 'boolean') {
      if (task.kind === 'command' && patch.is_backgrounded) this.include(task);
      if (task.detail) task.detail.agent.background = patch.is_backgrounded;
    }
    if (task.detail && !task.hasCommand && typeof patch.description === 'string') task.detail.agent.task = oneLine(patch.description);
    switch (patch.status) {
      case 'pending': this.state(task, 'starting'); break;
      case 'killed': this.state(task, 'stopped'); break;
      case 'running': case 'completed': case 'failed': case 'paused': this.state(task, patch.status); break;
    }
  }

  private state(task: Task, state: State) {
    if (ended(task.state)) return;
    this.touch(task);
    if (task.state !== state) this.recount = true;
    task.state = state;
    if (ended(state) && task.kind === 'command' && !this.recorded.has(task)) delete task.detail;
    const detail = task.detail;
    if (!detail) return;
    const agent = detail.agent;
    agent.state = state;
    if (ended(state)) {
      for (const step of detail.steps) if (step.status === 'running') step.status = 'interrupted';
      agent.doing = null;
      agent.ended_at = state === 'unknown' ? null : Date.now();
    }
  }

  private bind(task: Task, callId?: string) {
    if (typeof callId !== 'string' || !callId || task.callId) return;
    task.callId = callId;
    this.byCall.set(callId, task);
    const launch = this.launches.get(callId);
    if (launch) { this.launch(task, launch); this.launches.delete(callId); }
    if (task.detail && !task.nested) task.detail.agent.call = callId;
  }

  private launch(task: Task, launch: Launch) {
    this.touch(task);
    task.nested ||= launch.nested;
    const agent = task.detail?.agent;
    if (agent && task.nested) agent.call = null;
    if (task.kind === 'agent' && task.detail && launch.result !== undefined) task.detail.result = launch.result;
    if (task.kind === 'command' && launch.bash?.harness !== undefined) {
      task.hasCommand = true;
      if (task.harness !== launch.bash.harness) this.recount = true;
      task.harness = launch.bash.harness;
      if (agent) {
        agent.harness = task.harness;
        if (launch.bash.text !== undefined) agent.task = launch.bash.text;
      }
    }
  }

  private tool(block: unknown, parent: string | null, subagent = false) {
    if (!object(block) || !['tool_use', 'server_tool_use', 'mcp_tool_use'].includes(String(block.type))) return;
    if (typeof block.id !== 'string' || typeof block.name !== 'string') return;
    const input = object(block.input) ? block.input : {};
    if (block.type === 'tool_use') this.rememberLaunch(block.id, block.name, input, !!parent || subagent);
    const owner = parent && this.byCall.get(parent);
    if (!owner || owner.kind !== 'agent' || !owner.detail || ended(owner.state)) return;
    this.touch(owner);
    const detail = owner.detail;
    const doing = preview(block.name, input);
    const existing = detail.steps.find(step => step.callId === block.id);
    if (existing) {
      if (doing.target === null || existing.status !== 'running') return;
      existing.target = doing.target;
      if (existing === detail.steps.at(-1)) detail.agent.doing = doing;
    } else {
      detail.steps.push({ ...doing, callId: block.id, status: 'running' });
      if (detail.steps.length > 20) detail.steps.shift();
      detail.agent.doing = doing;
    }
  }

  private rememberLaunch(callId: string, name: string, input: Block, nested: boolean) {
    if (name !== 'Bash' && name !== 'Agent' && name !== 'Task') return;
    const task = this.byCall.get(callId);
    if (task && ended(task.state)) return;
    const launch: Launch = { nested, result: this.launches.get(callId)?.result };
    if (name === 'Bash') {
      launch.bash = {};
      if (typeof input.command === 'string') {
        launch.bash.harness = commandHarness(input.command);
        if (task ? task.detail : !this.overflowed) launch.bash.text = oneLine(input.command);
      }
    }
    if (task) this.launch(task, launch);
    else this.launches.set(callId, launch);
  }

  private report(callId: string, output: unknown) {
    const task = this.byCall.get(callId);
    const launch = this.launches.get(callId);
    if (task && (task.kind !== 'agent' || !task.detail || task.detail.result !== null)) return;
    if (task && ended(task.state) && task.state !== 'completed') return;
    if (!task && (!launch || launch.result !== undefined || this.overflowed)) return;
    if (!object(output) || output.status !== 'completed' || !Array.isArray(output.content)) return;
    const text = output.content.filter(block => block?.type === 'text' && typeof block.text === 'string');
    if (!text.length) return;
    const report = textOrNull(clipTail(text.map(block => block.text).join('\n'), 4096));
    if (report === null) return;
    if (task?.detail) { task.detail.result = report; this.touch(task); }
    else if (launch) launch.result = report;
  }

  private stepResult(parent: string | null, callId: string, error: boolean) {
    const owner = parent && this.byCall.get(parent);
    if (!owner || ended(owner.state)) return;
    const step = owner.detail?.steps.find(step => step.callId === callId);
    if (step) { step.status = error ? 'error' : 'done'; this.touch(owner); }
  }
}
