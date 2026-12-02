# syntax=docker/dockerfile:1

FROM node:24-bookworm-slim AS assets
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci
COPY . .
RUN npm run build

FROM lukemathwalker/cargo-chef:latest-rust-1 AS chef
WORKDIR /app

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
RUN apt-get update \
    && apt-get install -y --no-install-recommends cmake pkg-config \
    && rm -rf /var/lib/apt/lists/*
COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --recipe-path recipe.json
COPY . .
RUN cargo build --release --bin pulsamet

# DB-IP publishes its free country database monthly, under CC BY 4.0. Early in a month the new
# file may not be out yet, so fall back to the previous one.
FROM debian:trixie-slim AS geoip
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
RUN this_month="$(date -u +%Y-%m)" \
    && last_month="$(date -u -d "$(date -u +%Y-%m-01) -1 month" +%Y-%m)" \
    && for month in "$this_month" "$last_month"; do \
        curl -fsSL "https://download.db-ip.com/free/dbip-country-lite-${month}.mmdb.gz" -o /tmp/dbip.mmdb.gz && break; \
    done \
    && gunzip -c /tmp/dbip.mmdb.gz > /dbip-country-lite.mmdb

FROM debian:trixie-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --home-dir /app --shell /usr/sbin/nologin pulsamet

WORKDIR /app
COPY --from=builder /app/target/release/pulsamet /usr/local/bin/pulsamet
COPY --from=assets /app/public ./public
COPY resources/views ./resources/views
COPY --from=geoip /dbip-country-lite.mmdb /usr/share/pulsamet/dbip-country-lite.mmdb
RUN mkdir -p storage/app storage/logs && chown -R pulsamet:pulsamet storage

ENV APP_ENV=production \
    APP_DEBUG=false \
    APP_BASE_PATH=/app \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000 \
    GEOIP_DATABASE=/usr/share/pulsamet/dbip-country-lite.mmdb

USER pulsamet
EXPOSE 8000

HEALTHCHECK --interval=10s --timeout=5s --start-period=20s --retries=5 \
    CMD curl -fsS "http://127.0.0.1:${SERVER_PORT}/up" || exit 1

CMD ["pulsamet"]
