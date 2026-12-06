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
type Step = Doing & { status: 'running' | 'done' | 'error' };
export type Agent = {
  id: string; kind: Kind; state: State; task: string; run: string; started_at: number; ended_at: number | null;
  call: string | null; parent: string | null; name: string | null; doing: Doing | null; note: string | null;
  model: null; effort: null; steps: number | null; tokens: number | null; elapsed_ms: number | null;
  background: boolean | null; harness: Harness;
};
type Detail = {
  parentTaskId?: string;
  agent: Agent; prompt: string | null; result: string | null;
  steps: (Step & { callId: string })[];
};
type Task = {
  runId?: string; kind: Kind; state: State; harness: Harness; detail?: Detail;
  callId?: string; nested: boolean; hasCommand: boolean; hidden: boolean;
};
type Launch = { nested: boolean; bash?: { text?: string; harness: Harness }; result?: string };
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

// Recognize literal shell words only. Validate the entire input before clipping its display text.
function commandHarness(command: string): Harness {
  const words = /[ \t]+|[^ \t\r\n'"\\$`;&|<>(){}*?!\[\]#\x00]+|'[^'\x00]*'|"(?:[^"$`\\\x00]|\\[^\x00])*"|\\[^\r\n\x00]/gy;
  let program = '';
  let first = true;
  let started = false;
  while (words.lastIndex < command.length) {
    const part = words.exec(command)?.[0];
    if (!part) return null;
    if (/^[ \t]/.test(part)) {
      if (started) first = false;
      continue;
    }
    started = true;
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
  return { name: bounded(call.name, 64), target: typeof target === 'string' && target ? oneLine(target) : null };
}

function applyUsage(agent: Agent, usage: SDKTaskProgressMessage['usage']) {
  const count = (value: number) => Number.isSafeInteger(value) && value >= 0 ? value : null;
  agent.steps = count(usage.tool_uses);
  agent.tokens = count(usage.total_tokens);
  agent.elapsed_ms = count(usage.duration_ms);
}

export class ClaudeAgents {
  private readonly run: string;
  // Older CLIs omit run_id on every event. Never join an unversioned event to a named run.
  private readonly latest = new Map<string, Task>();
  private readonly unnamed = new Map<string, Task>();
  private readonly byCall = new Map<string, Task>();
  private readonly launches = new Map<string, Launch>();
  private readonly recorded = new Set<Task>();
  private readonly dropped = new Set<Task>();
  private readonly ambient = new Map<string, string | undefined>();
  private closed = false;

  constructor(run: string) { this.run = run; }

  list() {
    const agents = Array.from(this.recorded, task => structuredClone(task.detail!.agent));
    let running = 0, commands = 0;
    for (const tasks of [this.recorded, this.dropped]) for (const task of tasks) {
      if (!active(task.state)) continue;
      if (task.kind === 'agent' || task.harness) running++;
      else commands++;
    }
    return { agents, dropped: this.dropped.size, running, commands };
  }

  detail(id: string) {
    for (const task of this.recorded) {
      const detail = task.detail!;
      if (detail.agent.id !== id) continue;
      const steps = detail.steps.map(({ name, target, status }) => ({ name, target, status }));
      return { agent: structuredClone(detail.agent), prompt: detail.prompt,
        result: task.state === 'completed' ? detail.result : null, steps, steps_total: detail.agent.steps };
    }
    return null;
  }

  processEnded() {
    this.closed = true;
    for (const tasks of [this.recorded, this.dropped]) for (const task of tasks) this.state(task, 'unknown');
    this.latest.clear();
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
        if (!Array.isArray(message.message?.content)) break;
        for (const block of message.message.content) {
          if (block.type === 'web_search_tool_result' || block.type === 'web_fetch_tool_result' || block.type === 'mcp_tool_result') {
            const error = block.type === 'mcp_tool_result' ? block.is_error : object(block.content) && 'error_code' in block.content;
            this.stepResult(message.parent_tool_use_id, block.tool_use_id, error);
          } else this.tool(block, message.parent_tool_use_id);
        }
        break;
      case 'user': {
        if (!Array.isArray(message.message?.content)) break;
        const results = message.message.content.filter(block => block.type === 'tool_result');
        for (const block of results) {
          // Structured output is on the envelope. Only an unambiguous result can claim it.
          if (results.length === 1 && !block.is_error) this.report(block.tool_use_id, message.tool_use_result);
          this.stepResult(message.parent_tool_use_id, block.tool_use_id, block.is_error === true);
        }
        break;
      }
    }
  }

  private background(entries: SDKBackgroundTasksChangedMessage['tasks']) {
    // The level may precede a start. Absence from its replacement never reports an end.
    if (!Array.isArray(entries)) return;
    this.ambient.clear();
    for (const entry of entries) {
      const task = this.lookup(entry.task_id, entry.run_id);
      if (entry.ambient) {
        this.ambient.set(entry.task_id, entry.run_id);
        this.hide(task);
      } else if (task?.detail) {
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
    this.bind(task, message.tool_use_id);
    const agent = task.detail?.agent;
    if (!agent) return;
    if (message.usage) applyUsage(agent, message.usage);
    if (task.kind === 'agent' && message.last_tool_name)
      agent.doing = { name: bounded(toolCall(message.last_tool_name, {}).name, 64), target: null };
  }

  private notification(message: SDKTaskNotificationMessage) {
    const task = this.lookup(message.task_id, message.run_id);
    if (message.ambient) { this.hide(task); return; }
    if (!task || !['completed', 'failed', 'stopped'].includes(message.status)) return;
    this.bind(task, message.tool_use_id);
    this.state(task, message.status);
    const agent = task.detail?.agent;
    if (agent && task.state === message.status) {
      if (typeof message.summary === 'string') agent.note = bounded(message.summary, 512, true);
      if (message.usage) applyUsage(agent, message.usage);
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
    if (previous && (runId === undefined || runId <= previous.runId!)) return;
    if (typeof id !== 'string' || typeof message.description !== 'string') return;
    if (message.task_type !== 'local_agent' && message.task_type !== 'local_bash') return;
    if (previous?.callId) this.byCall.delete(previous.callId);
    const kind = message.task_type === 'local_agent' ? 'agent' : 'command';
    const task: Task = { kind, state: 'running', runId, harness: null, hasCommand: false, hidden: false,
      nested: !!message.parent_task_id || (message.spawn_depth ?? 0) > 1 };
    index.set(id, task);
    if (message.ambient || (this.ambient.has(id) && this.ambient.get(id) === runId)) { task.hidden = true; return; }
    if (this.recorded.size < DETAIL_LIMIT) {
      task.detail = {
        parentTaskId: message.parent_task_id,
        agent: {
          id: randomUUID(), kind, state: 'running', task: oneLine(message.description), run: this.run, started_at: Date.now(),
          ended_at: null, call: null, parent: this.parentId(message.parent_task_id),
          name: kind === 'agent' && typeof message.subagent_type === 'string' ? bounded(message.subagent_type, 64) : null,
          doing: null, note: null, model: null, effort: null, steps: null, tokens: null, elapsed_ms: null,
          background: message.is_backgrounded ?? null, harness: null,
        },
        prompt: kind === 'agent' && typeof message.prompt === 'string' ? clipHead(message.prompt, 4096) : null,
        result: null, steps: [],
      };
    }
    this.bind(task, message.tool_use_id);
    if (kind === 'agent' || message.is_backgrounded) this.include(task);
  }

  private include(task: Task) {
    if (this.recorded.has(task) || this.dropped.has(task)) return;
    if (task.detail && this.recorded.size < DETAIL_LIMIT) this.recorded.add(task);
    else { delete task.detail; this.dropped.add(task); }
  }

  private hide(task?: Task) {
    if (!task) return;
    const id = task.detail?.agent.id;
    if (id) for (const child of this.recorded) {
      if (child.detail?.agent.parent === id) child.detail.agent.parent = null;
    }
    task.hidden = true;
    this.recorded.delete(task);
    this.dropped.delete(task);
    delete task.detail;
    if (task.callId) this.byCall.delete(task.callId);
  }

  private update(message: SDKTaskUpdatedMessage) {
    const task = this.lookup(message.task_id, message.run_id);
    if (!task || !message.patch) return;
    const patch = message.patch;
    const promoting = task.kind === 'command' && patch.is_backgrounded === true && !this.recorded.has(task) && !this.dropped.has(task);
    if (ended(task.state) && !promoting) return;
    if (typeof patch.is_backgrounded === 'boolean') {
      if (promoting) this.include(task);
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
    task.state = state;
    const agent = task.detail?.agent;
    if (!agent) return;
    agent.state = state;
    if (ended(state)) {
      agent.doing = null;
      agent.ended_at = state === 'unknown' ? null : Date.now();
    }
  }

  private bind(task: Task, callId?: string) {
    if (!callId || task.callId) return;
    task.callId = callId;
    this.byCall.set(callId, task);
    const launch = this.launches.get(callId);
    if (launch) { this.launch(task, launch); this.launches.delete(callId); }
    if (task.detail && !task.nested) task.detail.agent.call = callId;
  }

  private launch(task: Task, launch: Launch) {
    task.nested ||= launch.nested;
    const agent = task.detail?.agent;
    if (agent && task.nested) agent.call = null;
    if (task.kind === 'agent' && task.detail && launch.result !== undefined) task.detail.result = launch.result;
    if (task.kind === 'command' && launch.bash) {
      task.hasCommand = true;
      task.harness = launch.bash.harness;
      if (agent) {
        agent.harness = task.harness;
        if (launch.bash.text !== undefined) agent.task = launch.bash.text;
      }
    }
  }

  private tool(block: unknown, parent: string | null) {
    if (!object(block) || !['tool_use', 'server_tool_use', 'mcp_tool_use'].includes(String(block.type))) return;
    if (typeof block.id !== 'string' || typeof block.name !== 'string') return;
    const input = object(block.input) ? block.input : {};
    if (block.type === 'tool_use' && (block.name === 'Bash' || block.name === 'Agent' || block.name === 'Task')) {
      const command = block.name === 'Bash' && typeof input.command === 'string' ? input.command : undefined;
      const task = this.byCall.get(block.id);
      const keepText = task ? !!task.detail : this.recorded.size < DETAIL_LIMIT;
      const launch = {
        nested: !!parent,
        bash: command === undefined ? undefined : { text: keepText ? oneLine(command) : undefined, harness: commandHarness(command) },
      };
      if (task) this.launch(task, launch);
      else this.launches.set(block.id, launch);
    }
    const owner = parent && this.byCall.get(parent);
    if (!owner || owner.kind !== 'agent' || !owner.detail || ended(owner.state)) return;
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

  private report(callId: string, output: unknown) {
    const task = this.byCall.get(callId);
    const launch = this.launches.get(callId);
    if (launch?.bash) return;
    if (task && (task.kind !== 'agent' || !task.detail)) return;
    if (!task && (!launch || this.recorded.size >= DETAIL_LIMIT)) return;
    if (!object(output) || output.status !== 'completed' || !Array.isArray(output.content)) return;
    const text = output.content.filter(block => block?.type === 'text' && typeof block.text === 'string');
    if (!text.length) return;
    const report = clipTail(text.map(block => block.text).join('\n'), 4096);
    if (task?.detail) task.detail.result = report;
    else if (launch) launch.result = report;
  }

  private stepResult(parent: string | null, callId: string, error: boolean) {
    const owner = parent && this.byCall.get(parent);
    if (!owner || ended(owner.state)) return;
    const step = owner.detail?.steps.find(step => step.callId === callId);
    if (step) step.status = error ? 'error' : 'done';
  }
}
