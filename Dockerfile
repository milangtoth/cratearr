# syntax=docker/dockerfile:1

FROM node:24-slim AS web
WORKDIR /src/web
RUN npm install --global pnpm@10.24.0
COPY web/package.json web/pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile
COPY web/ ./
ARG COMMIT=local
RUN COMMIT_TAG="$COMMIT" pnpm build

FROM rust:1.100-slim-trixie AS server
WORKDIR /src
RUN apt-get update && apt-get install -y --no-install-recommends gcc libc6-dev
COPY Cargo.toml Cargo.lock ./
COPY crates/ crates/
COPY --from=web /src/web/dist web/dist
ARG COMMIT=local
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    CRATEARR_COMMIT="$COMMIT" cargo build --release --locked \
    && cp target/release/cratearr /usr/local/bin/cratearr

FROM denoland/deno:bin-2.9.9 AS deno

FROM debian:trixie-slim
ARG YT_DLP_VERSION=2026.12.12
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl ffmpeg python3 \
    && cd /tmp \
    && curl -fsSLO "https://github.com/yt-dlp/yt-dlp/releases/download/${YT_DLP_VERSION}/yt-dlp" \
    && curl -fsSL "https://github.com/yt-dlp/yt-dlp/releases/download/${YT_DLP_VERSION}/SHA2-256SUMS" \
        | grep ' yt-dlp$' | sha256sum --check - \
    && install -m 0755 yt-dlp /usr/local/bin/yt-dlp \
    && rm yt-dlp \
    && apt-get purge -y --auto-remove curl \
    && rm -rf /var/lib/apt/lists/* \
    && install -d -o 568 -g 568 /data
COPY --from=deno /deno /usr/local/bin/deno
COPY --from=server /usr/local/bin/cratearr /usr/local/bin/cratearr
COPY LICENSE NOTICE THIRD_PARTY_LICENSES.md /usr/share/doc/cratearr/

# The root filesystem is meant to be read-only: caches go to /data, the rest to /tmp.
ENV HOME=/tmp \
    XDG_CACHE_HOME=/data/cache \
    DENO_DIR=/data/cache/deno \
    DENO_NO_UPDATE_CHECK=1 \
    PYTHONDONTWRITEBYTECODE=1

USER 568:568
EXPOSE 5055
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s CMD ["cratearr", "healthcheck"]
CMD ["cratearr"]
