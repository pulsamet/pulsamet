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

# DB-IP publishes its free country and ASN databases monthly, under CC BY 4.0. Early in a month
# the new files may not be out yet, so fall back to the previous one.
FROM debian:trixie-slim AS geoip
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
RUN this_month="$(date -u +%Y-%m)" \
    && last_month="$(date -u -d "$(date -u +%Y-%m-01) -1 month" +%Y-%m)" \
    && for base in country asn; do \
        for month in "$this_month" "$last_month"; do \
            curl -fsSL "https://download.db-ip.com/free/dbip-${base}-lite-${month}.mmdb.gz" -o "/tmp/${base}.mmdb.gz" && break; \
        done; \
        gunzip -c "/tmp/${base}.mmdb.gz" > "/dbip-${base}-lite.mmdb" || exit 1; \
    done

# A static busybox adds the `wget` used by the healthcheck.
FROM busybox:1.37-musl AS tools
RUN mkdir -p /tools /app/storage/app/backups /app/storage/logs \
    && cp /bin/busybox /tools/busybox \
    && ln -s busybox /tools/sh \
    && ln -s busybox /tools/wget

# Backups run pg_dump and pg_restore, which must match the PostgreSQL 18 server: Debian ships an
# older client, so it comes from the PostgreSQL project's repository. The user keeps the uid of
# distroless's `nonroot`, which owns the existing volumes.
FROM debian:trixie-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && install -d /usr/share/postgresql-common/pgdg \
    && curl -fsSL https://www.postgresql.org/media/keys/ACCC4CF8.asc -o /usr/share/postgresql-common/pgdg/apt.postgresql.org.asc \
    && echo "deb [signed-by=/usr/share/postgresql-common/pgdg/apt.postgresql.org.asc] https://apt.postgresql.org/pub/repos/apt trixie-pgdg main" > /etc/apt/sources.list.d/pgdg.list \
    && apt-get update \
    && apt-get install -y --no-install-recommends postgresql-client-18 \
    && apt-get purge -y curl \
    && apt-get autoremove -y \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 65532 nonroot \
    && useradd --uid 65532 --gid 65532 --no-create-home --shell /usr/sbin/nologin nonroot
WORKDIR /app
COPY --from=tools /tools /usr/local/bin/
COPY --from=builder /app/target/release/pulsamet /usr/local/bin/pulsamet
COPY --from=assets /app/public ./public
COPY resources/views ./resources/views
COPY --from=geoip /dbip-country-lite.mmdb /dbip-asn-lite.mmdb /usr/share/pulsamet/
COPY --from=tools --chown=nonroot:nonroot /app/storage ./storage

# SERVER_IDLE_TIMEOUT doit dépasser les 120 s pendant lesquelles Caddy réutilise ses connexions, sans quoi
# il enverrait des requêtes sur une connexion en train de se fermer (75 s par défaut).
ENV APP_ENV=production \
    APP_DEBUG=false \
    APP_BASE_PATH=/app \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000 \
    SERVER_IDLE_TIMEOUT=180 \
    GEOIP_DATABASE=/usr/share/pulsamet/dbip-country-lite.mmdb \
    GEOIP_ASN_DATABASE=/usr/share/pulsamet/dbip-asn-lite.mmdb \
    PATH=/usr/lib/postgresql/18/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin

USER nonroot
EXPOSE 8000

HEALTHCHECK --interval=30s --timeout=5s --start-period=30s --start-interval=2s --retries=3 \
    CMD ["sh", "-c", "wget -qO /dev/null http://127.0.0.1:${SERVER_PORT}/up"]

CMD ["pulsamet"]
