FROM rust:1.83-alpine AS builder
RUN apk add --no-cache musl-dev pkgconf
WORKDIR /app
COPY . .
RUN cargo build --release --bin mockpilot

FROM alpine:3.20
RUN apk add --no-cache ca-certificates
COPY --from=builder /app/target/release/mockpilot /usr/local/bin/mockpilot
ENV MOCKPILOT_PORT=8080
ENV MOCKPILOT_ADMIN_PORT=8081
ENV MOCKPILOT_STORAGE_BACKEND=sqlite
ENV MOCKPILOT_STORAGE_PATH=/data/mockpilot.db
EXPOSE 8080 8081
VOLUME ["/data"]
HEALTHCHECK --interval=10s --timeout=3s CMD wget -qO- http://localhost:8081/health || exit 1
ENTRYPOINT ["mockpilot", "start"]
CMD ["--port", "8080", "--admin-port", "8081"]
