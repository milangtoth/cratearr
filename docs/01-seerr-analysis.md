# 01: Seerr analysis

Studied: `seerr-team/seerr` at commit `324893f` (2026-12-20), shallow-cloned to
`_reference/seerr`. All file paths below are relative to that clone. When this
doc and Seerr's own docs disagree, the code was taken as truth.

---

## 1. Architecture

Seerr is **one Node.js process** that serves both the API and the UI.

```
server/index.ts
 ├─ next({ dev })             Next.js 16 (pages router), SSR via custom server
 ├─ express 5
 │   ├─ cookie-parser, json, urlencoded
 │   ├─ csurf (optional, settings.network.csrfProtection)
 │   ├─ express-session  → TypeORM-backed store (entity/Session.ts)
 │   ├─ /api-docs        → swagger-ui over seerr-api.yml
 │   ├─ OpenApiValidator → validates /api/v1 requests against seerr-api.yml
 │   ├─ /api/v1          → server/routes/index.ts
 │   ├─ /imageproxy, /avatarproxy (image caching for TMDB/Plex/Jellyfin)
 │   └─ '*'              → Next request handler (SSR pages)
 └─ startJobs()          croner-based scheduler (server/job/schedule.ts)
```

**Folder layout**

| Path | Contents |
|---|---|
| `server/api/` | External API clients. `externalapi.ts` is the base class (axios + optional rate limit + node-cache TTL cache + "rolling" stale-while-revalidate). `themoviedb/`, `tvdb/`, `servarr/{base,radarr,sonarr}.ts`, `plexapi.ts`, `plextv.ts`, `jellyfin.ts`, `tautulli.ts`, `github.ts`, `rating/`. |
| `server/entity/` | TypeORM entities (see §2). |
| `server/subscriber/` | TypeORM subscribers. **This is where the request side effects live**: `MediaRequestSubscriber.ts` (sending to *arr, parent status), `MediaSubscriber.ts` (availability notifications). |
| `server/routes/` | Express routers, one per resource; `settings/` and `user/` are sub-routers. |
| `server/lib/` | Domain logic: `permissions.ts`, `availabilitySync.ts`, `downloadtracker.ts`, `scanners/{plex,jellyfin,radarr,sonarr}`, `notifications/{index.ts,agents/*}`, `email/`, `settings/` (settings.json + migrations), `cache.ts`, `imageproxy.ts`, `overrideRules.ts`, `serviceDefaults.ts`, `search.ts`, `watchlistsync.ts`. |
| `server/job/schedule.ts` | Job registry (see §6). |
| `server/migration/{sqlite,postgres}` | 57 SQLite migrations; parallel Postgres set. |
| `server/templates/email/*` | Pug email templates. |
| `server/i18n/` | Server-side strings (notifications). |
| `server/constants/` | Enums shared with the frontend. |
| `src/` | Next.js frontend: `pages/` (routes), `components/` (≈80 component dirs), `hooks/`, `context/`, `i18n/locale/*.json` (≈38 languages, 5.7 MB), `styles/`, `utils/`. |
| `seerr-api.yml` | Hand-written OpenAPI 3 spec, 8,363 lines, 169 paths. Used for request validation *and* docs. |

**Settings storage: split between file and DB.**

- `config/settings.json` (`server/lib/settings/index.ts`, `SETTINGS_PATH`
  honours `CONFIG_DIRECTORY`): *all* configuration. Includes main settings,
  Plex/Jellyfin/Tautulli connections, the `radarr[]` and `sonarr[]` server arrays,
  notification agent configs, job cron schedules, network/proxy settings, the
  API key, the session secret and the VAPID keys. Versioned by
  `lib/settings/migrations/0001…0009`, which run at boot via `migrator.ts`.
- **Database** (SQLite by default, Postgres optional): users, user settings,
  media, requests, seasons, issues, sessions, blocklist, watchlist, discover
  sliders, override rules, and push subscriptions.

For Cratearr we keep this split conceptually, but store settings as **rows in
SQLite** (a `settings` key→JSON table) instead of a file. That gives one data
store, atomic writes, and a single backup target in `/config`.

**Shared types.** The frontend imports from `@server/*` in 140 files.
Most are `import type`, but enums (`MediaStatus`, `MediaRequestStatus`,
`MediaServerType`, `Permission`, `IssueStatus`, `ApiErrorCode`,
`DiscoverSliderType`) and `hasPermission()` are value imports. A Rust backend
can't provide these, so the copied frontend needs a local copy (see §10).

