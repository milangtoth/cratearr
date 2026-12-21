-- M4: availability sync. Only adds, so 0.3.1 still runs on this schema.

-- When each scheduled job last ran. Written by the scheduler.
CREATE TABLE job_state (
  id          TEXT PRIMARY KEY,
  last_run_at INTEGER,            -- unix seconds
  last_error  TEXT
) STRICT, WITHOUT ROWID;

-- Where polling Lidarr's history left off, per server.
CREATE TABLE sync_cursor (
  server_id     INTEGER PRIMARY KEY,
  history_since TEXT NOT NULL      -- ISO time, as Lidarr wants it
) STRICT, WITHOUT ROWID;

CREATE INDEX media_server ON media(server_id, media_type);
