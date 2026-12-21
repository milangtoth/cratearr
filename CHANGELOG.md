# Changelog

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
