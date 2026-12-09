import { createHash } from 'node:crypto';
import { isDeepStrictEqual } from 'node:util';
import { existsSync, renameSync } from 'node:fs';
import { lstat, realpath } from 'node:fs/promises';
import { projectKind, rootIdentity } from '../safety.ts';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { validateAdmission, type Start, type Admission } from '../admission.ts';
import { fail, HostError, validate, type Snapshot } from '../protocol.ts';
import { defaultCatchUpMs, dueOccurrences, nextOccurrences, validateSchedule, type Schedule } from './schedule.ts';
import { importLegacy, importLegacyFolderChecks, legacyFile, schema, storeFile } from './schema.ts';

type Send = (request: Record<string, unknown>) => Promise<unknown>;
type Definition = Pick<Start, 'harness' | 'provider' | 'model_id' | 'mode' | 'thinking' | 'approval'> & {
  name: string; instructions: string; target: { kind: 'project' | 'worktree'; checkout: string } | { kind: 'directory'; path: string };
  command_policy: 'sandboxed' | 'trusted'; schedule: Schedule; catch_up_ms: number;
};
type Automation = { id: string; thread_id: string; definition: Definition; revision: number; state: string; pause_reason: string | null; cursor: number; missed_count: number };
const fields: Record<string, string[]> = {
  advance_automation_placement: ['id'], list_automations: [], automation_status: ['id'], get_automation: ['id'], create_automation: ['definition', 'request_id', 'caller'],
  update_automation: ['id', 'definition'], pause_automation: ['id'], resume_automation: ['id'],
  delete_automation: ['id'], run_automation_now: ['id', 'request_id', 'received_at_ms'],
};
const settle = 60_000;
const drift = 'Settings changed outside the automation';
function key(value: unknown) {
  if (typeof value !== 'string' || !/^[A-Za-z0-9_-]{1,128}$/.test(value)) fail('invalid_request', 'Invalid ID.');
  return value;
}
function placement(d: Definition, request_id: string): Start {
  const { target, harness, provider, model_id, approval, thinking, mode } = d;
  return {
    op: 'create_admitted_thread', request_id, checkout: target.kind === 'directory' ? target.path : target.checkout,
    placement: target.kind === 'directory' ? 'wait' : 'worktree', harness, provider, model_id, approval,
    ...(mode === undefined ? {} : { mode }), ...(thinking === undefined ? {} : { thinking })
  };
}
function definition(input: unknown): Definition {
  const d = input as Definition;
  const allowed = ['name', 'instructions', 'target', 'harness', 'provider', 'model_id', 'approval', 'thinking', 'mode', 'command_policy', 'schedule', 'catch_up_ms'];
  if (!d || typeof d !== 'object' || Object.keys(d).some(k => !allowed.includes(k)))
    fail('invalid_request', 'Unknown automation definition field.');
  if (typeof d.name !== 'string' || !d.name.trim() || !['project', 'directory', 'worktree'].includes(d.target?.kind)
    || !['trusted', 'sandboxed'].includes(d.command_policy)) fail('invalid_request', 'Invalid automation definition.');
  const targetPath = d.target.kind === 'directory' ? 'path' : 'checkout';
  if (Object.keys(d.target).some(k => k !== 'kind' && k !== targetPath))
    fail('invalid_request', 'Unknown target field.');
  if (d.harness !== 'pi' && d.mode === undefined) fail('invalid_request', 'Select a harness mode.');
  validateAdmission(placement(d, 'validate'));
  validate({ op: 'submit', thread_id: 'validate', request_id: 'validate', text: d.instructions });
  let schedule: Schedule;
  try { schedule = validateSchedule(d.schedule); } catch (error) { fail('invalid_request', String(error)); }
  const catch_up_ms = d.catch_up_ms ?? defaultCatchUpMs(schedule);
  if (!Number.isSafeInteger(catch_up_ms) || catch_up_ms < 0) fail('invalid_request', 'Invalid catch-up window.');
  return { ...d, schedule, catch_up_ms };
}
function decode(row: Record<string, unknown>) {
  return { ...row, definition: JSON.parse(String(row.definition)) } as Automation;
}
export class Automations {
  private db: DatabaseSync;
  private send: Send;
  private accepted: (thread: string, request: string) => boolean;
  private runs = new Map<string, Promise<unknown>>();
  // Which automation each started run belongs to.
  private starting = new Map<string, string>();
  private timer?: NodeJS.Timeout;
  private running = false;
  private ticking?: Promise<void>;
  private readyAt = 0;
  private steps = new Map<string, Promise<unknown>>();
  private localAdmission?: Send;
  private readonly probe: (checkout: string) => Promise<{ busy: boolean }>;
  constructor(directory: string, send: Send, accepted: Automations['accepted'] = () => false,
    probe: Automations['probe'] = checkout => send({ op: 'admission_info', checkout }) as Promise<{ busy: boolean }>,
    localAdmission?: Send) {
    this.localAdmission = localAdmission;
    this.probe = probe;
    this.send = send;
    this.accepted = accepted;
    this.db = new DatabaseSync(join(directory, storeFile));
    this.db.exec('PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL');
    this.db.exec(schema);
    this.adoptLegacy(join(directory, legacyFile));
  }
  /**
   * Import an earlier build's store once, then set it aside so an older build
   * after a rollback starts empty. A locked file is tried again at the next
   * start; a file that cannot be read is left where it is.
   */
  private adoptLegacy(path: string) {
    const outcome = this.db.prepare("SELECT value FROM automation_store WHERE key='legacy'").get()?.value;
    if (outcome === 'imported') return this.setAside(path);
    if (outcome !== undefined) return;
    if (!existsSync(path)) return this.markLegacy('none');
    this.db.exec('PRAGMA busy_timeout=5000');
    let attached = false;
    try {
      this.db.prepare('ATTACH DATABASE ? AS legacy').run(path);
      attached = true;
      this.transaction(() => {
        this.db.exec(importLegacy);
        if (this.db.prepare("SELECT 1 FROM legacy.sqlite_master WHERE name='automation_folder_checks'").get())
          this.db.exec(importLegacyFolderChecks);
        this.markLegacy('imported');
      });
    } catch (error) {
      console.error('Automation store import:', error);
      const code = (error as { errcode?: number }).errcode;
      // SQLITE_BUSY and SQLITE_LOCKED pass; anything else will not.
      if (code !== 5 && code !== 6) this.markLegacy('unreadable');
      return;
    } finally {
      if (attached) this.db.exec('DETACH DATABASE legacy');
    }
    this.setAside(path);
  }
  private markLegacy(outcome: string) {
    this.db.prepare("INSERT OR REPLACE INTO automation_store VALUES ('legacy', ?)").run(outcome);
  }
  /** Rename the imported file, also after a stop between the import and the rename. */
  private setAside(path: string) {
    // Once set aside, any automations.sqlite is an older build's own, made after a rollback.
    if (!existsSync(path) || existsSync(path + '.imported')) return;
    try { renameSync(path, path + '.imported'); } catch (error) { console.error('Automation store import:', error); }
  }
  /** A scheduled run cannot draft automations; any other thread may. */
  offersDrafts(thread: string) { return !this.db.prepare('SELECT 1 FROM automations WHERE thread_id=?').get(thread); }
  handles(input: unknown) { return Object.hasOwn(fields, (input as { op?: string } | null)?.op ?? ''); }
  private list() { return this.db.prepare('SELECT * FROM automations ORDER BY rowid').all().map(decode); }
  private get(id: string) {
    const row = this.db.prepare('SELECT * FROM automations WHERE id=?').get(id);
    if (!row) fail('not_found', 'Automation not found.');
    return decode(row);
  }
  private placements = new Map<string, Promise<void>>();
  private pending() {
    return this.db.prepare(`SELECT p.*, c.definition FROM automation_placements p
      JOIN automation_creations c USING(id) ORDER BY p.rowid`).all().map(row => ({
      id: String(row.id), definition: JSON.parse(String(row.definition)) as Definition,
      cursor: Number(row.cursor), submitted: Boolean(row.submitted),
      error: row.error === null ? null : String(row.error),
    }));
  }
  private progress(p: ReturnType<Automations['pending']>[number], fromHost = false) {
    if (this.localAdmission && !fromHost) {
      if (!p.error && !this.steps.has(p.id) && !this.placements.has(p.id)) {
        // The socket grants a background step. Its reply never waits for Git or a lease.
        const step = this.send({ op: 'advance_automation_placement', id: p.id })
          .catch(error => console.error('Automation placement step:', error))
          .finally(() => { this.steps.delete(p.id); });
        this.steps.set(p.id, step);
      }
      return this.placementStatus(p);
    }
    const request_id = 'automation-' + p.id;
    if (!p.error && !this.placements.has(p.id)) {
      const task = (async () => {
        try {
          const request = p.submitted ? { op: 'admission_status', request_id }
            : await this.preparePlacement(p.id, p.definition, request_id);
          const { admission } = await (this.localAdmission ?? this.send)(request) as { admission: Admission };
          if (admission.state === 'preparing') {
            this.db.prepare('UPDATE automation_placements SET submitted=1 WHERE id=?').run(p.id);
          } else if (admission.state === 'ready' && admission.thread_id) {
            this.transaction(() => {
              this.db.prepare("INSERT INTO automations(id,thread_id,definition,revision,state,cursor) VALUES (?,?,?,1,'active',?)")
                .run(p.id, admission.thread_id!, JSON.stringify(p.definition), p.cursor);
              this.db.prepare('DELETE FROM automation_placements WHERE id=?').run(p.id);
            });
          } else fail(admission.error?.code ?? 'busy', admission.error?.message ?? 'Placement failed.');
        } catch (error) {
          if (error instanceof HostError) this.db.prepare('UPDATE automation_placements SET error=? WHERE id=?').run(error.message, p.id);
          else console.error('Automation placement:', error);
        }
      })().finally(() => { this.placements.delete(p.id); this.arm(); });
      this.placements.set(p.id, task);
    }
    return this.placementStatus(p);
  }
  private placementStatus(p: ReturnType<Automations['pending']>[number]) {
    return { id: p.id, state: p.error ? 'failed' : 'preparing', admission_request_id: 'automation-' + p.id, cursor: p.cursor, error: p.error };
  }
  private async preparePlacement(id: string, definition: Definition, requestId: string) {
    const request = placement(definition, requestId);
    if (definition.target.kind === 'directory') {
      const target = await projectKind(request.checkout);
      if (target.vcs === 'git') {
        if (target.root !== request.checkout)
          fail('invalid_request', 'This folder is inside a Git project. Choose the project instead.');
        request.placement = 'worktree';
      } else this.db.prepare('INSERT OR IGNORE INTO automation_folder_checks VALUES (?)').run(id);
    }
    const folder = this.localAdmission && request.placement === 'wait';
    const identity = folder ? await rootIdentity(request.checkout) : undefined;
    await this.probe(request.checkout);
    if (this.db.prepare('SELECT 1 FROM automation_folder_checks WHERE id=?').get(id)
      && (await projectKind(request.checkout)).vcs !== 'folder')
      fail('permission_denied', 'The automation folder became a Git checkout. Choose the project instead.');
    if (identity) {
      const { placement: _, approval: _approval, ...create } = request;
      return { ...create, op: 'create_thread', protocol_version: 6, identity, priorAdmission: request };
    }
    return request;
  }
  private summary(a: Automation) {
    const { name, schedule, target } = a.definition;
    const last = this.db.prepare('SELECT due,outcome,detail FROM automation_occurrences WHERE automation_id=? ORDER BY due DESC,rowid DESC LIMIT 1').get(a.id);
    return { id: a.id, name, schedule, target_path: target.kind === 'directory' ? target.path : target.checkout,
      state: a.state, next_run: a.state === 'active' ? nextOccurrences(schedule, this.boundary(a), 1)[0] ?? null : null, last_result: last ?? null };
  }
  private create(d: Definition, id: string) {
    const saved = this.db.prepare('SELECT definition FROM automation_creations WHERE id=?').get(id);
    if (saved) {
      if (saved.definition === null) fail('not_found', 'This automation was deleted.');
      if (!isDeepStrictEqual(JSON.parse(String(saved.definition)), d)) fail('conflict', 'Creation request already used.');
    } else this.transaction(() => {
      this.db.prepare('INSERT INTO automation_creations VALUES (?,?)').run(id, JSON.stringify(d));
      this.db.prepare('INSERT INTO automation_placements(id,cursor) VALUES (?,?)').run(id, Date.now());
    });
    const pending = this.pending().find(p => p.id === id);
    return pending ? this.progress(pending) : this.summary(this.get(id));
  }
  private transaction<T>(work: () => T) {
    this.db.exec('BEGIN IMMEDIATE');
    try { const result = work(); this.db.exec('COMMIT'); return result; }
    catch (error) { this.db.exec('ROLLBACK'); throw error; }
  }
  private state(id: string, state: string, reason: string | null) {
    this.db.prepare('UPDATE automations SET state=?,pause_reason=?,revision=revision+1,cursor=CASE WHEN ? THEN ? ELSE cursor END WHERE id=?').run(state, reason, Number(state === 'active'), Date.now(), id);
    return this.get(id);
  }
  handle(input: unknown, send: Send = this.send) {
    const r = input as Record<string, unknown>;
    const dispatch = async () => {
      const allowed = fields[String(r.op)];
      if (!this.handles(r) || Object.keys(r).some(k => k !== 'op' && !allowed.includes(k)))
        fail('invalid_request', 'Unknown automation operation or field.');
      if (r.op === 'list_automations') return { automations: [...this.list().map(a => this.summary(a)), ...this.pending().map(p => {
        const { name, schedule, target } = p.definition;
        return { id: p.id, name, schedule, target_path: target.kind === 'directory' ? target.path : target.checkout,
          state: this.progress(p).state, next_run: null, last_result: null };
      })] };
      if (r.op === 'create_automation') {
        if (r.caller !== undefined) {
          const caller = key((r.caller as { thread_id?: unknown } | null)?.thread_id);
          if (this.db.prepare('SELECT 1 FROM automations WHERE thread_id=?').get(caller))
            fail('permission_denied', 'An automation thread cannot create automations.');
        }
        const d = definition(r.definition);
        // Admission compares canonical roots, so save the path the host resolves
        // (on macOS the temporary folder /var is a link to /private/var).
        // A path that cannot be resolved is left as given; the host refuses it at placement.
        if (d.target.kind === 'directory') d.target.path = await realpath(d.target.path).catch(() => (d.target as { path: string }).path);
        else d.target.checkout = await realpath(d.target.checkout).catch(() => (d.target as { checkout: string }).checkout);
        const request = key(r.request_id);
        const id = createHash('sha256').update(request).digest('hex');
        return { automation: this.create(d, id) };
      }
      const id = key(r.id);
      const pending = this.pending().find(p => p.id === id);
      if (r.op === 'advance_automation_placement') {
        if (pending) this.progress(pending, true);
        return {};
      }
      if (pending) {
        if (r.op === 'delete_automation' && pending.error) {
          this.transaction(() => {
            this.db.prepare('DELETE FROM automation_placements WHERE id=?').run(id);
            this.db.prepare('UPDATE automation_creations SET definition=NULL WHERE id=?').run(id);
          });
          return { deleted: true };
        }
        const status = this.progress(pending);
        if (r.op === 'automation_status') return { automation: status };
        if (r.op === 'get_automation') return { automation: { ...status, definition: pending.definition }, occurrences: [] };
        fail('conflict', pending.error ?? 'Automation is preparing.');
      }
      const a = this.get(id);
      switch (r.op) {
        case 'automation_status': return { automation: this.summary(a) };
        case 'get_automation': return { automation: a, occurrences: this.db.prepare('SELECT * FROM automation_occurrences WHERE automation_id=? ORDER BY due DESC').all(a.id) };
        case 'delete_automation':
          this.transaction(() => {
            this.db.prepare('DELETE FROM automations WHERE id=?').run(a.id);
            this.db.prepare('UPDATE automation_creations SET definition=NULL WHERE id=?').run(a.id);
          });
          return { deleted: true };
        case 'pause_automation': return { automation: this.summary(this.state(a.id, 'paused', a.pause_reason)) };
        case 'resume_automation': return { automation: this.summary(this.state(a.id, 'active', null)) };
        case 'update_automation': {
          const d = definition(r.definition);
          const old = a.definition;
          if (!isDeepStrictEqual(d.target, old.target) || d.harness !== old.harness)
            fail('conflict', 'An existing thread is bound to its checkout and harness.');
          if (d.mode !== old.mode || d.model_id !== old.model_id || d.provider !== old.provider || d.thinking !== old.thinking) {
            await send({
              op: 'configure_thread', protocol_version: 6, thread_id: a.thread_id, provider: d.provider, model_id: d.model_id,
              ...(d.mode === undefined ? {} : { mode: d.mode }), ...(d.thinking === undefined ? {} : { thinking: d.thinking })
            });
          }
          this.transaction(() => {
            this.db.prepare('UPDATE automations SET definition=?,cursor=?,revision=revision+1 WHERE id=?')
              .run(JSON.stringify(d), Date.now(), a.id);
          });
          return { automation: this.summary(this.get(a.id)) };
        }
        case 'run_automation_now': {
          const click = key(r.request_id);
          const received = typeof r.received_at_ms === 'number' && Number.isSafeInteger(r.received_at_ms) ? r.received_at_ms : Date.now();
          const claim = this.claimClick(a, click, received);
          if (!this.runs.has(claim.request_id)) this.reconcileAccepted(a, claim.request_id, claim.due, claim.revision);
          const receipt = this.receipt(id, claim.request_id);
          if (receipt) return { occurrence: receipt };
          if (claim.revision === a.revision)
            this.launch(a, claim.due, claim.request_id, Date.now()).catch(error => console.error('Automation run:', error));
          return { occurrence: { ...claim, outcome: 'pending' } };
        }
        default: fail('invalid_request', 'Unknown automation operation.');
      }
    };
    return dispatch().finally(() => {
      if (r.op !== 'list_automations' && r.op !== 'get_automation') this.arm();
    });
  }
  checkSubmission(thread: string, claim: { id: string; revision: number }, approval: string): string {
    const row = this.db.prepare(`SELECT a.definition FROM automation_claims c
      JOIN automations a ON a.id=c.automation_id AND a.revision=c.revision
      WHERE c.id=? AND c.revision=? AND a.thread_id=? AND NOT EXISTS
      (SELECT 1 FROM automation_occurrences WHERE automation_id=a.id AND request_id=c.id)`).get(claim.id, claim.revision, thread);
    if (!row || JSON.parse(String(row.definition)).approval !== approval)
      fail('conflict', 'Automation changed before submission.');
    return String((JSON.parse(String(row.definition)) as { name?: unknown }).name ?? '');
  }
  /**
   * Bind a Run now click to one claim, in one transaction, before anything is
   * submitted. A repeated click ID returns its original claim. A click joins a
   * scheduled run that is due or still unsettled, so Run now near the hour
   * runs once; otherwise it gets its own claim.
   */
  private claimClick(a: Automation, click: string, received: number) {
    return this.transaction(() => {
      // Claim what is due by now, so a click received just before the hour and
      // handled after it joins that hour's run instead of starting a second
      // one, and a retried click never revives an hour a newer one replaced.
      if (a.state === 'active') this.claimDue(a, Math.max(received, Date.now()));
      const saved = this.db.prepare(`SELECT c.id AS request_id,c.due,c.revision FROM automation_clicks k
        JOIN automation_claims c ON c.id=k.request_id WHERE k.automation_id=? AND k.click=?`).get(a.id, click);
      if (saved) return { request_id: String(saved.request_id), due: Number(saved.due), revision: Number(saved.revision) };
      if (received < a.cursor && a.revision > 1) fail('conflict', 'Automation changed after this click was received.');
      const open = this.db.prepare(`SELECT id AS request_id,due,revision FROM automation_claims c
        WHERE automation_id=? AND catch_up_ms IS NOT NULL AND revision=? AND due<=? AND ?-due<=catch_up_ms
          AND NOT EXISTS (SELECT 1 FROM automation_occurrences WHERE automation_id=c.automation_id AND request_id=c.id)
        ORDER BY due DESC LIMIT 1`).get(a.id, a.revision, Math.max(received, Date.now()), received);
      const claim = open
        ? { request_id: String(open.request_id), due: Number(open.due), revision: Number(open.revision) }
        : this.insertClaim(a, null, received, 'manual-' + createHash('sha256').update(a.id + '-' + click).digest('hex'));
      this.db.prepare('INSERT INTO automation_clicks VALUES (?,?,?)').run(a.id, click, claim.request_id);
      return claim;
    });
  }
  private receipt(automation: string, id: string) {
    return this.db.prepare('SELECT * FROM automation_occurrences WHERE automation_id=? AND request_id=?').get(automation, id);
  }
  /** The automation that owns a request in this thread, for requests saved before origins were columns. */
  originName(threadId: string, requestId: string): string | undefined {
    const row = this.db.prepare(`SELECT a.definition FROM automation_occurrences o
      JOIN automations a ON a.id=o.automation_id
      WHERE a.thread_id=? AND o.request_id=? ORDER BY o.due DESC LIMIT 1`).get(threadId, requestId) as { definition?: unknown } | undefined;
    if (typeof row?.definition !== 'string') return undefined;
    try {
      const definition = JSON.parse(row.definition) as { name?: unknown };
      return typeof definition.name === 'string' && definition.name.trim() ? definition.name : undefined;
    } catch { return undefined; }
  }
  private reconcileAccepted(a: Automation, id: string, due: number, revision: number) {
    if (!this.accepted(a.thread_id, id)) return false;
    // A lost reply can leave a pending claim for an already accepted submission.
    this.db.prepare("INSERT OR IGNORE INTO automation_occurrences VALUES (?,?,?,?,'queued',NULL)")
      .run(a.id, id, revision, due);
    return true;
  }
  private launch(a: Automation, due: number, id: string, now: number) {
    const active = this.runs.get(id);
    if (active) return active;
    const window = this.db.prepare('SELECT catch_up_ms AS ms FROM automation_claims WHERE id=?').get(id);
    const scheduled = window?.ms !== null && window?.ms !== undefined;
    if (scheduled && (now - due > Number(window.ms) || due < a.cursor)) return Promise.resolve(this.record(a, id, due, 'missed', null));
    // One run starts at a time per automation; a second would only queue behind it.
    if ([...this.starting.values()].includes(a.id))
      return Promise.resolve(this.record(a, id, due, 'skipped', 'Previous run still starting.'));
    const task = this.run(a, due, id).finally(() => { this.runs.delete(id); this.starting.delete(id); });
    this.runs.set(id, task);
    this.starting.set(id, a.id);
    return task;
  }
  private record(a: Automation, id: string, due: number, outcome: string, detail: string | null) {
    this.transaction(() => {
      this.db.prepare('INSERT OR IGNORE INTO automation_occurrences VALUES (?,?,?,?,?,?)').run(a.id, id, a.revision, due, outcome, detail);
      if (outcome === 'missed') this.db.prepare('UPDATE automations SET missed_count=missed_count+1 WHERE id=?').run(a.id);
    });
    return this.receipt(a.id, id);
  }
  private async run(a: Automation, due: number, request_id: string) {
    const d = a.definition;
    let outcome = 'queued', detail: string | null = null;
    let checkout: string | undefined;
    try {
      const { thread } = await this.send({ op: 'stored_thread', protocol_version: 6, thread_id: a.thread_id }) as { thread: Snapshot };
      checkout = thread.checkout;
      const { busy } = await this.probe(checkout).catch(async error => {
        if (error instanceof HostError && error.code === 'internal') {
          const missing = await lstat(thread.checkout).then(() => false, (cause: NodeJS.ErrnoException) => cause.code === 'ENOENT');
          if (missing) fail('checkout_missing', 'The automation checkout no longer exists.');
        }
        throw error;
      });
      if (busy || thread.status === 'running' || thread.status === 'awaiting_approval') {
        // A retry can find its own accepted message occupying the checkout.
        const { waiters } = await this.send({ op: 'checkout_queue', thread_id: a.thread_id }) as { waiters: { request_id: string }[] };
        if (!waiters.some(waiter => waiter.request_id === request_id)) {
          outcome = 'skipped'; detail = 'Checkout is busy.';
        }
      } else {
        const { policy } = await this.send({ op: 'command_policy', checkout }) as { policy: string };
        if ((thread.harness?.id ?? 'pi') !== d.harness || thread.model.provider !== d.provider || thread.model.model_id !== d.model_id
          || (thread.harness?.mode ?? null) !== (d.mode ?? null)
          || (d.thinking !== undefined && thread.thinking_level !== d.thinking) || policy !== d.command_policy) {
          detail = drift; outcome = 'paused';
        } else {
          await this.send({ op: 'submit_checkout', thread_id: a.thread_id, request_id, text: d.instructions, approval: d.approval,
            expect: { claim: { id: request_id, revision: a.revision }, command_policy: d.command_policy, harness: d.harness, mode: d.mode ?? null,
              provider: d.provider, model_id: d.model_id, ...(d.thinking === undefined ? {} : { thinking: d.thinking }) }
          });
        }
      }
    } catch (error) {
      // An unknown transport failure has no definitive receipt. Retry with the same submit ID.
      const missing = (error as NodeJS.ErrnoException)?.code === 'ENOENT' &&
        (error as NodeJS.ErrnoException).syscall === 'lstat' && (error as NodeJS.ErrnoException).path === checkout;
      if (!(error instanceof HostError) && !missing) throw error;
      detail = (error as Error).message;
      if (error instanceof HostError && error.code === 'busy') outcome = 'skipped';
      else if (error instanceof HostError && error.code === 'queue_settings_changed') { outcome = 'paused'; detail = drift; }
      else if (missing || error instanceof HostError && (error.code === 'checkout_missing' || error.code === 'permission_denied' && /checkout (?:root )?(?:identity )?changed/i.test(detail))) {
        outcome = 'paused'; detail = 'target missing';
      } else outcome = 'failed';
    }
    this.transaction(() => {
      const current = this.db.prepare('SELECT revision FROM automations WHERE id=?').get(a.id);
      if (!current || this.receipt(a.id, request_id)) return;
      if (outcome === 'paused' && current.revision === a.revision) this.state(a.id, 'paused', detail);
      this.db.prepare('INSERT INTO automation_occurrences VALUES (?,?,?,?,?,?)').run(a.id, request_id, a.revision, due, outcome, detail);
    });
    return this.receipt(a.id, request_id);
  }
  /** Scheduled occurrences are claimed after this time. */
  private boundary(a: Automation) {
    const row = this.db.prepare('SELECT max(due) AS latest FROM automation_claims WHERE automation_id=? AND catch_up_ms IS NOT NULL').get(a.id);
    return Math.max(a.cursor, Number(row?.latest ?? a.cursor));
  }
  private insertClaim(a: Automation, window: number | null, due: number, id: string) {
    this.db.prepare('INSERT OR IGNORE INTO automation_claims VALUES (?,?,?,?,?)').run(id, a.id, due, a.revision, window);
    return { request_id: id, due, revision: a.revision };
  }
  /** Claim the latest due occurrence and record the rest as missed. Never a burst. */
  private claimDue(a: Automation, now: number) {
    const due = dueOccurrences(a.definition.schedule, this.boundary(a), now, a.definition.catch_up_ms);
    const latest = due.run ?? due.missed.at(-1);
    if (latest === undefined) return;
    // An older scheduled claim that never started is superseded, unless the host already accepted it.
    const older = this.db.prepare(`SELECT id,due,revision FROM automation_claims c WHERE automation_id=? AND catch_up_ms IS NOT NULL
      AND due<? AND NOT EXISTS (SELECT 1 FROM automation_occurrences WHERE automation_id=c.automation_id AND request_id=c.id)`).all(a.id, latest);
    for (const claim of older) {
      if (this.runs.has(String(claim.id)) || this.reconcileAccepted(a, String(claim.id), Number(claim.due), Number(claim.revision))) continue;
      this.db.prepare("INSERT INTO automation_occurrences VALUES (?,?,?,?,'missed',NULL)").run(a.id, claim.id, claim.revision, claim.due);
      this.db.prepare('UPDATE automations SET missed_count=missed_count+1 WHERE id=?').run(a.id);
    }
    for (const time of due.missed) {
      this.insertClaim(a, a.definition.catch_up_ms, time, a.id + '-' + time);
      this.db.prepare("INSERT OR IGNORE INTO automation_occurrences VALUES (?,?,?,?,'missed',NULL)").run(a.id, a.id + '-' + time, a.revision, time);
    }
    if (due.missedTotal) this.db.prepare('UPDATE automations SET missed_count=missed_count+? WHERE id=?').run(due.missedTotal, a.id);
    if (due.run !== null) this.insertClaim(a, a.definition.catch_up_ms, due.run, a.id + '-' + due.run);
  }
  async tick(now = Date.now()) {
    const tasks = [];
    for (const a of this.list()) {
      if (a.state === 'active') this.transaction(() => this.claimDue(a, now));
      const pending = this.db.prepare(`SELECT id,due,revision FROM automation_claims c WHERE automation_id=?
        AND NOT EXISTS (SELECT 1 FROM automation_occurrences WHERE automation_id=c.automation_id AND request_id=c.id) ORDER BY due`).all(a.id);
      for (const claim of pending) {
        const id = String(claim.id), active = this.runs.get(id);
        if (active) { tasks.push(active); continue; }
        if (this.reconcileAccepted(a, id, Number(claim.due), Number(claim.revision))) continue;
        if (claim.revision !== a.revision) {
          this.db.prepare("INSERT OR IGNORE INTO automation_occurrences VALUES (?,?,?,?,'skipped','Automation changed before submission.')")
            .run(a.id, claim.id, claim.revision, claim.due);
        } else tasks.push(this.launch(a, Number(claim.due), id, now));
      }
    }
    const results = await Promise.allSettled(tasks);
    for (const result of results) if (result.status === 'rejected') throw result.reason;
  }
  start() { this.running = true; this.readyAt = Date.now() + settle; this.arm(); }
  private arm() {
    if (!this.running || this.ticking) return;
    clearTimeout(this.timer);
    const now = Date.now();
    let at = Infinity;
    for (const a of this.list()) if (a.state === 'active') {
      const next = nextOccurrences(a.definition.schedule, this.boundary(a), 1)[0];
      if (next !== undefined) at = Math.min(at, next);
    }
    if (this.db.prepare(`SELECT 1 FROM automation_claims c WHERE NOT EXISTS
      (SELECT 1 FROM automation_occurrences WHERE automation_id=c.automation_id AND request_id=c.id) LIMIT 1`).get()) at = Math.min(at, now + settle);
    // Periodically revisit a distant deadline so wake and wall-clock changes are observed.
    if (Number.isFinite(at)) at = Math.max(now, Math.min(at, now + settle), this.readyAt);
    if (this.pending().some(p => !p.error)) at = Math.min(at, now + 500);
    if (!Number.isFinite(at)) return;
    this.timer = setTimeout(async () => {
      for (const p of this.pending()) this.progress(p);
      if (Date.now() - at > 5000) this.readyAt = Date.now() + settle;
      if (Date.now() >= this.readyAt) {
        this.ticking = this.tick();
        try { await this.ticking; } catch (error) { console.error('Automation timer:', error); this.readyAt = Date.now() + settle; }
        finally { this.ticking = undefined; }
      }
      this.arm();
    }, at - now).unref();
  }
  async close() { this.running = false; clearTimeout(this.timer); await this.ticking?.catch(() => {}); await Promise.allSettled(this.runs.values()); await Promise.all(this.steps.values()); await Promise.all(this.placements.values()); this.db.close(); }
}
