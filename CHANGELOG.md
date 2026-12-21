# Changelog

## 0.4.0 (2026-12-21)

- Music that is already in Lidarr shows as available, or partly available, and
  can't be requested. Cratearr reads the library at start, nightly, and when a
  Lidarr server is saved.
- A Lidarr webhook (Settings → Services) updates statuses at once; without it
  Cratearr asks Lidarr what changed every 5 minutes.
- Requests are Completed when their music is available. The request list has a
  Completed filter.
- Music whose files are gone from Lidarr is Deleted, and can be requested again.
- Download progress from Lidarr's queue shows on cards, album pages and requests.
- Settings → Jobs & Cache: see and run the background jobs, and flush caches.
- A new database table keeps job times; 0.3.1 still runs on the new database.
- Checked against Lidarr 3.1.6: see the M4 notes in docs/06-roadmap.md. Download progress
  is not yet seen with a real download. Files that Lidarr finds by rescanning
  its folders send no webhook; the 5-minute check or the nightly scan sees them.

## 0.3.1 (2026-12-21)

- Albums that Cratearr adds to Lidarr itself now accept any edition, so their
  downloads are imported.

## 0.3.0 (2026-12-21)

- Request an artist (all or only future albums) or chosen albums, for yourself or
  somebody else, with quality profile, metadata profile, root folder and tags.
- Approve, decline, edit, retry and delete requests.
- Approved requests go to Lidarr, and wait there if Lidarr is down.
- If the MusicBrainz ID of a result from Deezer or Apple isn't certain, an admin chooses the match.
- Push messages through ntfy for requests that wait for approval, need a match or failed.

## 0.2.0 (2026-12-21)

- Search for artists and albums through Lidarr, with Deezer and iTunes as fallback.
- Artist and album pages with discography, related artists and track lists.
- Answers and images are cached, so pages seen before work during an outage.
- Optional Last.fm API key for missing biographies and genres.

## 0.1.0 (2026-12-21)

First version for testing. Search and requests are not built yet.

- Setup wizard: owner account, Lidarr connection, sign-in methods.
- Sign-in with Jellyfin, OpenID Connect or a local password.
- Users and permissions.
- Settings in the UI or in environment variables; the environment wins.
- `cratearr backup` and `cratearr reset-owner-password`.
