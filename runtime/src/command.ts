import type { CleanupProof } from './cleanup.ts';
import { mkdtemp, realpath } from 'node:fs/promises';
import { checkRoot } from './safety.ts';
import type { FileIdentity } from './safety.ts';
import type { BuildCache } from './build-cache.ts';
import { fail } from './protocol.ts';
import { sandboxedCommandPlatform } from './command/platform.ts';
import { runGuardian } from './command/supervisor.ts';
import { removeScratch } from './command/scratch.ts';
import { runEnvironment } from './run-context.ts';
import type { RunEnvironmentSpec } from './run-context.ts';

export { COMMAND_TIMEOUT_MS } from './command/supervisor.ts';

export async function command(root: string, text: string, _baseline: string[], signal: AbortSignal, output: (chunk: string) => void, checkoutFd?: number, identity?: FileIdentity, cache?: BuildCache, capture?: (chunk: string) => void, readable: string[] = [], lifecycleFd?: number, cleanup?: CleanupProof, run?: RunEnvironmentSpec): Promise<string> {
  const platform = sandboxedCommandPlatform();
  if (signal.aborted) fail('permission_denied', 'Run stopped.');
  // Platform paths keep native Unix socket names within the operating-system limit.
  const scratch = await realpath(await mkdtemp(platform.scratchPrefix));
  cache?.onCommandStart?.();
  try {
    if (identity) await checkRoot(root, identity);
    const environment = await platform.prepare(root, scratch, signal, cache, readable);
    // The sandbox environment is built, never inherited; add the run's fixed
    // PLAIT_ values to it before the guardian starts the command.
    const env = runEnvironment(environment.env, run);
    return await runGuardian({ root, text, ...environment, env, checkoutFd, lifecycleFd, cleanup }, signal, output, undefined, capture);
  } finally {
    try { await removeScratch(scratch); }
    finally { cache?.onCommandEnd?.(); }
  }
}
