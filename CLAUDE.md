# Cratearr

A Seerr-style request manager for Lidarr. Rust (Axum, SQLx/SQLite) backend with
an embedded React UI adapted from Seerr.

- Read `CONTRIBUTING.md` first: commands, layout, rules, and the attribution
  header that every file copied from Seerr needs.
- Design decisions are in `docs/03-architecture.md`, scope per milestone in
  `docs/06-roadmap.md`. When docs and code disagree, trust the code and say so.
- Run `make check` before calling work done.
- Backend-only commands need `--no-default-features` unless `web/dist` exists.
- `_reference/` is read-only source material. Never import from it.
- The UI still contains Seerr's movie/TV components that no route reaches. They
  are the starting point for M2/M3; delete each one once its music version exists.
