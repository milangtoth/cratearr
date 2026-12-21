# 06: Roadmap

Each milestone ends with green CI (fmt, clippy `-D warnings`, tests, web
lint/typecheck/build, Docker build) and an updated `CHANGELOG.md`.

## M0: Scaffold ✅ (this scaffold)

- Cargo workspace (`server`, `core`, `metadata`, `resolver`, `lidarr`,
  `fallback`) builds. `cratearr` binary serves `GET /api/v1/status` →
  `{version, commitTag, updateAvailable:false, commitsBehind:0}` (Seerr shape),
  plus `GET /api/v1/settings/public` (uninitialized defaults), `/healthz` and `/version`.
- SQLite opened in WAL mode under `$CRATEARR_DATA_DIR`; embedded SQLx
  migrations run at startup (first migration empty).
- Seerr frontend copied into `web/`, switched to Vite with `next/*` shims,
  rebranded to Cratearr, movie/TV pages stubbed. `pnpm typecheck`, `pnpm lint`
  and `pnpm build` pass. It runs against an in-browser mock (`VITE_MOCK=1`).
- `web/dist` embedded in the binary; SPA fallback works.
- Dockerfile (multi-stage; runtime has yt-dlp, deno, ffmpeg), compose
  example with Lidarr, GitHub Actions (CI and tag-triggered release), Makefile, licenses/NOTICE, README,
  CONTRIBUTING, CLAUDE.md.

**Acceptance**:
- `make build && ./target/release/cratearr` (with `CRATEARR_DATA_DIR=./data`) serves the UI at :5055.
- `curl :5055/api/v1/status` returns 200.
- `docker build .` succeeds, and the image runs as `568:568` with a read-only root.

## M1: Setup, login, permissions, Lidarr connection ✅

- Migrations: `user`, `session`, `settings`.
- `POST /settings/initialize`, setup wizard (break-glass admin → Lidarr → login methods → finish),
  route guard (uninitialized → `/setup`, anonymous → `/login`).
- Login with Jellyfin and OIDC (Authentik), next to the one local admin.
- Environment variables override settings and lock their field in the UI.
- `/auth/local`, `/auth/logout`, `/auth/me`. Admins set passwords directly, and
  `cratearr reset-owner-password` helps a locked-out owner. Reset links moved to M8.
- Permission bitmask port with the Seerr unit tests (`permissions` truth
  table). User CRUD + permission editor.
- `/settings/lidarr` CRUD, `/settings/lidarr/test` (system/status,
  profiles, metadata profiles, root folders, tags). It always asks Lidarr; the
  cached fallback moved to M3.

**Acceptance**:
- Fresh container → wizard → admin can log in.
- A Jellyfin user and an Authentik user can log in; the local admin still can with both stopped.
- A field set by an environment variable is locked in the UI, and no API response
  contains the Lidarr API key.
- Lidarr test shows the version and profiles.
- A non-admin gets 403 on `/settings/*`.
- Session survives restart.
- Argon2 hashes verified.

## M2: Metadata providers, cache, search, artist and album pages ✅

- Lidarr search first, then Deezer, then iTunes; Last.fm (optional key)
  for bios and tags.
- `provider_cache` with SWR, plus the circuit breaker; image proxy.
- `/search`, `/artist/{id}`, `/artist/{id}/albums`, `/artist/{id}/related`, `/album/{id}`,
  where `id` is `mbid:<uuid>`, `deezer:<id>` or `apple:<id>`.
- Artist and album pages and cards adapted from Seerr. The request button and status
  badges follow in M3, Discover in M6.

**Acceptance**:
- Search "radiohead" returns in < 50 ms cached. Uncached it is as fast as Lidarr
  answers, and never waits more than 3 s before trying Deezer.
- With Lidarr stopped, search returns Deezer results. With the network cut,
  previously viewed pages still render from cache.
- No browse path calls MusicBrainz directly (asserted by a test HTTP recorder).

## M3: Requests, approval, MBID resolver, sending to Lidarr ✅

