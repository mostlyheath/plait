// Agent data has its own tables because older hosts still write the conversation.
import { isDeepStrictEqual } from 'node:util';
import type { SQLOutputValue } from 'node:sqlite';
import type { Agent, AgentChanges, AgentDetail } from './claude/agents.ts';
import { fail, view, type Protocol, type Snapshot, type Summary } from './protocol.ts';
import type { Store } from './store.ts';
import { FULL_BOUND } from './transcript.ts';

type Row = Record<string, SQLOutputValue>;
export type OrderedAgent = { order: number; agent: Agent };
const unfinished = "state IN ('starting','running','paused')";
const bytes = (value: unknown) => Buffer.byteLength(JSON.stringify(value));
const placeholders = (values: string[]) => values.map(() => '?').join(',');

export class ThreadAgents {
  private readonly store: Store;
  private readonly live = new Map<string, AgentRecorder>();

  constructor(store: Store) {
    this.store = store;
    // The runs trigger also sees admissions by an older host after a rollback.
    store.db.exec(`CREATE TABLE IF NOT EXISTS thread_agents (
      seq INTEGER PRIMARY KEY, thread TEXT NOT NULL, id TEXT NOT NULL, agent TEXT NOT NULL,
      prompt TEXT, result TEXT, steps TEXT NOT NULL,
      run TEXT AS (json_extract(agent,'$.run')), state TEXT AS (json_extract(agent,'$.state')),
      call TEXT AS (json_extract(agent,'$.call')), parent TEXT AS (json_extract(agent,'$.parent')), UNIQUE(thread,id));
      CREATE INDEX IF NOT EXISTS agents_order ON thread_agents(thread,seq);
      CREATE INDEX IF NOT EXISTS agents_unfinished ON thread_agents(thread,seq) WHERE ${unfinished};
      CREATE INDEX IF NOT EXISTS agents_run ON thread_agents(thread,run);
      CREATE INDEX IF NOT EXISTS agents_call ON thread_agents(thread,call);
      CREATE INDEX IF NOT EXISTS agents_parent ON thread_agents(thread,parent);
      CREATE TABLE IF NOT EXISTS thread_agent_totals (thread TEXT PRIMARY KEY, latest TEXT NOT NULL,
        revision INTEGER NOT NULL, running INTEGER NOT NULL DEFAULT 0, commands INTEGER NOT NULL DEFAULT 0);
      CREATE TABLE IF NOT EXISTS thread_agent_drops (thread TEXT NOT NULL, run TEXT NOT NULL,
        dropped INTEGER NOT NULL, PRIMARY KEY(thread,run));
      CREATE TRIGGER IF NOT EXISTS agent_run_started AFTER INSERT ON runs WHEN NEW.harness='claude' BEGIN
        INSERT INTO thread_agent_totals(thread,latest,revision) VALUES(NEW.thread_id,'request-' || NEW.request_id,1)
        ON CONFLICT(thread) DO UPDATE SET latest=excluded.latest,revision=revision+1;
      END;`);
  }

  /** Claude reporters are in-process sessions. None reattach when the runtime opens. */
  recover() {
    const db = this.store.db;
    this.store.transaction(() => {
      db.exec(`UPDATE thread_agent_totals AS t SET revision=revision+(
          SELECT count(*) FROM thread_agents WHERE thread=t.thread AND ${unfinished})
        WHERE thread IN (SELECT thread FROM thread_agents WHERE ${unfinished});
        UPDATE thread_agents SET agent=json_set(agent,'$.state','unknown'), steps=(
          SELECT json_group_array(CASE WHEN value ->> 'status' = 'running'
            THEN json_set(value,'$.status','interrupted') ELSE json(value) END)
          FROM json_each(thread_agents.steps)
        ) WHERE ${unfinished};`);
      db.exec('UPDATE thread_agent_totals SET running=0,commands=0 WHERE running!=0 OR commands!=0');
    });
  }

  record(thread: string, run: string, notify: (summary: boolean) => void) {
    this.finish(thread);
    const recorder = new AgentRecorder(this.store, thread, run, notify);
    this.live.set(thread, recorder);
    return recorder;
  }

  finish(thread: string) {
    const recorder = this.live.get(thread);
    this.live.delete(thread);
    recorder?.close();
  }

  summaries(threads: Summary[]): Summary[] {
    const ids = threads.filter(thread => thread.harness === 'claude').map(thread => thread.id);
    if (!ids.length) return threads;
    const rows = this.store.db.prepare(`SELECT thread,running,commands,revision FROM thread_agent_totals t
      WHERE thread IN (${placeholders(ids)}) AND (EXISTS (SELECT 1 FROM thread_agents WHERE thread=t.thread)
        OR EXISTS (SELECT 1 FROM thread_agent_drops WHERE thread=t.thread))`).all(...ids);
    const totals = new Map(rows.map(row => [String(row.thread),
      { running: Number(row.running), commands: Number(row.commands), revision: Number(row.revision) }]));
    return threads.map(thread => ({ ...thread, agents: totals.get(thread.id) ?? null }));
  }

