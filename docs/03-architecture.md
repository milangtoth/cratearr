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
   rust-embed)      │  ├─ /imageproxy/*  (artwork cache on disk, /data/cache/images)                │
                    │  ├─ /api-docs      (utoipa → OpenAPI JSON + Swagger UI)                        │
                    │  └─ /*             SPA fallback → index.html                                  │
                    │                                                                               │
                    │  metadata ──► Lidarr search · Deezer · iTunes · Last.fm · Discogs (+TTL cache) │
                    │  resolver ──► mbid_mapping · Wikidata · Last.fm · [MusicBrainz] · Lidarr      │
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
  metadata/    MetadataProvider trait + deezer, itunes, lastfm, discogs, wikidata impls;
               aggregating provider with cache
  resolver/    MBID resolver chain + scoring (depends on metadata, lidarr)
  lidarr/      typed Lidarr v1 client + webhook payload types
  fallback/    yt-dlp runner, YT Music matcher, tagger (lofty), placement/hand-off
  mediaserver/ Jellyfin login (M1); Plex, Emby, Subsonic/Navidrome (M7)
web/           React + Vite frontend (copied/adapted from Seerr)
```

Dependency direction: `server → {resolver, fallback, mediaserver} → metadata → lidarr → core`.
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

```rust
#[async_trait]
pub trait MetadataProvider: Send + Sync {
    fn id(&self) -> ProviderId;                       // Deezer, Apple, LastFm, Discogs…
    fn capabilities(&self) -> Capabilities;           // bitflags: SEARCH, ARTIST, ALBUM, TRACKS, DISCOVER, RELATED, IMAGES, IDS
    async fn search(&self, q: &SearchQuery) -> Result<SearchPage>;           // artists + albums (+tracks)
    async fn artist(&self, id: &str) -> Result<Artist>;
    async fn artist_albums(&self, id: &str, page: Page) -> Result<Vec<AlbumSummary>>;
    async fn album(&self, id: &str) -> Result<Album>;
    async fn tracks(&self, album_id: &str, with_isrc: bool) -> Result<Vec<Track>>;
    async fn discover(&self, kind: DiscoverKind, region: Option<&str>, page: Page) -> Result<Vec<DiscoverItem>>;
    async fn related(&self, artist_id: &str) -> Result<Vec<ArtistSummary>>;
    async fn images(&self, entity: EntityRef) -> Result<Images>;
    async fn external_ids(&self, entity: EntityRef) -> Result<ExternalIds>;   // UPC, ISRC, mbid if known
}
```

- Every method has a default that returns `Unsupported`. `capabilities()`
  tells the aggregator which provider to ask.
- `AggregateProvider` composes them. **Search asks Lidarr first** (`/search`,
  `/artist/lookup`, called by the server so the API key never reaches the
  browser), then Deezer, then iTunes. It moves on when a source fails, exceeds
  a 3 s search timeout, or has an open circuit. Every result page comes from one
  source, so pages never mix identities. The response names the source.
- Detail pages use the provider in the item's ID: `mbid:<uuid>` from Lidarr or
  `deezer:<id>`. Discover (M6) uses Deezer and Last.fm, because Lidarr has no
  charts. iTunes also supplies artwork. Last.fm supplies tags, similar artists and charts. Discogs
  supplies label/format detail. Results are merged by `(provider, id)`, and
  cross-provider identity comes only from explicit IDs (UPC, ISRC, Wikidata).
  We never merge on name.
- **Cache** (`provider_cache` table, see 04): the key is
  `blake3(provider|method|args)`, the value is compressed JSON, plus
  `fetched_at` and `ttl_secs`. TTLs: search 1 h, artist/album 24 h,
  tracks 7 d, charts 1 h, related 24 h. **Stale-while-revalidate**: serve stale
  rows immediately and refresh in the background (like Seerr's `getRolling`).
  If the provider fails, stale rows are served without an expiry limit, so
  a provider outage degrades gracefully. A small in-process LRU (`moka` is
  heavy, so we write a ~60-line `HashMap` + `VecDeque` LRU) keeps hot items out of SQLite.
- Purge job: `cache-cleanup` daily, which deletes rows older than 30 days.

## 5. MBID resolver (`crates/resolver`)

```rust
pub struct Resolver { steps: Vec<Box<dyn ResolveStep>>, threshold: u8 }
#[async_trait] pub trait ResolveStep { async fn candidates(&self, e: &EntityCtx) -> StepResult; }
pub enum Resolution { Resolved{mbid, confidence, source}, NeedsMapping{candidates}, Retry{after} }
```

Steps in order: `CachedMapping`, `Wikidata`, `LastFm`, `MusicBrainz`
(optional), `LidarrLookup`. Each step returns scored candidates (scoring in
02 §4). The chain stops at the first candidate at or above the threshold. Transient
errors (network, 5xx, circuit open) produce `Retry`. "No candidates" moves on
to the next step. The resolver runs only from the fulfillment pipeline,
never from browse paths. An item found through Lidarr already has its MBID and
skips the resolver.

## 6. Lidarr client (`crates/lidarr`)

A typed port of Seerr's `ServarrBase` + `SonarrAPI` shape: `system_status`,
`quality_profiles`, `metadata_profiles`, `root_folders`, `tags`/`create_tag`,
`artist_by_mbid`, `add_artist`, `update_artist`, `albums_by_artist`,
`add_album`, `monitor_albums`, `command(Command)`, `command_status`, `queue`,
`wanted_missing`, `history_since`, `track_files`, `manual_import_{get,post}`.
Profiles and root folders use the rolling cache (1 h). Errors are classified as
`Unreachable | Unauthorized | MetadataUnavailable | NotFound | Rejected(msg)`.
`MetadataUnavailable` is detected from the 5xx/400 bodies that Lidarr returns
when `AddSkyhookData` fails. Only `Rejected` and `Unauthorized` are terminal.

Multiple instances: a list of `LidarrInstance` in settings (like Seerr's
`sonarr[]`), with `is_default` and `is_secondary`. "Secondary" plays the role of
Seerr's 4K server, for example a lossless instance.

## 7. Fulfillment layer

```rust
#[async_trait]
pub trait Fulfiller: Send + Sync {
    fn kind(&self) -> FulfillmentSource;                       // Lidarr | YtDlp
    async fn health(&self) -> Health;
    async fn submit(&self, req: &FulfillmentRequest) -> Result<Submission, FulfillError>;
    async fn poll(&self, sub: &Submission) -> Result<Progress, FulfillError>;
    async fn cancel(&self, sub: &Submission) -> Result<()>;
}
```

- **`LidarrFulfiller`** (the Seerr `sendToSonarr` port):
  1. Resolve the artist MBID (+ album MBIDs for selected-album requests).
  2. `artist_by_mbid`. If it exists → PUT with merged tags, then `album/monitor`
     for the requested albums and `AlbumSearch`. If not → POST `/artist` with
     `addOptions.monitor` from the request (`all | future | none`) and
     `albumsToMonitor` for selected albums, plus `searchForMissingAlbums`
     unless `prevent_search`.
  3. Requested albums missing after `RefreshArtist` (filtered by metadata
     profile) → `POST /album` with `addType=manual`.
  4. Store `lidarr_artist_id`, `lidarr_album_id`, `service_id` on the media rows.
- **`YtDlpFulfiller`**: match (02 §5.2) → download queue → tag → place/hand-off.
  Unlike Lidarr, it produces files itself, so `poll` reports real progress.
- **Escalation engine** (`server::fulfillment::escalate`), run by the
  `fulfillment-tick` job every 5 minutes and on webhook events:

  | Current state | Condition | Action |
  |---|---|---|
  | `needs_mapping` | age ≥ `fallback.after_unmapped_hours` and trigger (a) on | → `fallback_queued` |
  | `retrying` (Lidarr unreachable / metadata unavailable) | age ≥ `after_unreachable_hours` and trigger (b) on | → `fallback_queued` |
  | `sent` | album monitored ≥ `after_not_grabbed_days`, no Grab in history, still in wanted/missing, trigger (c) on | → `fallback_queued` (Lidarr keeps monitoring, so a later Grab upgrades it) |
  | any | user with `REQUEST_FALLBACK` clicks "Fetch via fallback" (d) | → `fallback_queued` |
  | `fallback_done` + MBID later resolved + placement standalone | — | offer "Import into Lidarr" |

  Fallback never cancels the Lidarr path. Both can be active, and a Lidarr
  import supersedes fallback files (the badge is cleared).

**Persisted job queue.** Seerr's fire-and-forget `.then()` is replaced by a
`job` table (see 04) consumed by a Tokio worker pool. Each job has a `kind`,
`payload` JSON, `run_after`, `attempts`, `max_attempts`, `locked_until`
(lease), and `last_error`. Leases make it crash-safe: jobs leased by a dead
process become runnable again when the lease expires. Kinds:
`send_to_lidarr`, `resolve_mbid`, `fallback_match`, `fallback_download`,
`fallback_import`, `notify`. Concurrency per kind is configurable
(fallback downloads default to 1).

## 8. Scheduler

A cron scheduler on top of Tokio (`croner` for parsing 6-field expressions,
the same syntax Seerr uses, so schedule strings and the Jobs settings UI carry
over). Jobs (defaults):

| Job id | Default | Purpose |
|---|---|---|
| `lidarr-scan` | 04:30 daily | Lidarr artists/albums/trackfiles → statuses (Sonarr-scan port) |
| `lidarr-recent-sync` | every 5 min | `/history/since` → incremental availability (needed when webhooks aren't configured) |
| `download-sync` | every minute | Lidarr `/queue` + fallback progress → download tracker |
| `download-sync-reset` | 01:00 daily | — |
| `availability-sync` | 05:00 daily | Verify AVAILABLE media still exists |
| `fulfillment-tick` | every 5 min | Escalation engine + job queue housekeeping |
| `mbid-resolve-retry` | every 15 min | Re-runs due `needs_mapping` resolutions (backoff in 02 §4) |
| `cache-cleanup` / `image-cache-cleanup` | 05:00 daily | — |
| `ytdlp-health` | 06:00 daily | yt-dlp/deno/ffmpeg version check |
| `{plex,jellyfin,subsonic}-{recently-added,full}-scan` | 5 min / 03:00 | M7 |

## 9. Auth and permissions

- **Sessions**: server-side, in the `session` table. The cookie is `cratearr.sid`
  (HttpOnly, SameSite=Lax, Secure when behind HTTPS), 30-day sliding expiry.
- **API key**: `X-Api-Key`, plus optional `X-API-User`, with Seerr semantics
  (acts as user 1 by default). The Lidarr webhook endpoint uses a separate
  secret (`?token=` or the Basic auth configured in Lidarr's webhook).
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
The other agents follow in M8: **webhook, Discord, email (lettre +
minijinja templates ported from Seerr's pug), Gotify, Telegram,
Pushover, Slack, Pushbullet, web push** (VAPID). Sends go through the `notify`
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
`login`, `lidarr` and `internal` so far). Values from the environment are never stored.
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

The environment configures the default Lidarr instance. A secondary one is added in the UI.

**Container.** Runs as `568:568` with a read-only root and a `/tmp` tmpfs, never
changes file ownership, and serves plain HTTP on one port. `/healthz` checks the
database and `/version` reports the build. SIGTERM finishes open requests and
checkpoints the WAL. Data goes to `/data`: `cratearr.db`, `cache/`, and an
optional `cookies.txt` for yt-dlp. Logs go to stdout; M8 adds a rotating copy
in `/data/logs` for the Logs page.

**The one exception to "everything in `/data`"** is the yt-dlp fallback (M5).
Lidarr has to import those files, so the staging folder must be a mount that both
containers see, ideally at the same path. With the fallback off, nothing else is needed.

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
