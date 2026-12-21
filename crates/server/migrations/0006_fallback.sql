-- M5: the yt-dlp fallback. Only adds, so 0.4.0 still runs on this schema.

-- When the request entered its fulfillment state (unix seconds), for the
-- triggers that wait for hours or days. NULL: use created_at.
ALTER TABLE media_request ADD COLUMN fulfillment_since INTEGER;

-- One fallback job per album and try.
CREATE TABLE download_job (
  id             INTEGER PRIMARY KEY,
  request_id     INTEGER REFERENCES media_request(id) ON DELETE SET NULL,
  album_media_id INTEGER NOT NULL REFERENCES media(id) ON DELETE CASCADE,
  -- matching | review | queued | downloading | tagging | importing | done | failed | cancelled
  state          TEXT NOT NULL,
  trigger        TEXT NOT NULL DEFAULT 'manual',  -- manual | unmapped | unreachable | notGrabbed
  wanted         TEXT,                            -- JSON: the provider's track list
  meta           TEXT,                            -- JSON: genre, label, cover address
  candidates     TEXT,                            -- JSON: what the matching found
  chosen         INTEGER,                         -- index in candidates
  match_score    REAL,
  codec          TEXT,
  bitrate_kbps   INTEGER,
  placement      TEXT,                            -- lidarr | standalone
  progress       REAL NOT NULL DEFAULT 0,
  tracks_total   INTEGER NOT NULL DEFAULT 0,
  tracks_done    INTEGER NOT NULL DEFAULT 0,
  last_error     TEXT,
  reviewed_by    INTEGER REFERENCES user(id) ON DELETE SET NULL,
  -- Lidarr's track files of the album before the hand-off, and those that are ours
  trackfiles_before TEXT,
  trackfile_ids  TEXT,
  lossy          INTEGER NOT NULL DEFAULT 0,
  -- The last import command we gave Lidarr, so a restart asks about it first
  import_command INTEGER,
  -- Lidarr did not answer: try again then (unix seconds), at most a few times
  retry_at       INTEGER,
  attempts       INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ')),
  updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ'))
) STRICT;
CREATE INDEX download_job_state ON download_job(state);
CREATE INDEX download_job_album ON download_job(album_media_id);
-- Two jobs for one album never run at the same time.
CREATE UNIQUE INDEX download_job_active ON download_job(album_media_id)
  WHERE state IN ('matching', 'review', 'queued', 'downloading', 'tagging', 'importing');

-- Every way a request was fulfilled (docs/04).
CREATE TABLE fulfillment_attempt (
  id             INTEGER PRIMARY KEY,
  request_id     INTEGER NOT NULL REFERENCES media_request(id) ON DELETE CASCADE,
  album_media_id INTEGER REFERENCES media(id) ON DELETE CASCADE,
  job_id         INTEGER,
  source         TEXT NOT NULL,      -- lidarr | youtube_music
  trigger        TEXT NOT NULL,      -- approval | unmapped | unreachable | not_grabbed | manual | retry
  outcome        TEXT NOT NULL,      -- pending | ok | retryable_error | error
  detail         TEXT,
  created_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ'))
) STRICT;
CREATE INDEX fulfillment_attempt_request ON fulfillment_attempt(request_id);
CREATE INDEX fulfillment_attempt_job ON fulfillment_attempt(job_id);