- Cached Lidarr profiles, root folders and tags, for when Lidarr is down.
- Migrations: `media`, `media_request`, `request_album`, `job`.
- Requests for all albums, future albums or chosen albums of an artist, with the edge
  cases from 01 §3: duplicates, album dedupe, permissions, auto-approve, request-as,
  advanced options, server fallback, `tagRequests`.
- ntfy push for new pending requests, and for ones that failed or need mapping.
- MBID resolver without guessing (03 §5), and a window to choose the match.
- Sending to Lidarr as a job that survives restarts and outages (03 §7).
- Request window, request list, status badges, notification settings.
- Moved: `fulfillment_attempt` to M5; secondary servers, override rules and quotas to M8.

**Acceptance**:
- Requesting an artist with "future" creates it in Lidarr with all
  existing albums unmonitored.
- A pending request reaches ntfy, and approving it adds the music to Lidarr.
- Requesting 2 selected albums monitors exactly those (including an EP outside
  the metadata profile, via manual album add).
- A request for an artist without an unambiguous link reaches `needs_mapping` and
  is sent after the admin pastes an MBID.
- With Lidarr stopped, requests go to `retrying` and are sent automatically
  when it comes back.
- Kill -9 during a send → the job resumes after restart.

## M4: Availability sync ✅

- Lidarr webhook receiver (`/api/v1/webhook/lidarr?token=`), plus
  `lidarr-scan`, `lidarr-recent-sync`, `download-sync`, `availability-sync`
  and `cache-clean-up` (03 §8).
- Partial availability by track files; availability is only logged (agents come in M8).
- The scan covers the whole library, so music that is already in Lidarr shows
  as available and can't be requested.
- Jobs & Cache settings page: run a job now, see the last error, flush caches.
  Schedules are fixed in the code, not editable.
- Download progress on cards, the album page and the request list.
- Migration 0005: `job_state`, `sync_cursor`, an index on `media`.
- Moved: the media manage slide-over to M8.

**Acceptance**:
- An import webhook flips an album to AVAILABLE and the request to COMPLETED
  within 1 s.
- Without a webhook, polling catches it within 5 min.
- Deleting an album in Lidarr marks it DELETED and allows re-request.
- Queue progress shows on cards.

Checked with tests against a fake Lidarr, and by hand against a real Lidarr
3.1.6 in Docker with FLAC files imported through its API:
- Music that was in Lidarr but never requested showed as available on Deezer
  and MusicBrainz search, artist and album pages, and could not be requested (409).
- With the webhook, an import made the album AVAILABLE and the request COMPLETED
  in 11 to 24 ms (4 runs, polled every 10 ms). Without it, the 5-minute timer did it
  2 min 49 s after the import. A scan that failed while Lidarr was stopped ran again
  after 5 minutes without restarting Cratearr.
- 3 of 6 tracks gave PARTIALLY_AVAILABLE; an album deleted in Lidarr became DELETED in
  0.35 s and could be requested, sent and completed again; with Lidarr stopped, no job
  deleted anything; imports during a scan that was started over and over never
  gave DELETED.
- Albums that Cratearr added have `anyReleaseOk` true. A 4-track edition of a
  10-track album was imported; Lidarr switched its release, so the album is AVAILABLE.
  With `anyReleaseOk` false, Lidarr rejected the same files with "Album release not requested".
- `GET /artist/{id}` has `statistics`; `/album`, `/history/since` and the Test
  webhook match our structs.
- The released 0.3.1 image started on a copy of the M4 database: sign-in, search and the
  request list answered 200.

