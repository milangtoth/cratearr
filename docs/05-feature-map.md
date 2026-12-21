# 05: Feature map (Seerr → Cratearr)

Reuse column: the Seerr file(s) copied or ported (paths relative to `_reference/seerr`).
**C** = frontend copy/adapt, **P** = backend port to Rust.

## Browse and discovery

| Seerr feature | Music equivalent | Milestone | Reuses |
|---|---|---|---|
| Search (multi: movie/tv/person) | Search artists + albums through Lidarr, with Deezer and then iTunes as fallback | M2 | C `components/Search`, `Layout/SearchInput`, `hooks/useSearchInput.ts`; P `routes/search.ts` |
| Movie detail page | **Album page**: hero with blurred cover backdrop, cover, artist link, year, type (album/EP/single), label, genres, tracklist with durations, request button, status, "More by artist" slider | M2 | C `MovieDetails` (layout), `Common/ImageFader`, `RequestButton`, `StatusBadge`; P `routes/movie.ts` |
| TV detail page | **Artist page**: hero (artist image), bio (Last.fm), discography grouped by type with per-album status badges, related artists slider, request artist button | M2 | C `TvDetails`, `TvDetails/Season` (→ album rows); P `routes/tv.ts` |
| Seasons accordion | Discography list (albums with per-album status) | M2 | C `TvDetails/Season` |
| Episodes | Tracklist (read-only) | M2 | C `TvDetails/Season` episode list |
| Person page / cast & crew | N/A (collaborators may come later via Discogs credits) | — | — |
| Collections | N/A (box sets are albums) | — | — |
| Recommendations / Similar | Related artists (Deezer `/related`, Last.fm `similar`) | M2/M6 | C `TvRecommendations`, `MediaSlider` |
| Discover home sliders | Deezer country charts (albums, artists), new releases from Apple's top albums, Last.fm top artists/tags, "Recently added" (Lidarr), "Recent requests", genre sliders | M6 | C `Discover/index.tsx`, `MediaSlider`, `RecentRequestsSlider`, `RecentlyAddedSlider`; P `routes/discover.ts`, `entity/DiscoverSlider.ts` |
| Trending / Popular / Upcoming | Charts / Popular by region / **New releases** | M6 | C `Discover/Trending.tsx`, `Upcoming.tsx` |
| Genre list + genre pages | Deezer genres (`/genre`, `/chart/{id}/albums`) | M6 | C `Discover/MovieGenreList`, `GenreCard` |
| Studio / Network / Keyword sliders | Label (Discogs, optional, later) / N/A / Last.fm tag | M6 | C `StudioSlider` (→ label) |
| Custom sliders (admin-created) | Same, with music slider types (genre, tag, label, search) | M6 | C `CreateSlider`, `DiscoverSliderEdit`; P `routes/settings/discover.ts` |
| Discover filters (`FilterSlideover`) | Genre only; the chart lists have no type or year | M6 | C `Discover/FilterSlideover` |
| Region setting | Deezer chart country | M6 | C `RegionSelector` |
| Plex watchlist slider / sync | N/A initially (possible "followed artists") | — | — |
| Ratings (RT/IMDb) | N/A (Last.fm listeners/playcount shown instead) | M6 | — |

## Requests

