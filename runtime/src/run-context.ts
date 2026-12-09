import { createHash } from 'node:crypto';
import { constants, readFileSync } from 'node:fs';
import { access, stat } from 'node:fs/promises';
import { delimiter, dirname, join, resolve } from 'node:path';
import { hostExecutable } from './host-process.ts';

/** What started a run: a person's message or a named automation. */
export type RunStarter = { kind: 'message' } | { kind: 'automation'; name: string };

/** The harness facts the run context reports. */
export type RunHarnessContext =
  | { id: 'pi'; approval: 'ask' | 'auto'; commandPolicy: 'trusted' | 'sandboxed' }
  | { id: 'codex' | 'claude'; modeId: string; mode: string; modeDetail: string };

/** Facts about one run, shared by the words and the command environment. */
export type RunContextFacts = {
  threadId: string;
  machine: string;
  harness: RunHarnessContext;
  release: string;
  startedBy: RunStarter;
  plaitOnPath: boolean;
};

/** The per-run values. Codex gets only the values every thread shares. */
export type RunEnvironmentSpec = {
  socket: string;
  release: string;
  threadId?: string;
  startedBy?: 'message' | 'automation';
};

/**
 * A command's environment comes from a login shell or the sandbox, never from
 * the host's own environment. Strip every PLAIT_ name from each source before
 * adding the fixed run values, so neither a person's shell nor the host can
 * smuggle one in.
 */
export function withoutPlait(env: NodeJS.ProcessEnv): Record<string, string> {
  const clean: Record<string, string> = {};
  for (const [key, value] of Object.entries(env)) {
    if (value !== undefined && !key.startsWith('PLAIT_')) clean[key] = value;
  }
  return clean;
}

/** The fixed PLAIT_ values for a run, added after every other source. */
export function runEnvironment(base: NodeJS.ProcessEnv, spec: RunEnvironmentSpec | undefined): Record<string, string> {
  const env = withoutPlait(base);
  if (!spec) return env;
  env.PLAIT_RUN = '1';
  if (spec.threadId !== undefined) env.PLAIT_THREAD_ID = spec.threadId;
  env.PLAIT_SOCKET = spec.socket;
  if (spec.startedBy !== undefined) env.PLAIT_STARTED_BY = spec.startedBy;
  env.PLAIT_RELEASE = spec.release;
  return env;
}

/** The host socket path for a store directory. */
export function hostSocket(directory: string): string {
  return resolve(directory, 'host.sock');
}

export type HostComponent = { release: string | null; build_id: string | null };

/** Packaged release metadata, when this is a packaged host; never throws. */
export function hostComponent(): HostComponent {
  try {
    const metadata = JSON.parse(readFileSync(join(dirname(dirname(hostExecutable() ?? '')), 'component.json'), 'utf8'));
    if (metadata.component !== 'host') return { release: null, build_id: null };
    return {
      release: typeof metadata.release === 'string' ? metadata.release : null,
      build_id: typeof metadata.build_id === 'string' ? metadata.build_id : null,
    };
  } catch {
    return { release: null, build_id: null };
  }
}

/** The release a run reports; empty for an untagged build. */
export function hostRelease(): string {
  return hostComponent().release ?? '';
}

/** The whole host-supplied block stays within this many bytes. */
export const MAX_RUN_CONTEXT_BYTES = 2048;

/** A prefix that fits a byte budget without splitting a UTF-8 character. */
export function fitUtf8(value: string, limit: number): string {
  if (limit <= 0) return '';
  if (Buffer.byteLength(value) <= limit) return value;
  const mark = limit >= 3 ? '…' : '.'.repeat(limit);
  const room = limit - Buffer.byteLength(mark);
  let low = 0, high = value.length;
  while (low < high) {
    const middle = Math.ceil((low + high) / 2);
    if (Buffer.byteLength(value.slice(0, middle)) <= room) low = middle;
    else high = middle - 1;
  }
  // Never leave half of a surrogate pair at the cut.
  if (low > 0 && /[\uD800-\uDBFF]/.test(value[low - 1])) low--;
  return value.slice(0, low) + mark;
}

// A control character must not let a person's automation name or machine name
// forge another line of the host-supplied block. The limits are generous for
// real values; together they keep the whole block below 2 KiB.
function flatFact(value: string): string {
  return value.replace(/[\u0000-\u001f\u007f]+/g, ' ').replace(/\s+/g, ' ').trim();
}

function fact(value: string, limit: number): string {
  return fitUtf8(flatFact(value), limit);
}

/** A shortened name keeps a stable suffix, so two long names stay distinct. */
function automationName(value: string, limit: number): string {
  const flat = flatFact(value);
  if (Buffer.byteLength(flat) <= limit) return flat;
  // Whitespace normalization can make two names identical. Hash the original
  // so the suffix still tells those names apart.
  const suffix = '#' + createHash('sha256').update(value).digest('hex').slice(0, 8);
  return fitUtf8(flat, limit - Buffer.byteLength(suffix)) + suffix;
}

/** The opening sentence and the run's identity. */
export function runContextOpening(facts: RunContextFacts): string {
  const harness = facts.harness.id === 'pi' ? 'Pi' : facts.harness.id === 'codex' ? 'Codex' : 'Claude Code';
  return `Plait is a host that runs agents for a person, who reads the conversation in the Plait app, perhaps on another machine.\n`
    + `Thread ID: ${fact(facts.threadId, 64)}\n`
    + `Machine: ${fact(facts.machine, 64)}\n`
    + `Harness: ${harness}\n`
    + `Plait release: ${fact(facts.release || 'untagged', 32)}\n`;
}

/** The run's approval, origin, and how to ask the person. */
export function runContextDetails(facts: RunContextFacts): string {
  const lines: string[] = [];
  if (facts.harness.id === 'pi') {
    lines.push(`Approvals: ${facts.harness.approval}.`);
    lines.push(`Command policy: ${facts.harness.commandPolicy}.`);
  } else {
    lines.push(`Approvals: ${fact(facts.harness.mode, 24)} (${fact(facts.harness.modeId, 24)}) — ${fact(facts.harness.modeDetail, 112)}`);
  }
  if (facts.startedBy.kind === 'automation') {
    lines.push(`Started by: automation ${automationName(facts.startedBy.name, 64)}. No one may be watching, so finish without waiting on an answer and end with a summary of what was done.`);
  } else {
    lines.push('Started by: message.');
  }
  lines.push('Ask the person in the reply.');
  if (facts.plaitOnPath) lines.push('The `plait` command is on this run\'s PATH; `plait --help` lists what it can do.');
  return lines.join('\n') + '\n';
}

/**
 * Whether an executable is on a PATH value, using the same search a shell
 * would. A relative PATH entry is relative to the command's working folder.
 */
export async function onPath(executable: string, pathValue: string | undefined, cwd?: string): Promise<boolean> {
  if (!pathValue) return false;
  for (const entry of pathValue.split(delimiter)) {
    const candidate = resolve(cwd ?? process.cwd(), entry || '.', executable);
    try {
      const info = await stat(candidate);
      if (!info.isFile()) continue;
      await access(candidate, constants.X_OK);
      return true;
    } catch {
      // Try the next PATH entry.
    }
  }
  return false;
}