Not checked live: `/queue/details` with a real download (Lidarr had no indexer, so
its answer was empty and the structs were only compared with Lidarr's source).
Known gaps: files that Lidarr finds by rescanning its folders send no webhook (the
5-minute check often sees them through history, otherwise the nightly scan does);
and two release groups of one artist with the same title and year can both show as
available when only one is in the library.

## M5: yt-dlp fallback ✅

- Settings → Fallback (admins): switch, three trigger switches with thresholds, the
  staging folder as Lidarr sees it, a speed limit, and a health card (yt-dlp, deno,
  ffmpeg, folders, cookies, last success and error, pause, old yt-dlp). The `REQUEST_FALLBACK`
  permission. The folders and program paths are environment variables (03 §12).
- YT Music album matcher (`#albums` search → `MPREb_` → `OLAK5uy_`), track-by-track
  fallback, scoring, and the review queue (Fallback page, review window, ntfy "Needs review").
- Queue (`download_job`): one album at a time, progress parsing, cancel, retries, a 30-minute
  pause after 429/403, restart from every state; lofty tagging with the cover; Lidarr-style naming.
- Hand-off: staging + `DownloadedAlbumsScan` (path mapping) → `manualimport`, never
  over a track that Lidarr has a file for; standalone library folder.
- Triggers `unmapped`, `unreachable`, `notGrabbed` (job `fulfillment-tick`) and by hand;
  the lossy badge; `fulfillment_attempt` for every way a request is fulfilled.
- Migration 0006: `download_job`, `fulfillment_attempt`, `media_request.fulfillment_since`.

**Not in M5**: "Import into Lidarr" for standalone music; the media manage slide-over
(moved to M8); MP3 re-encoding; fallback for requests of "all" or "future" albums.

**Acceptance**:
- With the feature off, there are no yt-dlp invocations and no fallback UI.
- Manual fallback of a known album yields correctly tagged files that Lidarr
  imports, and the album shows the lossy badge.
- A later Lidarr upgrade clears the badge.
- A low-confidence match lands in review instead of downloading.
- Removing deno from the image disables the feature with a clear health error.

Checked with tests (a stand-in yt-dlp, deno and ffmpeg, a stateful fake Lidarr; no
internet), and by hand with the image built from the tree (read-only root, 568:568, all
capabilities dropped, 512 MB), real Lidarr 3.1.6 and real yt-dlp 2026.12.12 on YouTube Music:
- Off: no yt-dlp call on start, on any page or in any job, and no fallback UI. On: the card
  showed the real versions. With `deno` masked, or a staging folder that 568 can't write,
  the feature was unavailable with the reason.
- A real single (1 track, Opus, 131 kbps, 174 s, ffprobe) was found, downloaded in about
  12 s, tagged with a 500×500 cover, put in the library folder, the request completed, the
  Lossy badge showed, and a library scan did not mark it deleted.
- A first real download of a 4-track EP was thrown away: the album had no MBID yet, so
  it had nowhere to go. Now such a job fails before it asks YouTube.
- The hand-off to Lidarr (files made of one real download, served by a stand-in yt-dlp):
  imported in 11 s, album AVAILABLE, request COMPLETED, badge, staging empty. Lidarr's scan
  never took the files ("Unknown Artist <job id>"); the manual import took them every time,
  also with Lidarr seeing the folder under another path. A FLAC import over them cleared
  the badge. With FLACs imported while a job ran, the FLAC files and ids stayed: the job
  was cancelled when all tracks had one, and only the free tracks were imported otherwise.
- `docker kill` while downloading and while importing: the job finished, 4 track files, one
  import, no extra process. Cancelling during a download stopped the stand-in yt-dlp and its child in 1 s.
- Unsure match: review in the UI, rejected → cancelled, accepted → downloaded and imported.
  The page and the review window fit 375 px wide without sideways scrolling.
- The released 0.4.0 image (linux/amd64) started on a copy of the M5 database: sign-in,
  search, the request list and public settings answered 200.
- Peak memory of Cratearr with the stand-in: under 30 MiB. Real yt-dlp and deno were
  not measured.

Not checked: the 403 and 429 paths on real YouTube (not provoked), cookies, real ffmpeg
being cancelled, a track list for an album that Lidarr knows only by MBID (Deezer is the
source of the track list), a fallback EP end to end with real downloads (the YouTube budget
allowed one single and one EP that failed for the reason above), more than one Lidarr server.

## M6: Discover ✅

- Discover home page with sliders: recently added, recent requests, popular albums and
  artists, new releases, similar artists ("Because you requested X"), genres, and Last.fm
  top artists and tags when a key is set. Admins reorder, switch off, create (genre,
  Last.fm tag, search), edit, delete and reset them.
- A page behind every slider, genre and tag pages, and the Albums and Artists menu entries.
- Chart country: the main setting, and per user (Default, Worldwide or a country).
- Job `discover-refresh` (at startup, every 6 h) keeps the lists cached.
- Migration 0007: `discover_slider`, `media.available_at`, `sync_cursor.library_dated`.
- Also: "Use a link" for the fallback. A manager pastes a YouTube link for a failed,
  cancelled or unsure job and reviews it before anything downloads; rejected matches of a
  failed job can be chosen as well. Migration 0008.

**Changed from the plan** after probing the providers (2026-12-21):
- Deezer's `/chart/0/albums` ignores the country and holds odd old albums. Popular lists
  come from the "Top <country>" playlists of Deezer's own chart account instead.
- Deezer's `/editorial/{id}/releases` is empty. New releases are the albums of the last 60
  days in Apple's top albums for the country, so albums that already sell, not every release.
  They get Deezer's id in the background; the rest keep Apple's.
- Deezer's lists of artists per genre ignore the genre. A genre's artists are those of its
  popular albums.

**Not in M6**: filters by release type and year (the chart lists have neither), label pages
(Discogs), watchlists.

**Acceptance**:
- Discover renders 6+ default sliders in < 1 s uncached.
- The admin can reorder, disable and create sliders.
- Region change updates charts.

Checked with tests, and once by hand against the real Deezer and Apple with an empty
database: of 7 lists asked for at once, 6 answered within 0.6 s and new releases took 1.4 s
(Apple). The charts of NL, DE and JP differ.

Also by hand, with the embedded UI: the page, dragging a slider, saving a new order. "Use a
link" with real YouTube links: a perfect album match still waited for review, a dead link kept
the earlier match, one video for an album and another site were refused.

Not checked: Last.fm with a real key, "Recently added" with a real library, a download from
a pasted link.

## M7: Media servers

- Plex (PIN login, music libraries), Jellyfin library scan and QuickConnect, Emby,
  Navidrome/Subsonic (login, library scan); user import; library scans as
  availability sources; "Open in …" links.

**Acceptance**:
- Each server type can be configured in setup.
- Users of that server can log in.
- An album added outside Lidarr shows as AVAILABLE after a recently-added scan.

## M8: Notifications, quotas, issues, public API docs

- Password reset links by email.
- The remaining notification agents + templates; per-user notification settings; quotas (artist/
  album) with `QuotaDisplay`; issues + comments; blocklist; override rules;
  requests for secondary servers; network settings; logs page.
- OpenAPI completeness pass; `/api-docs`; API key auth; generated TS client
  replaces `web/src/server-types`.

**Acceptance**:
- Each agent's "test" works against a mock server.
- Quota exceeded → 403 `QuotaRestrictedError` with the Seerr message shape.
- The OpenAPI spec validates (spectral), and the TS client compiles.

## M9: Polish, i18n, mobile, performance

- i18n extraction; prune movie/TV strings; mobile layout pass; PWA assets;
  accessibility pass.
- Performance budget in CI: cold start < 300 ms, p95 < 50 ms cached API calls,
  idle RSS < 50 MB (measured in the container after 10 min idle with 1k
  media rows). The image was 934 MB in M0 (arm64), mostly
  Debian's ffmpeg with its libraries, plus Python and Deno. Target: < 350 MB, by using a smaller
  static ffmpeg, and a `-slim` tag without the fallback runtime.

**Acceptance**:
- The budget is met in the CI perf job.
- Lighthouse mobile ≥ 90 performance / ≥ 95 accessibility on Discover.