| Seerr feature | Music equivalent | Milestone | Reuses |
|---|---|---|---|
| Request movie | **Request album** (`request_type='album'`) | M3 | C `RequestModal/MovieRequestModal.tsx`; P `entity/MediaRequest.ts` |
| Request series (all / selected seasons) | **Request artist** with monitor option **all / future** or **selected albums** | M3 | C `RequestModal/TvRequestModal.tsx` (season checkboxes → album checkboxes, plus monitor radio); P `MediaRequest.ts` TV branch |
| "Request more seasons" on partially available | "Request more albums" on partially available artists; existing/active albums greyed out | M3 | same; dedupe logic from `MediaRequest.ts` |
| Specials toggle (`enableSpecialEpisodes`) | Include EPs/singles/compilations toggle (default: albums + EPs) | M3 | P setting |
| 4K server / 4K request | **Secondary Lidarr instance** (e.g. lossless), `is_secondary`, separate status | M3 | P `serviceDefaults.ts#resolveService`; C 4K buttons relabelled |
| Advanced requester: server, quality profile, root folder, language profile, tags, request-as-user | Lidarr instance, **quality profile, metadata profile**, root folder, tags, request-as-user | M3 | C `RequestModal/AdvancedRequester`; P `routes/service.ts` |
| Override rules (by user/genre/language/keyword) | By user/genre → quality profile, metadata profile, root folder, tags | M8 | C `Settings/OverrideRule`; P `lib/overrideRules.ts` |
| Auto-approve permissions | AUTO_APPROVE_ALBUM / _ARTIST / _SECONDARY | M3 | P `lib/permissions.ts` |
| Approve / decline / retry / delete | same, plus **"Map MBID"** and **"Fetch via fallback"** actions | M3/M5 | C `RequestList/RequestItem`, `RequestCard`; P `routes/request.ts` |
| Request list filters (pending/approved/processing/available/failed…) | same + **Needs mapping**, **Fallback** filters | M3 | C `RequestList` |
| Request count badge (PWA) | same | M3 | C `_app.tsx` badge logic |
| Requester tag in *arr (`tagRequests`) | same in Lidarr (`<id>-<name>` tag) | M3 | P `MediaRequestSubscriber.ts` tag logic |
| Send to Radarr/Sonarr | **Send to Lidarr** via persisted `send` job + MBID resolver | M3 | P `MediaRequestSubscriber.ts#sendToSonarr`, `api/servarr/sonarr.ts#addSeries` |
| `preventSearch` | same (`searchForMissingAlbums=false`) | M3 | P |
| `monitorNewItems` (Sonarr) | Lidarr `monitorNewItems` (`all/none/new`) per instance default | M3 | C `SonarrModal` field |
| `SearchByNameModal` (TVDB fallback) | **MBID mapping modal** (candidates + paste MBID) | M3 | C `RequestModal/SearchByNameModal` layout |
| Quotas (movie / TV seasons) | Album quota (albums count like seasons) / artist quota | M8 | C `QuotaSelector`, `RequestModal/QuotaDisplay`; P `User.getQuota` |
| Auto-requests from watchlist | N/A (reserved permissions) | — | — |
| Blocklist | Blocklist artists/albums | M8 | C `Blocklist*`; P `routes/blocklist.ts` |

## Availability and downloads

| Seerr feature | Music equivalent | Milestone | Reuses |
|---|---|---|---|
| Radarr/Sonarr scan jobs | `lidarr-scan` (the whole library: artists, albums, statistics → status; partial = some tracks) ✅ M4 | P `lib/scanners/sonarr`, `baseScanner.ts` |
| (Seerr has no *arr webhook) | **Lidarr Connect webhook receiver**: any event syncs its artist; Test and Health change nothing. Plus `lidarr-recent-sync` as the fallback for a missed call ✅ | M4 | new |
| Download sync (queue progress bars) | Lidarr `/queue/details` ✅ M4, kept in memory; yt-dlp job progress in M5 | M4/M5 | P `lib/downloadtracker.ts`; C `DownloadBlock` |
| Availability sync (removals) | same against Lidarr ✅ M4 (DELETED, can be requested again); media server in M7 | M4/M7 | P `lib/availabilitySync.ts` |
| Plex/Jellyfin library scans | Plex/Jellyfin/Emby **music** libraries; **Navidrome/Subsonic** (`getArtists`, `getAlbumList2`, `search3`) | M7 | P `lib/scanners/{plex,jellyfin}`, `api/plexapi.ts`, `api/jellyfin.ts` |
| "Play on Plex/Jellyfin" button | "Open in Plex/Jellyfin/Navidrome" | M7 | C `Common/PlayButton` |
| Media manage slide-over (remove from *arr, mark available, clear data) | same for Lidarr + fallback files. Not built in M4 or M5, moved to M8 | M8 | C `ManageSlideOver`; P `routes/media.ts` |
| — | **yt-dlp fallback** ✅ M5: matching, review queue (Fallback page), downloads, tagging, Lidarr hand-off, standalone library folder, "Lossy" badge. "Import into Lidarr" for standalone music is not built | M5 | new (`crates/fallback`, `server/src/fallback`); C `Settings` tab pattern |

## Users, auth, settings

