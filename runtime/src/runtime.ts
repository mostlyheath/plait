import { sweepStaleScratch } from './command/scratch.ts';
import { BuildCacheManager } from './build-cache.ts';
import { COMMAND_TIMEOUT_MS } from './command/supervisor.ts';
import { Automations } from './automations/service.ts';
import { Graph } from './graph/host.ts';
import { harnessLogin } from './harness-sign-in.ts';
import { installable, installTool, managedPath } from './agent-tools.ts';
import { promoteThreadToGit, threadKind } from './store.ts';
import { Devices } from './devices.ts';
import { ThreadNaming } from './thread-naming.ts';
import { CheckoutWatcher } from './watcher.ts';
import { queueOperation, queueRequest, queueSettings, CHECKOUT_QUEUE_LIMIT, CHECKOUT_QUEUE_BYTES } from './checkout-queue.ts';
import { runHeader } from './safety.ts';
import { Worktrees, type Create as WorktreeCreate } from './worktrees.ts';
import { CleanupProof, NEVER, RESTART_REASON, cleanupHelper, resolveProvedCleanup, handlesCleanup, validateCleanup } from './cleanup.ts';
import { Admissions, handlesAdmission } from './admission.ts';
import { RunCapacity, resourceError, resourceFailure } from './run-capacity.ts';
import type { ImageData } from './images.ts';
import { TurnReview } from './turn-review.ts';
import { GitReads } from './git-read.ts';
import { Workspace, WORKSPACE_TOPIC } from './workspace.ts';
import { Folders } from './folders.ts';
import { LinearService } from './linear/service.ts';
import { randomBytes, randomUUID } from 'node:crypto';
import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { BACKGROUND_CONTEXT as context } from '@earendil-works/chord/context';
import { clampThinkingLevel, createModels, getSupportedThinkingLevels } from '@earendil-works/pi-ai/models';
import type { Api, Model, Models } from '@earendil-works/pi-ai';
import { createRegistry, Harness, ROOT_CONVERSATION_ID } from '@earendil-works/pi-durable';
import type { Conversation, ConversationRetryPolicy, ConversationWatch, Cursor, EntryQuery, EntryRecord, Submission, SubmissionDraft } from '@earendil-works/pi-durable';
import { SqliteStorage } from '@earendil-works/pi-durable/storage/sqlite';
import { openNodeSqliteDatabase } from '@earendil-works/pi-durable/storage/sqlite/node';
import { ThreadAgents } from './thread-agents.ts';
import { HostError, PROTOCOL_VERSIONS, fail, failure, queuedView, steersRun, summaryView, THINKING_LEVELS, validate, version, view } from './protocol.ts';
import type { ApprovalMode, HarnessId, ModelChoice, Protocol, QueueMode, Request, Snapshot, Summary, InputRecord, ThinkingLevel } from './protocol.ts';
import { Store } from './store.ts';
import { RunnerRegistry, type RunnerEntry } from './runner/registry.ts';
import { RunnerSession, applyRunnerReceipt } from './runner/session.ts';
import { Records } from './records.ts';
import { checkout, projectKind, gitCheckout, approvalDirtyPaths, fileAction, acquireCheckout, rootIdentity, checkRoot, verifyExpectedIdentity } from './safety.ts';
import type { CheckoutLease, FileIdentity, ProjectVcs } from './safety.ts';
import { registry } from './tools.ts';
import { mcpPolicy, setMcpEnabled } from './mcp/policy.ts';
import { fingerprint, nameKey } from './mcp/tools.ts';
import type { Observation } from './mcp/tools.ts';
import { discover, expandInput, report } from './skills.ts';
import type { ToolState } from './tools.ts';
import { MAX_TURNS } from './transcript.ts';
import { InProcessSink, TurnExecutor, TurnSnapshotApplier, type PiTurnInput, type TurnSink } from './turn-executor.ts';
import { historyPage, historyText } from './history.ts';
import type { HistorySource } from './history.ts';
import { customTitle } from './text.ts';
import { RunAuthorization } from './authorization.ts';
import { InteractiveApproval, automaticApproval } from './approval.ts';
import type { Providers } from './providers.ts';
import { commandPolicy, commandPolicyOperation } from './command/policy.ts';
import type { TemplateEntry } from './templates.ts';
import { CODEX_MODES, CODEX_PROVIDER, CodexHarness, PI_ENTRY, codexEffort, codexLevels } from './harness.ts';
import { ExternalEntries, transcriptPath } from './external/entries.ts';
import { ExternalHarnesses, type ExternalRun } from './external/registry.ts';
import { CodexRun } from './codex/run.ts';
import { CLAUDE_MODES, CLAUDE_PROVIDER, ClaudeHarness } from './claude/harness.ts';
import { sandboxRunPath } from './command/macos.ts';
import { hostComponent, hostRelease, hostSocket, onPath } from './run-context.ts';
import { preparePrivateProcess } from './host-process.ts';
import type { RunContextFacts, RunEnvironmentSpec, RunStarter } from './run-context.ts';
import { ClaudeRun } from './claude/run.ts';
import { sdkDirectory } from './claude/sdk.ts';

