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
| **Deezer public API** (`api.deezer.com`) | No (OAuth only for user data) | ✅ Live. `/search/artist`, `/artist/{id}` (`nb_album`, `picture_xl` 1000²), `/album/{id}` (`upc`, `release_date`, `record_type`, `genres`, `tracks`), `/track/{id}` (`isrc`, `duration`, `track_position`, `disk_number`), `/genre`, `/artist/{id}/related`, `/playlist/{id}/tracks` (country charts). Not usable: `/chart/0/albums` (ignores the country), `/editorial/{id}/releases` (empty), `/genre/{id}/artists` and `/chart/{id}/artists` (ignore the genre; `/chart/{id}/albums` does not) | ~**50 requests / 5 s per IP** (third-party sources, consistent; quota errors return `{"error":{"code":4}}` with HTTP 200) *(unverified officially)*. Images on `cdn-images.dzcdn.net`. Terms allow non-commercial catalog display with attribution. | **Primary**: search, artist/album/track, charts, genres, related, images, UPC, ISRC. |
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

Probed: yt-dlp `2026.12.06` (mise-managed, Deno present on this machine). Built in M5
and run in the container image with yt-dlp `2026.12.12`, Deno `2.9.9`, ffmpeg `7.1.6`
and Lidarr `3.1.6`. What was checked there is said under each part.

### 5.1 When it triggers

The feature is **off by default** (Settings → Fallback, admins). While it is off, no
external program is started and nothing of it shows in the UI. It works on chosen
albums of an approved request, one job per album; requests for "all" or "future" have
no fallback. Each trigger is a separate switch, all off:

| Trigger | Condition (checked every 5 minutes by `fulfillment-tick`) |
|---|---|
| `unmapped` | the request is in `needs_mapping` for ≥ N hours (default 72) |
| `unreachable` | `retrying` for ≥ N hours (default 24) |
| `notGrabbed` | `sent` for ≥ N days (default 14), no `Grab` in Lidarr's `/history` for the album, and its music is not there. If Lidarr can't answer, it does not fire |
| manual | a user with `MANAGE_REQUESTS`, or with `REQUEST_FALLBACK` for their own request |

An album gets one automatic job. After a failure or a cancel only a person starts
another. Fallback never cancels the Lidarr path: the album stays monitored.

### 5.2 Finding the source

1. **The wanted track list** is the provider's (Deezer): Lidarr has none for an
   MBID. **YouTube Music album search.** Verified:
   `yt-dlp --flat-playlist -J "https://music.youtube.com/search?q=<artist> <album>#albums"`
   returns `music.youtube.com/browse/MPREb_…` entries; each of the first 5 is resolved
   with `--flat-playlist -J` to the official album playlist (`OLAK5uy_…`, with `title`,
   `duration` and `url` per track). Checked live: one search and one album page found a
   4-track EP with score 1.00. For Daft Punk "One More Time", YouTube Music said 321 s
   and Deezer said 320 s, which supports the ±3 s tolerance.
2. **Match** each candidate against the wanted tracks: titles by normalised
   similarity, lengths, track count, channel. Titles with the words *live, cover,
   karaoke, remix, sped up, slowed, nightcore, 8d, instrumental, reverb* are rejected
   unless the wanted title has the word too.
3. **Track by track** only when no album reaches 0.6: search `#songs` per track
   (3 results each) and keep one only with a fitting length and channel.
4. **Score** = 0.5·title + 0.3·duration + 0.1·count + 0.1·channel trust, then capped:
   anything that makes the match unsure (reject words, a missing track, a very
   different length) is at most 0.84, and a wrong artist or album at most 0.5.
   ≥ 0.85 downloads, 0.6–0.85 waits in review, below 0.6 fails. A match that lacks a
   wanted track, or whose lengths are unknown, always goes to review: nothing unsure
   is downloaded without a person. A manager sees the candidates next to the wanted
   tracks (Fallback page) and accepts or rejects; ntfy sends "Needs review".

### 5.3 Downloading

- A subprocess per track: no shell, `--` before the URL, only `music.youtube.com` and
  `www.youtube.com` URLs with a parsed id, user text only inside a URL-encoded query.
  Arguments: `--ignore-config --no-plugin-dirs --no-exec --no-update --socket-timeout
  30 --js-runtimes deno:<path> --ffmpeg-location <path> --no-playlist -f
  bestaudio[acodec=opus]/bestaudio[ext=m4a]/bestaudio -x --audio-format best
  --no-mtime --newline --progress --retries 3 --fragment-retries 5 --sleep-requests 1`,
  a progress template, `--limit-rate` if set, and `--cookies /data/cookies.txt` when
  that file exists. It keeps the native Opus or AAC: **no re-encoding**, and
  nothing is called lossless (MP3 re-encoding is not built).
