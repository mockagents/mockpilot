FROM node:22-bookworm-slim AS ui
WORKDIR /app/ui
COPY ui/package*.json ./
RUN npm ci
COPY ui/ ./
RUN npm run build

FROM rust:1.96-bookworm AS builder
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config libssl-dev && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY . .
COPY --from=ui /app/ui/dist ./ui/dist
# The distributed image supports both advertised durable storage backends.
ARG CARGO_NET_OFFLINE=false
RUN CARGO_NET_OFFLINE="$CARGO_NET_OFFLINE" cargo build --release --locked --bin mockpilot --features postgres

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libssl3 curl && rm -rf /var/lib/apt/lists/*     && groupadd --gid 10001 mockpilot && useradd --uid 10001 --gid 10001 --home-dir /data --no-create-home mockpilot     && mkdir -p /data && chown mockpilot:mockpilot /data
COPY --from=builder /app/target/release/mockpilot /usr/local/bin/mockpilot
ENV MOCKPILOT_PORT=8080 MOCKPILOT_ADMIN_PORT=8081 MOCKPILOT_ADMIN_BIND=0.0.0.0
ENV MOCKPILOT_STORAGE_BACKEND=sqlite MOCKPILOT_STORAGE_PATH=/data/mockpilot.db
USER mockpilot
EXPOSE 8080 8081
VOLUME ["/data"]
HEALTHCHECK --interval=10s --timeout=3s CMD curl --fail --silent "http://127.0.0.1:${MOCKPILOT_ADMIN_PORT}/health" || exit 1
ENTRYPOINT ["mockpilot", "start"]
