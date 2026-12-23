-- Facts only: what was received and what the person decided. Whether a payment counts is derived in `domain.rs`.
CREATE TABLE IF NOT EXISTS payments(
  id INTEGER PRIMARY KEY,
  -- Madrid local time, or only the date when the time is unknown. `at_utc` exists only with a time.
  occurred_at TEXT NOT NULL, at_utc INTEGER,
  merchant TEXT NOT NULL,
  kind TEXT NOT NULL CHECK(kind IN('purchase','refund','settlement','transfer')),
  amount_cents INTEGER CHECK(amount_cents > 0), currency TEXT NOT NULL,
  eur_cents INTEGER CHECK(eur_cents > 0), mine_cents INTEGER CHECK(mine_cents >= 0),
  card_last4 TEXT, category TEXT, proposal_category TEXT, proposal_by TEXT, note TEXT NOT NULL DEFAULT '',
  manual INTEGER NOT NULL DEFAULT 0, edited INTEGER NOT NULL DEFAULT 0,
  card_answered INTEGER NOT NULL DEFAULT 0,
  -- 0: nothing to ask, 1: whose part came back?, 2: answered.
  share INTEGER NOT NULL DEFAULT 0,
  duplicate_of INTEGER REFERENCES payments(id),
  untracked INTEGER NOT NULL DEFAULT 0, not_mine INTEGER NOT NULL DEFAULT 0, deleted INTEGER NOT NULL DEFAULT 0,
  -- Set when the person says it was the same payment as another one: it stays only so ids keep answering.
  merged_into INTEGER REFERENCES payments(id)
) STRICT;
CREATE INDEX IF NOT EXISTS payments_by_day ON payments(occurred_at);
CREATE TABLE IF NOT EXISTS receipts(
  id INTEGER PRIMARY KEY, payment_id INTEGER NOT NULL REFERENCES payments(id),
  source TEXT NOT NULL, external_id TEXT,
  -- What identifies the content: a retry carries the same one.
  content TEXT NOT NULL,
  -- Emails only, shared by both agents: `kind|amount|currency|item`, and the same plus merchant and time.
  email_key TEXT, facts TEXT,
  agent TEXT NOT NULL CHECK(agent IN('person','iphone','dot','fino')),
  received_at TEXT NOT NULL, text TEXT NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS receipts_by_id ON receipts(source, external_id);
CREATE INDEX IF NOT EXISTS receipts_by_content ON receipts(source, content) WHERE external_id IS NULL;
CREATE INDEX IF NOT EXISTS receipts_by_facts ON receipts(agent, facts) WHERE facts IS NOT NULL;
CREATE INDEX IF NOT EXISTS receipts_by_payment ON receipts(payment_id);
CREATE TABLE IF NOT EXISTS cards(
  last4 TEXT PRIMARY KEY, name TEXT NOT NULL, type TEXT NOT NULL CHECK(type IN('debit','credit'))
) STRICT;
CREATE TABLE IF NOT EXISTS rules(
  id INTEGER PRIMARY KEY, merchant TEXT NOT NULL, normalized TEXT NOT NULL UNIQUE, category TEXT NOT NULL
) STRICT;
-- A plan applies from its month until the next saved one.
CREATE TABLE IF NOT EXISTS plans(month TEXT PRIMARY KEY, body TEXT NOT NULL) STRICT;
-- Signs the passes for password sign-in. Each installation creates its own.
CREATE TABLE IF NOT EXISTS session_key(id INTEGER PRIMARY KEY CHECK(id=1), secret BLOB NOT NULL) STRICT;
INSERT OR IGNORE INTO session_key VALUES(1, randomblob(32));