- **Runtime dependencies (important):** since yt-dlp 2025.11, full YouTube support
  needs an external JavaScript runtime (Deno ≥ 2.3) and the matching `yt-dlp-ejs`
  that each yt-dlp release pins; the official release file bundles EJS. The Docker
  image ships yt-dlp (checksum-verified at build), Deno and ffmpeg. With any of them
  missing, the feature is unavailable and Settings says which.
- Each process has its own process group; the whole group is killed on cancel, on
  a timeout (20 min per track), after 2 minutes without output, and at shutdown.
  Checked live: cancelling during a download left no yt-dlp or child process after
  1 s (with a stand-in yt-dlp that starts a child; real ffmpeg was not cancelled).
- One album at a time, up to 2 tracks in parallel, 3 attempts with jittered backoff,
  at most one lookup a second. HTTP 429, 403 or a "confirm you're not a bot"
  answer pauses the whole queue for 30 minutes (kept across restarts).
- The work is in `<staging>/.partial/<job-id>/` (the same file system, so the move
  is a rename), never in `/tmp`, which is memory. A real 1-track download took
  about 12 s; the 4-track hand-off with files from a stand-in used under 30 MiB.
- Measured on real YouTube Music: Opus, 131 kbps, 48 kHz stereo.

### 5.4 Tagging and placement

- Tagging with **`lofty`**: artist, album artist, album, title, track/total,
  disc/total, date, genre, label, ISRC (if known), the front cover (Deezer's
  `cover_big`, JPEG or PNG, as a picture in the Vorbis comment) and
  `MUSICBRAINZ_*` ids when known. Checked with ffprobe on a real download: tags and a
  500×500 cover were there.
- Naming, like Lidarr's `CleanFileName`:
  `{Album Artist}/{Album Title} ({Release Year})/{track:00} - {Track Title}.{ext}`,
  with more than one disc `{disc}-{track:00} - …`. The final path must stay inside
  the target folder.

### 5.5 Handing off

- **MBID known and the artist is in Lidarr:** files go to
  `<staging>/<job-id>/…`. Then `POST /command {name: "DownloadedAlbumsScan", path,
  importMode: "move"}` with the path as Lidarr sees it (setting *Staging folder in
  Lidarr*, empty = the same), polled until it ends, then `/trackfile?albumId=`. What
  the scan left is imported by `GET /manualimport` → `POST /manualimport` →
  `POST /command ManualImport` with our album and track ids. **Checked against Lidarr
  3.1.6: the scan never took our files**, because it reads the folder name (`7`) as an
  artist ("Unknown Artist 7") and ignores them; the manual import took all of them each
  time, also with a different path in Lidarr. The scan is kept as the cheap first try.
- **Never import a track that already has a file in Lidarr.** A manual import replaces
  files, so before the scan and again before the manual import the album's `/track`
  list is read and tracks with a file are left out (files that came from this job
  excepted). If none remain, the job ends cancelled ("Lidarr has this music now").
  Checked live: with FLACs imported while a job ran, all four FLAC files and ids stayed;
  with FLACs for two tracks only the other two were imported. If the album became
  available meanwhile, the job is also cancelled before it downloads.
- After a hand-off the trackfile ids that Lidarr gave our files are stored. The lossy
  badge goes when none of them is left (an upgrade, checked live with a FLAC imported
  over Opus). "Lidarr has files" alone never clears it. The album stays monitored.
- A job that cannot reach Lidarr waits (10 tries, 2 minutes apart), then uses the
  library folder if there is one. A restart looks at `/trackfile` and the last command
  before it does anything, so nothing is imported twice (checked live with
  `docker kill` while importing).
- **No MBID:** the files go to `CRATEARR_FALLBACK_LIBRARY_DIR` ("standalone"), the
  album is *available* by the fallback, and the request completes without Lidarr.
  The library scan does not mark it deleted. Without a library folder the job fails
  at once with a message saying so (before anything is downloaded). Checked live with
  one real single. "Import into Lidarr" for standalone music is not built.

### 5.6 Upkeep

- The Docker image pins yt-dlp and Deno. For bare-binary installs, updating yt-dlp
  is up to the admin; `yt-dlp -U` is not run.
- When the feature is switched on, at startup and daily (job `ytdlp-health`):
  `yt-dlp --version`, `deno --version`, `ffmpeg -version`, and a test file in the
  staging folder. Not while it is off. The Settings card shows versions, folders,
  whether `cookies.txt` exists, the last success, the last error, a pause, and
  whether yt-dlp is older than 60 days. With `deno` missing or the staging folder
  not writable it said so ("deno: not found", "Staging folder: can't write there")
  and the feature was unavailable.
- Fallback albums get a **Lossy** badge with codec and bitrate. The job table
  records codec, bitrate, placement and the match; `fulfillment_attempt` records every
  way a request was fulfilled.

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
