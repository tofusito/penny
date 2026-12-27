-- Facts only: what was received and what the person decided. Whether a payment counts is derived in `domain.rs`.
CREATE TABLE IF NOT EXISTS payments(
  id INTEGER PRIMARY KEY,
  -- Madrid local time, or only the date when the time is unknown. `at_utc` exists only with a time.
  occurred_at TEXT NOT NULL, at_utc INTEGER,
  merchant TEXT NOT NULL,
  kind TEXT NOT NULL CHECK(kind IN('purchase','refund','settlement','transfer','payback','income')),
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
  merged_into INTEGER REFERENCES payments(id),
  -- Version 5. The purchase that a payback lowers, and the account where received money went in.
  for_payment INTEGER REFERENCES payments(id), account_id INTEGER REFERENCES accounts(id)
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
-- Credit cards whose monthly bill counts, instead of each purchase. Additive: an older server ignores it.
CREATE TABLE IF NOT EXISTS card_bills(last4 TEXT PRIMARY KEY) STRICT;
-- The card already chosen in a new payment and in review; null is cash. No row: the first card.
-- Additive: an older server ignores it.
CREATE TABLE IF NOT EXISTS default_card(id INTEGER PRIMARY KEY CHECK(id=1), last4 TEXT) STRICT;
CREATE TABLE IF NOT EXISTS rules(
  id INTEGER PRIMARY KEY, merchant TEXT NOT NULL, normalized TEXT NOT NULL UNIQUE, category TEXT NOT NULL
) STRICT;
-- A plan applies from its month until the next saved one.
CREATE TABLE IF NOT EXISTS plans(month TEXT PRIMARY KEY, body TEXT NOT NULL) STRICT;
-- The payroll calculator of 1.1.0, only one. It is read once, below, and left as it was for a way back.
CREATE TABLE IF NOT EXISTS payroll(id INTEGER PRIMARY KEY CHECK(id=1), body TEXT NOT NULL) STRICT;
-- One payroll a month. Additive: an older server ignores it. The one from 1.1.0 becomes the month of the upgrade.
CREATE TABLE IF NOT EXISTS payrolls(month TEXT PRIMARY KEY, body TEXT NOT NULL) STRICT;
INSERT INTO payrolls SELECT strftime('%Y-%m','now'), body FROM payroll WHERE NOT EXISTS(SELECT 1 FROM payrolls);
-- Signs the passes for password sign-in. Each installation creates its own.
CREATE TABLE IF NOT EXISTS session_key(id INTEGER PRIMARY KEY CHECK(id=1), secret BLOB NOT NULL) STRICT;
INSERT OR IGNORE INTO session_key VALUES(1, randomblob(32));

-- Net worth (version 2). Nothing here is spending.
CREATE TABLE IF NOT EXISTS accounts(
  id INTEGER PRIMARY KEY, name TEXT NOT NULL,
  grp TEXT NOT NULL CHECK(grp IN('daily','savings','reserve','bills','emergency','investment')),
  -- Day it was closed: out of totals from then on.
  closed TEXT,
  -- Investments only (`quote` is null for money). Units and prices are whole millionths.
  quote TEXT, units INTEGER CHECK(units >= 0), units_estimated INTEGER NOT NULL DEFAULT 0,
  start_cents INTEGER NOT NULL DEFAULT 0, added_cents INTEGER NOT NULL DEFAULT 0,
  price INTEGER CHECK(price > 0), price_date TEXT,
  -- A jump that waits for the person, and the date of the last one they refused.
  new_price INTEGER CHECK(new_price > 0), new_date TEXT, refused_date TEXT
) STRICT;
-- Real balances of money accounts. Never overwritten; only the latest can be undone.
CREATE TABLE IF NOT EXISTS readings(
  id INTEGER PRIMARY KEY, account_id INTEGER NOT NULL REFERENCES accounts(id),
  cents INTEGER NOT NULL, at TEXT NOT NULL, at_utc INTEGER NOT NULL,
  agent TEXT NOT NULL CHECK(agent IN('person','fino'))
) STRICT;
CREATE INDEX IF NOT EXISTS readings_by_account ON readings(account_id, at_utc);
-- Apart from `cards`, so that removing a card keeps its saved payments applying.
CREATE TABLE IF NOT EXISTS card_accounts(
  last4 TEXT PRIMARY KEY, account_id INTEGER NOT NULL REFERENCES accounts(id)
) STRICT;
-- One row per account and Madrid day, with the group it had that day.
CREATE TABLE IF NOT EXISTS snapshots(
  day TEXT NOT NULL, account_id INTEGER NOT NULL REFERENCES accounts(id), grp TEXT NOT NULL, cents INTEGER NOT NULL,
  PRIMARY KEY(day, account_id)
) STRICT;
-- When each quote was last asked for, so that restarts do not ask again.
CREATE TABLE IF NOT EXISTS quote_checks(quote TEXT PRIMARY KEY, checked_at INTEGER NOT NULL) STRICT;
-- What the savings are for (version 4). A share of the savings balance, never money of its own.
CREATE TABLE IF NOT EXISTS goals(
  id INTEGER PRIMARY KEY, name TEXT NOT NULL,
  saved_cents INTEGER NOT NULL CHECK(saved_cents >= 0), target_cents INTEGER CHECK(target_cents > 0)
) STRICT;
-- Version 1.4. All three are additive: the database stays at version 5 and an older server ignores them.
-- A month whose payroll has arrived. No amounts: balances are worked out from the payroll when they are read.
CREATE TABLE IF NOT EXISTS paydays(
  month TEXT PRIMARY KEY, account_id INTEGER NOT NULL REFERENCES accounts(id), at TEXT NOT NULL, at_utc INTEGER
) STRICT;
CREATE TABLE IF NOT EXISTS transfers(
  id INTEGER PRIMARY KEY, key TEXT NOT NULL UNIQUE,
  from_account_id INTEGER NOT NULL REFERENCES accounts(id), to_account_id INTEGER NOT NULL REFERENCES accounts(id),
  cents INTEGER NOT NULL CHECK(cents > 0),
  -- The day as it was sent, null for "right now": a retry carries the same one.
  on_day TEXT, at TEXT NOT NULL, at_utc INTEGER, deleted INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE TABLE IF NOT EXISTS dismissed_due(key TEXT PRIMARY KEY) STRICT;

-- The house: shared bills, read by nothing else (see store/house.rs). Additive: an older server ignores it.
CREATE TABLE IF NOT EXISTS house_pots(
  id INTEGER PRIMARY KEY, name TEXT NOT NULL,
  monthly_cents INTEGER NOT NULL CHECK(monthly_cents >= 0), day INTEGER NOT NULL CHECK(day BETWEEN 1 AND 28),
  -- The last reading, with the bills noted since and the monthly money already settled into it.
  cents INTEGER NOT NULL,
  -- The day of that reading, and the last month (year*12+month-1) whose money is already in `cents`.
  read_on TEXT NOT NULL, through INTEGER NOT NULL
) STRICT;
-- Only the items the person has saved; the others have their defaults.
CREATE TABLE IF NOT EXISTS house_items(
  item TEXT PRIMARY KEY, pot_id INTEGER REFERENCES house_pots(id), every INTEGER NOT NULL, lag_months INTEGER NOT NULL
) STRICT;
-- One amount per month and item. `pot_id` is the pot it was first noted on.
CREATE TABLE IF NOT EXISTS house_bills(
  month TEXT NOT NULL, item TEXT NOT NULL, cents INTEGER NOT NULL CHECK(cents > 0),
  pot_id INTEGER REFERENCES house_pots(id), PRIMARY KEY(month, item)
) STRICT;
-- What costs the same every month and notes itself. `through` is the last month (as in house_pots)
-- already dealt with: a bill removed from it does not come back.
CREATE TABLE IF NOT EXISTS house_fixed(
  item TEXT PRIMARY KEY, cents INTEGER NOT NULL CHECK(cents > 0), through INTEGER NOT NULL
) STRICT;

-- Historical routing belongs to the payment. Missing rows use the legacy card link until saved.
CREATE TABLE IF NOT EXISTS payment_routes(
  payment_id INTEGER PRIMARY KEY REFERENCES payments(id),
  card_account_id INTEGER REFERENCES accounts(id),
  needs_account INTEGER NOT NULL CHECK(needs_account IN (0,1))
) STRICT;
CREATE INDEX IF NOT EXISTS payment_routes_by_account ON payment_routes(card_account_id);
CREATE TABLE IF NOT EXISTS archived_cards(last4 TEXT PRIMARY KEY) STRICT;
CREATE TABLE IF NOT EXISTS card_aliases(
  alias TEXT PRIMARY KEY, last4 TEXT NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS card_aliases_by_card ON card_aliases(last4);
CREATE TABLE IF NOT EXISTS direct_debits(
  id INTEGER PRIMARY KEY, account_id INTEGER NOT NULL REFERENCES accounts(id),
  merchant TEXT NOT NULL, category TEXT NOT NULL,
  day INTEGER NOT NULL CHECK(day BETWEEN 1 AND 31),
  cents INTEGER CHECK(cents > 0),
  automatic INTEGER NOT NULL CHECK(automatic IN (0,1) AND (automatic=0 OR cents IS NOT NULL)),
  active INTEGER NOT NULL CHECK(active IN (0,1)),
  active_from TEXT NOT NULL, next_due TEXT
) STRICT;
CREATE TABLE IF NOT EXISTS direct_debit_months(
  debit_id INTEGER NOT NULL REFERENCES direct_debits(id),
  month TEXT NOT NULL, payment_id INTEGER NOT NULL REFERENCES payments(id),
  merchant_key TEXT NOT NULL, account_id INTEGER NOT NULL REFERENCES accounts(id),
  due_on TEXT NOT NULL, cents INTEGER NOT NULL CHECK(cents > 0),
  PRIMARY KEY(debit_id,month), UNIQUE(payment_id)
) STRICT;
