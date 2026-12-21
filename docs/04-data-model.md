# 04: Data model (SQLite)

Adapted from Seerr's TypeORM entities (01 §2). Conventions:

- `INTEGER PRIMARY KEY` ids.
- Timestamps are `TEXT` ISO-8601 UTC (`strftime('%Y-%m-%dT%H:%M:%fZ')`).
- Enums are stored as `INTEGER` with **Seerr's numeric values** where Seerr has
  the enum, otherwise as `TEXT` with a `CHECK` constraint.
- `STRICT` tables, and `foreign_keys=ON`.

The schema below is the target for M1–M8. The M0 migration is intentionally
empty; each milestone adds its own migration.

## 1. Enums

```text
MediaType            'artist' | 'album'
MediaStatus          1 UNKNOWN, 2 PENDING, 3 PROCESSING, 4 PARTIALLY_AVAILABLE,
                     5 AVAILABLE, 6 BLOCKLISTED, 7 DELETED                 (= Seerr)
MediaRequestStatus   1 PENDING, 2 APPROVED, 3 DECLINED, 4 FAILED, 5 COMPLETED  (= Seerr)
RequestType          'artist'          whole artist, monitor mode applies
                     'albums'          selected albums of an artist
                     'album'           single album request from an album page
MonitorMode          'all' | 'future' | 'none'   (+ selected albums → albumsToMonitor)
FulfillmentState     'none'            not approved yet / nothing to do
                     'resolving'       MBID resolver running
                     'needs_mapping'   resolver gave up or confidence low (admin action)
                     'queued'          send_to_lidarr job pending
                     'retrying'        Lidarr unreachable / metadata unavailable, backoff
                     'sent'            accepted by Lidarr, waiting for grab/import
                     'fallback_queued' 'fallback_review' 'fallback_downloading'
                     'fallback_done'   'fallback_failed'
                     'done'            imported / available
FulfillmentSource    'lidarr' | 'youtube_music' | 'manual'
Placement            'lidarr' | 'standalone'
UserType             1 PLEX, 2 LOCAL, 3 JELLYFIN, 4 EMBY, 5 SUBSONIC, 6 OIDC  (= Seerr + 5, 6)
IssueType            1 AUDIO_QUALITY, 2 WRONG_RELEASE, 3 MISSING_TRACKS, 4 OTHER, 5 TAGS
IssueStatus          1 OPEN, 2 RESOLVED                                      (= Seerr)
```

**Why `fulfillment_state` is separate from `MediaRequestStatus`.** It keeps
Seerr's request status semantics (and the copied UI's badge logic) intact.
"Needs mapping" is an APPROVED request whose fulfillment is blocked. It isn't a
new request status. The UI shows `fulfillment_state` as a secondary badge.

## 2. Tables