| Seerr feature | Music equivalent | Milestone | Reuses |
|---|---|---|---|
| Setup wizard | 1. create the break-glass admin → 2. Lidarr connection → 3. Jellyfin and/or OIDC login (optional) → finish. Steps set by environment variables are shown as done | M1 | C `components/Setup/*`, `pages/setup.tsx` |
| Local login, password reset | Break-glass admin (argon2id) | M1 | C `Login/LocalLogin.tsx`, `ResetPassword`; P `routes/auth.ts#/local`, `/reset-password` |
| Jellyfin login | same (`/Users/AuthenticateByName`) | M1 | C `Login/JellyfinLogin.tsx`; P `routes/auth.ts` |
| — | **OIDC login** (Authentik) | M1 | new |
| Plex / Emby login, QuickConnect | same | M7 | C `Login/*`, `hooks/usePlexLogin.ts`, `useQuickConnect.ts`; P `routes/auth.ts` |
| — | Navidrome/Subsonic login | M7 | new (`Login/JellyfinLogin.tsx` as template) |
| User import from Plex/Jellyfin | same + Navidrome (`getUsers`, admin only) | M7 | C `UserList/*ImportModal.tsx`; P `routes/user/index.ts` |
| Users list, bulk edit, profile, per-user settings | same | M1/M8 | C `UserList`, `UserProfile/*`; P `routes/user/*` |
| Permission editor | same tree with music labels + "Fallback" permission | M1 | C `PermissionEdit`, `PermissionOption` |
| Settings → General | same (app title, URL, region, default permissions, partial requests, hide available) | M1 | C `Settings/SettingsMain` |
| Settings → Services (Radarr/Sonarr) | **Lidarr** instances (+ test, profiles, metadata profiles, root folders, tags, secondary flag, webhook URL helper) | M1/M3 | C `Settings/SettingsServices.tsx`, `SonarrModal` → `LidarrModal`; P `routes/settings/sonarr.ts` |
| Settings → Metadata (TMDB/TVDB) | **Metadata providers** (Deezer on, iTunes on, Last.fm key, Discogs token, Wikidata on, MusicBrainz off, Spotify optional) + test buttons | M2 | C `Settings/SettingsMetadata.tsx` |
| — | **Settings → Fallback** ✅ (enable, triggers + thresholds, path in Lidarr, speed limit, health card; folders and programs are environment variables, cookies a file in `/data`; concurrency is fixed) | M5 | new, styled like `SettingsNetwork` |
| Settings → Plex / Jellyfin | Media server (Plex/Jellyfin/Emby/Navidrome) | M7 | C `SettingsPlex.tsx`, `SettingsJellyfin.tsx` |
| Settings → Notifications (agents) | same agents (ntfy first) | M3/M8 | C `Settings/Notifications/*`; P `lib/notifications/**` |
| Settings → Network (proxy, CSRF, trust proxy, DNS cache) | same minus DNS cache | M8 | C `Settings/SettingsNetwork` |
| Settings → Jobs & Cache | run now, cache stats and flush ✅. Schedules are fixed and shown in words; editing them is not planned | M4 | C `Settings/SettingsJobsCache`; P `routes/settings/index.ts#jobs` |
| Settings → Logs | same (tail of `/data/logs`) | M8 | C `Settings/SettingsLogs` |
| Settings → About | same | M0/M1 | C `Settings/SettingsAbout` |

## Issues, notifications, API, platform

| Seerr feature | Music equivalent | Milestone | Reuses |
|---|---|---|---|
| Issues (video/audio/subtitle/other; season/episode) | Issues (audio quality / wrong release / missing tracks / tags / other; album/track) | M8 | C `Issue*`; P `routes/issue.ts`, `issueComment.ts`, `subscriber/Issue*` |
| Notification agents (Discord, Email, Gotify, ntfy, Pushbullet, Pushover, Slack, Telegram, Webhook, WebPush) | same + new types NEEDS_MAPPING, FALLBACK_REVIEW, FALLBACK_COMPLETED | ntfy M3, rest M8 | P `lib/notifications/**`, `templates/email/*` |
| Public API + Swagger (`/api-docs`) | utoipa-generated OpenAPI + Swagger UI; same auth headers | M8 (spec from M0) | structure of `seerr-api.yml` |
| i18n (38 locales) | same structure and locale files; music strings added to `en.json` first | M9 | C `src/i18n/**`, `hooks/useLocale.ts`, `context/LanguageContext.tsx` |
| PWA (manifest, service worker, push) | same, rebranded | M9 | C `PWAHeader`, `ServiceWorkerSetup`, `public/sw.js` |
| Mobile layout (bottom nav, pull to refresh) | same | M9 | C `Layout/MobileMenu`, `PullToRefresh` |
| Image proxy cache | Artwork cache (Deezer/iTunes/Cover Art) | M2 | P `lib/imageproxy.ts` |
| Overseerr→Seerr DB merge (`overseerrMerge.ts`) | N/A | — | — |
| Tautulli watch data | N/A | — | — |
| Postgres support | N/A (SQLite only, by design) | — | — |