type Session = ToolState & {
  runId: string;
  finish(): void;
  snapshot: Snapshot;
  harness?: Harness; root?: Conversation; watch?: ConversationWatch; finished?: Promise<void>;
  inputs: InputRecord[]; requestId: string; approvals: InteractiveApproval; save(): void;
  /** Set once the run's own input is in the conversation store; steering needs a run to join. */
  started?: boolean;
  cleanupToken?: string;
  steered: Map<string, Submission>;
  /** The person's prompt templates, found when the run started. */
  templates?: TemplateEntry[];
  external?: ExternalRun;
  sink?: TurnSink; executor?: TurnExecutor;
};
type Query = { minEntryId?: number; maxEntryId?: number; order: 'ascending' | 'descending' };
/** Inputs one thread may hold behind its run. */
const QUEUE_LIMIT = 16;
/** Marks a steering input in the conversation store, apart from the ID a later run of its own would use. */
const steerKey = (requestId: string) => `steer:${requestId}`;
/** Stands for a steering message Codex or Claude Code took; it has no submission to withdraw. */
const JOINED = { abort: async () => 'already_placed' } as unknown as Submission;
/** The supported level closest to `wanted`, preferring the lower one; `undefined` when there are none. */
function nearest(levels: ThinkingLevel[], wanted: ThinkingLevel): ThinkingLevel | undefined {
  if (levels.includes(wanted)) return wanted;
  const rank = (level: ThinkingLevel) => THINKING_LEVELS.indexOf(level);
  return [...levels].sort((a, b) => Math.abs(rank(a) - rank(wanted)) - Math.abs(rank(b) - rank(wanted)) || rank(a) - rank(b))[0];
}
function capabilities(model: Model<Api>) {
  return { reasoning: model.reasoning === true, thinking_levels: getSupportedThinkingLevels(model), context_window: model.contextWindow ?? null, input: [...model.input] };
}
export class Runtime {
  private graph?: Graph;
  store: Store;
  readonly agents: ThreadAgents;
  /** The checkout as each run found and left it, in the host's own store. */
  records: Records;
  turnReview: TurnReview;
  gitReads: GitReads;
  workspace: Workspace;
  folders = new Folders();
  devices: Devices;
  naming: ThreadNaming;
  private checkoutWatcher: CheckoutWatcher;
  linear: LinearService;
  worktrees: Worktrees;
  buildCaches: BuildCacheManager;
  admissions: Admissions;
  private automations?: Automations;
  capacity = new RunCapacity();
  sessions = new Map<string, Session>();
  runnerSessions = new Map<string, RunnerSession>();
  active = new Map<string, string>();
  private runnerRegistry: RunnerRegistry;
  models: Models;
  directory: string;
  /** The host socket runs use for PLAIT_SOCKET and the `plait` command. */
  socket: string;
  authenticated: Set<string>;
  // Provider sign-in operations; a reload replaces `models` and `authenticated` together.
  providers?: Providers;
  /** A published provider registry can change the catalog; workspace watchers learn its revision. */
  providersPublished() { this.changed(WORKSPACE_TOPIC); }
  /** Bounded backoff for transient provider failures of a model request. Tool calls are never retried. */
  retry: ConversationRetryPolicy = { enabled: true, maxRetries: 3, baseDelayMs: 2000 };
  maxTurns = MAX_TURNS;
  /** The person's Codex; a test runtime gives it a scripted app-server. */
  codex: CodexHarness;
  /** The person's Claude Code; a test runtime points it at the fake and the dev copy of the SDK. */
  claude: ClaudeHarness;
  private external = new ExternalHarnesses(this);
  private draining = false;
  private closing = false;
  private admitWork() { if (this.draining) fail('busy', 'The host is updating. Try again when it finishes.'); }
  private queueDrains = new Map<string, Promise<void>>();
  private queueWake?: ReturnType<typeof setTimeout>;
  private mcpObserved = new Map<string, Map<string, { fingerprint: string; observation: Observation }>>();
  private gates = new Map<string, Promise<unknown>>();
  private listeners = new Set<(id: string) => void>();
  subscribe(listener: (id: string) => void) {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  }
  private changed(id: string) { for (const listener of this.listeners) listener(id); }
  /** `#` tells thread-list watchers that some summary changed; snapshot text alone does not. */
  private notify(id: string, summary: boolean) { this.changed(id); if (summary) { this.changed('#'); this.graph?.summaryChanged(id); } }
  private save(snapshot: Snapshot, head = 0) { this.notify(snapshot.id, this.store.save(snapshot, head)); }
  /** One conversation store has one user at a time: open, close, and history reads take turns. */
  private gate<T>(id: string, work: () => Promise<T>): Promise<T> {
    const result = (this.gates.get(id) ?? Promise.resolve()).then(work, work);
    const tail = result.catch(() => {});
    this.gates.set(id, tail);
    void tail.then(() => { if (this.gates.get(id) === tail) this.gates.delete(id); });
    return result;
  }
  constructor(directory: string, models: Models, authenticated: Set<string>, socket = hostSocket(directory)) {
    // Credential helpers and other request-time child processes inherit
    // process.env. Keep host-private values available only at Plait's own
    // launch boundaries instead of in that environment.
    preparePrivateProcess();
    this.directory = directory; this.models = models; this.authenticated = authenticated; this.socket = socket;
    this.runnerRegistry = new RunnerRegistry(directory);
    this.store = new Store(directory);
    this.store.automationOrigin = (thread, request) => {
      const name = this.automations?.originName(thread, request);
      return name === undefined ? undefined : { kind: 'automation', name };
    };
    this.agents = new ThreadAgents(this.store);
    this.agents.recover();
    const runtime = this;
    this.naming = new ThreadNaming(this.store, {
      get models() { return runtime.models; },
      get authenticated() { return runtime.authenticated; },
      get providers() { return runtime.providers; },
      snapshot: id => this.snapshot(id),
      save: snapshot => this.save(snapshot),
    });
    this.store.waiters.changed = () => this.changed('#');
    this.records = new Records(this.store, directory, id => this.changed(id));
    this.turnReview = new TurnReview(this.store, this.records, directory);
    this.gitReads = new GitReads(undefined, undefined, directory, this.store);
    // Each device writes only its own state and nothing subscribes to it, so it announces nothing.
    this.devices = new Devices(this.store, () => {});
    this.workspace = new Workspace(this.store, () => this.changed(WORKSPACE_TOPIC), (path, roots) => this.gitReads.checkoutSummary(path, roots), () => this.providers?.revision ?? 0);
    this.checkoutWatcher = new CheckoutWatcher((folder, refsChanged) => { if (folder && refsChanged) this.workspace.refreshSummary(folder); this.changed(WORKSPACE_TOPIC); });
    this.workspace.setWatcher(this.checkoutWatcher);
    this.linear = new LinearService(this.store, directory);
    this.codex = new CodexHarness(this.store, { directory: join(directory, 'tools') });
    this.claude = new ClaudeHarness(this.store, { sdk: sdkDirectory(directory), cwd: directory });
    this.worktrees = new Worktrees(this.store, directory, (request, id) => this.prepareWorktreeThread(request, id), () => this.changed('#'), root => this.active.has(root) || this.records.busy(root), () => this.admitWork(), {
      made: (tree, creation) => this.workspace.madeWorktree(tree.path, tree.parent.root, tree.branch, creation, tree.identity),
      removed: folder => this.workspace.removedWorktree(folder),
    });
    this.buildCaches = new BuildCacheManager(this.directory, {
      isActive: id => this.sessions.has(id) || this.runnerSessions.has(id) || this.worktrees.builds.isWarming(id) || this.worktrees.builds.isSeedingFrom(id),
      isArchived: id => this.store.isArchived(id),
    });
    this.admissions = new Admissions(this.store, this.worktrees, this.capacity, (input, identity) => this.handle(input, identity), root => this.active.has(root) || this.records.busy(root) || this.store.waiters.line(root).some(waiter => waiter.kind === 'checkout' || waiter.state === 'waiting'), () => this.admitWork());
  }
  startBackground(client: (request: Record<string, unknown>) => Promise<unknown>) {
    const send = (request: Record<string, unknown>) => client(
      request.op === 'create_admitted_thread' || request.op === 'admission_status' ? { ...request, poll: true } : request);
    if (process.env.PLAIT_GRAPH === '1') {
      const graphSend = async (request: Record<string, unknown>) => {
        if (request.op !== 'create_admitted_thread') return send(request);
        // Poll over the socket. Admission validates the original payload locally
        // and performs any first checkout probe after the socket reply.
        try { await send({ op: 'admission_status', request_id: request.request_id }); }
        catch (error) { if (!(error instanceof HostError && error.code === 'not_found')) throw error; }
        return this.gate('graph:admission', () => this.handle({ ...request, poll: true }));
      };
      this.graph = new Graph(this.directory, graphSend,
        id => this.store.refreshRootIdentity(id, this.store.get(id).checkout),
        (id, request) => this.store.waiters.get(id, request), id => this.store.rootIdentity(id));
    }
    {
      this.automations = new Automations(this.directory, send,
        (id, request) => this.store.waiters.get(id, request)?.kind === 'checkout',
        checkout => this.admissions.info(checkout), async request => {
          if (request.op !== 'create_thread') return this.handle({ ...request, poll: true });
          const { priorAdmission, ...create } = request;
          // Replay the original payload if a prior runtime published its plan but lost the reply.
          if (this.store.db.prepare('SELECT 1 FROM thread_admissions WHERE request_id=?').get(String(create.request_id)))
            return this.handle({ ...priorAdmission as object, poll: true });
          const { thread } = await this.handle(create, undefined, true) as { thread: Snapshot };
          return { admission: { state: 'ready', thread_id: thread.id } };
        });
      this.automations.start();
    }
    this.graph?.wake();
  }
  /** Reconcile persisted work before accepting requests. */
  async recover(): Promise<void> {
    // A host killed mid-command leaves its scratch folder behind; commands end within
    // COMMAND_TIMEOUT_MS, so anything older is stale. Runs in the background.
    if (process.platform === 'darwin') void sweepStaleScratch('/private/tmp/plait-command-', 2 * COMMAND_TIMEOUT_MS).catch(() => {});
    const entries = await this.runnerRegistry.scan();
    const liveCheckouts = new Set<string>();
    const handledThreads = new Set<string>();
    for (const entry of entries) {
      const { manifest } = entry;
      let snapshot: Snapshot;
      try { snapshot = this.store.get(manifest.thread_id); }
      catch {
        if (entry.status !== 'live') await this.runnerRegistry.remove(manifest.run_id).catch(() => {});
        continue;
      }
      const lastSeq = this.store.run(manifest.run_id)?.last_seq ?? 0;
      if (entry.status === 'live') {
        this.active.set(manifest.checkout, manifest.thread_id);
        this.capacity.phases.set(manifest.thread_id, 'running');
        liveCheckouts.add(manifest.checkout);
        handledThreads.add(manifest.thread_id);
        const session = this.createRunnerSession(manifest.run_id, manifest.thread_id, manifest.request_id, snapshot);
        this.runnerSessions.set(manifest.thread_id, session);
        try {
          await session.supervisor.attach(manifest.run_id, lastSeq);
        } catch {
          // Runner may have exited or transiently dropped between scan() and attach(); re-check lock state.
          let refreshed: RunnerEntry | undefined;
          let scanFailed = false;
          try {
            refreshed = (await this.runnerRegistry.scan()).find(item => item.manifest.run_id === manifest.run_id);
          } catch (scanError) {
            scanFailed = true;
            console.error(`Runner ${manifest.run_id} recovery rescan failed:`, scanError);
          }
          if (scanFailed || refreshed?.status === 'live') {
            // Lock is still held (or scan error is unknown): keep reservation and registry files, retry with backoff.
            session.supervisor.startReconnect(manifest.run_id, lastSeq);
          } else {
            session.detach();
            this.runnerSessions.delete(manifest.thread_id);
            this.active.delete(manifest.checkout);
            this.capacity.phases.delete(manifest.thread_id);
            liveCheckouts.delete(manifest.checkout);
            if (refreshed?.status === 'finished') {
              this.finishRunnerReceipt(manifest.run_id, snapshot, refreshed.receipt, lastSeq);
            } else if (this.store.run(manifest.run_id)?.state !== 'finished') {
              this.interruptDeadRunner(manifest.run_id, snapshot);
            }
            await this.runnerRegistry.remove(manifest.run_id).catch(() => {});
          }
        }
      } else if (entry.status === 'finished') {
        handledThreads.add(manifest.thread_id);
        this.finishRunnerReceipt(manifest.run_id, snapshot, entry.receipt, lastSeq);
        await this.runnerRegistry.remove(manifest.run_id).catch(() => {});
      } else {
        handledThreads.add(manifest.thread_id);
        const runState = this.store.run(manifest.run_id)?.state;
        if (runState !== 'finished' && runState !== 'gap') {
          this.interruptDeadRunner(manifest.run_id, snapshot);
        } else if (runState === 'gap') {
          this.store.saveRunEvent(manifest.run_id, lastSeq, snapshot, { state: 'gap', finished: true });
          this.store.waiters.hold(snapshot.id);
        }
        await this.runnerRegistry.remove(manifest.run_id).catch(() => {});
      }
    }
    for (const snapshot of this.store.recoverable()) {
      if (handledThreads.has(snapshot.id)) continue;
      if (snapshot.status === 'running' || snapshot.status === 'awaiting_approval') new TurnSnapshotApplier(snapshot).interrupt();
      this.store.transaction(() => this.store.closeRecoveredRuns(snapshot));
    }
    this.records.start(liveCheckouts);
    // Sweep orphaned removal directories, archived thread caches, and LRU excess off the startup path.
    this.buildCaches.scheduleStartupCleanup();
  }
  private runnerEventHooks() {
    return {
      records: this.records,
      onMcpObserved: (checkoutPath: string, rootDev: string, rootIno: string, name: string, fp: string, observation: Observation) => {
        const key = JSON.stringify([checkoutPath, rootDev, rootIno]);
        let observed = this.mcpObserved.get(key);
        if (!observed) {
          observed = new Map();
          this.mcpObserved.set(key, observed);
        }
        observed.set(name, { fingerprint: fp, observation });
      },
    };
  }
  private createRunnerSession(runId: string, threadId: string, requestId: string, snapshot: Snapshot): RunnerSession {
    return new RunnerSession(runId, threadId, requestId, snapshot, {
      store: this.store,
      directory: this.directory,
      ...this.runnerEventHooks(),
      notify: (id, summary) => this.notify(id, summary),
      phase: (id, state) => this.capacity.phases.set(id, state === 'preparing' ? 'preparing' : 'running'),
      onClosed: (session, entry, finishedResult) => this.onRunnerClosed(session, entry, finishedResult),
    });
  }
  private finishRunnerReceipt(runId: string, snapshot: Snapshot, receipt: unknown, lastSeq: number): boolean {
    const summaryChanged = applyRunnerReceipt(this.store, runId, snapshot, receipt, lastSeq, false, this.runnerEventHooks());
    if (snapshot.status === 'error' || snapshot.status === 'interrupted') this.store.waiters.hold(snapshot.id);
    return summaryChanged;
  }
  private interruptDeadRunner(runId: string, snapshot: Snapshot): boolean {
    new TurnSnapshotApplier(snapshot).interrupt();
    const summaryChanged = this.store.saveRunEvent(runId, this.store.run(runId)?.last_seq ?? 0, snapshot, { state: 'dead', finished: true });
    this.store.waiters.hold(snapshot.id);
    return summaryChanged;
  }
  private async onRunnerClosed(session: RunnerSession, entry: RunnerEntry | undefined, finishedResult: Record<string, unknown> | undefined): Promise<void> {
    if (this.runnerSessions.get(session.threadId) !== session) return;
    if (entry?.status === 'live') return;
    this.runnerSessions.delete(session.threadId);
    if (this.active.get(session.snapshot.checkout) === session.threadId) this.active.delete(session.snapshot.checkout);
    this.capacity.phases.delete(session.threadId);
    const runRow = this.store.run(session.runId);
    const lastSeq = runRow?.last_seq ?? 0;
    const isGapped = session.gapped || runRow?.state === 'gap';
    let summaryChanged = false;
    if (isGapped) {
      // Gap already marked the thread interrupted and stopped the runner; reconcile receipt effects without overwriting status.
      const receipt = entry?.status === 'finished' && entry.receipt ? entry.receipt : {};
      summaryChanged = applyRunnerReceipt(this.store, session.runId, session.snapshot, receipt, lastSeq, true, this.runnerEventHooks());
      this.store.waiters.hold(session.threadId);
    } else if (finishedResult !== undefined || entry?.status === 'finished' || runRow?.state === 'finished') {
      const receipt = entry?.status === 'finished' && entry.receipt ? entry.receipt : { result: finishedResult };
      summaryChanged = this.finishRunnerReceipt(session.runId, session.snapshot, receipt, lastSeq);
    } else {
      summaryChanged = this.interruptDeadRunner(session.runId, session.snapshot);
    }
    await this.runnerRegistry.remove(session.runId).catch(() => {});
    this.notify(session.threadId, summaryChanged);
    this.changed('#');
    for (const root of this.store.waiters.roots()) this.drainCheckout(root);
    if (session.snapshot.archived) this.buildCaches.scheduleRemove(session.threadId);
    else this.buildCaches.scheduleEnforceCap(session.threadId);
  }
  /** Validate the selected harness before reserving filesystem effects. */
  private async prepareWorktreeThread(request: WorktreeCreate, id: string): Promise<Snapshot> {
    const { harness, mode, thinking } = request;
    if (harness !== 'pi' && harness !== 'codex' && harness !== 'claude') unsupportedHarness();
    const choice = { provider: request.provider, model_id: request.model_id };
    if (harness !== providerHarness(choice.provider)) fail('invalid_request', 'Choose a model from the harness that runs the thread.');
    const levels = harness === 'pi' ? (this.model(choice), undefined) : await this.levels(harness, choice.model_id);
    if (mode !== undefined) this.checkMode(harness, mode);
    const snapshot: Snapshot = { id, checkout: request.parent.root, model: choice, status: 'idle', messages: [], live_text: '', tools: [], pending_approval: null, error: null, truncated: false, approval_mode: request.approval };
    if (harness !== 'pi') snapshot.harness = { id: harness, version: null, mode: mode ?? this.externalHarness(harness).defaultMode(), reported: null };
    if (thinking !== undefined) snapshot.thinking_level = levels ? nearest(levels, thinking) : clampThinkingLevel(this.models.getModel(choice.provider, choice.model_id)!, thinking);
    return snapshot;
  }
  private async checkoutCleanup(input: unknown) {
    const request = validateCleanup(input);
    const root = await checkout(request.checkout);
    await verifyExpectedIdentity(root, request.identity);
    if (request.op === 'stop_checkout_cleanup') {
      const reply = await cleanupHelper('stop', root, request.token);
      if (reply.cleanup === null) this.cleanupResolved(root);
      return reply;
    }
    if (request.op === 'resolve_checkout_cleanup') {
      if (this.active.has(root)) fail('busy', 'This checkout still has a run finishing. Wait for it to stop.');
      const reply = await cleanupHelper('resolve', root, request.token);
      if (reply.cleanup === null) this.cleanupResolved(root);
      return reply;
    }
    const reply = await cleanupHelper('read', root);
    if (reply.cleanup === null && this.store.db.prepare('SELECT id FROM threads WHERE checkout=?').all(root).some(row => this.store.get(String(row.id)).error?.code === 'cleanup_uncertain')) this.cleanupResolved(root);
    return reply;
  }
  private cleanupResolved(root: string) {
    if (!this.active.has(root)) this.records.recoverCheckout(root);
    for (const row of this.store.db.prepare('SELECT id FROM threads WHERE checkout=?').all(root)) {
      const snapshot = this.store.get(String(row.id));
      if (snapshot.error?.code === 'cleanup_uncertain') {
        const restart = snapshot.status === 'interrupted' ? 'The run stopped when the host restarted. ' : '';
        snapshot.error = { code: 'cleanup_resolved', message: restart + 'Cleanup is finished. Send a message to continue.' };
        this.save(snapshot);
      }
    }
    this.changed('#');
  }
  private async beginCleanup(session: Session) {
    if (!session.lease || session.cleanupToken) return;
    const token = randomUUID();
    await cleanupHelper('begin', session.snapshot.checkout, token, RESTART_REASON, session.lease);
    session.cleanupToken = token;
    session.lease.cleanup = new CleanupProof();
  }
  private async finishCleanup(session: Session, record?: string) {
    const { snapshot, lease, cleanupToken } = session;
    if (!lease || !cleanupToken) return;
    const proof = lease.cleanup!;
    await proof.wait();
    if (!proof.reason() && record !== undefined) {
      if (session.sink) await session.sink.emit({ type: 'record_after', records: this.records, record, lease });
      else await this.records.after(record, lease);
      await proof.wait();
    }
    const reason = proof.reason();
    if (!reason) {
      await cleanupHelper('finish', snapshot.checkout, cleanupToken, undefined, lease);
      return;
    }
    await cleanupHelper('mark', snapshot.checkout, cleanupToken, reason, lease);
    snapshot.error = { code: 'cleanup_uncertain', message: `Stop unconfirmed. ${reason} New runs and Git changes are blocked until cleanup is confirmed.` };
    // The durable marker retains exclusion after the OS descriptors close, even
    // across host stores or a crash. Late proof can clear only this run's token.
    void resolveProvedCleanup(proof, snapshot.checkout, cleanupToken).then(resolved => {
      if (resolved && !this.closing) this.cleanupResolved(snapshot.checkout);
    }).catch(() => {});
  }
  /** Every harness, Pi first. */
  private async harnesses(fresh?: HarnessId, protocol: Protocol = 4) {
    const [codex, claude] = await Promise.all([this.codex.entry(fresh === 'codex'), this.claude.entry(fresh === 'claude')]);
    const [codexPath, claudePath] = await Promise.all([managedPath('codex', join(this.directory, 'tools')), managedPath('claude', join(this.directory, 'tools'))]);
    const managedPaths = { codex: codexPath, claude: claudePath };
    return { harnesses: [PI_ENTRY, codex, claude].map(entry => ({ ...entry, installable: entry.id === 'pi' ? null : installable(entry.id), managed: entry.id !== 'pi' && !!entry.path && entry.path === managedPaths[entry.id] && !this.externalHarness(entry.id).path() })).map(entry => protocol >= 6 ? { ...entry, models: entry.models?.map(model => ({ ...model, image_input: entry.id === 'codex' ? this.codex.imageInput(model.model_id) : 'unknown' })) ?? null } : entry) };
  }
  /** The mode list of a harness that has its own modes; Pi has none. */
  private modes(harness: HarnessId | undefined) {
    return harness === 'codex' ? CODEX_MODES : harness === 'claude' ? CLAUDE_MODES : undefined;
  }
  private checkMode(harness: HarnessId | undefined, mode: unknown) {
    const modes = this.modes(harness);
    if (!modes) fail('invalid_request', "Pi threads use Plait's approval mode, not a harness mode.");
    if (!modes.some(candidate => candidate.id === mode)) fail('invalid_request', `${harness === 'codex' ? 'Codex' : 'Claude Code'} has no such mode.`);
  }
  /** The adapter for a known external harness. Exhaustive: a new harness ID fails to compile here instead of being sent to another adapter. */
  private externalHarness(id: 'codex' | 'claude'): CodexHarness | ClaudeHarness {
    switch (id) {
      case 'codex': return this.codex;
      case 'claude': return this.claude;
    }
  }
  /** A harness's thinking levels for one of its models. */
  private async levels(harness: HarnessId, modelId: string) {
    switch (harness) {
      case 'codex': return codexLevels((await this.codex.model(modelId)).efforts);
      case 'claude': return (await this.claude.model(modelId)).levels;
      case 'pi': return fail('invalid_request', "Pi threads use Plait's model catalog.");
      default: return unsupportedHarness();
    }
  }
  catalog(protocol: Protocol = 1) {
    return this.models.getModels().map(model => ({
      provider: model.provider, model_id: model.id, name: model.name, authenticated: this.authenticated.has(model.provider),
      ...(protocol >= 3 ? capabilities(model) : {}),
      ...(protocol >= 6 ? { image_input: model.input.includes('image') ? 'yes' : 'no' } : {}),
    }));
  }
  /** Refuses a model the thread's harness cannot run now. Synchronous, so admission timing is the same for both harnesses. */
  usable(snapshot: Snapshot) {
    const selected = this.external.resolveHarness(snapshot);
    switch (selected.kind) {
      case 'pi': return this.model(snapshot.model);
      case 'external': return selected.harness.refuse(snapshot.model.model_id);
      case 'unknown': return unsupportedHarness();
    }
  }
  model(choice: ModelChoice) {
    if (!this.models.getModel(choice.provider, choice.model_id) || !this.authenticated.has(choice.provider)) {
      fail('model_unavailable', 'Exact model is missing or has no configured authentication. Sign in to its provider in Settings.');
    }
  }
  snapshot(id: string) { const snapshot = this.sessions.get(id)?.snapshot ?? this.runnerSessions.get(id)?.snapshot ?? this.store.get(id); snapshot.records_revision = this.records.revision(id); snapshot.image_input = this.imageInput(snapshot); return snapshot; }
  private imageInput(snapshot: Snapshot): 'yes' | 'no' | 'unknown' {
    const selected = this.external.resolveHarness(snapshot);
    switch (selected.kind) {
      case 'unknown': return 'unknown';
      case 'external': return selected.id === 'codex' ? selected.harness.imageInput(snapshot.model.model_id) : 'unknown';
      case 'pi': {
        const model = this.models.getModel(snapshot.model.provider, snapshot.model.model_id);
        return model ? model.input.includes('image') ? 'yes' : 'no' : 'unknown';
      }
    }
  }
  private imageData(thread: string, request: string): ImageData[] {
    return this.store.images.data(thread, this.store.images.forRequest(thread, request));
  }
  async handle(input: unknown, expectedCheckout?: FileIdentity, folderOnly = false): Promise<unknown> {
    const op = input && typeof input === 'object' ? (input as { op?: unknown }).op : undefined;
    if (op === 'host_info' || op === 'drain_for_update' || op === 'cancel_drain') {
      if (Array.isArray(input) || Object.keys(input as object).some(key => key !== 'op')) fail('invalid_request', 'Unknown operation or field.');
      if (op === 'host_info') {
        const { release, build_id } = hostComponent();
        return { schema: 1, release, build_id, protocol_min: PROTOCOL_VERSIONS[0], protocol_max: PROTOCOL_VERSIONS[PROTOCOL_VERSIONS.length - 1], capabilities: ['drain_v1', 'checkout_identity_v1', 'project_fingerprint_v1', 'guarded_discard_v1', 'build_cache_v1', 'thread_pins_v1', 'thread_agents_v1'], storage_schema: 1 };
      }
      if (op === 'drain_for_update') {
        this.draining = true;
        const activeIds = new Set(this.store.db.prepare("SELECT id FROM threads WHERE json_extract(snapshot,'$.status') IN ('running','awaiting_approval')").all().map(row => String(row.id)));
        for (const id of this.runnerSessions.keys()) activeIds.add(id);
        return { draining: true, active_runs: activeIds.size };
      }
      this.draining = false; this.wakeQueue(); return { draining: false };
    }
    if (op === 'create_worktree_thread' || op === 'create_admitted_thread' || op === 'submit_checkout' || op === 'create_thread' && !expectedCheckout || op === 'submit' || op === 'undo_turn') this.admitWork();
    if (this.automations?.handles(input)) return this.automations.handle(input, request => this.handle(request));
    if (this.graph?.handles(input)) return this.graph.handle(input, request => this.handle(request));
    if (this.naming.handles(input)) return this.naming.handle(input);
    if (this.providers?.handles(input)) return this.providers.handle(input);
    if (handlesCleanup(input)) return this.checkoutCleanup(input);
    if (this.turnReview.handles(input)) return this.turnReview.handle(input);
    if (this.gitReads.handles(input)) return this.gitReads.handle(input);
    if (this.devices.handles(input)) return this.devices.handle(input);
    if (this.folders.handles(input)) return this.folders.handle(input);
    if (this.workspace.handles(input)) return this.workspace.handle(input);
    if (this.linear.handles(input)) return this.linear.handle(input);
    if (this.worktrees.handles(input)) return this.worktrees.handle(input);
    if (this.buildCaches.handles(input)) return this.buildCaches.handle(input);
    if ((this.graph || this.automations) && (op === 'admission_status' || op === 'create_admitted_thread')) {
      const { poll, ...request } = input as Record<string, unknown>;
      if (poll === true) return this.admissions.handle(request, true);
    }
    if (handlesAdmission(input)) return this.admissions.handle(input);
    if (queueOperation(input)) return this.checkoutQueue(input);
    const stored = op === 'stored_thread' && (this.graph || this.automations);
    const request = validate(stored ? { ...input as object, op: 'watch' } : input);
    if (stored && request.include_agents !== undefined) fail('invalid_request', 'Unknown operation or field.');
    const protocol = op === 'pin_thread' ? 7 : version(request);
    const result = stored ? { thread: this.snapshot(String(request.thread_id)) } : await this.dispatch(request, protocol, expectedCheckout, folderOnly);
    // Every snapshot leaves through the negotiated wire shape.
    if (result && typeof result === 'object' && 'thread' in result) {
      const snapshot = result.thread as Snapshot;
      const current = { ...snapshot, image_input: this.imageInput(snapshot), records_revision: this.records.revision(snapshot.id) };
      const pins = op === 'pin_thread' || request.include_pins === true;
      return { ...result, thread: op === 'watch' && request.include_agents === true
        ? this.agents.snapshot(current, protocol, pins) : view(current, protocol, pins) };
    }
    return result;
  }