  private agent(thread: string, row: Row, watch = false): Agent {
    const run = this.live.get(thread);
    const id = String(row.id);
    return (watch ? run?.visible.get(id) : run?.details.get(id)?.agent) ?? { ...JSON.parse(String(row.agent)), doing: null };
  }

  detail(thread: string, id: string) {
    const live = this.live.get(thread)?.details.get(id);
    if (live) return { schema: 1, ...live };
    const row = this.store.db.prepare('SELECT * FROM thread_agents WHERE thread=? AND id=?').get(thread, id);
    if (!row) fail('not_found', 'Agent not found.');
    const agent = this.agent(thread, row);
    return { schema: 1, agent, prompt: row.prompt, result: row.result, steps: JSON.parse(String(row.steps)), steps_total: agent.steps };
  }

  page(thread: string, latest: boolean, limit: number, before?: string) {
    const db = this.store.db;
    const totals = db.prepare('SELECT latest,revision FROM thread_agent_totals WHERE thread=?').get(thread);
    const run = String(totals?.latest ?? '');
    const rows = latest
      ? db.prepare(`SELECT seq,id,agent FROM thread_agents WHERE thread=? AND (run=? OR ${unfinished}) ORDER BY seq`).all(thread, run)
      : db.prepare('SELECT seq,id,agent FROM thread_agents WHERE thread=? AND seq<? ORDER BY seq DESC LIMIT ?')
        .all(thread, Number(before ?? Number.MAX_SAFE_INTEGER), limit + 1);
    let cursor = null;
    if (!latest) {
      if (rows.length > limit) { rows.pop(); cursor = String(rows.at(-1)!.seq); }
      rows.reverse();
    }
    const drops = latest ? db.prepare('SELECT dropped FROM thread_agent_drops WHERE thread=? AND run=?').get(thread, run)
      : db.prepare('SELECT SUM(dropped) AS dropped FROM thread_agent_drops WHERE thread=?').get(thread);
    return { schema: 1, agents: rows.map(row => this.agent(thread, row)), before: cursor, revision: Number(totals?.revision ?? 0), dropped: Number(drops?.dropped ?? 0) };
  }

  snapshot(snapshot: Snapshot, protocol: Protocol, pins: boolean) {
    const base = view(snapshot, protocol, pins);
    const overhead = bytes({ agents: [], agents_truncated: false }) - 1;
    let size = bytes(base) + overhead;
    const thread = snapshot.id;
    const calls = base.tools.map(tool => tool.id);
    // Keep the oldest unfinished first, then the newest ended. The wire order is always recording order.
    const rows = this.store.db.prepare(`SELECT seq,id,agent FROM thread_agents WHERE thread=? AND
      (${unfinished} OR run=(SELECT latest FROM thread_agent_totals WHERE thread=?) OR call IN (${placeholders(calls)}))
      ORDER BY (${unfinished}) DESC, CASE WHEN ${unfinished} THEN seq ELSE -seq END LIMIT 65`).all(thread, thread, ...calls);
    const kept: OrderedAgent[] = [];
    for (const row of rows) {
      const agent = this.agent(thread, row, true);
      size += bytes(agent) + (kept.length ? 1 : 0);
      if (kept.length === 64 || size > FULL_BOUND) break;
      kept.push({ order: Number(row.seq), agent });
    }
    return { ...base, agents: kept.sort((a, b) => a.order - b.order).map(row => row.agent), agents_truncated: kept.length < rows.length };
  }

  forCalls(thread: string, calls: string[]): OrderedAgent[] {
    if (!calls.length) return [];
    const rows = this.store.db.prepare(`WITH RECURSIVE family(id) AS (
      SELECT id FROM thread_agents WHERE thread=? AND call IN (${placeholders(calls)})
      UNION SELECT child.id FROM thread_agents child JOIN family ON child.parent=family.id WHERE child.thread=?)
      SELECT seq,id,agent FROM thread_agents JOIN family USING(id) WHERE thread=? ORDER BY seq`).all(thread, ...calls, thread, thread);
    return rows.map(row => {
      const agent = this.agent(thread, row);
      return { order: Number(row.seq), agent: agent.state === 'running' ? agent : { ...agent, doing: null } };
    });
  }
}

const revisionFields = ['state', 'task', 'name', 'parent', 'harness'] as const;

