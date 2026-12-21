-- M2: answers of the metadata providers (docs/03-architecture.md §4).

CREATE TABLE provider_cache (
  key        TEXT PRIMARY KEY,   -- version|provider|method|argument
  value      TEXT NOT NULL,      -- JSON
  fetched_at INTEGER NOT NULL,   -- unix seconds
  ttl_secs   INTEGER NOT NULL    -- older rows are still served, but refreshed
) STRICT, WITHOUT ROWID;
CREATE INDEX provider_cache_age ON provider_cache(fetched_at);
