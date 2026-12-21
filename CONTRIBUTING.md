# Contributing

## Commands

`make help` lists them. Run `make check` before you push; CI runs the same
checks plus the Docker build. To run one Rust test:
`cargo test -p cratearr-server --no-default-features <name>`.

The default `embed-web` feature needs `web/dist`, so use `--no-default-features`
for backend work, or run `make build`.

After you add or change a UI text, run `pnpm i18n` in `web/`. It updates `en.json`.

## Where things are

| Path | Contents |
|---|---|
| `crates/server` | The `cratearr` binary: routes, sign-in, settings, database, embedded UI |
| `crates/core` | Shared enums, permissions and the HTTP client |
| `crates/lidarr` | Lidarr API client |
| `crates/metadata` | Lidarr, Deezer, iTunes and Last.fm answers as shared types |
| `crates/{resolver,fallback}` | Stubs until M3–M5 |
| `web/` | React UI, adapted from Seerr |
| `web/src/compat/next` | Small replacements for the `next/*` modules Seerr uses |
| `web/src/pages` | One file per route, in Next.js naming (`[artistId]`) |
| `web/src/mocks` | Fixtures for `make dev-mock` |
| `docs/` | Research (01–02) and design (03–06). Start with 03 |

`_reference/` holds local checkouts of Seerr and Lidarr. It is not in git.

## Code copied from Seerr

Seerr is MIT licensed, so we may reuse its code but must keep its notice.

- Every copied or ported file starts with a header that names the source file
  and Seerr's copyright. Copy the wording from an existing file.
- Files that can't hold a comment (JSON, images) go in the table in
  `THIRD_PARTY_LICENSES.md`.
- Never use Seerr's name or logo as ours.

## Rules

- **Migrations only add.** The previous version must still run on the new
  schema, so don't drop or rename columns, and give new ones a default. Never
  edit a migration that was released.
- **External calls** need a timeout, retries with jitter, rate-limit handling
  and a cached fallback (docs/03 §3).
- **Secrets** come from environment variables or the settings table, and never reach the browser or the logs.
- **Writes** go to `/data` or `/tmp` only.
- **Permission bits** keep Seerr's values. Never use 2^31, because JavaScript's
  bitwise operators are signed 32-bit.
- **Dependencies**: prefer none. Explain a heavy one in the pull request.

## Releasing

1. Set `version` in `Cargo.toml` and commit.
2. Push a matching tag, such as `v1.2.3`.

CI runs the tests, then publishes `1.2.3`, `1.2` and `1` to GHCR. There is no
`latest` tag. Publishing happens for `linux/amd64` only.