---

## 2. Data model

| Entity | Key columns | Relations | Music verdict |
|---|---|---|---|
| **User** | email (unique), username, plexUsername, jellyfinUsername, password (bcrypt, `select:false`), resetPasswordGuid, recoveryLinkExpirationDate, userType (`UserType`), plexId, plexToken, jellyfinUserId/DeviceId/AuthToken, **permissions (int bitmask)**, avatar (+ETag/version), movieQuotaLimit/Days, tvQuotaLimit/Days | 1–N requests, watchlists, issues, push subs; 1–1 settings | **Carry over.** Quota columns become `artist_quota_*` and `album_quota_*`. Add Navidrome/Subsonic user type. |
| **UserSettings** | locale, discoverRegion, streamingRegion, originalLanguage, pgpKey, discordIds[], pushbullet/pushover/telegram per-user creds, watchlistSync*, notificationTypes (JSON per agent) | 1–1 User | **Carry over**, drop streaming region/original language, keep region (Deezer charts are per country). |
| **Media** | mediaType (`movie`/`tv`), tmdbId, tvdbId, imdbId, **status / status4k** (`MediaStatus`), serviceId(4k), externalServiceId(4k) (the *arr item id), externalServiceSlug(4k), ratingKey(4k) (Plex), jellyfinMediaId(4k), lastSeasonChange, mediaAddedAt | 1–N requests, seasons, issues, watchlists; 1–1 blocklist | **Carry over, re-keyed.** `media_type` = `artist`/`album`. Provider IDs (deezer/apple/discogs) + nullable mbid replace tmdb/tvdb/imdb. "4k" becomes the **secondary** Lidarr instance (e.g. lossless). |
| **Season** | seasonNumber, status, status4k | N–1 Media | **Maps to album-under-artist** (see 04). |
| **MediaRequest** | status (`MediaRequestStatus`), type, is4k, serverId, profileId, rootFolder, languageProfileId, tags (CSV, `"none"` = empty array), isAutoRequest, ignoreQuota | N–1 Media, requestedBy, modifiedBy; 1–N SeasonRequest | **Carry over.** `languageProfileId` becomes `metadata_profile_id`. Add `request_type` (artist/albums/future), `monitor` mode, fulfillment fields. |
| **SeasonRequest** | seasonNumber, status | N–1 MediaRequest | **Becomes `request_album`** (selected albums of an artist request). |
| **Issue** | issueType (`VIDEO/AUDIO/SUBTITLES/OTHER`), status (`OPEN/RESOLVED`), problemSeason, problemEpisode | Media, createdBy, modifiedBy, comments | **Carry over.** Types become `AUDIO_QUALITY / WRONG_RELEASE / MISSING_TRACKS / TAGS / OTHER`; problemSeason/Episode become album/track. |
| **IssueComment** | message | Issue, User | Carry over as-is. |
| **Session** | id, expiredAt, json | — | Carry over (our own table, server-side sessions). |
| **Blocklist** | mediaType, tmdbId, title, blocklistedTags | User, 1–1 Media | Carry over (block artists/albums). Tag-based auto-blocklisting (TMDB keywords) → Deezer genre / Last.fm tag, **later**. |
| **Watchlist** | ratingKey, tmdbId, title | User, Media | Plex-watchlist specific. **Not needed initially**; possible later as "follow artist". |
| **DiscoverSlider** | type (`DiscoverSliderType`), order, isBuiltIn, enabled, title, data | — | **Carry over** with music slider types. |
| **OverrideRule** | radarr/sonarrServiceId, users, genre, language, keywords, profileId, rootFolder, tags | — | **Carry over** (lidarrServiceId, users, genre → quality/metadata profile, root folder, tags). |
| **UserPushSubscription** | endpoint, p256dh, auth, userAgent | User | Carry over (web push). |

**Status enums** (`server/constants/media.ts`), kept numerically identical so the copied
UI's badges work:

```ts
MediaRequestStatus { PENDING=1, APPROVED, DECLINED, FAILED, COMPLETED }
MediaStatus { UNKNOWN=1, PENDING, PROCESSING, PARTIALLY_AVAILABLE, AVAILABLE, BLOCKLISTED, DELETED }
```

New music states (Needs mapping, Fallback queued/downloading/done) are **not**
added to these enums. They go on a separate `fulfillment_state` column (see
04), so existing values and UI logic stay valid.

---

## 3. Request lifecycle

