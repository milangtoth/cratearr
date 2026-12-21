-- M3: requests (docs/04-data-model.md §2). Status numbers are Seerr's.

CREATE TABLE media (
  id           INTEGER PRIMARY KEY,
  media_type   TEXT NOT NULL CHECK (media_type IN ('artist','album')),
  artist_id    INTEGER REFERENCES media(id) ON DELETE CASCADE,  -- albums only
  title        TEXT NOT NULL,
  image        TEXT,
  release_date TEXT,              -- albums, YYYY-MM-DD
  album_type   TEXT,
  mbid         TEXT,              -- NULL until resolved
  deezer_id    INTEGER,
  apple_id     INTEGER,
  status       INTEGER NOT NULL DEFAULT 1,  -- MediaStatus
  server_id    INTEGER,           -- the Lidarr server that has it
  lidarr_id    INTEGER,           -- its id there
  created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ')),
  updated_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ'))
) STRICT;
CREATE UNIQUE INDEX media_mbid   ON media(media_type, mbid)      WHERE mbid IS NOT NULL;
CREATE UNIQUE INDEX media_deezer ON media(media_type, deezer_id) WHERE deezer_id IS NOT NULL;
CREATE UNIQUE INDEX media_apple  ON media(media_type, apple_id)  WHERE apple_id IS NOT NULL;
CREATE INDEX media_artist ON media(artist_id);

CREATE TABLE media_request (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  media_id     INTEGER NOT NULL REFERENCES media(id) ON DELETE CASCADE,  -- the artist
  monitor      TEXT CHECK (monitor IN ('all','future')),  -- NULL: only the albums in request_album
  status       INTEGER NOT NULL,  -- MediaRequestStatus
  requested_by INTEGER NOT NULL REFERENCES user(id) ON DELETE CASCADE,
  modified_by  INTEGER REFERENCES user(id) ON DELETE SET NULL,
  -- NULL: whatever the server's settings say when it is sent
  server_id    INTEGER,
  quality_profile_id  INTEGER,
  metadata_profile_id INTEGER,
  root_folder  TEXT,
  tags         TEXT,              -- JSON array of Lidarr tag ids
  fulfillment_state TEXT NOT NULL DEFAULT 'none',
  fulfillment_error TEXT,
  created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ')),
  updated_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ'))
) STRICT;
CREATE INDEX media_request_status ON media_request(status);
CREATE INDEX media_request_media  ON media_request(media_id);
CREATE INDEX media_request_user   ON media_request(requested_by);

CREATE TABLE request_album (
  request_id INTEGER NOT NULL REFERENCES media_request(id) ON DELETE CASCADE,
  media_id   INTEGER NOT NULL REFERENCES media(id) ON DELETE CASCADE,
  PRIMARY KEY (request_id, media_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX request_album_media ON request_album(media_id);

-- Work that must survive a restart. A row is deleted once its work is done.
CREATE TABLE job (
  id         INTEGER PRIMARY KEY,
  kind       TEXT NOT NULL,       -- send | push
  request_id INTEGER REFERENCES media_request(id) ON DELETE CASCADE,
  payload    TEXT,                -- JSON
  run_after  INTEGER NOT NULL,    -- unix seconds
  attempts   INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX job_due ON job(kind, run_after);
CREATE UNIQUE INDEX job_send ON job(request_id) WHERE kind = 'send';
