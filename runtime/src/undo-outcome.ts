// Both the helper reply and its recovery journal carry the same outcome.
import type { Made } from './records.ts';

export type UndoOutcome = {
  state: 'blocked' | 'applying' | 'undone' | 'incomplete'; applied: number;
  changed_since: string[]; not_covered: Made['not_covered']; before: Made; after: Made | null;
};

const object = (v: unknown): v is Record<string, unknown> => v !== null && typeof v === 'object' && !Array.isArray(v);
const string = (v: unknown): v is string => typeof v === 'string';
const count = (v: unknown): v is number => typeof v === 'number' && Number.isSafeInteger(v) && v >= 0;
const coverage = (v: unknown): v is Made['not_covered'] =>
  Array.isArray(v) && v.every(p => object(p) && string(p.path) && string(p.reason));

function record(v: unknown, after: boolean): v is Made {
  if (!object(v) || !string(v.commit) || !string(v.tree) || !string(v.object_format) || !count(v.elapsed_ms)
      || !(v.head === null || string(v.head)) || !(v.head_ref === null || string(v.head_ref))
      || !coverage(v.not_covered) || !count(v.not_covered_total)) return false;
  if (!after) return v.paths === null;
  return Array.isArray(v.paths) && v.paths.every(p => object(p) && string(p.path)
    && [p.before_mode, p.before_oid, p.after_mode, p.after_oid].every(field => field === null || string(field))
    && [p.added, p.removed].every(field => field === null || count(field)))
    && new Set(v.paths.map(p => p.path)).size === v.paths.length;
}

/** Only a complete, consistent journal can prove that no writes took place. */
export function isUndoOutcome(v: unknown): v is UndoOutcome {
  if (!object(v) || !record(v.before, false) || !(v.after === null || record(v.after, true))
      || !coverage(v.not_covered) || !Array.isArray(v.changed_since) || !v.changed_since.every(string)
      || !count(v.applied) || !Array.isArray(v.applied_paths) || !v.applied_paths.every(string)) return false;
  const applied = new Set(v.applied_paths);
  if (v.applied !== v.applied_paths.length || applied.size !== v.applied
      || v.after?.paths?.some(p => !applied.has(p.path))) return false;
  switch (v.state) {
    case 'blocked': return v.error === null && v.after === null && v.applied === 0 && v.changed_since.length > 0;
    case 'applying': return v.error === null && v.after === null;
    case 'undone': return v.error === null && v.after !== null;
    case 'incomplete': return string(v.error);
    default: return false;
  }
}
