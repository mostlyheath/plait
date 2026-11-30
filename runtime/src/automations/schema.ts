// The automations store. Only this build's scheduler opens this file: an older
// build after a rollback reads automations.sqlite instead and finds no
// automations, so it never acts on claims it does not understand.
export const storeFile = 'automations-v2.sqlite';
export const legacyFile = 'automations.sqlite';

export const schema = `
CREATE TABLE IF NOT EXISTS automation_creations (
  id TEXT PRIMARY KEY, definition TEXT
);
CREATE TABLE IF NOT EXISTS automations (
  id TEXT PRIMARY KEY, thread_id TEXT NOT NULL UNIQUE, definition TEXT NOT NULL,
  revision INTEGER NOT NULL, state TEXT NOT NULL CHECK(state IN ('active','paused')),
  pause_reason TEXT, cursor INTEGER NOT NULL, missed_count INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS automation_placements (
  id TEXT PRIMARY KEY REFERENCES automation_creations(id), cursor INTEGER NOT NULL,
  submitted INTEGER NOT NULL DEFAULT 0, error TEXT
);
CREATE TABLE IF NOT EXISTS automation_folder_checks (
  id TEXT PRIMARY KEY REFERENCES automation_placements(id) ON DELETE CASCADE
);
-- A claim is one intended run. A scheduled claim's ID is "<automation>-<due>"
-- and carries the catch-up window it was claimed with; a Run now claim has none.
CREATE TABLE IF NOT EXISTS automation_claims (
  id TEXT PRIMARY KEY, automation_id TEXT NOT NULL REFERENCES automations(id) ON DELETE CASCADE,
  due INTEGER NOT NULL, revision INTEGER NOT NULL, catch_up_ms INTEGER
);
CREATE INDEX IF NOT EXISTS automation_claims_due ON automation_claims(automation_id, due);
CREATE TABLE IF NOT EXISTS automation_clicks (
  automation_id TEXT NOT NULL REFERENCES automations(id) ON DELETE CASCADE,
  click TEXT NOT NULL, request_id TEXT NOT NULL, PRIMARY KEY(automation_id, click)
);
CREATE TABLE IF NOT EXISTS automation_occurrences (
  automation_id TEXT NOT NULL REFERENCES automations(id) ON DELETE CASCADE,
  request_id TEXT NOT NULL, revision INTEGER NOT NULL, due INTEGER NOT NULL,
  outcome TEXT NOT NULL, detail TEXT, PRIMARY KEY(automation_id, request_id)
);
CREATE TABLE IF NOT EXISTS automation_store (key TEXT PRIMARY KEY, value TEXT NOT NULL);
`;

// Copies an earlier build's store, attached as "legacy". These tables have kept
// their columns in every earlier build. Claims are not imported: their layout
// changed between builds. Clicks are, for runs with a receipt; an earlier
// click without one derives the same request ID again. Each schedule resumes after its latest
// receipt, and a claim the host had already accepted keeps its request ID, so
// claiming that hour again is answered by the host's own deduplication.
export const importLegacy = `
INSERT OR IGNORE INTO automation_creations SELECT id, definition FROM legacy.automation_creations;
INSERT OR IGNORE INTO automations SELECT id, thread_id, definition, abs(revision), state, pause_reason, cursor, missed_count
  FROM legacy.automations;
INSERT OR IGNORE INTO automation_placements SELECT id, cursor, submitted,
  CASE WHEN error = 'Folder placement requires the newer automation runtime.' THEN NULL ELSE error END
  FROM legacy.automation_placements;
INSERT OR IGNORE INTO automation_occurrences SELECT automation_id, request_id, abs(revision), due, outcome, detail
  FROM legacy.automation_occurrences WHERE automation_id IN (SELECT id FROM automations);
-- A click that joined an hour with a receipt keeps returning that receipt.
INSERT OR IGNORE INTO automation_claims SELECT o.request_id, o.automation_id, o.due, o.revision, NULL
  FROM automation_occurrences o WHERE EXISTS (SELECT 1 FROM legacy.automation_clicks k
    WHERE k.automation_id = o.automation_id AND k.request_id = o.request_id);
INSERT OR IGNORE INTO automation_clicks SELECT automation_id, click, request_id FROM legacy.automation_clicks
  WHERE request_id IN (SELECT id FROM automation_claims);
UPDATE automations SET cursor = max(cursor, coalesce((SELECT max(due) FROM automation_occurrences o
  WHERE o.automation_id = automations.id AND o.request_id = automations.id || '-' || o.due), cursor));
`;
// Later builds also record that a folder placement was checked; older ones did not.
export const importLegacyFolderChecks = `
INSERT OR IGNORE INTO automation_folder_checks SELECT id FROM legacy.automation_folder_checks
  WHERE id IN (SELECT id FROM automation_placements);
`;