Files: `entity/MediaRequest.ts` (create + notifications),
`subscriber/MediaRequestSubscriber.ts` (side effects), `routes/request.ts`
(HTTP), `entity/User.ts#getQuota`, `lib/overrideRules.ts`,
`lib/serviceDefaults.ts`, `utils/requestLock.ts`.

1. **POST /api/v1/request**. `MediaRequest.request()` serialises on two
   async locks: per user (`userKey`) and per media (`mediaKey`). The media
   key deliberately excludes `is4k`, because one Media row holds both statuses.
2. **Acting on behalf of another user.** `body.userId` is honoured only with
   `MANAGE_USERS` or `MANAGE_REQUESTS`; otherwise `RequestPermissionError`.
3. **Permission check.** Uses OR semantics: movie needs `REQUEST` or
   `REQUEST_MOVIE` (4K: `REQUEST_4K` or `REQUEST_4K_MOVIE`), and TV likewise.
4. **Quota.** `User.getQuota()`: users with `MANAGE_USERS` bypass it (limit 0).
   Otherwise the user's own limit/days are used, falling back to
   `settings.main.defaultQuotas`. Movies count one per request; **TV counts
   seasons** (a sub-select of SeasonRequest count). Declined requests and
   `ignoreQuota=true` requests are excluded. `ignoreQuota` is accepted only from
   `MANAGE_REQUESTS` users and only when a limit is actually set.
   A TV request that would exceed the *remaining* season count is rejected
   after season filtering.
5. **Media row.** Created if missing with status PENDING (or status4k PENDING).
   If the media is BLOCKLISTED → `BlocklistedMediaError`. UNKNOWN or DELETED
   → reset to PENDING.
6. **Duplicates.** Movies: any existing non-DECLINED, non-COMPLETED request
   for the same is4k → `DuplicateMediaRequestError`. TV: an existing
   **auto-request** from the same user (and media not DELETED) blocks. Seasons
   that already have active requests, or that are not UNKNOWN/DELETED, are
   silently dropped. If nothing remains → `NoSeasonsAvailableError`.
   Specials (season 0) are dropped unless `enableSpecialEpisodes`, and seasons
   with `episode_count == 0` are dropped.
7. **Server and options.** `REQUEST_ADVANCED`/`MANAGE_REQUESTS` users may pick
   serverId, profileId, rootFolder, languageProfileId and tags. An unknown or
   wrong-tier serverId **falls back to the default server, and the picked
   options are then discarded** (`resolveService().fellBack`). Override rules
   (`lib/overrideRules.ts`) match on users/genre/language/keywords and fill in
   any options the advanced user didn't set. `stripDefaultOverrides` removes
   values equal to the server defaults so later default changes apply.
8. **Auto-approve.** The status is APPROVED if the *acting* user has
   `AUTO_APPROVE` / `AUTO_APPROVE_MOVIE|TV` (or the 4K variants) /
   `MANAGE_REQUESTS`, with OR semantics; otherwise PENDING. `modifiedBy` is set to
   the acting user when auto-approved. Season requests copy the parent status.
9. **Notifications** (entity hooks): AfterInsert PENDING → `MEDIA_PENDING`
   (+ `MEDIA_AUTO_REQUESTED`). AfterInsert APPROVED → `MEDIA_AUTO_APPROVED`.
   AfterUpdate APPROVED/DECLINED → `MEDIA_APPROVED`/`MEDIA_DECLINED`, except that
   APPROVED on already-AVAILABLE media sends `MEDIA_AVAILABLE` instead.
10. **Approve/decline**: `POST /request/:id/approve|decline`
    (`MANAGE_REQUESTS`); `POST /request/:id/retry` re-runs the send.
11. **Send to *arr** (`MediaRequestSubscriber.afterInsert/afterUpdate`):
    - `sendToRadarr` / `sendToSonarr` only act on APPROVED.
    - No server configured: `handleUnresolvedServer`. A stale explicit
      serverId → FAILED + `MEDIA_FAILED`. Already available → COMPLETED.
    - Media already AVAILABLE → request COMPLETED.
    - Optional `tagRequests`: find or create a tag `"<userId>-<sanitized display name>"`.
      Legacy tags `"<id> - name"` are still matched.
    - **The *arr call is fire-and-forget** (`.then/.catch`, not awaited). On
      success it stores `externalServiceId/Slug/serviceId` on Media. On error
      the request becomes FAILED and `MEDIA_FAILED` is sent.
    - Sonarr: if the series exists → PUT `/series` with merged tags and season
      monitoring, re-monitor unmonitored episodes, then `MissingEpisodeSearch`.
      Otherwise POST `/series` with all seasons unmonitored except the
      requested ones, and `addOptions.searchForMissingEpisodes`.
      `SonarrMissingSeasonsError` still links the series.
