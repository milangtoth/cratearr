# Cratearr

A request manager for music, in the style of [Seerr](https://github.com/seerr-team/seerr),
for [Lidarr](https://github.com/Lidarr/Lidarr).

> **Status: early (M6).** Discover with charts, search, artist and album pages, requests, approval,
> sending to Lidarr, showing what is available and the optional yt-dlp fallback work. See the
> [roadmap](docs/06-roadmap.md).

## Goals

- Search and browse artists and albums, request them, and let an admin approve.
- Send approved requests to Lidarr, and show when the music is available.
- Keep working when Lidarr or its metadata server is down: search falls back to
  Deezer, and approved requests wait and retry.
- Optionally fetch what Lidarr can't find with yt-dlp. Off by default.
- One small container: a Rust binary with the UI built in, and SQLite.

## Run it

You need Docker, `docker-compose.yml` and `.env.example`. The image is
`ghcr.io/milangtoth/cratearr`, for x86-64 only. On another machine, build it with
`make docker` and use `cratearr:dev` in the compose file.

```bash
cp .env.example .env
docker network create npm-cratearr
docker network create arr-requests
mkdir -p data && sudo chown 568:568 data
docker compose up -d
```

Then open http://127.0.0.1:5055 and follow the setup. The first person to open it
becomes the owner, so finish setup before you put Cratearr online. The port listens on localhost only; put a
reverse proxy in front of it for TLS.

The container runs as `568:568` with a read-only root filesystem, and writes
only to `/data`. It never changes file ownership.

| Path | Purpose |
|---|---|
| `/healthz` | 200 when the database answers, otherwise 503 |
| `/version` | Version and commit |
| `/api/v1/openapi.json` | API description |

### Settings

Set connections in the UI or in `.env`. A value in `.env` wins and locks its
field. [.env.example](.env.example) lists them all.

- **Jellyfin**: people sign in with their Jellyfin account.
- **OpenID Connect**, such as Authentik: create a confidential client with the
  redirect URI `https://<your address>/api/v1/auth/oidc/callback`. Copy the issuer
  URL exactly, including a slash at the end. The setup page shows both.
- **Last.fm** (optional): an API key adds missing biographies and genres.
- **ntfy** (optional): push messages for requests that wait for approval, need a
  match or failed. Give the topic's full address, such as `https://ntfy.sh/my-topic`.
- **Behind a reverse proxy**: set `CRATEARR_TRUST_PROXY=true`, so sign-in limits
  count per visitor instead of for everyone together.

The owner can always sign in with a password. If it is lost, this
prints a new one:

```bash
docker exec cratearr cratearr reset-owner-password
```

### Availability and the Lidarr webhook

Cratearr reads Lidarr's library when it starts and every night, so music that is
already there shows as available and can't be requested. Every 5 minutes it asks
Lidarr what changed. To see changes at once, add a webhook in Lidarr:

1. In Cratearr, open Settings → Services. Copy the *Webhook address* (an admin
   sees it; it holds a secret token).
2. In Lidarr, open Settings → Connect → Add → Webhook. Paste the address, set the
   method to POST, and turn on *On Grab*, *On Release Import*, *On Upgrade*,
   *On Rename*, *On Album Delete* and *On Artist Delete*. Press Test, then Save.
3. Lidarr must reach the address. In one Docker network use the name of the
   container, such as `http://cratearr:5055/api/v1/webhook/lidarr?token=…`.

Badges on artists and albums:

| Badge | Meaning |
|---|---|
| Pending | Waiting for approval |
| Requested | Approved, and on its way to Lidarr or waiting for files |
| Downloading 42%, Queued, Importing, Warning | Lidarr is fetching it. The bar on the card shows the progress. A warning means Lidarr has trouble; admins see why |
| Partially available | Some tracks have files |
| Available | All tracks have files |
| Deleted | It was available, and its files are gone. You can request it again |

A request is Completed when all its albums are available. A request for the whole
artist completes once the artist is available; one for future albums stays approved.
Settings → Jobs & Cache lists the background jobs and can run them now.

Before the first request, choose a quality profile, metadata profile and root folder
for your Lidarr server under Settings → Services. Requests can't be sent without them.

### Fallback (yt-dlp)

When Lidarr can't get an album, Cratearr can find it on YouTube Music with
[yt-dlp](https://github.com/yt-dlp/yt-dlp), download it, tag it (including the
cover) and hand it to Lidarr. Lidarr then owns the files, and its normal upgrade
rules replace them when a better release comes. Music that Lidarr can't take (no
MusicBrainz match) goes to a library folder of its own.

- **It is lossy and off by default.** YouTube serves Opus or AAC at about 130 kbps.
  Cratearr never re-encodes and never calls the result lossless; albums from the
  fallback carry a *Lossy* badge until Lidarr upgrades them. While the fallback is
  off, no external program is ever started and the UI shows nothing of it.
- **You are responsible for having the right to download the music.** Use it for
  music that is free to download, or that you may copy. Cratearr does not check.
- **What you need.** The image has yt-dlp, Deno and ffmpeg. A bare-metal install
  needs the three on `PATH` (or set `CRATEARR_YT_DLP`, `CRATEARR_DENO`,
  `CRATEARR_FFMPEG`). Without one of them the fallback says why under Settings →
  Fallback and does nothing.
- **A folder that both containers see.** Files wait in a *staging* folder until
  Lidarr has imported them. Mount the same host folder into Cratearr and Lidarr,
  at the same path if you can, and let `568:568` own it:

  ```bash
  mkdir -p /mnt/music/cratearr-staging && sudo chown 568:568 /mnt/music/cratearr-staging
  ```

  Then set `CRATEARR_FALLBACK_STAGING_DIR=/mnt/music/cratearr-staging` in `.env`
  and mount it in `docker-compose.yml`. If Lidarr sees the folder under another
  path, enter that path under Settings → Fallback, *Staging folder in Lidarr*.
  The work happens in `.partial` inside it, never in `/tmp`, which is memory.
- **Optional library folder.** `CRATEARR_FALLBACK_LIBRARY_DIR` is where music goes
  that Lidarr can't take. Without it, such albums fail with a message that says so.
  Cratearr never deletes files there.
- **Optional cookies.** If YouTube asks you to sign in, put a Netscape-format
  `cookies.txt` at `/data/cookies.txt`. It is read when it exists and never shown.
- **Turn it on** under Settings → Fallback (admins). Each automatic trigger has its
  own switch, all off: no match for 72 hours, Lidarr unreachable for 24 hours, or
  nothing grabbed 14 days after sending. An album gets one automatic try; after a
  failure only a person starts another. People with *Manage requests*, or with the
  *Use Fallback Downloads* permission for their own requests, can start it by hand on
  chosen albums of an approved request.
- **Review.** A sure match downloads. An unsure one waits on the *Fallback* page
  for a manager, who sees the YouTube tracks next to the wanted ones and accepts or
  rejects. Titles with words such as live or remix never download unattended.
- **Use a link.** When no match is right, a manager can paste a YouTube or YouTube Music
  link (album, playlist, or one song or video) on that page. It always waits for a
  review first.
- **Limits.** One album at a time, two tracks in parallel. If YouTube answers 429
  or 403, or asks to confirm you are not a bot, the whole queue rests for 30
  minutes. Cratearr never imports a track that Lidarr already has a file for.

### Back up and restore

This writes a consistent copy while Cratearr runs, and replaces the previous one:

```bash
docker exec cratearr cratearr backup /data/backup/cratearr.db
```

The copy contains the secrets you typed into the UI. Values from `.env` are not in it.

Run it nightly before your off-site upload, and upload the `backup` folder. To
restore, stop the container, replace `data/cratearr.db` with the copy, delete
`data/cratearr.db-wal` and `data/cratearr.db-shm`, and make sure `568:568` owns the file.

## Develop

You need Rust 1.94 or newer, Node 24 and pnpm 10 (`mise install` sets up the last two).

```bash
make setup
make dev
```

This runs the backend on :5055 and the UI on http://localhost:5173. `make dev-mock`
runs the UI alone with fixture data. See [CONTRIBUTING.md](CONTRIBUTING.md).

## Credits

The UI and much of the design come from Seerr, Overseerr and Jellyseerr. See
[NOTICE](NOTICE) and [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
Licensed under [MIT](LICENSE).