```sql
-- users / auth ---------------------------------------------------------------
-- Later migrations add columns here: quotas (M3), Plex and Subsonic ids (M7),
-- password reset and notification settings (M8). There is no user_settings table.
CREATE TABLE user (
  id               INTEGER PRIMARY KEY AUTOINCREMENT,  -- id 1 is the owner; ids are never reused
  email            TEXT COLLATE NOCASE,                -- name for local sign-in; never used to match accounts
  username         TEXT,                               -- display name
  password_hash    TEXT,                               -- argon2id; NULL = no local sign-in
  user_type        INTEGER NOT NULL,                   -- Seerr UserType, plus 6 = OIDC
  permissions      INTEGER NOT NULL DEFAULT 0,
  jellyfin_user_id TEXT,
  jellyfin_username TEXT,
  oidc_issuer      TEXT,
  oidc_subject     TEXT,
  locale           TEXT NOT NULL DEFAULT '',
  discover_region  TEXT NOT NULL DEFAULT '',
  created_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ')),
  updated_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ'))
) STRICT;
CREATE UNIQUE INDEX user_email    ON user(email)            WHERE email IS NOT NULL;
CREATE UNIQUE INDEX user_jellyfin ON user(jellyfin_user_id) WHERE jellyfin_user_id IS NOT NULL;
CREATE UNIQUE INDEX user_oidc     ON user(oidc_issuer, oidc_subject) WHERE oidc_subject IS NOT NULL;

CREATE TABLE session (
  id         TEXT PRIMARY KEY,   -- HMAC of the cookie's token, so a backup holds no usable session
  user_id    INTEGER NOT NULL REFERENCES user(id) ON DELETE CASCADE,
  expires_at INTEGER NOT NULL,   -- unix seconds
  created_at INTEGER NOT NULL
) STRICT;
CREATE INDEX session_user    ON session(user_id);
CREATE INDEX session_expires ON session(expires_at);

CREATE TABLE user_push_subscription (
  id INTEGER PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES user(id) ON DELETE CASCADE,
  endpoint TEXT NOT NULL, p256dh TEXT NOT NULL, auth TEXT NOT NULL, user_agent TEXT,
  created_at TEXT NOT NULL, UNIQUE(endpoint, user_id)
) STRICT;

-- settings (replaces Seerr settings.json) -------------------------------------
CREATE TABLE settings (
  section    TEXT PRIMARY KEY,   -- main | login | lidarr | internal
  value      TEXT NOT NULL,      -- JSON; values from environment variables are never stored
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ'))
) STRICT;

-- media ------------------------------------------------------------------------
CREATE TABLE media (
  id            INTEGER PRIMARY KEY,
  media_type    TEXT NOT NULL CHECK (media_type IN ('artist','album')),
  parent_id     INTEGER REFERENCES media(id) ON DELETE CASCADE,   -- album → its primary artist
  title         TEXT NOT NULL,          -- denormalized for lists/notifications
  sort_title    TEXT,
  deezer_id     INTEGER, apple_id INTEGER, discogs_id INTEGER,
  lastfm_url    TEXT,
  mbid          TEXT,                   -- artist or release-group MBID; set at once for Lidarr results, else NULL until resolved
  mbid_source   TEXT, mbid_confidence INTEGER,
  upc           TEXT,                   -- albums
  release_date  TEXT, record_type TEXT, -- albums: album|ep|single|compile
  image_url     TEXT,
  status            INTEGER NOT NULL DEFAULT 1,   -- MediaStatus, primary Lidarr
  status_secondary  INTEGER NOT NULL DEFAULT 1,   -- Seerr status4k → secondary (e.g. lossless) instance
  service_id INTEGER, service_id_secondary INTEGER,               -- which Lidarr instance
  lidarr_id INTEGER, lidarr_id_secondary INTEGER,                 -- Lidarr artistId / albumId
  lidarr_slug TEXT, lidarr_slug_secondary TEXT,
  fulfillment_source TEXT,             -- source of the files we know about
  quality TEXT,                        -- e.g. "FLAC 16/44.1", "Opus ~160 kbps"
  is_lossy_fallback INTEGER NOT NULL DEFAULT 0,  -- drives "Fallback (lossy)" badge
  rating_key TEXT, jellyfin_media_id TEXT, subsonic_id TEXT,      -- media server ids (M7)
  media_added_at TEXT, last_album_change TEXT,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX media_deezer   ON media(media_type, deezer_id)  WHERE deezer_id  IS NOT NULL;
CREATE UNIQUE INDEX media_apple    ON media(media_type, apple_id)   WHERE apple_id   IS NOT NULL;
CREATE UNIQUE INDEX media_mbid     ON media(media_type, mbid)       WHERE mbid       IS NOT NULL;
CREATE        INDEX media_status   ON media(status);
CREATE        INDEX media_parent   ON media(parent_id);

-- A row has a Deezer ID, an MBID, or both. When the resolver finds an MBID that
-- another row already has, the two rows are merged in one transaction: requests move
-- to the older row, which also takes over the missing IDs.

-- MBID crosswalk cache (independent of media rows; reused across requests)
CREATE TABLE mbid_mapping (
  provider TEXT NOT NULL, provider_id TEXT NOT NULL, entity TEXT NOT NULL,  -- artist|album
  mbid TEXT,                           -- NULL = negative cache
  confidence INTEGER NOT NULL, source TEXT NOT NULL,   -- cache|wikidata|lastfm|musicbrainz|lidarr|manual
  candidates TEXT,                     -- JSON (for needs_mapping UI)
  next_attempt_at TEXT, attempts INTEGER NOT NULL DEFAULT 0,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (provider, provider_id, entity)
) STRICT;

-- requests -----------------------------------------------------------------------
CREATE TABLE media_request (
  id            INTEGER PRIMARY KEY,
  media_id      INTEGER NOT NULL REFERENCES media(id) ON DELETE CASCADE,  -- artist (artist/albums) or album
  request_type  TEXT NOT NULL CHECK (request_type IN ('artist','albums','album')),
  monitor       TEXT CHECK (monitor IN ('all','future','none')),           -- artist/albums only
  status        INTEGER NOT NULL,      -- MediaRequestStatus
  requested_by  INTEGER NOT NULL REFERENCES user(id) ON DELETE CASCADE,
  modified_by   INTEGER REFERENCES user(id) ON DELETE SET NULL,
  is_secondary  INTEGER NOT NULL DEFAULT 0,   -- Seerr is4k
  server_id INTEGER, quality_profile_id INTEGER, metadata_profile_id INTEGER,
  root_folder TEXT, tags TEXT,               -- Seerr encoding: CSV, 'none' = explicit empty
  is_auto_request INTEGER NOT NULL DEFAULT 0, ignore_quota INTEGER NOT NULL DEFAULT 0,
  fulfillment_state TEXT NOT NULL DEFAULT 'none',
  fulfillment_error TEXT, fulfillment_updated_at TEXT,
  allow_fallback INTEGER NOT NULL DEFAULT 1,  -- requester/admin may opt out per request
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX request_status ON media_request(status);
CREATE INDEX request_media  ON media_request(media_id);
CREATE INDEX request_user   ON media_request(requested_by, created_at);
CREATE INDEX request_fstate ON media_request(fulfillment_state);

-- Seerr SeasonRequest → selected albums of an artist request
CREATE TABLE request_album (
  id INTEGER PRIMARY KEY,
  request_id INTEGER NOT NULL REFERENCES media_request(id) ON DELETE CASCADE,
  album_media_id INTEGER NOT NULL REFERENCES media(id) ON DELETE CASCADE,
  status INTEGER NOT NULL DEFAULT 1,        -- MediaRequestStatus
  fulfillment_state TEXT NOT NULL DEFAULT 'none',
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
  UNIQUE(request_id, album_media_id)
) STRICT;

-- fulfillment / downloads -------------------------------------------------------
CREATE TABLE fulfillment_attempt (          -- audit trail per request (and album)
  id INTEGER PRIMARY KEY,
  request_id INTEGER NOT NULL REFERENCES media_request(id) ON DELETE CASCADE,
  album_media_id INTEGER REFERENCES media(id) ON DELETE CASCADE,
  source TEXT NOT NULL,                     -- lidarr | youtube_music
  trigger TEXT NOT NULL,                    -- approval | unmapped | unreachable | not_grabbed | manual | retry
  outcome TEXT NOT NULL,                    -- pending | ok | retryable_error | error
  detail TEXT, created_at TEXT NOT NULL
) STRICT;

CREATE TABLE download_job (                 -- yt-dlp jobs (one per album)
  id INTEGER PRIMARY KEY,
  request_id INTEGER REFERENCES media_request(id) ON DELETE SET NULL,
  album_media_id INTEGER NOT NULL REFERENCES media(id) ON DELETE CASCADE,
  state TEXT NOT NULL,                      -- matching|review|queued|downloading|tagging|importing|done|failed|cancelled
  source TEXT NOT NULL DEFAULT 'youtube_music',
  source_url TEXT,                          -- OLAK5uy_ playlist or per-track
  match_score REAL, match_detail TEXT,      -- JSON candidates + per-track scores
  codec TEXT, bitrate_kbps INTEGER,
  placement TEXT,                           -- lidarr | standalone
  output_path TEXT,
  progress REAL NOT NULL DEFAULT 0, tracks_total INTEGER, tracks_done INTEGER NOT NULL DEFAULT 0,
  attempts INTEGER NOT NULL DEFAULT 0, last_error TEXT,
  reviewed_by INTEGER REFERENCES user(id) ON DELETE SET NULL,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX download_job_state ON download_job(state);

CREATE TABLE download_track (
  id INTEGER PRIMARY KEY,
  job_id INTEGER NOT NULL REFERENCES download_job(id) ON DELETE CASCADE,
  disc INTEGER NOT NULL DEFAULT 1, position INTEGER NOT NULL,
  title TEXT NOT NULL, isrc TEXT, duration_s INTEGER,
  source_url TEXT, source_duration_s INTEGER, score REAL,
  state TEXT NOT NULL, file_path TEXT, codec TEXT, bitrate_kbps INTEGER
) STRICT;

-- generic persisted job queue (03 §7) -------------------------------------------
CREATE TABLE job (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL,                       -- send_to_lidarr | resolve_mbid | fallback_* | notify
  payload TEXT NOT NULL,                    -- JSON
  dedupe_key TEXT,                          -- e.g. "send_to_lidarr:42"
  run_after TEXT NOT NULL, attempts INTEGER NOT NULL DEFAULT 0, max_attempts INTEGER NOT NULL DEFAULT 8,
  locked_until TEXT, last_error TEXT,
  created_at TEXT NOT NULL
) STRICT;
CREATE INDEX job_due ON job(run_after) WHERE locked_until IS NULL;
CREATE UNIQUE INDEX job_dedupe ON job(dedupe_key) WHERE dedupe_key IS NOT NULL;

-- issues -------------------------------------------------------------------------
CREATE TABLE issue (
  id INTEGER PRIMARY KEY, issue_type INTEGER NOT NULL, status INTEGER NOT NULL DEFAULT 1,
  media_id INTEGER NOT NULL REFERENCES media(id) ON DELETE CASCADE,
  problem_album_media_id INTEGER REFERENCES media(id) ON DELETE SET NULL,  -- Seerr problemSeason
  problem_track INTEGER NOT NULL DEFAULT 0,                                -- Seerr problemEpisode
  created_by INTEGER NOT NULL REFERENCES user(id) ON DELETE CASCADE,
  modified_by INTEGER REFERENCES user(id) ON DELETE SET NULL,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL
) STRICT;
CREATE TABLE issue_comment (
  id INTEGER PRIMARY KEY, issue_id INTEGER NOT NULL REFERENCES issue(id) ON DELETE CASCADE,
  user_id INTEGER NOT NULL REFERENCES user(id) ON DELETE CASCADE,
  message TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL
) STRICT;

-- misc carried over from Seerr ---------------------------------------------------
CREATE TABLE blocklist (
  id INTEGER PRIMARY KEY, media_type TEXT NOT NULL, deezer_id INTEGER NOT NULL, title TEXT,
  user_id INTEGER REFERENCES user(id) ON DELETE SET NULL,
  media_id INTEGER UNIQUE REFERENCES media(id) ON DELETE CASCADE,
  blocklisted_tags TEXT, created_at TEXT NOT NULL, UNIQUE(media_type, deezer_id)
) STRICT;
CREATE TABLE discover_slider (
  id INTEGER PRIMARY KEY, type INTEGER NOT NULL, "order" INTEGER NOT NULL,
  is_built_in INTEGER NOT NULL DEFAULT 0, enabled INTEGER NOT NULL DEFAULT 1,
  title TEXT, data TEXT, created_at TEXT NOT NULL, updated_at TEXT NOT NULL
) STRICT;
CREATE TABLE override_rule (
  id INTEGER PRIMARY KEY, lidarr_service_id INTEGER,
  users TEXT, genre TEXT,                    -- CSV, like Seerr
  quality_profile_id INTEGER, metadata_profile_id INTEGER, root_folder TEXT, tags TEXT,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL
) STRICT;

-- provider cache (03 §4) --------------------------------------------------------
CREATE TABLE provider_cache (
  key TEXT PRIMARY KEY,                      -- blake3(provider|method|args), hex
  provider TEXT NOT NULL,
  value BLOB NOT NULL,                       -- zstd-compressed JSON
  fetched_at INTEGER NOT NULL,               -- unix seconds
  ttl_secs INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
CREATE INDEX provider_cache_age ON provider_cache(fetched_at);
```