12. **Parent status** (`updateParentStatus`): APPROVED → media PROCESSING
    (unless already AVAILABLE, PARTIALLY_AVAILABLE or PROCESSING). Movie DECLINED → media UNKNOWN.
    TV DECLINED → UNKNOWN only if no other PENDING requests exist; season
    statuses are reset unless another active request covers them.
13. **Delete** (`handleRemoveParentUpdate`): with no active requests left, media
    → DELETED if any request had COMPLETED, otherwise UNKNOWN. Stale PENDING or PROCESSING
    seasons → UNKNOWN, so the item can be re-requested.
14. **Availability sync back.** Scanners (§6) set Media/Season status to
    AVAILABLE or PARTIALLY_AVAILABLE. `MediaSubscriber` then marks the related
    requests COMPLETED and sends `MEDIA_AVAILABLE`.

**Lessons for the port:**

- Fire-and-forget sends lose work on restart. We'll make "send to Lidarr" a
  **persisted job** with retries (see 03).
- Seerr's single FAILED status mixes up "misconfigured" and "upstream down". We
  separate these with `fulfillment_state` (`needs_mapping`, `retrying`, …).

---

## 4. Servarr integration (`server/api/servarr/`)

Base: `ServarrBase` (`base.ts`) extends `ExternalAPI`. The API key goes as the
`apikey` query param, the timeout is `settings.network.apiRequestTimeout`, and a
node-cache is kept per service. Profiles and root folders use `getRolling`
(1 h TTL, stale-while-revalidate).

| Endpoint | Method | When | Payload / notes |
|---|---|---|---|
| `/system/status` | GET | Settings "Test" button, health | — |
| `/qualityProfile` | GET | Settings + request modal (advanced) | cached 1 h |
| `/rootfolder` | GET | same | cached 1 h |
| `/languageprofile` | GET | Sonarr v3 only | cached 1 h |
| `/tag` | GET/POST/PUT | `tagRequests`, settings | `{label}` |
| `/queue?includeEpisode=true` | GET | download-sync job (every minute) | records → in-memory download tracker |
| `/command` `RefreshMonitoredDownloads` | POST | before reading the queue | `{name}` |
| Radarr `/movie`, `/movie?tmdbId=` | GET | scanner, existence checks | — |
| Radarr `/movie/lookup?term=tmdb:<id>` | GET | before add | — |
| Radarr `/movie` | POST | add | `{title, qualityProfileId, profileId, rootFolderPath, minimumAvailability, tmdbId, year, monitored:true, tags, addOptions:{searchForMovie}}` |
| Radarr `/movie` | PUT | existing but unmonitored → monitor + search | full movie object |
| Radarr `/command` `MoviesSearch` | POST | after (re)monitor | `{movieIds:[id]}` |
| Radarr `/movie/{id}?deleteFiles=` | DELETE | "Remove from *arr" in the media manage panel | — |
| Sonarr `/series`, `/series?tvdbId=`, `/series/{id}` | GET | scanner, add path | — |
| Sonarr `/series/lookup?term=tvdb:<id>` | GET | before add | — |
| Sonarr `/series` | POST/PUT | add / update | see §3 step 11 |
| Sonarr `/episode?seriesId=` + `/episode/monitor` | GET/PUT | re-monitor episodes | `{episodeIds, monitored:true}` |
| Sonarr `/command` `MissingEpisodeSearch` | POST | after update | `{seriesId}` |
| Sonarr `/series/{id}` | DELETE | remove | — |

---

## 5. Auth and permissions

- **Session**: `express-session` with a TypeORM store; the cookie is
  `connect.sid`. `checkUser` middleware: `X-API-Key == settings.main.apiKey`
  authenticates as **user 1** (or as `X-API-User: <id>`). Otherwise
  `req.session.userId` is used. `isAuthenticated(perms, {type})` returns
  **403** (not 401) on failure.
- **Local login**: `POST /auth/local {email,password}`. Lowercases the email,
  bcrypt compare, disabled when `settings.main.localLogin=false`. Errors are deliberately
  generic ("Access denied."). Password reset: `POST /auth/reset-password`
  emails a GUID link (`resetPasswordGuid`, `recoveryLinkExpirationDate`).
