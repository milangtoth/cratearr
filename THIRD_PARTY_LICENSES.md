# Third-party licences

## Seerr, Overseerr and Jellyseerr

Source: https://github.com/seerr-team/seerr, commit `324893f`.
Seerr merges Overseerr (https://github.com/sct/overseerr) and Jellyseerr
(https://github.com/Fallenbagel/jellyseerr).

| Here | From Seerr | Changes |
|---|---|---|
| `web/src/**` with a header comment | `src/**` | Next.js replaced by Vite and small `next/*` shims, movie/TV pages removed, rebranded |
| `web/src/i18n/locale/*.json` | `src/i18n/locale/*.json` | Rebranded (JSON cannot carry a header) |
| `web/src/assets/**` | `src/assets/**` | None |
| `web/src/server-types/**` | `server/**` (types and enums) | Type declarations only |
| `web/public/sw.js`, `offline.html`, shortcut icons | `public/**` | Rebranded |
| `web/tailwind.config.cjs`, `postcss.config.cjs`, `eslint.config.mts` | same names | Next.js rules removed |
| `crates/core/src/{media,permissions}.rs` | `server/constants/media.ts`, `server/lib/permissions.ts` | Ported to Rust |
| `crates/server/src/users.rs`, `crates/server/src/auth/jellyfin.rs` | `server/routes/user/**`, `server/api/jellyfin.ts` | Ported to Rust, movie/TV and Plex parts removed |

```text
MIT License

Copyright (c) 2020 sct

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Bundled in the container image

These run as separate programs and keep their own licences.

| Program | Licence |
|---|---|
| yt-dlp (https://github.com/yt-dlp/yt-dlp) | Unlicense; its release file bundles components under other licences |
| Deno (https://github.com/denoland/deno) | MIT |
| FFmpeg (Debian package) | GPL-2.0-or-later as built by Debian; see `/usr/share/doc/ffmpeg/copyright` in the image |
| Python 3 (Debian package) | PSF-2.0 |

## Libraries

Rust crates and npm packages are listed in `Cargo.lock` and
`web/pnpm-lock.yaml`. A generated licence report for both is planned before the
first public release.
