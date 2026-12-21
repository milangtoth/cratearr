# 02: Lidarr, the metadata landscape, and yt-dlp

> **Decision after this research (2026-12-21):** search goes through Lidarr first,
> with Deezer as the fallback, instead of Deezer only. Items found through Lidarr
> carry an MBID and skip the resolver in §4. Where this document says that browsing
> never uses Lidarr lookup, [03 §4](03-architecture.md) replaces it.

Sources:

- Lidarr `develop` at `f602526` (2026-12-20), cloned to `_reference/lidarr`. I used
  `src/Lidarr.Api.V1/openapi.json` and the C# services as the source of truth.
- Live probes of Deezer, iTunes, Wikidata and yt-dlp `2026.12.06` (run 2026-12-21).
- Web research on provider terms. Items marked *(unverified)* come from
  provider docs or secondary sources I didn't confirm against a live call or an
  official page.

---

## 1. Lidarr API v1

Auth: the `X-Api-Key` header (or the `apikey` query param). Base path `/api/v1`. All IDs are
Lidarr-internal ints, except `foreignArtistId` (MusicBrainz **artist** MBID)
and `foreignAlbumId` (MusicBrainz **release-group** MBID). Releases carry
`foreignReleaseId` (MB release MBID).

| Endpoint | Methods | Our use |
|---|---|---|
| `/system/status` | GET | Connection test, version gate, health. |
| `/qualityprofile`, `/metadataprofile`, `/rootfolder`, `/tag` | GET (+POST `/tag`) | Settings modal and advanced request options; cached 1 h (rolling) like Seerr. `tagRequests` creates `"<userId>-<name>"` tags. |
| `/artist/lookup?term=` | GET | **Resolver last resort only.** Supports the prefixes `lidarr:<mbid>`, `lidarrid:<mbid>`, `mbid:<mbid>` (`SkyHookProxy.cs:435`). It goes through Lidarr's metadata server. |
| `/album/lookup?term=` | GET | Same; used to confirm a release-group MBID. |
| `/artist` | GET, POST | GET (optionally `?mbId=`) for existence checks and the scanner. POST adds an artist; body below. |
| `/artist/{id}` | GET, PUT, DELETE | Update monitoring/tags; remove from the manage panel. |
| `/album` | GET, POST | `GET ?artistId=` / `?foreignAlbumId=` to find albums after an artist add. POST adds a single album (and its artist if missing) with `addOptions.addType=manual`, which survives metadata-profile filtering. |
| `/album/{id}` | GET, PUT | |
| `/album/monitor` | PUT | `{albumIds:[…], monitored:true}`: monitor selected albums of an existing artist. |
| `/command` | POST, GET `/command/{id}` | See commands below; poll the command id for completion. |
| `/manualimport` | GET, POST | GET `?folder=&artistId=&filterExistingFiles=&replaceExistingFiles=` returns candidate mappings; POST imports them. Used when automatic scan matching fails for fallback files. |
| `/queue`, `/queue/details`, `/queue/status` | GET | Download progress (`albumId`, `artistId`, `size`, `sizeleft`, `timeleft`, `estimatedCompletionTime`, `status`, `trackedDownloadState`). |
| `/wanted/missing` | GET | Paged monitored albums with no files. Drives fallback trigger (c). |
| `/history`, `/history/since?date=`, `/history/artist` | GET | Grab/import events for availability sync and for "never grabbed" detection. |
| `/trackfile?albumId=` | GET | Track-level availability and quality (`quality.quality.name`). |

**POST /artist body** (from `ArtistResource` + `AddArtistOptions`):

```json
{
  "foreignArtistId": "<artist mbid>",
  "artistName": "Radiohead",
  "qualityProfileId": 1,
  "metadataProfileId": 1,
  "rootFolderPath": "/music",
  "monitored": true,
  "monitorNewItems": "all | none | new",
  "tags": [3],
  "addOptions": {
    "monitor": "all | future | missing | existing | latest | first | none | unknown",
    "albumsToMonitor": ["<release-group mbid>", "..."],
    "monitored": true,
    "searchForMissingAlbums": true
  }
}
```

`AlbumMonitoredService.SetAlbumMonitoredStatus`: **if `albumsToMonitor` is
non-empty it wins over `monitor`**. Exactly those albums get monitored and
every other album is unmonitored. `future` unmonitors all existing albums
(with or without files) and relies on `monitorNewItems` for new ones.