- **Plex**: the frontend does the plex.tv PIN OAuth (`usePlexLogin`,
  `utils/plex.ts`) and posts `{authToken}` to `/auth/plex`. The server fetches the
  plex.tv account; the **first user ever becomes ADMIN and sets mediaServerType=PLEX**.
  Later users must have access to the admin's server (checked through the
  admin's token).
- **Jellyfin/Emby**: `POST /auth/jellyfin {username,password,hostname?...}`.
  The first login also configures the server connection. QuickConnect endpoints
  `/auth/jellyfin/quickconnect/{initiate,check,authenticate}`.
- **User import**: `POST /user/import-from-plex`, `/user/import-from-jellyfin`
  create users with `settings.main.defaultPermissions` and default quotas.
- **Permission bitmask** (`server/lib/permissions.ts`):

  ```
  NONE 0, ADMIN 2, MANAGE_SETTINGS 4, MANAGE_USERS 8, MANAGE_REQUESTS 16,
  REQUEST 32, VOTE 64, AUTO_APPROVE 128, AUTO_APPROVE_MOVIE 256,
  AUTO_APPROVE_TV 512, REQUEST_4K 1024, REQUEST_4K_MOVIE 2048,
  REQUEST_4K_TV 4096, REQUEST_ADVANCED 8192, REQUEST_VIEW 16384,
  AUTO_APPROVE_4K 32768, AUTO_APPROVE_4K_MOVIE 65536, AUTO_APPROVE_4K_TV 131072,
  REQUEST_MOVIE 262144, REQUEST_TV 524288, MANAGE_ISSUES 1048576,
  VIEW_ISSUES 2097152, CREATE_ISSUES 4194304, AUTO_REQUEST 8388608,
  AUTO_REQUEST_MOVIE 16777216, AUTO_REQUEST_TV 33554432, RECENT_VIEW 67108864,
  WATCHLIST_VIEW 134217728, MANAGE_BLOCKLIST 268435456, VIEW_BLOCKLIST 1073741824
  ```

  Edge cases worth porting exactly:
  - `hasPermission(0, x)` is always true.
  - ADMIN short-circuits every check.
  - An array check defaults to `and`.
  - Bit 1 and bit 2^29 (536870912) are unused. 2^29 was skipped, probably the
    retired `MANAGE_BLACKLIST` slot.
  - **The frontend uses JS `&`, which is signed 32-bit.** `VIEW_BLOCKLIST` is
    already 2^30, so **2^31 can't be used**. New music permissions must reuse
    movie/TV-only bits or the two free slots (see 04).

---

## 6. Background jobs (`server/job/schedule.ts`, defaults in `lib/settings/index.ts`)

Croner, 6-field cron (with seconds). Schedules are user-editable and stored in
settings.json `jobs[id].schedule`. There are run/cancel/schedule endpoints at
`/settings/jobs/*`.

| Job id | Default | What it does |
|---|---|---|
| `plex-recently-added-scan` | every 5 min | Recent items from Plex libraries → Media status |
| `plex-full-scan` | 03:00 daily | Full Plex library scan |
| `plex-watchlist-sync` | every 3 min | Watchlist → auto-requests (`AUTO_REQUEST*`) |
| `plex-refresh-token` | 05:00 daily | Refresh the admin Plex token |
| `jellyfin-recently-added-scan` | every 5 min | Same for Jellyfin/Emby |
| `jellyfin-full-scan` | 03:00 daily | Full Jellyfin/Emby scan |
| `radarr-scan` | 04:00 daily | Radarr movies → status + `externalServiceId` |
| `sonarr-scan` | 04:30 daily | Sonarr series/seasons → status |
| `availability-sync` | 05:00 daily | Walks AVAILABLE media in pages of 50; checks the *arr **and** media server; demotes or DELETEs removed items (`lib/availabilitySync.ts`, 1,373 lines) |
| `download-sync` | every minute | *arr queues → in-memory `downloadTracker` (progress bars) |
| `download-sync-reset` | 01:00 daily | Clears the tracker |
| `image-cache-cleanup` | 05:00 daily | Prunes `/config/cache/images` |
| `process-blocklisted-tags` | 01:30 every 7 days | TMDB keyword-based auto-blocklist |

Scanners share `lib/scanners/baseScanner.ts` (`processMovie`, `processShow`,
`declineOrphanedRequests`, `resolveStatusResets`, batched `loop`).
Download tracker de-dupes servers that share host, port and baseUrl.

---

