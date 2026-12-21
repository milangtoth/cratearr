# 03: Architecture

## 0. Language: Rust (not Go)

Phases 1–2 turned up no reason to prefer Go:

- No dependency forces Go. Every integration is HTTP/JSON (Lidarr, Deezer,
  iTunes, Last.fm, Discogs, Wikidata, Plex, Jellyfin, Subsonic) or a
  subprocess (yt-dlp, ffmpeg). Both languages handle these equally well.
- Audio tagging is the one domain library we need. Rust has `lofty`
  (pure Rust; ID3v2, MP4, Vorbis/Opus, FLAC). Go's options (`dhowden/tag`) are
  read-only, so we would have to shell out to another tool.
- The memory budget (~50 MB idle) is easier to hit without a GC. Compile-time
  checked SQL (`sqlx::query!`) catches schema drift from porting Seerr's large
  query surface.
- Go would compile faster and has a lower barrier for contributors. We accept that cost.

Decision: **Rust** (Axum 0.8, Tokio, SQLx/SQLite, reqwest/rustls, serde, tracing).

## 1. Components

```
                    ┌────────────────────────── cratearr (single binary) ───────────────────────────┐
 Browser ──HTTP──►  │ axum router                                                                   │
  (React SPA,       │  ├─ /api/v1/*  handlers ──► services ──► sqlx (SQLite, WAL)  ◄─ /data         │
   embedded via     │  ├─ /api/v1/webhook/lidarr  (Lidarr Connect)                                  │
   rust-embed)      │  ├─ /imageproxy    (artwork cache on disk, /data/cache/images)                │
                    │  ├─ /api-docs      (utoipa → OpenAPI JSON + Swagger UI)                        │
                    │  └─ /*             SPA fallback → index.html                                  │
                    │                                                                               │
                    │  metadata ──► Lidarr search · Deezer · iTunes · Last.fm · Discogs (+TTL cache) │
                    │  resolver ──► Lidarr lookup · Wikidata                                      │
                    │  fulfillment ─► LidarrFulfiller ──► Lidarr API v1                             │
                    │              └► YtDlpFulfiller ──► yt-dlp + deno + ffmpeg ──► lofty tags      │
                    │  scheduler (cron jobs) · job queue (persisted) · notifier (agents)            │
                    └───────────────────────────────────────────────────────────────────────────────┘
```

## 2. Cargo workspace / module layout

```
crates/
  server/      bin "cratearr": axum app, routes, auth/session, settings, scheduler,
               request lifecycle, notification dispatch, embedded web assets
  core/        shared domain types: enums (MediaStatus, MediaRequestStatus, Permission,
               Notification, FulfillmentState…), ids, errors, http client builder
               (timeouts, retries with jitter, rate limiter), TTL cache trait
  metadata/    Lidarr, Deezer, iTunes and Last.fm answers as shared types
  lidarr/      typed Lidarr v1 client + webhook payload types
  fallback/    yt-dlp runner, YT Music matcher, tagger (lofty), placement/hand-off
  mediaserver/ Jellyfin login (M1); Plex, Emby, Subsonic/Navidrome (M7)
web/           React + Vite frontend (copied/adapted from Seerr)
```

Dependency direction: `server → {fallback, mediaserver} → metadata → lidarr → core`.
Only `server` knows about the DB schema. The library crates return plain
structs, so we can test them with recorded HTTP fixtures (`wiremock`, dev-only).

## 3. Cross-cutting: the HTTP client policy (`core::http`)

Every external client is built from one `ClientPolicy`:

| Concern | Default |
|---|---|
| Connect / total timeout | 5 s / 20 s (Lidarr: settings `apiRequestTimeout`, like Seerr) |
| Retries | 2, on connect errors, 429, 502/503/504. Exponential backoff with **full jitter**. `Retry-After` is honoured. A call that changes something retries only if it never connected. |
| Rate limit | Token bucket per provider (Deezer 50/5 s, Discogs 60/min, Wikidata 1/s, MusicBrainz 1/s, iTunes 20/min). Shared across tasks. |
| Circuit breaker | Opens after 5 consecutive failures for 60 s. While open, calls fail fast and the cache serves stale data. |
| User-Agent | `Cratearr/<version> (+https://github.com/milangtoth/cratearr)`. Never user data. |

M1 has the timeouts, retries and User-Agent. The rate limits and the circuit
breaker come with the metadata providers in M2, and the cached fallback for
Lidarr profiles in M3, when requests first use them.

We implement this with a small middleware around `reqwest` (~200 lines)
instead of pulling in `reqwest-middleware`, `governor` and `backoff`, which
keeps the dependency count down.