**Commands** (`POST /command {name, …}`):

| Name | Fields | Use |
|---|---|---|
| `ArtistSearch` | `artistId` | After an artist add/update with monitored albums. |
| `AlbumSearch` | `albumIds: int[]` | After monitoring selected albums. |
| `RefreshArtist` | `artistIds: int[]`, `isNewArtist` | Pick up new albums before monitoring. |
| `DownloadedAlbumsScan` | `path`, `downloadClientId?`, `importMode: Auto/Move/Copy` | Fallback hand-off: import a staging folder. |
| `RescanFolders` | `folders?` | Standalone→Lidarr migration. |
| `RefreshMonitoredDownloads` | — | Before reading `/queue` (same as Seerr). |

**Connect → Webhook payloads** (`NzbDrone.Core/Notifications/Webhook`). Every
payload has `eventType`, `instanceName` and `applicationUrl`.

| eventType | Body | Our reaction |
|---|---|---|
| `Test` | — | 200 OK. |
| `Grab` | `artist`, `albums[]`, `release{quality, releaseTitle, indexer, size…}`, `downloadClient`, `downloadId` | Album → PROCESSING; stop the fallback "never grabbed" timer. |
| `Download` (import) | `artist`, `album`, `tracks[]`, `trackFiles[]{path, quality, size}`, `deletedFiles[]`, `isUpgrade`, `downloadId` | Album → AVAILABLE (or PARTIALLY_AVAILABLE by track count), request COMPLETED, `MEDIA_AVAILABLE`. If `isUpgrade` replaced fallback files → clear the "Fallback (lossy)" badge. |
| `DownloadFailure` / `ImportFailure` | quality, releaseTitle, downloadClient, downloadId / album payload | Count toward fallback escalation. |
| `AlbumDelete` | `artist`, `album`, `deletedFiles` | Album → DELETED if files deleted. |
| `ArtistAdd` / `ArtistDelete` | `artist` (+`deletedFiles`) | Link or unlink `lidarr_artist_id`. |
| `Rename`, `Retag` | — | Ignore. |
| `Health`, `HealthRestored`, `ApplicationUpdate` | level, message | Surface on the Lidarr status card. |

`WebhookArtist`: `id, name, disambiguation, path, mbId, type, overview, genres, images, tags`.
`WebhookAlbum`: `id, mbId, title, disambiguation, overview, albumType, secondaryAlbumTypes, releaseDate, genres, images`.
`WebhookTrackFile`: `id, path, quality, qualityVersion, releaseGroup, sceneName, size, dateAdded`.

### Measured with Lidarr 3.1.6 (M3)

- `POST /artist` answers within a second and loads the albums in the background.
  `addOptions` stays non-null until that is done (4–5 s). Changes made before are overwritten.
- With `monitor: none` the artist itself ends up unmonitored, whatever `monitored` says.
  Monitored albums of such an artist are missing from `/wanted/missing`.
- `POST /album` with `addType: manual` adds an album outside the metadata profile, and
  it survives `RefreshArtist`.
- A 400 body is a list of `{propertyName, errorCode, errorMessage}`. `ArtistExistsValidator` and
  `AlbumExistsValidator` mean it is there already. `MusicbrainzId` without a code means
  that the ID is unknown.
- With the metadata server down, adding answers 500 and lookups 503.
- Tag labels are lowercased, and creating an existing one returns its ID.
- `artist/lookup` returns MusicBrainz' links, usually with one to Deezer. Lookups can take
  more than 25 s.

### Findings from the source that change the design

1. **Adding needs Lidarr's metadata server, even with a correct MBID.**
   `AddArtistService` and `AddAlbumService` both call `AddSkyhookData`,
   which calls `GetArtistInfo` / `GetAlbumInfo` on the configured metadata source
   (`api.lidarr.audio` by default). During a metadata outage, `POST /artist`
   fails no matter how good our MBID is. So:
   - A Lidarr add failure that looks like metadata unavailability (5xx, or a
     400 whose body mentions the metadata source/SkyHook) is **retryable**
     (`fulfillment_state = retrying`). It is **not** Seerr's terminal FAILED.
   - Repeated retryable failures count toward fallback trigger (b) "Lidarr
     unreachable", configurable as "unreachable *or* can't add".
   - Lidarr's `MetadataSource` config (`IMetadataRequestBuilder.cs`) can point
     at a mirror. We document it, and show it in the Lidarr status card when
     `/system/status` reports it.