## 7. Notifications (`server/lib/notifications/`)

- `Notification` bitmask: `MEDIA_PENDING 2, MEDIA_APPROVED 4,
  MEDIA_AVAILABLE 8, MEDIA_FAILED 16, TEST_NOTIFICATION 32, MEDIA_DECLINED 64,
  MEDIA_AUTO_APPROVED 128, ISSUE_CREATED 256, ISSUE_COMMENT 512,
  ISSUE_RESOLVED 1024, ISSUE_REOPENED 2048, MEDIA_AUTO_REQUESTED 4096`.
- `hasNotificationType()` always lets TEST through.
- `shouldSendAdminNotification()` maps a type to the required admin permission
  (MANAGE_REQUESTS for media events, MANAGE_ISSUES for issue events). It
  suppresses self-notifications: the requester of an auto-approved request, the
  issue creator, the comment author, and the issue resolver.
- `NotificationManager` fans out to every agent whose `shouldSend()` is true.
- Agents (`agents/`): **discord, email (nodemailer + pug templates + optional
  OpenPGP), gotify, ntfy, pushbullet, pushover, slack, telegram, webhook (JSON
  template with `{{variable}}` substitution), webpush (VAPID)**. Each has
  `enabled`, `types` bitmask, `options`. Per-user overrides live in
  UserSettings.notificationTypes.
- Email templates: `generatedpassword, media-issue, media-request,
  resetpassword, test-email`.

---

## 8. UI/UX inventory (`src/`)

- **Shell**: `components/Layout` (Sidebar on desktop, `MobileMenu` bottom bar
  on mobile, `SearchInput`, `UserDropdown`, `Notifications`, `LanguagePicker`,
  `PullToRefresh`, `VersionStatus`, `UserWarnings`). `_app.tsx` wraps
  SWR, IntlProvider, SettingsProvider, UserContext, InteractionProvider and Toaster.
- **Discover**: `components/Discover/index.tsx` renders the ordered sliders from
  `/settings/discover`. Sliders: Trending, Popular, Upcoming, genre/studio/network
  sliders, RecentlyAdded, RecentRequests, PlexWatchlist, and custom sliders
  (`CreateSlider`, `DiscoverSliderEdit`). Full pages: `DiscoverMovies`,
  `DiscoverTv` with `FilterSlideover`, and genre lists.
- **Cards and sliders**: `TitleCard` (poster, status badge, hover overlay with
  request button), `TmdbTitleCard` (lazy-fetches details), `MediaSlider`,
  `Slider` (horizontal scroll), `PersonCard`, `GenreCard`, `CompanyCard`.
- **Detail pages**: `MovieDetails`, `TvDetails` (backdrop hero via
  `ImageFader`, poster, status badge, `RequestButton` with dropdown, ratings,
  cast slider, `Season` accordion, recommendations/similar sliders,
  `ManageSlideOver` for admins, `IssueModal`), `PersonDetails`,
  `CollectionDetails`.
- **Request modal**: `RequestModal/{MovieRequestModal,TvRequestModal}` with
  season checkboxes, `QuotaDisplay`, `AdvancedRequester` (server, profile,
  root folder, language profile, tags, request-as user), `SearchByNameModal`
  (TVDB fallback).
- **Requests**: `RequestList` + `RequestItem` (filter and sort, approve/decline
  inline), `RequestCard`, `RequestBlock`.
- **Issues**: `IssueList`, `IssueDetails` (comments), `IssueModal`, `IssueBlock`.
- **Users**: `UserList` (bulk edit, Plex/Jellyfin import modals),
  `UserProfile` (header, recent requests, quota) and `UserSettings` tabs
  (General, Password, Linked accounts, Notifications, Permissions).
  `PermissionEdit` renders the permission tree.
- **Settings tabs** (`SettingsLayout`): General (`SettingsMain`), Users,
  Plex/Jellyfin, Services (`SettingsServices` + `RadarrModal`/`SonarrModal`),
  Network, Notifications (one form per agent), Jobs & Cache, Logs, About,
  Metadata, Override rules.
- **Setup wizard**: `components/Setup` (`SetupSteps`: 1. sign in with media
  server, 2. configure media server, 3. configure services, then finish →
  `POST /settings/initialize`).
- **Other**: `Login` (local, Plex, Jellyfin, QuickConnect), `ResetPassword`,
  `Blocklist`, `StatusBadge`, `DownloadBlock` (progress), `Common/*`
  (Button, Modal, SlideOver, Table, Tooltip, Badge, Alert, ListView,
  SettingsTabs, SensitiveInput, ConfirmButton…), PWA/service worker.