## 4. Metadata layer

`crates/metadata` has one plain struct or module per provider (`lidarr`,
`deezer`, `itunes`, `lastfm`) that turns its answers into shared types.
`crates/server/src/catalog.rs` decides whom to ask and caches the answers. We
planned a `MetadataProvider` trait, but the providers share too few methods for
it to help.

- **Search asks Lidarr first** (`/search`, called by the server so the API key
  never reaches the browser), then Deezer, then iTunes. It moves on when a source
  fails, has an open circuit, or, for Lidarr, takes longer than 3 s. A slow
  Lidarr request goes on in the background and fills the cache. Lidarr's search
  has no pages and returns 10 to 20 results. Every result page comes from one
  source, so pages never mix identities. The response names the source.
- **Detail pages** use the provider in the item's ID: `mbid:<uuid>` from Lidarr,
  `deezer:<id>` or `apple:<id>`. Discover uses Deezer (country chart
  playlists, genres), Apple (new releases) and Last.fm, because Lidarr has no charts. Last.fm fills in a missing biography or genres.
- **What Lidarr lacks.** Its lookups have no discography and no track lists. Its
  artists link to their Deezer page, so the discography and related artists
  come from there. Without a link, we show the albums that a Lidarr search for the
  artist's name finds, filtered by artist ID.
- **Track lists** of a Lidarr album come from Deezer: the album with the same
  title in the discography of the linked artist. The API and the page say so
  (`tracksSource`). This is the only match on a name, and it is for display only.
  Everywhere else, identity comes from explicit IDs and links. Requests must never
  use this match.
- **Editions.** Lidarr preselects the release with the most tracks, which can be a
  box set. The album page shows the most common track count instead.
- **Cache** (`provider_cache` table, see 04). TTLs: search 1 h, artist, album,
  discography and related artists 24 h, Last.fm 7 d. **Stale-while-revalidate**:
  old rows are served at once and refreshed in the background (like Seerr's
  `getRolling`), so a provider outage degrades gracefully. The same question
  asked twice at once is sent once. A cached search takes about 2 ms, so there
  is no second cache in memory.
- **Images** go through `/imageproxy?url=…`, for signed-in users and a fixed list
  of hosts. Files live in `/data/cache/images`.
- A daily task deletes rows and images older than 30 days, and the oldest images
  above 1 GB.
- Cratearr never calls MusicBrainz or `api.lidarr.audio` to browse. A test records every
  host name and fails on an unexpected one.

## 5. MBID resolver (`server/src/resolve.rs`)

It runs only while a request is sent, never from browse paths. Music found through
Lidarr already has its MBID and skips it. A wrong match would download the wrong
music, so there is no score and no threshold: a match is certain or a person decides.

- **Artist**: the artists that a Lidarr lookup of the name returns carry MusicBrainz'
  links. Exactly one of them must link to the Deezer or Apple Music page that was
  picked. If two do (it happens: Omega, Deezer 13654), nobody is trusted. If none
  does, Wikidata is asked for the same ID. The name alone never counts.
- **Album**: among the albums of the resolved artist, the one with the same title,
  first in full and then without edition words ("(Remastered 2009)", "- EP"). Several are
  narrowed down by type, then year (±1). The type or the year must agree as well.
  Otherwise Wikidata, by the Deezer or Apple album ID.
- Everything else gets `fulfillment_state = needs_mapping`. An admin chooses among
  live candidates or enters an MBID, which Lidarr must know. Albums must be by the
  request's artist.

If Lidarr doesn't answer, the request is retried. If Wikidata doesn't, a person decides.
Last.fm and MusicBrainz itself are not used. If a found MBID belongs to another `media`
row already, the two rows are merged.

## 6. Lidarr client (`crates/lidarr`)

A small typed client for the calls that are needed. Errors are classified as
`Unreachable | Unauthorized | NotLidarr | Status | Exists | UnknownId | Rejected(message)`.
Lidarr's metadata server being down shows up as a 5xx status. For the sender only
`Rejected` and `Unauthorized` are final. `UnknownId` sends a matched ID back to
mapping, `Exists` means "look again", and the rest is retried.
Profiles, root folders and tags are cached for an hour, and longer while Lidarr is down.
For M4 it also reads the library (`/artist`, `/album`, which wait up to 120 s because
they can be big), `/history/since` and `/queue/details`.

Multiple instances: a list of `LidarrInstance` in settings (like Seerr's
`sonarr[]`), with `is_default` and `is_secondary`. "Secondary" plays the role of
Seerr's 4K server, for example a lossless instance. Requests can't use it yet.

## 7. Fulfillment layer

