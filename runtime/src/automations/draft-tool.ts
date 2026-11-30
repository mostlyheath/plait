import { defineTool } from '@earendil-works/pi-durable';
import type { ToolExecutionApi } from '@earendil-works/pi-durable';
import type { Context } from '@earendil-works/chord/context';
import { fail } from '../protocol.ts';
import { nextOccurrences, validateSchedule, type Schedule } from './schedule.ts';

export const DRAFT_TOOL = 'draft_automation';
const MAX_INSTRUCTIONS = 16_384;

const description = 'Draft an automation: instructions this host sends on a schedule, in this thread\'s project, with this thread\'s harness and model. '
  + 'Use it when the person asks for something to happen regularly or at a later time, for example "every weekday at 9". '
  + 'It schedules nothing: the person reviews the draft in a form and presses Create. '
  + 'schedule.kind is once (at "YYYY-MM-DDTHH:mm"), hourly (minute 0-59), daily or weekdays (time "HH:mm"), or weekly (days 0=Sunday..6, time). '
  + 'timeZone is an IANA name; use the person\'s if known. Write instructions as the full message each run should receive.';

const parameters = {
  type: 'object',
  properties: {
    name: { type: 'string', description: 'Short name shown in the sidebar.' },
    instructions: { type: 'string', description: 'The message sent at each run.' },
    schedule: {
      type: 'object',
      properties: {
        kind: { type: 'string', enum: ['once', 'hourly', 'daily', 'weekdays', 'weekly'] },
        at: { type: 'string' }, minute: { type: 'integer', minimum: 0, maximum: 59 }, time: { type: 'string' },
        days: { type: 'array', items: { type: 'integer', minimum: 0, maximum: 6 } }, timeZone: { type: 'string' },
      },
      required: ['kind', 'timeZone'],
      additionalProperties: false,
    },
    catch_up_minutes: { type: 'integer', minimum: 0, description: 'Optional: how late a missed run may still start.' },
  },
  required: ['name', 'instructions', 'schedule'],
  additionalProperties: false,
};

type Draft = { name: string; instructions: string; schedule: Schedule; catch_up_minutes?: number };

/** Checks a draft and describes it. Pure: no state, so it may replay. */
export function checkDraft(input: unknown, now = Date.now()): { draft: Draft; text: string } {
  const args = input as Record<string, unknown>;
  const name = typeof args?.name === 'string' ? args.name.trim() : '';
  const instructions = typeof args?.instructions === 'string' ? args.instructions : '';
  if (!name) fail('invalid_request', 'Give the automation a name.');
  if (!instructions.trim()) fail('invalid_request', 'Write the instructions each run should receive.');
  if (Buffer.byteLength(instructions) > MAX_INSTRUCTIONS) fail('invalid_request', 'The instructions are too long for one automation.');
  let schedule: Schedule;
  try { schedule = validateSchedule(args.schedule); } catch (error) { fail('invalid_request', `Schedule: ${(error as Error).message}`); }
  const catchUp = args.catch_up_minutes;
  if (catchUp !== undefined && (!Number.isSafeInteger(catchUp) || (catchUp as number) < 0))
    fail('invalid_request', 'catch_up_minutes must be a whole number of minutes.');
  const next = nextOccurrences(schedule, now, 3);
  if (!next.length) fail('invalid_request', 'Schedule: this time has already passed. Choose a future time.');
  const when = next.map(time => new Date(time).toLocaleString('en-US', { timeZone: schedule.timeZone, dateStyle: 'medium', timeStyle: 'short' })).join('; ');
  const draft: Draft = { name, instructions, schedule, ...(catchUp === undefined ? {} : { catch_up_minutes: catchUp as number }) };
  return {
    draft,
    text: `Draft ready for review: "${name}". Next runs (${schedule.timeZone}): ${when}. `
      + 'Nothing is scheduled. The person opens the draft from this tool call, checks it, and presses Create.',
  };
}

export function draftTool() {
  return defineTool({
    name: DRAFT_TOOL,
    description,
    parameters,
    replay: 'safe' as const,
    executionMode: 'sequential' as const,
    outputLimits: { maxBytes: 4096, maxLines: 40 },
    async execute(input: unknown, _api: ToolExecutionApi, _context: Context) {
      return { output: [{ type: 'text' as const, text: checkDraft(input).text }] };
    },
  });
}