  private summaries(threads: Summary[], protocol: Protocol, request: ReturnType<typeof validate>) {
    const include = request.include_agents === true;
    return (include ? this.agents.summaries(threads) : threads)
      .map(summary => summaryView(summary, protocol, request.include_pins === true, include));
  }
  private async dispatch(request: ReturnType<typeof validate>, protocol: Protocol, expectedCheckout?: FileIdentity, folderOnly = false): Promise<unknown> {
    switch (request.op) {
      case 'status': return { protocol_version: protocol, default_model: this.store.defaultModel(), models: this.catalog(protocol) };
      case 'set_default_model': {
        const choice = { provider: String(request.provider), model_id: String(request.model_id) };
        this.model(choice); this.store.setDefault(choice); return { default_model: choice };
      }
      case 'list_threads': {
        if (protocol < 3) {
          const root = await checkout(String(request.checkout));
          await verifyExpectedIdentity(root, request.identity);
          return { threads: this.store.list(root) };
        }
        const root = request.checkout === undefined ? undefined : await checkout(String(request.checkout));
        if (root) await verifyExpectedIdentity(root, request.identity);
        const page = this.store.summaries({ checkout: root, limit: Number(request.limit ?? 100), cursor: request.cursor as string | undefined, archived: request.archived === true, pinnedOnly: request.pinned_only === true });
        return { ...page, threads: this.summaries(page.threads, protocol, request) };
      }
      // The host repeats this read after each summary change and sends what differs.
      case 'watch_threads': {
        const threads = this.store.summaries({ limit: 200, archived: request.archived === true, watchPins: request.include_pins === true }).threads;
        return { threads: this.summaries(threads, protocol, request) };
      }
      case 'create_thread': {
        const { root, vcs } = await projectKind(String(request.checkout));
        if (folderOnly && vcs !== 'folder')
          fail('permission_denied', 'The automation folder became a Git checkout. Choose the project instead.');
        if (expectedCheckout) await checkRoot(root, expectedCheckout);
        await verifyExpectedIdentity(root, request.identity);
        const choice = { provider: String(request.provider), model_id: String(request.model_id) };
        const requested = request.thinking as ThinkingLevel | undefined;
        const harness = (request.harness ?? 'pi') as HarnessId;
        // Appended only when given, so a retried request from an older client matches its record.
        const mode = request.mode as string | undefined;
        const input = [root, choice.provider, choice.model_id, ...(requested === undefined ? [] : [requested]), ...(harness === 'pi' ? [] : [harness]), ...(mode === undefined ? [] : [`mode:${mode}`])];
        const duplicate = this.store.duplicate('create', String(request.request_id), input);
        if (duplicate !== undefined) return duplicate;
        // A provider names its harness, so a model can never run in another one.
        if (harness !== providerHarness(choice.provider)) fail('invalid_request', 'Choose a model from the harness that runs the thread.');
        const levels = harness === 'pi' ? (this.model(choice), undefined) : await this.levels(harness, choice.model_id);
        const snapshot: Snapshot = { id: randomUUID(), checkout: root, model: choice, status: 'idle', messages: [], live_text: '', tools: [], pending_approval: null, error: null, truncated: false };
        if (mode !== undefined) this.checkMode(harness, mode);
        if (harness !== 'pi') snapshot.harness = { id: harness, version: null, mode: mode ?? this.externalHarness(harness).defaultMode(), reported: null };
        // A starting level is a preference, not a demand: use the nearest one the model has.
        if (requested !== undefined) {
          snapshot.thinking_level = levels ? nearest(levels, requested) : clampThinkingLevel(this.models.getModel(choice.provider, choice.model_id)!, requested);
        }
        const result = { thread: snapshot };
        const identity = await rootIdentity(root);
        await verifyExpectedIdentity(root, request.identity);
        // Admission captured the directory before model discovery could yield.
        if (expectedCheckout && (identity.dev !== expectedCheckout.dev || identity.ino !== expectedCheckout.ino)) fail('permission_denied', 'Checkout identity changed. Refresh before starting a thread.');
        if (folderOnly && (await projectKind(root)).vcs !== 'folder')
          fail('permission_denied', 'The automation folder became a Git checkout. Choose the project instead.');
        if (!expectedCheckout) this.admitWork();
        this.store.admit('create', String(request.request_id), input, result, snapshot, identity, [], vcs);
        this.changed('#');
        return result;
      }
      case 'harnesses': return this.harnesses(undefined, protocol);
      case 'start_harness_sign_in': {
        if (request.harness !== 'codex' && request.harness !== 'claude') fail('invalid_request', 'Only Codex and Claude Code support this sign-in.');
        if (!this.providers) fail('unavailable', 'Sign-in is unavailable.');
        const harness = request.harness;
        const probe = await (harness === 'codex' ? this.codex.probe() : this.claude.probe());
        if (!probe.install.path || probe.install.state !== 'ready') fail('model_unavailable', probe.install.message);
        return { sign_in: await this.providers.signIns.start(`harness:${harness}`, undefined, harnessLogin(harness, probe.install.path, probe.env), async () => {
          if (harness === 'codex') this.codex.invalidate(); else this.claude.forget();
          this.changed('#');
        }, 900_000) };
      }
      case 'install_harness': {
        if (request.harness !== 'codex' && request.harness !== 'claude') fail('invalid_request', 'Only Codex and Claude Code can be installed.');
        await installTool(request.harness, { directory: join(this.directory, 'tools') });
        if (request.harness === 'claude') await this.claude.setUp();
        // Like the other harness operations, the reply is the whole list, this harness checked again.
        return this.harnesses(request.harness, protocol);
      }
      case 'set_harness_path': {
        if (request.harness === 'pi') fail('invalid_request', 'Pi runs inside the host, not from a chosen path.');
        this.externalHarness(request.harness as 'codex' | 'claude').setPath(request.path as string | undefined);
        return this.harnesses(request.harness as HarnessId, protocol);
      }
      case 'set_harness_mode': {
        if (request.harness === 'pi') fail('invalid_request', "Pi threads use Plait's approval mode, not a harness mode.");
        this.externalHarness(request.harness as 'codex' | 'claude').setDefaultMode(String(request.mode));
        return this.harnesses(undefined, protocol);
      }
      // The only operation that reaches the network for a harness: it downloads the pinned Agent SDK.
      case 'set_up_harness': {
        if (request.harness !== 'claude') fail('invalid_request', 'Only Claude Code threads need setting up.');
        await this.claude.setUp();
        return this.harnesses('claude', protocol);
      }
      case 'image_put': {
        const id = String(request.thread_id); this.snapshot(id);
        return this.store.images.put(id, String(request.image_id), Number(request.offset), Number(request.total), String(request.data));
      }
      case 'image_read': {
        const id = String(request.thread_id); this.snapshot(id);
        return this.store.images.read(id, String(request.image_id), Number(request.offset));
      }
      case 'watch': {
        const id = String(request.thread_id);
        // An opened Codex thread must use the catalog, even before Settings loads it.
        if (this.snapshot(id).harness?.id === 'codex') await this.codex.entry();
        return { thread: this.snapshot(id) };
      }
      case 'submit':
        await verifyExpectedIdentity(this.snapshot(String(request.thread_id)).checkout, request.identity);
        return this.submit(String(request.thread_id), String(request.request_id), String(request.text),
        request.approval === 'auto' ? 'auto' : 'ask', request.when_busy as QueueMode | undefined, request.images as string[] | undefined);
      case 'stop': {
        const id = String(request.thread_id);
        const snapshot = this.snapshot(id);
        const session = this.sessions.get(id);
        const runnerSession = this.runnerSessions.get(id);
        session?.sink?.flush();
        snapshot.status = 'stopped'; snapshot.pending_approval = null;
        session?.authorization.revoke();
        // Stop also discards everything waiting behind the run.
        if (this.store.cancel(id)) snapshot.queued = [];
        const runId = session?.runId ?? runnerSession?.runId;
        if (runId) this.notify(id, this.store.saveRunEvent(runId, 0, snapshot));
        else this.save(snapshot);
        this.changed('#'); this.drainCheckout(snapshot.checkout);
        if (runnerSession) runnerSession.stop();
        if (session) void session.root?.abort(context).catch(() => {});
        return { thread: snapshot };
      }
      case 'approve': {
        const id = String(request.thread_id);
        const runnerSession = this.runnerSessions.get(id);
        if (runnerSession) {
          await runnerSession.approve(String(request.approval_id), request.allow === true);
          return { thread: runnerSession.snapshot };
        }
        const session = this.sessions.get(id);
        if (!session) fail('not_found', 'Approval is stale, stopped, or already answered.');
        if (session.executor) session.executor.command({ type: 'approve', id: String(request.approval_id), allow: request.allow === true });
        else session.approvals.answer(String(request.approval_id), request.allow === true);
        return { thread: session.snapshot };
      }
      case 'command_policy': case 'set_command_policy': return commandPolicyOperation(this.store, request);
      case 'agent_resources': case 'set_mcp_server': return this.agentResources(request);
      case 'rename_thread': {
        const snapshot = this.snapshot(String(request.thread_id));
        const title = customTitle(String(request.title));
        if (!title) fail('invalid_request', 'title must contain visible text.');
        snapshot.title = title; snapshot.renamed = true;
        this.save(snapshot);
        return { thread: snapshot };
      }
      case 'pin_thread': {
        const snapshot = this.snapshot(String(request.thread_id));
        const pinned = request.pinned === true;
        if (pinned && snapshot.archived) fail('conflict', 'Unarchive the thread before pinning it.');
        this.notify(snapshot.id, this.store.save(snapshot, 0, pinned));
        return { thread: snapshot };
      }
      case 'archive_thread': {
        const snapshot = this.snapshot(String(request.thread_id));
        snapshot.archived = request.archived === true;
        this.save(snapshot);
        // Active runs keep their cache until the run ends; idle ones are removed in the background.
        if (snapshot.archived) this.buildCaches.scheduleRemove(snapshot.id);
        return { thread: snapshot };
      }
      case 'configure_thread': return { thread: await this.configure(String(request.thread_id), request) };
      case 'cancel_queued': return { thread: await this.cancelQueued(String(request.thread_id), String(request.request_id)) };
      case 'changed_files': {
        // Files this thread's tools wrote, as recorded for provenance: a list, not a diff.
        const id = String(request.thread_id); this.snapshot(id);
        return { files: protocol >= 5 ? this.records.changedPaths(id) : this.store.changedPaths(id) };
      }
      case 'turn_records': {
        const id = String(request.thread_id); this.snapshot(id);
        return this.records.page(id, request.before as string | undefined, request.limit as number | undefined, protocol);
      }
      case 'undo_turn': {
        const snapshot = this.snapshot(String(request.thread_id));
        if (threadKind(this.store, snapshot.id) === 'folder') fail('unsupported', 'Undo needs a Git repository; this folder is not one.');
        return this.records.undo(snapshot, String(request.record_id), String(request.request_id), request.leave_changed === true, this.active.has(snapshot.checkout));
      }
      case 'thread_agents': {
        const id = String(request.thread_id); this.store.get(id);
        return this.agents.page(id, request.run === 'latest', Number(request.limit ?? 50), request.before as string | undefined);
      }
      case 'thread_agent': {
        const id = String(request.thread_id); this.store.get(id);
        return this.agents.detail(id, String(request.agent_id));
      }
      case 'history': {
        const id = String(request.thread_id); this.snapshot(id);
        return this.read(id, source => historyPage(source, request.before as string | undefined, Number(request.limit ?? 100),
          request.include_agents === true ? calls => this.agents.forCalls(id, calls) : undefined,
          item => {
            if (item.type === 'tool' && item.name.startsWith('mcp__')) item.name = this.store.setting(nameKey(id, item.name)) ?? item.name;
            if (protocol < 6 && item.type === 'message') delete item.images;
          }));
      }
      case 'history_text': {
        const id = String(request.thread_id); this.snapshot(id);
        return this.read(id, source => historyText(source, String(request.ref), Number(request.offset)));
      }
      default: fail('invalid_request', 'Unknown operation.');
    }
  }
  /** Changes apply from the next run, so a busy thread refuses them. */
  private async configure(id: string, request: ReturnType<typeof validate>) {
    const snapshot = this.snapshot(id);
    if (this.external.resolveHarness(snapshot).kind === 'unknown') unsupportedHarness();
    if (request.mode !== undefined) {
      this.checkMode(snapshot.harness?.id, request.mode);
      // A mode alone may change while a run goes on: Codex takes it from the next turn, Claude Code
      // at once. What the harness reported was for the old mode, so it is cleared until it reports again.
      if (request.provider === undefined && request.thinking === undefined) {
        snapshot.harness = { ...snapshot.harness!, mode: String(request.mode), reported: null };
        this.save(snapshot);
        void this.sessions.get(id)?.external?.setMode?.(String(request.mode));
        return snapshot;
      }
    }
    if (this.sessions.has(id) || this.runnerSessions.has(id)) fail('busy', 'Stop the run or wait for it before changing the model or thinking level.');
    if (request.mode !== undefined) snapshot.harness = { ...snapshot.harness!, mode: String(request.mode), reported: null };
    const choice = request.provider === undefined ? snapshot.model : { provider: String(request.provider), model_id: String(request.model_id) };
    const harness = snapshot.harness?.id ?? 'pi';
    // A thread stays in its harness.
    if (harness !== providerHarness(choice.provider)) fail('invalid_request', 'Choose a model from the harness that runs the thread.');
    if (harness !== 'pi') {
      const levels = await this.levels(harness, choice.model_id);
      const requested = request.thinking as ThinkingLevel | undefined;
      if (requested !== undefined && !levels.includes(requested)) fail('invalid_request', `This model does not support thinking level ${requested}.`);
      snapshot.model = choice; snapshot.thinking_level = requested ?? nearest(levels, snapshot.thinking_level ?? 'off');
      this.save(snapshot);
      return snapshot;
    }
    this.model(choice);
    const model = this.models.getModel(choice.provider, choice.model_id)!;
    const requested = request.thinking as ThinkingLevel | undefined;
    if (requested !== undefined && !getSupportedThinkingLevels(model).includes(requested)) fail('invalid_request', `This model does not support thinking level ${requested}.`);
    // A level the new model lacks moves to its nearest supported one.
    const level = requested ?? clampThinkingLevel(model, snapshot.thinking_level ?? 'off');
    snapshot.model = choice; snapshot.thinking_level = level;
    this.save(snapshot);
    return snapshot;
  }
  private async cancelQueued(id: string, requestId: string) {
    const snapshot = this.snapshot(id);
    const session = this.sessions.get(id);
    const missing = () => fail('not_found', 'Queued message already started or was cancelled.');
    if (this.graph?.ownsSubmission(id, requestId)) {
      const waiter = this.store.waiters.get(id, requestId);
      if (!waiter || !['waiting', 'held'].includes(waiter.state) || !this.store.cancel(id, requestId)) missing();
      this.notify(id, true);
      this.drainCheckout(snapshot.checkout);
      return snapshot;
    }
    if (!this.store.queue(id).some(input => input.request_id === requestId)) missing();
    const steered = session?.steered.get(requestId);
    // A steering input the run already took is part of the conversation and cannot be withdrawn.
    if (steered && await steered.abort(context).catch(() => 'aborted') === 'already_placed') {
      await this.syncInputs(session!).catch(() => {});
      missing();
    }
    session?.steered.delete(requestId);
    if (!this.store.cancel(id, requestId)) missing();
    snapshot.queued = this.store.queue(id).map(queuedView);
    if (session) session.inputs = this.store.inputs(id);
    this.save(snapshot);
    return snapshot;
  }
  /** Reads a thread's complete conversation without the ability to run anything in it. */
  private read<T>(id: string, work: (source: HistorySource) => Promise<T>): Promise<T> {
    const entries = (root: Conversation) => async (query: Query, limit: number) => {
      const items: EntryRecord[] = []; let cursor: Cursor | undefined;
      do {
        const page = await root.entries(query as unknown as Omit<EntryQuery, 'conversationId'>, limit - items.length, cursor, context);
        items.push(...page.items); cursor = page.next;
      } while (cursor && items.length < limit);
      return items;
    };
    return this.gate(id, async () => {
      const session = this.sessions.get(id);
      const base = {
        pending: (anchor: number, rowid: number, limit: number) => this.store.pendingBefore(id, anchor, rowid, limit),
        placed: (low: number, high: number) => this.store.placed(id, low, high),
        typed: (entry: number) => this.store.placed(id, entry, entry).get(entry)?.text,
        journal: (rowid: number) => this.store.journal(id, rowid),
        journalHasImages: (rowid: number) => this.store.journalHasImages(id, rowid), active: !!(session || this.runnerSessions.has(id)),
      };
      if (session?.root) return work({ ...base, entries: entries(session.root) });
      // A Codex thread's translated transcript is its own store, read the same way.
      const stored = (codex: ExternalEntries) => async (query: Query, limit: number) => codex.entries(query, limit) as unknown as EntryRecord[];
      if (session?.external?.entries) return work({ ...base, entries: stored(session.external.entries) });
      const selected = this.external.resolveHarness(this.snapshot(id));
      switch (selected.kind) {
        case 'external':
        case 'unknown': {
          if (!/^[a-z][a-z0-9-]{0,31}$/.test(selected.id)) return work(base);
          const storedPath = transcriptPath(this.directory, id, selected.id);
          if (!existsSync(storedPath)) return work(base);
          const file = new ExternalEntries(storedPath, { readOnly: true });
          try { return await work({ ...base, entries: stored(file) }); } finally { file.close(); }
        }
        case 'pi': break;
      }
      const path = join(this.directory, `${id}.sqlite`);
      if (!existsSync(path)) return work(base);
      if (this.runnerSessions.has(id)) {
        // Detached Pi runner holds the WAL writer; query entries strictly read-only without migrations or checkpoints.
        const db = new DatabaseSync(path, { readOnly: true, timeout: 5000 });
        try {
          const table = db.prepare("SELECT 1 FROM sqlite_master WHERE type='table' AND name='entries'").get();
          if (!table) return await work(base);
          const rootId = Number(ROOT_CONVERSATION_ID);
          const readOnlyEntries = async (query: Query, limit: number): Promise<EntryRecord[]> => {
            const clauses = ['conversation_id = ?'];
            const params: number[] = [rootId];
            if (query.minEntryId !== undefined) { clauses.push('id >= ?'); params.push(query.minEntryId); }
            if (query.maxEntryId !== undefined) { clauses.push('id <= ?'); params.push(query.maxEntryId); }
            const dir = query.order === 'ascending' ? 'ASC' : 'DESC';
            params.push(limit);
            const rows = db.prepare(`SELECT record FROM entries WHERE ${clauses.join(' AND ')} ORDER BY id ${dir} LIMIT ?`).all(...params);
            return rows.map(row => JSON.parse(String(row.record)) as EntryRecord);
          };
          return await work({ ...base, entries: readOnlyEntries });
        } finally { db.close(); }
      }
      // A read-only harness recovers nothing and can never schedule a task, a tool, or a model request.
      const harness = await Harness.open(await SqliteStorage.open(await openNodeSqliteDatabase(path)), { models: createModels(), registry: createRegistry(), readOnly: true }, context);
      try {
        const root = await harness.conversation(ROOT_CONVERSATION_ID, context);
        return await work(root ? { ...base, entries: entries(root) } : base);
      } finally { await harness.close(context); }
    });
  }
  registry(state: ToolState) { return registry(state); }
  /** Settings reads and switch replies share discovery and the same metadata-only report. */
  async agentResources(request: Request) {
    const root = await checkout(String(request.checkout));
    const identity = await rootIdentity(root);
    await verifyExpectedIdentity(root, request.identity);
    const trusted = commandPolicy(this.store, root, identity) === 'trusted';
    const found = await this.resources(root, trusted, true);
    if (request.op === 'set_mcp_server') {
      const server = found.mcpServers?.find(server => server.name === request.name);
      if (!server) fail('not_found', 'This MCP server is no longer configured. Refresh the list.');
      if (!server.can_enable) fail('permission_denied', 'Fix the MCP configuration or enable MCP in Pi settings first.');
      const entry = found.mcpEntries?.get(server.name);
      if (!entry) fail('not_found', 'This MCP server is no longer configured. Refresh the list.');
      if (request.enabled === true && (entry.project || request.definition !== undefined) && request.definition !== server.definition) {
        fail('permission_denied', 'The MCP definition must be reviewed again. Refresh, read its configuration file, and turn it on.');
      }
      setMcpEnabled(this.store, root, identity, entry, request.enabled === true);
    }
    const servers = mcpPolicy(this.store, root, identity, found.mcpServers ?? [], found.mcpEntries ?? new Map()).map(server => {
      const entry = found.mcpEntries?.get(server.name);
      const seen = this.mcpObserved.get(JSON.stringify([root, identity.dev, identity.ino]))?.get(server.name);
      return entry && seen?.fingerprint === fingerprint(entry) ? { ...server, ...seen.observation } : server;
    });
    for (const server of servers) if (server.state && server.problem) found.problems.push({ path: server.source, message: `${server.name}: ${server.problem}` });
    return report(root, trusted, found, servers);
  }

