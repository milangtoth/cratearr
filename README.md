# Cratearr

A request manager for music, in the style of [Seerr](https://github.com/seerr-team/seerr),
for [Lidarr](https://github.com/Lidarr/Lidarr).

> **Status: early (M3).** Search, artist and album pages, requests, approval and
> sending to Lidarr work. Showing what is available comes in M4. See the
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

Before the first request, choose a quality profile, metadata profile and root folder
for your Lidarr server under Settings → Services. Requests can't be sent without them.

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