## 3. Permissions (bitmask, signed 32-bit safe)

| Value | Seerr name | Cratearr meaning |
|---|---|---|
| 2 | ADMIN | same |
| 4 | MANAGE_SETTINGS | same |
| 8 | MANAGE_USERS | same |
| 16 | MANAGE_REQUESTS | same (also reviews fallback matches and maps MBIDs) |
| 32 | REQUEST | request anything |
| 64 | VOTE | same (unused) |
| 128 | AUTO_APPROVE | same |
| 256 | AUTO_APPROVE_MOVIE | **AUTO_APPROVE_ALBUM** |
| 512 | AUTO_APPROVE_TV | **AUTO_APPROVE_ARTIST** |
| 1024 / 2048 / 4096 | REQUEST_4K / _MOVIE / _TV | **REQUEST_SECONDARY / _ALBUM / _ARTIST** |
| 8192 | REQUEST_ADVANCED | same (profiles, root folder, tags, instance) |
| 16384 | REQUEST_VIEW | same |
| 32768 / 65536 / 131072 | AUTO_APPROVE_4K / _MOVIE / _TV | **AUTO_APPROVE_SECONDARY / _ALBUM / _ARTIST** |
| 262144 | REQUEST_MOVIE | **REQUEST_ALBUM** |
| 524288 | REQUEST_TV | **REQUEST_ARTIST** |
| 1048576 / 2097152 / 4194304 | MANAGE/VIEW/CREATE_ISSUES | same |
| 8388608 / 16777216 / 33554432 | AUTO_REQUEST / _MOVIE / _TV | reserved (future "follow artist → auto-request") |
| 67108864 | RECENT_VIEW | same |
| 134217728 | WATCHLIST_VIEW | reserved |
| 268435456 | MANAGE_BLOCKLIST | same |
| **536870912** | *(unused in Seerr)* | **REQUEST_FALLBACK**: may trigger "Fetch via fallback" |
| 1073741824 | VIEW_BLOCKLIST | same |
| 2^31 | — | **never use** (JS signed 32-bit) |