### Next.js coupling, and the frontend build decision

Measured usage in `src/`:

| API | Files / uses |
|---|---|
| `next/router` | 57 files; `router.query` ×115, `pathname` ×46, `push` ×17, `asPath` ×10, `events` ×9, `replace` ×8, `reload`, `back`, `basePath` ×1 each |
| `next/link` | 50 files |
| `next/image` | 7 files |
| `next/head` / `next/dynamic` | 2 / 2 files |
| `getInitialProps` / `getServerSideProps` | `_app.tsx`, `_document.tsx`, `_error.tsx`, and the movie/tv/collection detail pages |

`_app.tsx#getInitialProps` uses `ctx.res.writeHead(307)` for the setup and login
redirects and fetches `/auth/me` server-side with the cookie. A static export
can't do that, and pages-router dynamic routes (`/artist/[artistId]`) can't be
statically exported without `getStaticPaths` over a known ID set.

**Decision: Vite + react-router, with a thin `next/*` compatibility shim.**
- `next/router` → `useRouter()` returning `{query, pathname, asPath, push,
  replace, back, reload, basePath, events}` over react-router. `events`
  emits `routeChangeStart/Complete` for `LoadingBar`.
- `next/link` → wraps react-router `<Link>`.
- `next/head` → sets `document.title`.
- `next/image` → `<img>`.
- `next/dynamic` → `React.lazy`.

That's about 150 lines in one place, aliased in `vite.config.ts`, so **the
~115 importing files stay unchanged**. The SSR redirects become a client-side
route guard in `App.tsx`. The Rust server then needs only one SPA fallback
(`index.html`) and no per-route rewrites. Keeping Next.js with static export
would save nothing: `_app` has to be rewritten anyway, and we'd also need Rust
rewrites for every dynamic route pattern.

---

## 9. Public API

`seerr-api.yml` (OpenAPI 3.0, 169 paths) is both documentation (`/api-docs`)
and a runtime validator. Auth: cookie or `X-Api-Key` (+ optional `X-API-User`).
Endpoints that third-party tools use (Homarr/Organizr/Dashy widgets,
LunaSea/Ruddarr-style mobile apps, Home Assistant, Requestrr-style Discord bots,
Tautulli/Unpackerr-adjacent scripts):

- `GET /status` (version, update available), `GET /settings/public`, `GET /settings/about`
- `GET /request?take=&skip=&filter=&sort=`, `GET /request/count`
  (pending/approved/processing/available counts: the dashboard widget call),
  `POST /request`, `POST /request/{id}/{approve|decline}`, `DELETE /request/{id}`
- `GET /search?query=`, `GET /movie/{id}`, `GET /tv/{id}`
- `GET /media?filter=`, `POST /media/{id}/{status}`
- `GET /user`, `GET /user/{id}/quota`, `GET /auth/me`
- `GET /issue/count`, `GET /issue`

We keep these paths and shapes where they make sense
(`/request`, `/request/count`, `/status`, `/settings/public`, `/auth/*`,
`/user/*`, `/issue/*`, `/media`) and replace `/movie` and `/tv` with
`/artist/{id}` and `/album/{id}`.

---

## 10. Reuse plan

Verdicts: **copy** = copy as-is (attribution header only); **adapt** = copy and
adapt; **port** = port the logic to Rust; **n/a** = not needed.
Effort: S < ½ day, M ½–2 days, L 2–5 days, XL > 5 days.

