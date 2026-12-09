-- Initial schema for till (user_version = 1)

CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE recurring (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    amount      INTEGER NOT NULL,
    currency    TEXT    NOT NULL,
    note        TEXT    NOT NULL,
    category    TEXT,
    cadence     TEXT    NOT NULL,
    next_due_on TEXT    NOT NULL,
    active      INTEGER NOT NULL DEFAULT 1,
    created_at  INTEGER NOT NULL
);

CREATE TABLE transactions (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    occurred_on   TEXT    NOT NULL,
    orig_amount   INTEGER NOT NULL,
    orig_currency TEXT    NOT NULL,
    base_amount   INTEGER NOT NULL,
    base_currency TEXT    NOT NULL,
    fx_rate       REAL    NOT NULL DEFAULT 1.0,
    note          TEXT    NOT NULL DEFAULT '',
    category      TEXT,
    recurring_id  INTEGER REFERENCES recurring(id) ON DELETE SET NULL,
    created_at    INTEGER NOT NULL,
    deleted_at    INTEGER
);

CREATE INDEX idx_tx_occurred ON transactions(occurred_on) WHERE deleted_at IS NULL;
CREATE INDEX idx_tx_category ON transactions(category)    WHERE deleted_at IS NULL;

CREATE VIEW active_transactions AS
SELECT * FROM transactions WHERE deleted_at IS NULL;

CREATE TABLE goals (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    name          TEXT    NOT NULL UNIQUE,
    target_amount INTEGER NOT NULL,
    saved_amount  INTEGER NOT NULL DEFAULT 0,
    deadline_on   TEXT,
    created_at    INTEGER NOT NULL
);

CREATE TABLE fx_cache (
    base_currency  TEXT    NOT NULL,
    quote_currency TEXT    NOT NULL,
    rate           REAL    NOT NULL,
    fetched_at     INTEGER NOT NULL,
    PRIMARY KEY (base_currency, quote_currency)
);