  /** The person's Pi setup; a test runtime overrides it to stay independent of the machine. */
  resources(checkout: string, trusted: boolean, describe = false) { return discover(checkout, trusted, { protect: [this.directory], describe }); }
  async syncInputs(session: Session, all = false) {
    for (const input of session.inputs) {
      const steered = session.steered.has(input.request_id);
      if (input.entry !== null || (!all && !steered && input.request_id !== session.requestId)) continue;
      // A queued follow-up is not in the conversation store. A steering input is, under its own key.
      if (input.queued && (input.queued.mode !== 'steer' || !(all || steered))) continue;
      const key = input.queued ? steerKey(input.request_id) : input.request_id;
      const record = await session.harness!.commit(tx => tx.submissionByRequest(session.root!.id, key), context);
      if (record?.type === 'input' && record.entry !== undefined) {
        input.entry = Number(record.entry);
        this.store.place(session.snapshot.id, input.request_id, input.entry);
        if (input.queued) { delete input.queued; session.snapshot.queued = this.store.queue(session.snapshot.id).map(queuedView); }
      }
    }
  }
  open(session: Session, executor: TurnExecutor, input: PiTurnInput): Promise<void> {
    return this.gate(session.snapshot.id, async () => {
      if (session.harness) return;
      const snapshot = session.snapshot;
      // A provider reload swaps the registry; this run keeps the one it started with.
      const opened = await executor.open(input, { models: this.models, state: session, retry: this.retry, registry: state => this.registry(state) });
      session.harness = opened.harness; session.root = opened.root;
      await this.syncInputs(session, true);
      session.watch = await executor.watch(session.root, session.sink!, async () => {
        await this.syncInputs(session); return session.inputs;
      }, () => this.models.getModel(snapshot.model.provider, snapshot.model.model_id)?.contextWindow ?? null);
    });
  }
  async submit(id: string, requestId: string, text: string, mode: ApprovalMode = 'ask', whenBusy?: QueueMode, images: string[] = []) {
    const snapshot = this.snapshot(id);
    const firstMessage = !snapshot.title && !snapshot.messages.length && !snapshot.renamed;
    const selected = this.external.resolveHarness(snapshot);
    if (selected.kind === 'unknown') unsupportedHarness();
    if (whenBusy === 'steer' && selected.kind === 'external' && !selected.harness.supportsSteer) {
      fail('invalid_request', 'This harness cannot take a message while it runs. Queue it instead.');
    }
    const duplicate = this.store.duplicate(id, requestId, images.length ? { text, images } : text);
    if (duplicate !== undefined) return duplicate;
    this.usable(snapshot);
    this.store.images.refs(id, images);
    if (images.length) {
      if (snapshot.harness?.id === 'codex') await this.codex.model(snapshot.model.model_id);
      if (this.imageInput(snapshot) === 'no') fail('model_unavailable', 'This model cannot take images. Remove the images or choose another model.');
    }
    const result = { thread_id: id, request_id: requestId, accepted: true };
    const session = this.sessions.get(id);
    const runnerSession = this.runnerSessions.get(id);
    if (whenBusy && (session || runnerSession || this.store.queue(id).length)) {
      // An idle thread with a held queue resumes it now, which needs the checkout as any run does.
      if (!session && !runnerSession && this.active.has(snapshot.checkout)) fail('busy', 'This checkout already has an active run.');
      if (this.store.queue(id).length >= QUEUE_LIMIT) fail('busy', `This thread already has ${QUEUE_LIMIT} queued messages.`);
      this.admitWork();
      const steerRunId = whenBusy === 'steer' ? (session?.runId ?? runnerSession?.runId) : undefined;
      this.notify(id, this.store.enqueue(requestId, text, result, { mode: whenBusy, approval: mode, steerRunId }, snapshot, images));
      if (firstMessage) this.naming.accepted(id, requestId, text);
      this.changed('#');
      if (runnerSession) {
        if (whenBusy === 'steer') runnerSession.steer(requestId, text, this.store.images.refs(id, images));
      } else if (!session) { this.store.waiters.resumeThread(id); this.drainCheckout(snapshot.checkout); }
      else { session.inputs = this.store.inputs(id); await this.steer(session); }
      return result;
    }
    if (this.store.waiters.line(snapshot.checkout).some(waiter => waiter.state === 'waiting' || waiter.kind === 'checkout')) fail('busy', 'This checkout has waiting messages. Choose Wait to join its queue.');
    await this.start(snapshot, requestId, text, mode, () => this.store.admit(id, requestId, text, result, snapshot, undefined, images));
    if (firstMessage) this.naming.accepted(id, requestId, text);
    this.store.waiters.resumeThread(id);
    return result;
  }
  /** Narrow test-only hook: never reachable without both detached-runner and test-turn env flags. */
  private detachedTestPayload(snapshot: Snapshot, text: string): Record<string, unknown> | undefined {
    if (process.env.PLAIT_DETACHED_RUNNERS !== '1' || process.env.PLAIT_RUNNER_TEST_TURNS !== '1') return undefined;
    if (this.external.resolveHarness(snapshot).kind !== 'pi') return undefined;
    if (!text.startsWith('__plait_runner_test__:')) return undefined;
    const raw = text.slice('__plait_runner_test__:'.length);
    const parsed = raw ? JSON.parse(raw) : {};
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return undefined;
    return { ...(parsed as Record<string, unknown>), kind: 'test' };
  }
  private async leasedKind(snapshot: Snapshot, lease: CheckoutLease): Promise<ProjectVcs> {
    const current = await checkRoot(snapshot.checkout, this.store.rootIdentity(snapshot.id));
    if (current.dev !== lease.identity.dev || current.ino !== lease.identity.ino) {
      fail('permission_denied', 'Checkout changed while taking its lease.');
    }
    if (threadKind(this.store, snapshot.id) === 'git') {
      await gitCheckout(snapshot.checkout);
      return 'git';
    }
    const project = await projectKind(snapshot.checkout);
    if (project.root !== snapshot.checkout) fail('invalid_request', 'Checkout must be an accessible Git working tree.');
    return project.vcs;
  }
  /** Admits one detached runner: reserves checkout, hands off lease, and commits acceptance. */
  private async startDetached(
    snapshot: Snapshot,
    requestId: string,
    mode: ApprovalMode,
    accept: () => boolean,
    payload: Record<string, unknown> | ((root: FileIdentity, vcs: ProjectVcs) => Record<string, unknown>),
  ): Promise<void> {
    const id = snapshot.id;
    if (this.active.has(snapshot.checkout)) fail('busy', 'This checkout already has an active run.');
    this.capacity.admit(this.active.size);
    this.active.set(snapshot.checkout, id);
    this.capacity.phases.set(id, 'preparing');
    let accepted = false;
    let lease: CheckoutLease | undefined;
    let cleanupToken: string | undefined;
    let runnerSession: RunnerSession | undefined;
    try {
      await this.store.refreshRootIdentity(id, snapshot.checkout);
      await this.worktrees.builds.yieldToRun(snapshot.checkout);
      await this.admissions.probing(snapshot.checkout);
      if (this.records.busy(snapshot.checkout)) await this.records.settled(snapshot.checkout);
      lease = await acquireCheckout(snapshot.checkout, 'writer');
      const vcs = await this.leasedKind(snapshot, lease);
      const resolvedPayload = typeof payload === 'function' ? payload(lease.identity, vcs) : { ...payload, vcs };
      cleanupToken = randomUUID();
      await cleanupHelper('begin', snapshot.checkout, cleanupToken, RESTART_REASON, lease);
      this.admitWork();
      // Short ids keep the runner socket path inside macOS's 104-byte Unix socket limit.
      const runId = randomBytes(6).toString('hex');
      runnerSession = this.createRunnerSession(runId, id, requestId, snapshot);
      this.runnerSessions.set(id, runnerSession);
      snapshot.status = 'running'; snapshot.error = null; snapshot.live_text = ''; snapshot.pending_approval = null;
      snapshot.live_reasoning = ''; snapshot.retry = null;
      snapshot.approval_mode = mode;
      let summaryChanged = false;
      await runnerSession.supervisor.launch({
        runId, threadId: id, requestId, lease, payload: resolvedPayload, cleanupToken,
        // Commit durable acceptance and run creation in ONE transaction before `start`.
        beforeStart: () => {
          summaryChanged = this.store.transaction(() => {
            const changed = accept();
            if (vcs === 'git') promoteThreadToGit(this.store, id);
            this.store.createRun(runId, id, requestId, String(resolvedPayload.kind ?? 'test'));
            return changed;
          });
        },
      });
      // Lease was handed off and closed by supervisor.launch; clear local ref so finally does not touch it.
      lease = undefined;
      this.notify(id, summaryChanged);
      accepted = true;
    } finally {
      if (!accepted) {
        runnerSession?.detach();
        if (runnerSession && this.runnerSessions.get(id) === runnerSession) this.runnerSessions.delete(id);
        try {
          if (cleanupToken && lease) await cleanupHelper('finish', snapshot.checkout, cleanupToken, undefined, lease).catch(() => {});
        } finally {
          try { await lease?.close(); } finally { this.active.delete(snapshot.checkout); this.capacity.phases.delete(id); }
        }
      }
    }
  }
  runUsesEndpoint(id: string): boolean {
    for (const session of this.sessions.values()) if (session.executor && session.snapshot.model.provider === id) return true;
    for (const { snapshot } of this.runnerSessions.values()) if (snapshot.model.provider === id) return true;
    return false;
  }

