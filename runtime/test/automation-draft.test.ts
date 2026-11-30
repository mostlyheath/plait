import assert from 'node:assert/strict';
import { test } from 'node:test';
import { realpathSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fixtureDirectorySync } from './support/temp.ts';
import { checkDraft, DRAFT_TOOL } from '../src/automations/draft-tool.ts';
import { Automations } from '../src/automations/service.ts';
import { registry, type ToolState } from '../src/tools.ts';
import { HostError } from '../src/protocol.ts';

const names = (state: Partial<ToolState>) =>
  registry(state as ToolState).snapshot().tools().map(({ tool }) => tool.name);

test('the draft tool is offered only where automation drafts are allowed', () => {
  assert.ok(!names({}).includes(DRAFT_TOOL));
  assert.ok(!names({ automationDrafts: false }).includes(DRAFT_TOOL));
  assert.ok(names({ automationDrafts: true }).includes(DRAFT_TOOL));
});

test('a draft is checked and described, and schedules nothing', () => {
  const now = Date.UTC(2026, 0, 5, 8); // a Monday
  const { draft, text } = checkDraft({
    name: ' Standup notes ', instructions: 'Summarize yesterday.',
    schedule: { kind: 'weekdays', time: '09:00', timeZone: 'UTC' }, catch_up_minutes: 30,
  }, now);
  assert.deepEqual(draft, {
    name: 'Standup notes', instructions: 'Summarize yesterday.',
    schedule: { kind: 'weekdays', time: '09:00', timeZone: 'UTC' }, catch_up_minutes: 30,
  });
  assert.match(text, /Draft ready for review: "Standup notes"/);
  assert.match(text, /Jan 5, 2026, 9:00 AM; Jan 6, 2026, 9:00 AM; Jan 7, 2026, 9:00 AM/);
  assert.match(text, /Nothing is scheduled/);
});

test('a bad draft is refused with a reason the agent can fix', () => {
  const refused = (input: unknown, pattern: RegExp) => assert.throws(() => checkDraft(input),
    (error: HostError) => error.code === 'invalid_request' && pattern.test(error.message));
  const schedule = { kind: 'daily', time: '09:00', timeZone: 'UTC' };
  refused({ name: '', instructions: 'x', schedule }, /name/);
  refused({ name: 'n', instructions: '  ', schedule }, /instructions/);
  refused({ name: 'n', instructions: 'x'.repeat(20_000), schedule }, /too long/);
  refused({ name: 'n', instructions: 'x', schedule: { kind: 'daily', time: '25:00', timeZone: 'UTC' } }, /^Schedule:/);
  refused({ name: 'n', instructions: 'x', schedule: { kind: 'daily', time: '09:00', timeZone: 'Mars/Base' } }, /^Schedule:/);
  refused({ name: 'n', instructions: 'x', schedule, catch_up_minutes: 1.5 }, /catch_up_minutes/);
  refused({ name: 'n', instructions: 'x', schedule: { kind: 'once', at: '2020-01-01T09:00', timeZone: 'UTC' } }, /already passed/);
});

test('an automation\'s own thread is never offered drafts', async t => {
  const dir = realpathSync(fixtureDirectorySync(join(tmpdir(), 'automation-draft-')));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const service = new Automations(dir, async () => ({}));
  try {
    const db = (service as unknown as { db: import('node:sqlite').DatabaseSync }).db;
    db.prepare("INSERT INTO automations VALUES ('a','scheduled-thread','{}',1,'active',NULL,0,0)").run();
    assert.equal(service.offersDrafts('scheduled-thread'), false);
    assert.equal(service.offersDrafts('typed-thread'), true);
  } finally { await service.close(); }
});