2. **The metadata profile filters albums.** Lidarr only knows albums that match
   the artist's metadata profile (primary/secondary types, release statuses). An
   EP requested under an "Albums only" profile won't exist after `POST /artist`.
   For selected-album requests we therefore `POST /album` with
   `addOptions.addType=manual` for any album missing after the refresh.
3. **Lidarr search is async.** Commands return immediately. Availability comes
   back through webhooks or polling, never from the add call.
4. **Paths must match for the hand-off.** `DownloadedAlbumsScan.path` is
   resolved *inside the Lidarr container*. The fallback staging folder must
   be mounted at the same path in both containers, or the admin configures a
   path mapping (`our_path → lidarr_path`) in the fallback settings.

---

## 2. The MusicBrainz problem

The Lidarr metadata server has been unreliable since April 2025, and its README
still carried a "recovering / rebuilding cache" notice in December 2026
(Lidarr issue #5498, plus #6219 about corrupted metadata rows breaking the UI).
Lidarr calls `api.lidarr.audio`, not MusicBrainz directly, so an outage of
either breaks Lidarr lookups.

**Design rule: MBIDs are a fulfillment detail, not an identity.**

- Our identity for an artist or album is `(provider, provider_id)`, primarily
  Deezer. Search, browse, discover, detail pages, requests, approvals,
  quotas, notifications, issues: none of these touch MusicBrainz or Lidarr lookup.
- `mbid` is a nullable column, filled by the resolver (§4) **only when an
  approved request is about to be sent to Lidarr**, or opportunistically when a
  cheap source (Last.fm, Wikidata) has already returned it.
- If resolution fails, the request stays APPROVED with
  `fulfillment_state = needs_mapping`. Users see "Approved, waiting for
  mapping", never an error.
- An outage of Wikidata, Last.fm, Lidarr or MusicBrainz only delays the
  hand-off. It never blocks browsing or creating requests.

---

## 3. Alternative metadata providers

| Provider | Key? | Status (probed 2026-12-21) | Limits / terms | Role |
|---|---|---|---|---|
| **Deezer public API** (`api.deezer.com`) | No (OAuth only for user data) | ✅ Live. `/search/artist`, `/artist/{id}` (`nb_album`, `picture_xl` 1000²), `/album/{id}` (`upc`, `release_date`, `record_type`, `genres`, `tracks`), `/track/{id}` (`isrc`, `duration`, `track_position`, `disk_number`), `/chart/0/albums`, `/genre`, `/artist/{id}/related`, `/editorial/{id}/releases` | ~**50 requests / 5 s per IP** (third-party sources, consistent; quota errors return `{"error":{"code":4}}` with HTTP 200) *(unverified officially)*. Images on `cdn-images.dzcdn.net`. Terms allow non-commercial catalog display with attribution. | **Primary**: search, artist/album/track, charts, genres, related, images, UPC, ISRC. |
| **Apple iTunes Search/Lookup** (`itunes.apple.com/search`, `/lookup`) | No | ✅ Live. `entity=album|musicArtist|song`, `collectionId`, `trackCount`, `artworkUrl100` (rewrite `100x100bb` → `3000x3000bb` for large art) | ~20 req/min per IP (Apple docs) *(unverified)*. | Fallback search, artwork, UPC lookup (`/lookup?upc=`), `apple_id`. |
| **Last.fm** | Yes (free API key) | Not probed (no key) | Terms: attribution, non-commercial use; guidance of ≤5 req/s per key *(unverified)*. | Tags (genre), similar artists, top charts, often returns `mbid` on `artist.getInfo` / `album.getInfo`. |
| **Discogs** | Token (personal access token) | Not probed | **60 req/min authenticated, 25 unauthenticated**, moving 60 s window; `X-Discogs-Ratelimit-Remaining` headers; requires a unique User-Agent. | Optional: labels, formats, credits, release detail; `discogs_id`. |
| **Wikidata** (`query.wikidata.org/sparql`) | No | ✅ Live. Deezer artist **P2722** → MB artist **P434** (399 → `a74b1b7f…` Radiohead). Deezer album **P2723** → MB release group **P436** (302127 → `48117b90…` Discovery). | WDQS: 60 s query time per minute per IP, needs a descriptive User-Agent; 429 + `Retry-After` on overload. | **MBID crosswalk** (also Spotify P1902/P2205, Apple P2850/P2281, Discogs P1953/P1954). |
| **Spotify Web API** | OAuth client creds | Not probed | Since Feb–Mar 2026, Development Mode needs a Premium account, has a 5-user cap and fewer endpoints (e.g. `browse/new-releases` removed for new dev apps). July 2026: up to 25 client IDs per developer, but a **shared** quota. Extended quota needs a registered business + 250k MAU. | **Optional only**, behind a feature flag; not in the default chain. |
| **Fanart.tv** | Project API key (+ optional personal key) | Not probed | *(unverified)* free for non-commercial use. Keyed by **MBID**. | Optional artist backgrounds/logos once the MBID is known. |
| **TheAudioDB** | Free test key `2`; premium via Patreon | Not probed | *(unverified)* free key limited (~30 req/min), some endpoints premium-only. Keyed by name or MBID. | Optional artist bios/banners. |
| **MusicBrainz** | No | Not used for browse | 1 req/s per IP, User-Agent required. | **Not used** for search/browse/display (by requirement). May be an optional resolver step if the admin enables it. |

**Verified data quirks**

- Deezer `GET /album/{id}` returns `tracks.data[].isrc = null`. ISRCs need a
  `GET /track/{id}` per track (14 calls for a 14-track album). Fetch ISRCs
  **lazily**, only for MBID resolution or fallback tagging, and count them
  against the 50/5 s budget through a shared token bucket.
- Deezer `record_type` ∈ `album | ep | single | compile`. This maps to Lidarr's
  primary types; `compile` → "Compilation" secondary type.
- Deezer returns quota errors as HTTP 200 with an `error` object, so the client
  must check the body, not just the status.

---

## 4. MBID resolution strategy

> The first plan. M3 built a stricter and simpler one: 03 §5.

Runs **only** when a request enters APPROVED (or on a manual retry, or the
scheduled retry job). Runs per entity: the artist first, then each requested album.

```
resolve(entity):
  1. cache        mbid_mapping table (provider, provider_id) → mbid, confidence, source
  2. wikidata     SPARQL by Deezer ID (P2722/P2723), then Apple/Discogs IDs
  3. lastfm       artist.getInfo / album.getInfo → mbid (if a key is configured)
  4. upc/isrc     OPTIONAL, off by default (talks to MusicBrainz WS2, 1 req/s):
                  album: /release?query=barcode:<upc> → release → release group;
                  artist: /isrc/<isrc of top track> → recording → artist credit.
                  Lidarr's lookup has no barcode/ISRC prefix, so it can't do this.
  5. lidarr       /artist/lookup?term=<name>  |  /album/lookup?term=<artist> <title>
                  (metadata server; last resort)
  → candidates scored; best ≥ threshold accepted
```

**Confidence scoring (0–100)**, computed for every candidate that doesn't come
from an ID-exact source:

| Signal | Weight | Notes |
|---|---|---|
| Normalized name similarity (Jaro-Winkler; Seerr already uses `wink-jaro-distance`) | 40 | NFKD, casefold, strip "the", punctuation, `feat.` |
| Album-count overlap (artist) / track-count match ±1 (album) | 20 | Deezer `nb_album` vs Lidarr `statistics.albumCount` or MB RG count |
| Release-year overlap | 20 | Artist: earliest/latest release years; album: year equal ±1 |
| Disambiguation / type agreement | 10 | Person vs group, `record_type` vs primary type |
| Shared external ID (Discogs, Apple, Spotify) | 10 | From Wikidata or Lidarr `links` |

- ID-exact sources (cached mapping, Wikidata P434/P436 on our exact Deezer
  ID, UPC→release) get confidence 95 and still need a name check above 0.8.
- Accept at ≥ 80. Between 50 and 79 → `needs_mapping` with the
  candidates stored for the admin to pick from. Below 50 → `needs_mapping`
  with no suggestion.
- **Admin UI**: a "Needs mapping" filter in Requests, a panel listing candidates
  (name, disambiguation, album count, years, link to musicbrainz.org), and a
  "Paste MBID" field that validates the UUID format and stores it at
  confidence 100, source `manual`.
- **Retries**: the `mbid-resolve-retry` job uses exponential backoff with full
  jitter: 5 min, 15 min, 1 h, 4 h, then every 12 h, capped at 14 days. After
  that it waits for manual mapping only. Network errors don't consume
  attempts; "resolved nothing" does.
- Successful mappings are written to `mbid_mapping` and reused for every
  later request. Wikidata misses are cached negatively for 7 days.

---

## 5. yt-dlp fallback

Probed: yt-dlp `2026.12.06` (mise-managed, Deno present on this machine).

### 5.1 When it triggers

The feature is **off by default**. It needs both the admin setting
`fallback.enabled` and the user permission `REQUEST_FALLBACK` (or
`MANAGE_REQUESTS`). Each trigger is a separate toggle:

| Trigger | Default when enabled | Condition |
|---|---|---|
| (a) unresolvable MBID | off | `needs_mapping` for ≥ N hours (default 72) |
| (b) Lidarr unreachable / can't add | off | `retrying` for ≥ N hours (default 24), counting metadata-server add failures (§1) |
| (c) not grabbed | off | Album monitored + searched in Lidarr for ≥ N days (default 14) with no `Grab` in `/history` and still in `/wanted/missing` |
| (d) manual | on | Admin, or a user with `REQUEST_FALLBACK`, clicks "Fetch via fallback" |

### 5.2 Finding the source

1. **YouTube Music album search.** Verified:
   `yt-dlp --flat-playlist -J "https://music.youtube.com/search?q=<artist> <album>#albums"`
   returns `music.youtube.com/browse/MPREb_…` entries. Resolving one with
   `--flat-playlist -J` yields the official album playlist
   (`id: OLAK5uy_…`, `title: "Album - Discovery"`, 14 entries with
   `title`, `duration`, `url`). For Daft Punk "One More Time", YouTube Music said
   321 s and Deezer said 320 s, which supports the ±3 s tolerance.
2. **Match** each candidate album against the provider tracklist:
   - track count equal (or YTM ≥ provider for deluxe editions, scored down)
   - per track: normalized title similarity ≥ 0.85, duration within ±3 s
     (±1 % for tracks over 10 min), order agreement
   - **reject** titles matching `/\b(live|cover|karaoke|remix|sped ?up|slowed|
     nightcore|8d|instrumental|reverb)\b/i`, unless the *provider* title
     has the same token
3. **Track-by-track fallback** when no album scores ≥ threshold:
   search `#songs` per track (`"<artist> <title>"`) and keep a result only if the
   duration is within ±3 s and the uploader is the artist's "- Topic" channel or
   an official artist channel. "Topic" uploads are auto-generated from label
   deliveries.
4. **Score** = 0.5·title + 0.3·duration + 0.1·count + 0.1·channel trust.
   At ≥ 0.85 → auto-download. 0.6–0.85 → `fallback_review` (an admin sees
   candidates side by side with the provider tracklist). Below 0.6 → fail.

### 5.3 Downloading

- Subprocess per job via `tokio::process::Command`, killed on cancel.
  Arguments:
  `-f bestaudio[acodec=opus]/bestaudio[ext=m4a]/bestaudio -x --audio-format best`
  (keeps the native opus/m4a; **no transcoding to FLAC**; an optional MP3/Opus re-encode
  is a setting), `--embed-metadata` off (we tag ourselves), `--no-playlist` per
  track, `-o <tmp>/<idx>.%(ext)s`, `--newline --progress-template
  "download:%(progress._percent_str)s|%(progress.speed)s|%(progress.eta)s"`
  for parseable progress, `--cookies <file>` if configured,
  `--limit-rate`, `--sleep-requests`, `--retries 3 --fragment-retries 5`.
- **Runtime dependencies (important):** since yt-dlp 2025.11, full YouTube
  support needs an **external JavaScript runtime (Deno ≥ 2.3 recommended;
  Node ≥ 22 only with `--js-runtimes node`) plus the matching `yt-dlp-ejs`
  version** that each yt-dlp release pins. The official standalone binaries bundle
  EJS; pip installs need `yt-dlp[default]`. Some clients also need **PO
  tokens**, best supplied by a provider plugin (e.g. bgutil). Without the runtime,
  formats are skipped with 403-prone warnings.
  → The Docker image ships yt-dlp (official binary) + Deno + ffmpeg.
  The startup health check verifies all three, and the feature disables itself
  if any is missing.
- ffmpeg is used for remux only (`-c copy`, e.g. webm/opus → .opus Ogg container)
  and for embedding cover art in m4a.
- Concurrency: a global semaphore (default 1 album, 2 parallel tracks), plus
  per-job retry with jittered backoff (3 attempts). HTTP 429/403 results
  trigger a cool-down of the whole queue (default 30 min).

### 5.4 Tagging and placement

- Tagging with **`lofty`** (pure Rust; reads and writes ID3v2, MP4 atoms, Vorbis
  comments in Ogg/Opus). Fields: artist, album artist, album, title,
  track/total, disc/total, year/date, genre, ISRC, label (if known), embedded
  front cover (Deezer `cover_xl`), and `MUSICBRAINZ_ARTISTID` /
  `MUSICBRAINZ_RELEASEGROUPID` / `MUSICBRAINZ_ALBUMID` when known.
- Naming, Lidarr-style:
  `{Album Artist}/{Album Title} ({Release Year})/{track:00} - {Track Title}.{ext}`,
  with multi-disc `{disc}{track:00}` and filesystem-unsafe characters replaced
  like Lidarr's `CleanFileName`.

### 5.5 Handing off

- **MBID known and the artist is in Lidarr (or can be added):** write to
  `fallback.staging_dir/<job-id>/…`. Then `POST /command
  {name:"DownloadedAlbumsScan", path:<lidarr-visible path>, importMode:"Move"}`.
  Poll the command, then confirm via `/trackfile?albumId=`. If nothing was
  imported, fall back to `GET /manualimport?folder=…&artistId=…` → `POST
  /manualimport` with our album/track IDs. Lidarr then owns the files and can
  **upgrade** them through its normal cutoff logic. The album stays monitored so a
  lossless grab replaces them.
- **No MBID:** write to `fallback.library_dir` (standalone library), which the
  media server scans directly. Record `placement = standalone`. When the MBID
  resolves later, a notification and button offer "Import into Lidarr", which
  moves the folder to staging and runs the hand-off above.

### 5.6 Upkeep

- The Docker image pins yt-dlp and Deno versions. A weekly CI rebuild bumps
  yt-dlp (yt-dlp often ships fixes within days of YouTube changes).
- For bare-binary installs, an optional `ytdlp-update` job runs `yt-dlp -U`,
  only when the binary is the official self-updating build and is writable.
- At startup and daily: `yt-dlp --version`, `deno --version`, `ffmpeg
  -version`. The result is shown on a "Fallback health" card (versions, last
  successful download, last error, and whether the yt-dlp version is over 60 days old).
- Fallback media gets a **"Fallback (lossy)"** badge. The DB records `source =
  youtube_music`, `source_url`, `codec`, `bitrate_kbps`, `placement`, and the
  per-track match score.

---

Sources:
[Lidarr #5498](https://github.com/Lidarr/Lidarr/issues/5498),
[Lidarr #6219](https://github.com/Lidarr/Lidarr/issues/6219),
[Self-hosted music still sucks (2026)](https://www.joekarlsson.com/blog/self-hosted-music-still-sucks-in-2026/),
[yt-dlp #15012: external JS runtime required](https://github.com/yt-dlp/yt-dlp/issues/15012),
[yt-dlp/ejs](https://github.com/yt-dlp/ejs),
[yt-dlp PO Token Guide](https://github.com/yt-dlp/yt-dlp/wiki/PO-Token-Guide),
[Spotify dev-mode changes (TechCrunch, Feb 2026)](https://techcrunch.com/2026/02/06/spotify-changes-developer-mode-api-to-require-premium-accounts-limits-test-users/),
[Spotify Web API quota updates (Jul 2026)](https://developer.spotify.com/blog/2026-07-23-web-api-quota-updates),
[Discogs rate limits](https://apis.io/rate-limits/discogs/discogs-rate-limits/),
[Deezer developer FAQ](https://support.deezer.com/hc/en-gb/articles/360011538897-Deezer-FAQs-For-Developers).