/** Live detail can move ahead of both the published snapshot and the crash checkpoint. */
class AgentRecorder {
  readonly details = new Map<string, AgentDetail>();
  readonly visible = new Map<string, Agent>();
  private readonly writes = new Map<string, NodeJS.Timeout>();
  private readonly pending = new Set<string>();
  private timer?: NodeJS.Timeout;
  private counts = { running: 0, commands: 0, dropped: 0 };
  private readonly store: Store;
  private readonly thread: string;
  private readonly run: string;
  private readonly notify: (summary: boolean) => void;

  constructor(store: Store, thread: string, run: string, notify: (summary: boolean) => void) {
    this.store = store; this.thread = thread; this.run = run; this.notify = notify;
  }

  private save(detail: AgentDetail) {
    const { doing: _live, ...agent } = detail.agent;
    this.store.db.prepare(`INSERT INTO thread_agents(thread,id,agent,prompt,result,steps) VALUES(?,?,?,?,?,?)
      ON CONFLICT(thread,id) DO UPDATE SET agent=excluded.agent,prompt=excluded.prompt,result=excluded.result,steps=excluded.steps`)
      .run(this.thread, agent.id, JSON.stringify(agent), detail.prompt, detail.result, JSON.stringify(detail.steps));
  }

  private checkpoint(id: string) {
    if (this.writes.has(id)) return;
    this.writes.set(id, setTimeout(() => {
      this.save(this.details.get(id)!);
      this.writes.delete(id);
    }, 1000).unref());
  }

  private publishLater(id: string) {
    this.pending.add(id);
    this.timer ??= setTimeout(() => {
      this.timer = undefined;
      for (const id of this.pending) this.visible.set(id, this.details.get(id)!.agent);
      if (this.pending.size) this.notify(false);
      this.pending.clear();
    }, 250).unref();
  }

  private cancelWrite(id: string) {
    clearTimeout(this.writes.get(id));
    this.writes.delete(id);
  }

  private saveDropped(dropped: number) {
    if (dropped) this.store.db.prepare('INSERT OR REPLACE INTO thread_agent_drops(thread,run,dropped) VALUES(?,?,?)')
      .run(this.thread, this.run, dropped);
    else this.store.db.prepare('DELETE FROM thread_agent_drops WHERE thread=? AND run=?').run(this.thread, this.run);
  }

  update({ details, removed, counts }: AgentChanges) {
    const totals = counts ?? this.counts;
    const dropsChanged = totals.dropped !== this.counts.dropped;
    let advances = removed.length + Number(dropsChanged);
    const saveNow: AgentDetail[] = [];
    const progress: AgentDetail[] = [];
    const links: Agent[] = [];
    for (const detail of details) {
      const agent = detail.agent;
      const old = this.details.get(agent.id);
      if (isDeepStrictEqual(detail, old)) continue;
      const revised = !old || revisionFields.some(key => agent[key] !== old.agent[key]);
      if (revised) { advances++; saveNow.push(detail); }
      else {
        if (agent.call !== old.agent.call || agent.background !== old.agent.background) links.push(agent);
        progress.push(detail);
      }
    }
    const summary = advances > 0 || totals.running !== this.counts.running || totals.commands !== this.counts.commands;
    if (summary || links.length) this.store.transaction(() => {
      for (const id of removed) this.store.db.prepare('DELETE FROM thread_agents WHERE thread=? AND id=?').run(this.thread, id);
      for (const detail of saveNow) this.save(detail);
      // A late tool ID must join history immediately without checkpointing steps early.
      for (const agent of links) this.store.db.prepare("UPDATE thread_agents SET agent=json_set(agent,'$.call',?,'$.background',json(?)) WHERE thread=? AND id=?")
        .run(agent.call, JSON.stringify(agent.background), this.thread, agent.id);
      if (dropsChanged) this.saveDropped(totals.dropped);
      // Claude has one live run per thread. Its process ends and unfinished agents become unknown before the next run.
      if (summary) this.store.db.prepare('UPDATE thread_agent_totals SET running=?,commands=?,revision=revision+? WHERE thread=?')
        .run(totals.running, totals.commands, advances, this.thread);
    });
    this.counts = totals;
    for (const id of removed) {
      this.cancelWrite(id); this.details.delete(id); this.visible.delete(id); this.pending.delete(id);
    }
    for (const detail of saveNow) {
      const id = detail.agent.id;
      this.cancelWrite(id); this.pending.delete(id);
      this.details.set(id, detail); this.visible.set(id, detail.agent);
    }
    for (const detail of progress) {
      const id = detail.agent.id;
      this.details.set(id, detail);
      this.checkpoint(id);
      this.publishLater(id);
    }
    if (summary) this.notify(true);
  }

  close() {
    clearTimeout(this.timer);
    for (const timer of this.writes.values()) clearTimeout(timer);
    for (const id of this.writes.keys()) this.save(this.details.get(id)!);
    this.writes.clear();
  }
}