**Sending to Lidarr** (`server/src/send.rs`, the port of Seerr's `sendToSonarr`). Every
step can be repeated, so a restart simply runs it again:

1. Resolve the missing MBIDs (§5).
2. Find the artist by MBID, or add it with `addOptions.monitor` = `all`, `future` or
   `none` (selected albums). `monitorNewItems` is `all` for artist requests, else `none`.
3. While `addOptions` is not null, Lidarr is still loading the albums and would undo
   any change. The job runs again two seconds later.
4. Add requested albums that the metadata profile left out, with `addType=manual`.
5. Monitor the artist (`/artist/editor`, which also adds the tags), then the albums, and check
   that it worked. Lidarr ignores monitored albums of an unmonitored artist.
6. Search, unless `prevent_search` is on or only future albums were requested.

**The yt-dlp fallback** (M5) is the second way to fulfill a request. Matching,
downloading and tagging are in `crates/fallback` (no database, no server types:
`Fallback::find`, `download`, `tag`, `track_path`); the queue and the hand-off are in
`server/src/fallback/`:

- `worker.rs`: one loop, one album at a time. A job is a row of `download_job` and
  goes `matching → (review →) queued → downloading → tagging → importing → done`, or
  `failed` / `cancelled`. Every step can be repeated, so a restart starts a job again
  from its state: files that are already finished are found by markers in
  `.partial`, and `importing` asks Lidarr (`/trackfile`, the last command) first.
  Jobs hold no transaction while a download runs.
- `handoff.rs`: DownloadedAlbumsScan, then manual import, or the library folder
  (`standalone`). It never imports a track that has a file in Lidarr (02 §5.5).
- `tick.rs`: the job `fulfillment-tick` (every 5 minutes) that starts the three
  automatic triggers. `api.rs`: the endpoints; `view.rs`: job, lossy and download views.
- Health (`yt-dlp`, `deno`, `ffmpeg`, the folders) is checked when the feature is
  switched on, at startup and daily, never while it is off. Unavailable means no job runs.
- The lossy badge: at hand-off the trackfile ids Lidarr gave our files are stored; the
  badge clears after a sync when none of them is left.

Fallback never cancels the Lidarr path. Both can be active, and a Lidarr import that
replaces the fallback files clears the badge.

**Persisted job queue** (`server/src/jobs.rs`). Seerr's fire-and-forget `.then()` is
replaced by a `job` table (see 04). One loop per kind (`send`, `push`) runs its due
jobs one after the other. A row is deleted when its work is done, so jobs that a crash
interrupted run again. There is only one process, so no leases are needed.
Before a run the job is pushed back by 30 s, doubled for each attempt up to 10 minutes.
Requests are retried without end, notifications 12 times.

## 8. Scheduler and availability sync

**Scheduler** (`server/src/schedule.rs`). One task checks every second which jobs are due.
The schedules are fixed in the code and in UTC. There is no cron parser and no way to
edit them in M4 (so no `croner`). The API sends them as cron strings, and the UI
shows them as words ("Every 5 minutes", "Daily at 03:00 UTC"). A job never overlaps
itself: if it is still running when it is due again, that round is skipped. The last
run and the last error are kept in `job_state`; the next run is worked out from the clock.
"Run now" starts a job in the background and answers at once.

| Job id | Runs | Purpose |
|---|---|---|
| `lidarr-scan` | at startup, 03:00 daily, and when an admin saves a Lidarr server | The whole library: artists and albums with their statistics → statuses |
| `lidarr-recent-sync` | at startup, then every 5 min | `/history/since` → sync the artists that have news. Catches what a missed webhook would have said |
| `download-sync` | every minute, but it only asks Lidarr while something is on its way | `/queue/details` → progress in memory. "Run now" always asks |
| `availability-sync` | 04:00 daily | Finds music that is gone. Same code as the scan, and the two never run together |
| `cache-clean-up` | 05:00 daily | Provider cache and image cache |

Still to come: `fulfillment-tick` (M5), `mbid-resolve-retry`, `ytdlp-health` (M5) and the
media server scans (M7). `download-sync-reset` is gone: progress is not stored.

**Availability** (`server/src/sync.rs`). Lidarr is the truth, but only when it answers clearly.

- The scan reads `/artist` and `/album` (with `statistics`) and writes `media` rows
  by MBID, so music nobody requested gets a status too. Rows merge with the ones that
  requests made, as in `media.rs`. Artists carry the Deezer id from Lidarr's links.
- Album: all tracks have files = AVAILABLE, some = PARTIALLY_AVAILABLE. Artist: the
  same for its monitored albums that are out (`trackCount`; `totalTrackCount` counts
  all). `BLOCKLISTED` is never changed.
- **Deleted**: an AVAILABLE or PARTIALLY_AVAILABLE row of the asked server that
  has no files any more, or that Lidarr no longer lists, becomes DELETED. An error, a
  timeout or an empty answer never deletes anything. An artist that lists no
  albums is not trusted to have lost them. `update_statuses` keeps 7 until somebody
  requests the music again.
- Pages show Deezer ids and the library has MBIDs. An album without a row of its own is
  looked up among the albums of its artist (by MBID or Deezer id) by title, with the
  resolver's strict rule (`same_album`). One query per artist and page. The same check
  runs when a request is created, so music that is there can't be requested.
- **Requests**: a request for chosen albums is COMPLETED when all of them are
  AVAILABLE. `monitor=all` is COMPLETED when the artist is AVAILABLE and the request was
  sent. `future` has no end and stays approved. Nothing is reopened automatically.
- **Webhook**: see §9. The payload is only a hint. The handler answers at once, then
  reads the queue and syncs the artist from the payload (`artist.id`, or `artist.mbId`)
  in the background, one artist at a time.
- **Download progress** (`downloads.rs`) is a map in memory, per server, from `/queue/details`.
  Several downloads of one album are combined by size. Pages show `download`
  (`progress`, `timeLeft`, `state`, and `message` only for people who manage requests).
- A new status is only logged ("now available"). Agents come in M8.

## 9. Auth and permissions

- **Sessions**: server-side, in the `session` table. The cookie is `cratearr.sid`
  (HttpOnly, SameSite=Lax, Secure when behind HTTPS), 30-day sliding expiry.
- **API key**: `X-Api-Key`, plus optional `X-API-User`, with Seerr semantics
  (acts as user 1 by default). The Lidarr webhook endpoint
  (`POST /api/v1/webhook/lidarr?token=…`) needs no session. It has its own random
  token, made once and kept in `settings` (`internal.webhook_token`), compared in
  constant time; a wrong token is a 401. Only admins see it (Settings → Services).
  The request log leaves out the query string, so the token is not logged.
- **Local auth**: argon2id hashes (`argon2` crate). Seerr's bcrypt hashes are
  never imported, so we don't need bcrypt. Same generic error messages, plus
  per-IP and per-email login rate limiting.
- **Permission check**: a port of `hasPermission`, with ADMIN short-circuit, `0`
  always true, arrays defaulting to `and`, and 403 on failure.
- **Bitmask**: **every Seerr value stays the same** (the copied UI depends on
  them). Movie/TV-specific bits get music meanings, and the one new bit uses
  the free slot 2^29. 2^31 is off-limits because JS bitwise ops are signed
  32-bit. Full table in 04 §3.
- **Jellyfin login** (M1): `POST /Users/AuthenticateByName` on the configured
  server. Cratearr forwards the password and never stores it.
- **OIDC login** (M1, for Authentik): authorization code flow with PKCE, `state`
  and `nonce`. Users are keyed by `(issuer, sub)`, never by email, because an
  unverified email could take over an account. The `openidconnect` crate verifies
  the tokens, because hand-written JWT checks are easy to get wrong. It uses our
  own HTTP client.
- **Break-glass admin** (M1): one local account created in setup, so a Jellyfin
  or Authentik outage can't lock the admin out. Other users have no local password
  unless an admin sets one. `cratearr reset-owner-password` helps a locked-out owner.
- **First start**: whoever opens the setup page first becomes the owner, so finish
  setup before you expose Cratearr.
- **Sessions** are stored as an HMAC of the cookie's token, so a stolen backup
  holds no usable session.
- **Later** (M7): Plex PIN, Emby, Jellyfin QuickConnect, Navidrome/Subsonic.

## 10. Notifications

A port of Seerr's design: the same `Notification` bitmask values, plus three new
types in free bits: `MEDIA_NEEDS_MAPPING = 8192`, `FALLBACK_REVIEW = 16384`,
`FALLBACK_COMPLETED = 32768`. The same `shouldSendAdminNotification` rules apply.
Agents implement:

```rust
#[async_trait] trait NotificationAgent { fn should_send(&self) -> bool; async fn send(&self, t: Notification, p: &Payload) -> Result<()>; }
```

**ntfy** ships in M3, because a pending request must reach the admin's phone.
It sends new pending requests, failed ones and ones that need mapping; the agent
trait comes with the second agent.
The other agents follow in M8: **webhook, Discord, email (lettre +
minijinja templates ported from Seerr's pug), Gotify, Telegram,
Pushover, Slack, Pushbullet, web push** (VAPID). Sends go through the `push`
job kind, so slow agents never block request handling and failures retry.

## 11. Frontend

- Vite + React 19 + Tailwind 3 + SWR + react-intl, copied from Seerr (see 01
  §8 for why Vite). `web/src/compat/next/*` shims `next/router`, `next/link`,
  `next/head`, `next/image` and `next/dynamic`, and `vite.config.ts` aliases them.
- `@server/*` imports resolve to `web/src/server-types/` (copied from Seerr
  with headers). From M1 on, generated types from the OpenAPI spec
  (`openapi-typescript`, dev-only) replace them file by file.
- Dev: `vite` on :5173 proxies `/api`, `/imageproxy` and `/api-docs` to the
  Rust server on :5055. `VITE_MOCK=1` enables an in-browser fixture mock
  (`web/src/mocks/`) so the UI runs without a backend.
- Prod: `web/dist` is embedded with `rust-embed` (compressed, with
  `Cache-Control: immutable` for hashed assets). Unknown non-API paths serve
  `index.html`.

## 12. Configuration and deployment

**Environment wins, the UI covers the rest.** Connection settings and secrets
can come from environment variables. A variable that is set overrides the stored
value and locks its field in the UI. Everything else is edited in the UI and
stored in the `settings` table as one JSON document per section (`main`,
`login`, `lidarr`, `fallback` and `internal` so far). Values from the environment are never stored.
The settings API returns connection secrets as "set" or "not set", never their
value. Secrets typed into the UI are in the database, so also in its backups.

| Variable (`CRATEARR_` prefix) | Default | Read from |
|---|---|---|
| `DATA_DIR`, `HOST`, `PORT` | `/data`, `0.0.0.0`, `5055` | M0 |
| `LOG_LEVEL`, `LOG_FORMAT` | `info,sqlx=warn`, `pretty` (or `json`) | M0 |
| `SESSION_SECRET` | generated and stored if unset | M1 |
| `APPLICATION_URL` (public address, needed for OIDC) | — | M1 |
| `LIDARR_URL`, `LIDARR_API_KEY`, `JELLYFIN_URL` | — | M1 |
| `OIDC_ISSUER_URL`, `OIDC_CLIENT_ID`, `OIDC_CLIENT_SECRET` | — | M1 |
| `TRUST_PROXY` | off | M1 |
| `NTFY_URL`, `NTFY_TOKEN` | — | M3 |
| `FALLBACK_STAGING_DIR`, `FALLBACK_LIBRARY_DIR` (mounts, so not in the UI) | — | M5 |
| `YT_DLP`, `DENO`, `FFMPEG` (program paths; otherwise `PATH`) | names on `PATH` | M5 |

The environment configures the default Lidarr instance. A secondary one is added in the UI.

**Container.** Runs as `568:568` with a read-only root and a `/tmp` tmpfs, never
changes file ownership, and serves plain HTTP on one port. `/healthz` checks the
database and `/version` reports the build. SIGTERM finishes open requests and
checkpoints the WAL. Data goes to `/data`: `cratearr.db`, `cache/`, and an
optional `cookies.txt` for yt-dlp. Logs go to stdout; M8 adds a rotating copy
in `/data/logs` for the Logs page.

**The one exception to "everything in `/data`"** is the yt-dlp fallback (M5).
Lidarr has to import those files, so the staging folder (`CRATEARR_FALLBACK_STAGING_DIR`)
must be a mount that both containers see, ideally at the same path (otherwise the setting
*Staging folder in Lidarr* maps it), writable by `568:568`. Its `.partial` holds the work.
The optional library folder is a second mount. With the fallback off, nothing else is needed.

**Upgrades and rollback.** Migrations run at startup and only add. An older image
ignores migrations it doesn't know, so going back one version works.

**Backups.** `cratearr backup <file>` runs `VACUUM INTO`, flushes the copy and then
replaces the previous one. Run it nightly with `docker exec`, before the 01:00 upload.
The copy is a normal database file; to restore, stop
the container, replace `cratearr.db` and remove `cratearr.db-wal` and `cratearr.db-shm`.

## 13. Performance budget (enforced in M9)

- Cold start < 300 ms to listening (migrations included).
- p95 < 50 ms for cached API calls, < 400 ms for uncached provider calls.
- Idle RSS < 50 MB (excluding yt-dlp subprocesses).
- SQLite: WAL, `synchronous=NORMAL`, `busy_timeout=5000`,
  `foreign_keys=ON`, and a pool of 8 readers plus 1 writer (a dedicated write
  connection avoids `SQLITE_BUSY` under load).