  private start(snapshot: Snapshot, requestId: string, text: string, mode: ApprovalMode, accept: () => boolean) {
    const admit = () => this.admitRun(snapshot, requestId, text, mode, accept);
    if (!this.providers || this.external.resolveHarness(snapshot).kind !== 'pi') return admit();
    // Cover admission until the session map takes over, including detached runner startup.
    return this.providers.usingEndpoint(snapshot.model.provider, () => {
      this.model(snapshot.model);
      return admit();
    });
  }

  /** Admits one run: reserves the checkout, creates its own authorization, then commits acceptance. */
  private async admitRun(snapshot: Snapshot, requestId: string, text: string, mode: ApprovalMode, accept: () => boolean) {
    const selected = this.external.resolveHarness(snapshot);
    if (selected.kind === 'unknown') unsupportedHarness();
    const testPayload = this.detachedTestPayload(snapshot, text);
    if (testPayload) return this.startDetached(snapshot, requestId, mode, accept, testPayload);
    if (process.env.PLAIT_DETACHED_RUNNERS === '1' && selected.kind === 'pi') {
      // Detached runners resolve keys from the host environment only. Refuse, before the run is
      // accepted, one whose credential here depends on the login shell, so it never runs with another.
      const problem = await this.providers?.detachedRunProblem(snapshot.model.provider);
      if (problem) fail('model_unavailable', problem);
      const startedBy = this.store.requestOrigin(snapshot.id, requestId);
      const machine = this.workspace.identity().name;
      const release = hostRelease();
      const socket = this.socket;
      return this.startDetached(snapshot, requestId, mode, accept, (root, vcs) => {
        const policy = commandPolicy(this.store, snapshot.checkout, root);
        return {
          kind: 'pi',
          thread_id: snapshot.id,
          request_id: requestId,
          text,
          checkout: snapshot.checkout,
          vcs,
          model: { provider: snapshot.model.provider, modelId: snapshot.model.model_id },
          thinking_level: snapshot.thinking_level ?? null,
          max_turns: this.maxTurns,
          retry: this.retry,
          approval_mode: mode === 'auto' ? 'auto' : 'manual',
          ...(policy ? { command_policy: policy } : {}),
          root_identity: root,
          started_by: startedBy,
          machine,
          release,
          socket,
        };
      });
    }
    const id = snapshot.id;
    if (this.active.has(snapshot.checkout)) fail('busy', 'This checkout already has an active run.');
    this.capacity.admit(this.active.size);
    // Reserve before async baseline reads so two admissions cannot race.
    this.active.set(snapshot.checkout, id);
    this.capacity.phases.set(id, 'preparing');
    let accepted = false;
    let lease: CheckoutLease | undefined;
    let authorization: RunAuthorization | undefined;
    let admitted: Session | undefined;
    try {
      await this.store.refreshRootIdentity(id, snapshot.checkout);
      // Recovery owns this host's lease until its record finishes. Accept now;
      // the detached run waits for it instead of blocking the request deadline.
      // A placement probe briefly holds the lease; wait for it rather than collide.
      await this.worktrees.builds.yieldToRun(snapshot.checkout);
      await this.admissions.probing(snapshot.checkout);
      if (!this.records.busy(snapshot.checkout)) lease = await acquireCheckout(snapshot.checkout, 'writer');
      const vcs = lease ? await this.leasedKind(snapshot, lease) : undefined;
      const save = () => this.save(snapshot);
      let sink: TurnSink | undefined;
      const approvals = new InteractiveApproval(snapshot, save);
      const executor = this.external.resolveHarness(snapshot).kind === 'pi' ? new TurnExecutor() : undefined;
      // The mode belongs to this admission only; the next submission chooses again.
      authorization = new RunAuthorization(mode === 'auto' ? automaticApproval : (executor ?? approvals));
      const runId = randomUUID();
      const finish = () => this.notify(id, this.store.saveRunEvent(runId, 0, snapshot, { state: 'finished', finished: true }));
      const session: Session = {
        runId, finish, snapshot, vcs, baseline: [], protected: [], rootIdentity: this.store.rootIdentity(id), buildCache: this.buildCaches.forThread(id), owned: new Map(), inputs: [], requestId,
        authorization, approvals, mcpApproval: executor ?? approvals, lease, save, outputs: this.store.outputs, record: image => this.store.record(id, image), steered: new Map(),
      };
      if (executor) {
        sink = this.createTurnSink(snapshot, () => this.capacity.phases.set(snapshot.id, 'running'), finish);
        session.sink = sink; session.executor = executor; executor.connect(sink);
      }
      admitted = session;
      await this.beginCleanup(session);
      // Read once here: the run keeps this policy, and a later change waits for the next run.
      session.commandPolicy = commandPolicy(this.store, snapshot.checkout, session.rootIdentity);
      session.forget = path => this.store.forget(id, path);
      this.admitWork();
      this.sessions.set(id, session);
      snapshot.status = 'running'; snapshot.error = null; snapshot.live_text = ''; snapshot.pending_approval = null;
      snapshot.live_reasoning = ''; snapshot.retry = null;
      snapshot.approval_mode = mode;
      this.notify(id, this.store.transaction(() => {
        const changed = accept();
        if (vcs === 'git') promoteThreadToGit(this.store, id);
        this.store.createRun(session.runId, id, requestId, selected.kind === 'external' ? selected.id : selected.kind);
        return changed;
      }));
      session.inputs = this.store.inputs(id); session.requestId = requestId;
      accepted = true;
      session.finished = this.run(session, requestId, text);
    } finally {
      if (!accepted) {
        authorization?.revoke();
        try {
          if (admitted?.cleanupToken && lease) await cleanupHelper('finish', snapshot.checkout, admitted.cleanupToken, undefined, lease);
        } finally {
          if (authorization) this.sessions.delete(id);
          try { await lease?.close(); } finally { this.active.delete(snapshot.checkout); this.capacity.phases.delete(id); }
        }
      }
    }
  }
  private *pendingSteers(session: Session) {
    for (const input of session.inputs) {
      if (steersRun(input, session.runId) && !session.steered.has(input.request_id)) yield input;
    }
  }
  /** Offers queued steering inputs to the run that is active now, under that run's authorization. */
  private async steer(session: Session) {
    const selected = this.external.resolveHarness(session.snapshot);
    switch (selected.kind) {
      case 'unknown': return unsupportedHarness();
      case 'external': return selected.id === 'codex' ? this.steerCodex(session) : this.steerClaude(session);
      case 'pi': break;
    }
    if (!session.started || !session.root || session.authorization.signal.aborted) return;
    for (const input of this.pendingSteers(session)) {
      try {
        session.steered.set(input.request_id, await session.root.submit(
          { type: 'input', requestId: steerKey(input.request_id), content: await this.piInput(session, input.request_id, input.text), whenBusy: 'steer', whenIdle: 'reject' }, context));
      } catch { /* The run is ending. The input stays queued and starts a run of its own. */ }
    }
  }
  /** Codex takes a steering message into the running turn at once, so it cannot be withdrawn afterwards. */
  private async steerCodex(session: Session) {
    const run = session.external?.harness === 'codex' ? session.external.run : undefined;
    if (!session.started || !run) return;
    for (const input of this.pendingSteers(session)) {
      // Marked first, so a second submit during the request does not send it twice.
      session.steered.set(input.request_id, JOINED);
      if (!await run.steer(input.request_id, input.text, this.imageData(session.snapshot.id, input.request_id))) session.steered.delete(input.request_id);
    }
  }
  /** Claude Code takes a steering message at its next step, or as the next turn; either way it cannot be withdrawn. */
  private steerClaude(session: Session) {
    const run = session.external?.harness === 'claude' ? session.external.run : undefined;
    if (!session.started || !run) return;
    for (const input of this.pendingSteers(session)) {
      if (run.steer(input.request_id, input.text, this.imageData(session.snapshot.id, input.request_id))) session.steered.set(input.request_id, JOINED);
    }
  }
  private async checkoutQueue(input: unknown): Promise<unknown> {
    const request = queueRequest(input);
    if (request.op === 'checkout_queue_info') return { schema: 1, checkout_queue_v1: true, limit: CHECKOUT_QUEUE_LIMIT, payload_bytes: CHECKOUT_QUEUE_BYTES };
    if (request.op === 'list_threads_queue' || request.op === 'watch_threads_queue') {
      const page = await this.dispatch(validate({ ...request, op: request.op.replace('_queue',''), protocol_version: 6 }), 6) as { threads: import('./protocol.ts').Summary[] };
      return { ...page, threads: this.store.waiters.summaries(page.threads) };
    }
    const id = String(request.thread_id); const snapshot = this.snapshot(id);
    if (request.op === 'submit_checkout') return this.gate(`queue:${id}`, async () => {
      await verifyExpectedIdentity(this.snapshot(id).checkout, request.identity);
      if (this.external.resolveHarness(this.snapshot(id)).kind === 'unknown') unsupportedHarness();
      const images = request.images ?? []; const approval = request.approval ?? 'ask';
      const previous = this.store.waiters.get(id,request.request_id);
      if (previous && (previous.kind !== 'checkout' || previous.approval !== approval)) fail('conflict','Request ID was already used with different queue permissions.');
      const duplicate = this.store.duplicate(id,request.request_id,images.length ? { text: request.text, images } : request.text);
      if (duplicate !== undefined) {
        if (!previous || previous.kind !== 'checkout') fail('conflict','Request ID already belongs to another submission.');
        return duplicate;
      }
      let current = this.snapshot(id);
      this.usable(current);
      await this.store.refreshRootIdentity(id, current.checkout);
      if (this.graph || this.automations) current = this.snapshot(id);
      let startedBy: RunStarter = { kind: 'message' };
      if (request.expect) {
        const actual: Record<string, unknown> = {
          command_policy: commandPolicy(this.store, current.checkout, this.store.rootIdentity(id)),
          harness: current.harness?.id ?? 'pi', mode: current.harness?.mode ?? null,
          provider: current.model.provider, model_id: current.model.model_id,
          thinking: current.thinking_level ?? 'off', approval: current.approval_mode ?? 'ask'
        };
        const { claim, ...settings } = request.expect;
        if (claim) {
          if (!this.automations) fail('conflict', 'Automation service is unavailable.');
          const name = this.automations.checkSubmission(id, claim, approval);
          startedBy = { kind: 'automation', name };
        }
        for (const [key, expected] of Object.entries(settings)) {
          if (actual[key] !== expected) fail('queue_settings_changed', `Checkout setting ${key} changed before submission.`);
        }
      }
      const refs = this.store.images.refs(id,images);
      if (refs.length && this.imageInput(current) === 'no') fail('model_unavailable','This model cannot take images.');
      const result = { thread_id: id, request_id: request.request_id, accepted: true };
      this.admitWork();
      const firstMessage = !current.title && !current.messages.length && !current.renamed;
      this.notify(id,this.store.enqueue(request.request_id,request.text,result,{mode:'follow_up',approval},current,images,true,startedBy));
      if (firstMessage) this.naming.accepted(id, request.request_id, request.text);
      this.changed('#'); this.drainCheckout(current.checkout); return result;
    });
    if (request.op === 'resume_checkout_queue') {
      this.store.waiters.resume(snapshot.checkout); this.changed('#'); this.drainCheckout(snapshot.checkout);
    }
    if (request.op === 'cancel_checkout_wait') {
      const waiter = this.store.waiters.get(id,request.request_id);
      if (!waiter || waiter.kind !== 'checkout') fail('not_found','Checkout waiter not found.');
      if (waiter.state === 'started') {
        // Never stop a later run in the same thread with an old cancellation.
        if (this.sessions.get(id)?.requestId === request.request_id || this.runnerSessions.get(id)?.requestId === request.request_id) await this.dispatch(validate({op:'stop',thread_id:id}),1);
      } else if (waiter.state === 'waiting' || waiter.state === 'held') {
        this.store.cancel(id,request.request_id); this.notify(id, true); this.drainCheckout(snapshot.checkout);
      }
    }
    const line = this.store.waiters.line(snapshot.checkout);
    return { schema: 1, thread_id: id, checkout: snapshot.checkout, waiters: this.store.waiters.receipts(id,request.request_id).map(waiter => {
      return { request_id: waiter.request_id, state: waiter.state, position: line.findIndex(item => item.order === waiter.order) + 1, error: waiter.error };
    }) };
  }
  /** Run completions wake all independent checkouts. Only external lock contention needs a timer. */
  private drainCheckout(root: string) {
    if (this.closing || this.draining || this.active.has(root) || this.queueDrains.has(root)) return;
    const work = this.drainLine(root).finally(() => this.queueDrains.delete(root));
    this.queueDrains.set(root,work); void work.catch(() => {});
  }
  private async drainLine(root: string) {
    while (!this.closing && !this.draining && !this.active.has(root)) {
      const next = this.store.waiters.line(root).find(waiter => waiter.kind === 'checkout' || waiter.state === 'waiting');
      if (!next || next.state === 'held') return;
      const snapshot = this.store.get(next.thread_id);
      try {
        if (this.external.resolveHarness(snapshot).kind === 'unknown') unsupportedHarness();
        await checkRoot(root,next.identity);
        if (next.kind === 'checkout' && (queueSettings(snapshot) !== next.settings || commandPolicy(this.store,root,next.identity) !== next.policy)) fail('queue_settings_changed','The model, permissions or project policy changed while this message waited. Send it again with the intended settings.');
        this.usable(snapshot);
        if (snapshot.harness?.id && snapshot.harness.id !== 'pi') {
          await this.levels(snapshot.harness.id,snapshot.model.model_id);
          if (snapshot.harness.mode) this.checkMode(snapshot.harness.id,snapshot.harness.mode);
        }
        const input = this.store.waitingInput(next.thread_id,next.request_id);
        if (input.images?.length && this.imageInput(snapshot) === 'no') fail('model_unavailable','The queued images are not supported by this model.');
        await this.start(snapshot,next.request_id,input.text,next.approval,() => {
          // The cancellation may have arrived while admission awaited a lease or harness.
          this.admitWork();
          const current = this.store.waiters.get(next.thread_id,next.request_id);
          if (this.closing || current?.state !== 'waiting') fail('cancelled','This queued message is no longer ready to start.');
          const latest = this.store.get(next.thread_id);
          if (next.kind === 'checkout' && (queueSettings(latest) !== next.settings || commandPolicy(this.store,root,next.identity) !== next.policy)) fail('queue_settings_changed','Queued settings changed during admission. Send again with the intended settings.');
          // A rename, generated name or archive saved during admission's awaits must survive the dequeue save.
          snapshot.title = latest.title; snapshot.renamed = latest.renamed; snapshot.archived = latest.archived;
          return this.store.dequeue(input,snapshot);
        });
        this.changed('#'); return;
      } catch (error) {
        // A host stop is not the waiter's failure: it stays pending, and startup holds it for Resume.
        if (this.closing) return;
        const reason = resourceFailure(error) ?? failure(error);
        if (reason.code === 'busy' || reason.code === 'resource_exhausted' && this.capacity.maximum !== undefined && this.active.size >= this.capacity.maximum) { this.wakeQueue(); return; }
        if (reason.code === 'cleanup_uncertain') {
          // The whole checkout is blocked, not this message: failing each head would empty the line.
          this.store.waiters.holdCheckout(root); snapshot.status = 'error'; snapshot.error = reason; this.save(snapshot);
          this.changed('#'); return;
        }
        if (next.kind === 'checkout') {
          this.store.waiters.set(next.thread_id,next.request_id,'failed',reason);
          this.store.cancel(next.thread_id,next.request_id);
          if (this.store.waiters.get(next.thread_id,next.request_id)?.state === 'failed') {
            snapshot.status = 'error'; snapshot.error = reason; this.save(snapshot);
          }
        } else {
          this.store.waiters.hold(next.thread_id); snapshot.status = 'error'; snapshot.error = reason; this.save(snapshot);
        }
        this.changed('#');
      }
    }
  }
  private wakeQueue() {
    if (this.queueWake || this.closing) return;
    this.queueWake = setTimeout(() => {
      this.queueWake = undefined;
      for (const root of this.store.waiters.roots()) this.drainCheckout(root);
    },1000);
    this.queueWake.unref();
  }
  /** The run's own input, or a continuation when a crash hid that an earlier run already took it as steering. */
  private async piInput(session: Session, requestId: string, text: string) {
    const expanded = await expandInput(text, session);
    const images = this.imageData(session.snapshot.id, requestId);
    return images.length ? [...(expanded ? [{ type: 'text' as const, text: expanded }] : []), ...images.map(image => ({ type: 'image' as const, mimeType: image.ref.media_type, data: image.data }))] : expanded;
  }
  private async draft(session: Session, requestId: string, text: string): Promise<SubmissionDraft> {
    const earlier = await session.harness!.commit(tx => tx.submissionByRequest(session.root!.id, steerKey(requestId)), context);
    if (earlier?.type !== 'input' || earlier.entry === undefined) return { type: 'input', requestId, content: await this.piInput(session, requestId, text) };
    this.store.place(session.snapshot.id, requestId, Number(earlier.entry));
    session.inputs = this.store.inputs(session.snapshot.id);
    return { type: 'continue' };
  }
  private async release(session: Session) {
    if (session.external) {
      session.external.close();
      session.external = undefined;
      return;
    }
    await session.watch?.stop();
    // A steering input the run never took must not wait in the conversation store: it starts its own run later.
    if (session.harness && session.root && session.steered.size) {
      await this.syncInputs(session).catch(() => {});
      for (const submission of session.steered.values()) await submission.abort(context).catch(() => {});
    }
    await session.harness?.close(context);
    session.root = undefined;
  }
  createTurnSink(snapshot: Snapshot, phase: () => void, finish: () => void): TurnSink {
    return new InProcessSink(snapshot, this.store, head => this.save(snapshot, head), phase, finish);
  }
  /** The facts a run states about itself, from the harness it actually runs. */
  private async runFacts(session: Session, selected: ReturnType<ExternalHarnesses['resolveHarness']>, startedBy: RunStarter): Promise<RunContextFacts> {
    const snapshot = session.snapshot;
    const release = hostRelease();
    const machine = this.workspace.identity().name;
    if (selected.kind === 'pi') {
      const commandPolicy = session.commandPolicy ?? 'sandboxed';
      let path: string | undefined;
      if (commandPolicy === 'trusted') {
        // Starting the login shell is running a command, which must wait for
        // the run's first approved one. Use its PATH only if already loaded;
        // otherwise the block leaves out the plait line.
        const loaded = session.loginEnvironment?.catch(() => undefined);
        path = loaded ? (await Promise.race([loaded, Promise.resolve(undefined)]))?.env.PATH : undefined;
      } else {
        path = await sandboxRunPath(snapshot.checkout).catch(() => undefined);
      }
      return {
        threadId: snapshot.id, machine, release, startedBy,
        harness: { id: 'pi', approval: snapshot.approval_mode === 'auto' ? 'auto' : 'ask', commandPolicy },
        plaitOnPath: await onPath('plait', path, snapshot.checkout),
      };
    }
    if (selected.kind !== 'external') {
      return {
        threadId: snapshot.id, machine, release, startedBy,
        harness: { id: 'claude', modeId: '', mode: '', modeDetail: '' },
        plaitOnPath: false,
      };
    }
    const modeId = snapshot.harness?.mode ?? (selected.id === 'codex' ? this.codex.defaultMode() : this.claude.defaultMode());
    const modes = selected.id === 'codex' ? CODEX_MODES : CLAUDE_MODES;
    const mode = modes.find(candidate => candidate.id === modeId);
    return {
      threadId: snapshot.id, machine, release, startedBy,
      harness: {
        id: selected.id,
        modeId,
        mode: mode?.label ?? modeId,
        modeDetail: mode?.detail ?? '',
      },
      // The external run methods check the environment their harness uses.
      plaitOnPath: false,
    };
  }
  async run(session: Session, requestId: string, text: string): Promise<void> {
    const snapshot = session.snapshot;
    let interruption: Snapshot['error'] = null;
    let record: string | undefined;
    try {
      if (this.external.resolveHarness(snapshot).kind === 'unknown') unsupportedHarness();
      if (!session.lease) {
        await this.records.settled(snapshot.checkout);
        await checkRoot(snapshot.checkout, session.rootIdentity);
        await this.worktrees.builds.yieldToRun(snapshot.checkout);
        const lease = await acquireCheckout(snapshot.checkout, 'writer');
        session.lease = lease;
        session.vcs = await this.leasedKind(snapshot, lease);
        if (session.vcs === 'git') promoteThreadToGit(this.store, snapshot.id);
      }
      await this.beginCleanup(session);
      const vcs = session.vcs;
      if (!vcs) fail('internal', 'Run has no verified checkout kind.');
      // Before any harness starts: a run the host cannot record does not run.
      if (vcs === 'git') {
        const capture = () => this.capacity.prepare(session.rootIdentity.dev, snapshot.id, session.authorization.signal,
          () => this.records.before(snapshot.id, requestId, snapshot.checkout, session.lease));
        record = session.sink ? await session.sink.emit({ type: 'record_before', capacity: this.capacity, records: this.records, dev: session.rootIdentity.dev, requestId, signal: session.authorization.signal, lease: session.lease }) : await capture();
      }
      if (session.authorization.signal.aborted) return;
      const selected = this.external.resolveHarness(snapshot);
      if (selected.kind === 'unknown') return unsupportedHarness();
      const startedBy = this.store.origin(session.runId);
      const facts = await this.runFacts(session, selected, startedBy);
      if (selected.kind === 'external') {
        const socket = this.socket;
        interruption = (selected.id === 'codex'
          ? await this.runCodex(session, requestId, text, facts, { socket, release: facts.release })
          : await this.runClaude(session, requestId, text, facts, {
            socket, release: facts.release, threadId: snapshot.id, startedBy: startedBy.kind,
          })) ?? null;
        return;
      }
      const header = await runHeader(snapshot.checkout, vcs, facts);
      const executor = session.executor!;
      // The registry is built from the session itself.
      session.automationDrafts = this.automations?.offersDrafts(snapshot.id) ?? false;
      const runEnvironment: RunEnvironmentSpec = {
        socket: this.socket, release: facts.release, threadId: snapshot.id, startedBy: startedBy.kind,
      };
      session.runEnvironment = runEnvironment;
      const input: PiTurnInput = { sessionFile: join(this.directory, `${snapshot.id}.sqlite`), checkout: snapshot.checkout,
        model: { provider: snapshot.model.provider, modelId: snapshot.model.model_id }, maxTurns: this.maxTurns,
        vcs, priorOwned: this.store.owned(snapshot.id), directory: this.directory, threadId: snapshot.id,
        baseline: session.baseline, protected: session.protected, rootIdentity: session.rootIdentity, commandPolicy: session.commandPolicy,
        trusted: session.commandPolicy === 'trusted', header, runEnvironment,
        automationDrafts: session.automationDrafts,
        mcpSettings: Object.fromEntries(this.store.db.prepare("SELECT key, value FROM settings WHERE key LIKE 'mcp_server:%'").all().map(row => [String(row.key), String(row.value)])) };
      await executor.prepare(input, session);
      const observed = new Map<string, { fingerprint: string; observation: Observation }>();
      const resources = await executor.resources(input, session, {
        observe: (entry, observation) => {
          this.mcpObserved.set(JSON.stringify([snapshot.checkout, session.rootIdentity.dev, session.rootIdentity.ino]), observed);
          observed.set(entry.name, { fingerprint: fingerprint(entry), observation });
        },
        remember: (name, label) => {
          const key = nameKey(snapshot.id, name);
          if (this.store.setting(key) === null) this.store.setSetting(key, label);
          for (const tool of snapshot.tools) if (tool.name === name) tool.name = label;
        },
      }, (checkout, trusted) => this.resources(checkout, trusted));
      session.templates = resources.templates;
      await this.open(session, executor, input);
      // The thread's current model, thinking level, and turn limit apply from this run.
      await executor.run({ root: session.root!, instructions: resources.instructions,
        model: { provider: snapshot.model.provider, modelId: snapshot.model.model_id },
        thinkingLevel: snapshot.thinking_level ?? null, maxTurns: this.maxTurns,
        signal: session.authorization.signal }, session.sink!, {
        activate: () => session.authorization.activate(),
        draft: () => this.draft(session, requestId, text),
        started: () => { session.started = true; },
        steer: () => this.steer(session),
      });
    } catch (error) {
      if (snapshot.status !== 'stopped' && snapshot.status !== 'interrupted') {
        snapshot.error = resourceFailure(error) ?? failure(error);
      }
    } finally {
      session.authorization.revoke();
      await session.mcp?.close().catch(() => session.lease?.cleanup?.track(NEVER, 'The MCP connection did not confirm cleanup.'));
      session.sink?.flush();
      snapshot.pending_approval = null; snapshot.live_text = ''; snapshot.live_reasoning = ''; snapshot.retry = null;
      await this.gate(snapshot.id, () => this.release(session)).catch(() => session.lease?.cleanup?.track(NEVER, 'The harness did not confirm cleanup.'));
      // After every outcome, with the harness gone and the checkout still this run's.
      await this.finishCleanup(session, record).catch(() => { snapshot.error = { code: 'cleanup_uncertain', message: 'Stop unconfirmed. The host could not save cleanup confirmation. New runs and Git changes remain blocked.' }; });
      await session.lease?.close(); session.lease = undefined;
      this.active.delete(snapshot.checkout);
      this.capacity.phases.delete(snapshot.id);
      if (interruption && snapshot.status !== 'stopped' && snapshot.status !== 'interrupted') {
        snapshot.status = 'interrupted';
        snapshot.error ??= interruption;
      }
      if (snapshot.status === 'interrupted') {
        for (const tool of snapshot.tools) if (tool.status === 'running') tool.status = 'interrupted';
      }
      // Idle means a following submit can acquire the checkout immediately.
      if (snapshot.status !== 'stopped' && snapshot.status !== 'interrupted') snapshot.status = snapshot.error ? 'error' : 'idle';
      if (session.sink) session.sink.emit({ type: 'finished' });
      else session.finish();
      this.sessions.delete(snapshot.id);
      if (snapshot.archived) this.buildCaches.scheduleRemove(snapshot.id);
      else if (this.buildCaches.consumeUsed(snapshot.id)) this.buildCaches.scheduleEnforceCap(snapshot.id);
      if (snapshot.status === 'error' || snapshot.status === 'interrupted') this.store.waiters.hold(snapshot.id);
      this.changed('#');
      for (const root of this.store.waiters.roots()) this.drainCheckout(root);
      const selected = this.external.resolveHarness(snapshot);
      if (session.vcs === 'git') switch (selected.kind) {
        case 'unknown': break;
        case 'external': if (!snapshot.error) this.worktrees.builds.scheduleSeed(snapshot.checkout, ''); break;
        case 'pi': if (!snapshot.error) this.worktrees.builds.scheduleSeed(snapshot.checkout, session.commandPolicy === 'sandboxed' ? snapshot.id : ''); break;
      }
    }
  }
  /** A Codex thread's run: one Codex turn, under Codex's own sandbox and Plait's approvals. */
  private async runCodex(session: Session, requestId: string, text: string, facts: RunContextFacts, shared: { socket: string; release: string }) {
    const snapshot = session.snapshot;
    const id = snapshot.id;
    // Shown on edit approvals only; Codex does not honor Plait's guard on these files.
    const dirty = await approvalDirtyPaths(snapshot.checkout, threadKind(this.store, snapshot.id));
    const lease = await this.codex.acquire(shared);
    let instructions: string;
    try {
      instructions = await runHeader(snapshot.checkout, session.vcs ?? 'git', {
        ...facts,
        plaitOnPath: await onPath('plait', lease.env.PATH, snapshot.checkout),
      });
    } catch (error) {
      // The session does not own the lease until the header succeeds.
      lease.release();
      throw error;
    }
    session.external = { harness: 'codex', supportsSteer: this.codex.supportsSteer, lease, close() { this.run?.close(); this.entries?.close(); this.lease?.release(); } };
    const model = lease.models.find(candidate => candidate.id === snapshot.model.model_id);
    if (!model) fail('model_unavailable', 'This Codex model is no longer offered by your Codex. Choose another.');
    const mode = snapshot.harness?.mode ?? this.codex.defaultMode();
    snapshot.harness = { ...snapshot.harness, id: 'codex', version: lease.install.version ?? null, mode };
    const entries = await this.gate(id, async () => new ExternalEntries(transcriptPath(this.directory, id, 'codex')));
    session.external.entries = entries;
    const placed = (requestId: string, entry: number) => {
      this.store.place(id, requestId, entry);
      session.inputs = this.store.inputs(id);
      snapshot.queued = this.store.queue(id).map(queuedView);
    };
    const run = new CodexRun({
      snapshot, mode, lease, entries, instructions, cleanup: session.lease?.cleanup,
      approvals: session.approvals, signal: session.authorization.signal, dirty,
      inputs: () => session.inputs, place: placed, persist: head => this.save(snapshot, head), publish: () => this.changed(id),
      changed: path => this.store.recordWrite(id, path),
    });
    session.external.run = run;
    this.save(snapshot);
    if (session.authorization.signal.aborted) return;
    session.authorization.activate();
    const turn = run.run(requestId, text, model.id, codexEffort(snapshot.thinking_level, model.efforts), this.imageData(id, requestId));
    session.started = true; this.capacity.phases.set(snapshot.id, 'running');
    await this.steer(session);
    return turn;
  }
  /** A Claude Code thread's run: one Claude Code process, in the thread's mode, with Plait's approvals. */
  private async runClaude(session: Session, requestId: string, text: string, facts: RunContextFacts, runEnvironment: RunEnvironmentSpec) {
    const snapshot = session.snapshot;
    const id = snapshot.id;
    // Shown on edit approvals only; Claude Code does not honor Plait's guard on these files.
    const dirty = await approvalDirtyPaths(snapshot.checkout, threadKind(this.store, snapshot.id));
    const launch = await this.claude.launch();
    const instructions = await runHeader(snapshot.checkout, session.vcs ?? 'git', {
      ...facts,
      plaitOnPath: await onPath('plait', launch.env.PATH, snapshot.checkout),
    });
    const mode = snapshot.harness?.mode ?? this.claude.defaultMode();
    snapshot.harness = { ...snapshot.harness, id: 'claude', version: launch.install.version ?? null, mode };
    const entries = await this.gate(id, async () => new ExternalEntries(transcriptPath(this.directory, id, 'claude')));
    session.external = { harness: 'claude', supportsSteer: this.claude.supportsSteer, entries, close() { this.run?.close(); this.entries?.close(); } };
    const agents = this.agents.record(id, `request-${requestId}`, summary => this.notify(id, summary));
    try {
      const run = new ClaudeRun({
        agentsChanged: changes => agents.update(changes),
        snapshot, mode, launch, instructions, cleanup: session.lease?.cleanup, model: snapshot.model.model_id, level: snapshot.thinking_level, entries,
        approvals: session.approvals, signal: session.authorization.signal, dirty,
        inputs: () => session.inputs,
        place: (request, entry) => {
          this.store.place(id, request, entry);
          session.inputs = this.store.inputs(id);
          snapshot.queued = this.store.queue(id).map(queuedView);
        },
        persist: head => this.save(snapshot, head), publish: () => this.changed(id),
        changed: path => this.store.recordWrite(id, path),
        initialized: init => this.claude.observe(launch, init),
        opened: () => void this.steer(session),
        runEnvironment,
      });
      session.external.run = run;
      session.external.setMode = mode => run.setMode(mode);
      this.save(snapshot);
      if (session.authorization.signal.aborted) return;
      session.authorization.activate();
      const turn = run.run(requestId, text, this.imageData(id, requestId));
      session.started = true; this.capacity.phases.set(snapshot.id, 'running');
      return await turn;
    } finally { this.agents.finish(id); }
  }
  async close() {
    if (this.automations) await this.automations.close();
    this.closing = true;
    if (this.graph) await this.graph.close();
    await this.naming.close();
    clearTimeout(this.queueWake);
    await Promise.allSettled(this.queueDrains.values());
    // Stop build-cache work before detaching runnerSessions so queued cleanup never sees a live runner as idle.
    await this.buildCaches.close();
    // Detached runners survive host shutdown: disconnect without stopping or interrupting.
    for (const runnerSession of this.runnerSessions.values()) runnerSession.detach();
    this.runnerSessions.clear();
    for (const session of this.sessions.values()) {
      if (this.active.has(session.snapshot.checkout)) {
        session.sink?.flush();
        session.snapshot.status = 'interrupted'; session.snapshot.pending_approval = null;
        session.snapshot.error = { code: 'interrupted', message: 'Host stopped. Inspect effects before a new submission.' };
        this.notify(session.snapshot.id, this.store.saveRunEvent(session.runId, 0, session.snapshot));
      }
      session.authorization.revoke();
    }
    for (const session of this.sessions.values()) {
      await session.harness?.close(context);
      await session.finished;
      await session.harness?.close(context);
    }
    await this.providers?.close();
    await this.codex.close();
    await this.admissions.close();
    await this.worktrees.close();
    await this.records.close();
    this.checkoutWatcher.close();
    this.store.close();
  }
  async reply(input: unknown) {
    try {
      return { ok: true, result: await this.handle(input) };
    } catch (error) { return { ok: false, error: failure(resourceError(error)) }; }
  }
}

/** The harness a model's provider belongs to: Codex and Claude Code each have one provider name. */
function providerHarness(provider: string): HarnessId {
  switch (provider) {
    case CODEX_PROVIDER: return 'codex';
    case CLAUDE_PROVIDER: return 'claude';
    default: return 'pi';
  }
}

function unsupportedHarness(): never {
  return fail('invalid_request', "This thread uses a harness this host does not support. Update Plait's host to continue it.");
}