| Seerr path | Verdict | Effort | Notes |
|---|---|---|---|
| `tailwind.config.js`, `postcss.config.js`, `src/styles/*` | copy | S | Colour tokens unchanged at first; rebrand accent later. |
| `src/components/Common/*` | copy | S | Pure UI primitives. |
| `src/components/Layout/*` | adapt | M | Nav items (Discover, Artists, Albums, Requests, Issues, Users, Settings); logo. |
| `src/components/Setup/*` | adapt | M | Steps: admin account (local) → media server (optional) → Lidarr → done. |
| `src/components/Login/*` | adapt | S | Local first; Plex/Jellyfin in M7; add Navidrome. |
| `src/components/TitleCard`, `MediaSlider`, `Slider` | adapt | M | Square artwork for albums, round for artists. |
| `src/components/MovieDetails`, `TvDetails` | adapt → `ArtistDetails`, `AlbumDetails` | L | Hero/backdrop layout reused; seasons → album grid; episodes → tracklist. |
| `src/components/RequestModal/*` | adapt | L | `TvRequestModal` → `ArtistRequestModal` (monitor mode + album checkboxes); `MovieRequestModal` → `AlbumRequestModal`; AdvancedRequester gains metadata profile. |
| `src/components/RequestList`, `RequestCard`, `RequestBlock`, `StatusBadge`, `DownloadBlock` | adapt | M | Add Needs-mapping and Fallback badges. |
| `src/components/IssueList`, `IssueDetails`, `IssueModal`, `IssueBlock` | adapt | S | Issue types. |
| `src/components/UserList`, `UserProfile`, `PermissionEdit`, `QuotaSelector` | adapt | M | Permission labels/tree; artist/album quotas. |
| `src/components/Settings/*` | adapt | L | `SonarrModal` → `LidarrModal` (+ metadata profile, monitor-new-items); new Metadata providers tab, Fallback (yt-dlp) tab. Plex/Jellyfin tabs kept for M7. |
| `src/components/Discover/*` | adapt | L | New slider types; drop studio/network/keyword. |
| `src/components/{PersonDetails,PersonCard,CollectionDetails,CompanyCard,CompanyTag,KeywordTag,AirDateBadge,RegionSelector (streaming)}` | n/a | — | Movie-specific. |
| `src/hooks/*`, `src/context/*` | copy | S | `useDiscover`, `useUser`, `useSettings`, etc. |
| `src/i18n/*`, `src/i18n/locale/*.json` | adapt | M | Keep the structure + all locales; movie/TV strings are pruned when components are replaced. |
| `src/pages/*` | adapt | M | Become react-router route modules; movie/tv/person/collection → artist/album. |
| `public/*` (icons, splash) | replace | S | Rebranded assets. |
| `server/constants/*`, `lib/permissions.ts` | port + copy to `web/src/server-types` | S | Exact numeric values kept. |
| `server/interfaces/api/*` | copy to `web/src/server-types` (M0), then replace with utoipa-generated types | M | |
| `server/entity/*` | port | L | SQLx schema (04). |
| `server/entity/MediaRequest.ts` + `subscriber/MediaRequestSubscriber.ts` | port | XL | Core lifecycle; keep every edge case listed in §3. |
| `server/entity/User.ts#getQuota` | port | M | Albums count like seasons. |
| `server/lib/overrideRules.ts`, `serviceDefaults.ts` | port | M | |
| `server/utils/requestLock.ts` | port | S | `tokio::sync::Mutex` per key (`dashmap`). |
| `server/api/servarr/base.ts`, `sonarr.ts` | port → `crates/lidarr` | L | Endpoint mapping in 02. |
| `server/api/externalapi.ts` (+ `lib/cache.ts`) | port | M | reqwest + SQLite TTL cache + rolling refresh. |
| `server/api/themoviedb`, `tvdb`, `rating/*`, `animelist.ts` | n/a | — | Replaced by music providers. |
| `server/api/plexapi.ts`, `plextv.ts`, `jellyfin.ts` | port (M7) | L | Music libraries (`type=artist`) instead of movie/show. |
| `server/lib/scanners/*`, `availabilitySync.ts` | port (M4/M7) | XL | Lidarr scanner + media server scanners. |
| `server/lib/downloadtracker.ts` | port | M | Lidarr `/queue` + yt-dlp jobs. |
| `server/lib/notifications/**` | port | L | Same agents, same bitmask. |
| `server/templates/email/*` (pug) | adapt | M | Converted to minijinja (Jinja-like). Markup copied. |
| `server/routes/**` | port | XL | axum handlers; same paths where applicable. |
| `server/lib/settings/*` | port | M | SQLite-backed settings with the same JSON shapes. |
| `server/job/schedule.ts` | port | M | `tokio-cron-scheduler`-style, same 6-field crons. |
| `server/middleware/auth.ts` | port | S | Same 403 semantics, same API-key headers. |
| `server/lib/imageproxy.ts` | port | M | Album art cache. |
| `server/lib/watchlistsync.ts`, `entity/Watchlist.ts` | n/a (later) | — | |
| `server/migration/**` | n/a | — | Fresh SQLx migrations. |
| `seerr-api.yml` | adapt (structure only) | M | Generated by utoipa; tags/paths mirror Seerr. |
| `cypress/` | n/a (initially) | — | |
| `LICENSE` | copy (into THIRD_PARTY_LICENSES.md) | S | |