## 4. Quota rules (port of `User.getQuota`)

- `album_quota_*` counts album requests **plus** albums in `request_album` of
  `albums`-type requests. This matches Seerr counting TV seasons.
- `artist_quota_*` counts `artist`-type requests (a whole-artist request is the
  expensive one).
- Excluded: DECLINED requests and `ignore_quota = 1`. Users with `MANAGE_USERS`
  bypass. `ignore_quota` is accepted only from `MANAGE_REQUESTS` users and
  only when a limit is set.
- Defaults live in `settings.main.defaultQuotas.{artist,album}`.

## 5. Seerr → Cratearr mapping summary

| Seerr | Cratearr |
|---|---|
| Media(movie) | media(album) |
| Media(tv) | media(artist) |
| Season | media(album) with `parent_id` → artist (status per album) |
| MediaRequest(movie) | media_request(request_type='album') |
| MediaRequest(tv) + SeasonRequest | media_request(request_type='artist' or 'albums') + request_album |
| status4k / is4k / serviceId4k | status_secondary / is_secondary / service_id_secondary |
| languageProfileId | metadata_profile_id |
| externalServiceId | lidarr_id |
| tmdbId / tvdbId / imdbId | deezer_id / apple_id / discogs_id (+ mbid nullable) |
| Session (express-session JSON) | session (typed columns) |
| settings.json | settings table |
| (none) | mbid_mapping, fulfillment_attempt, download_job, download_track, job, provider_cache |
