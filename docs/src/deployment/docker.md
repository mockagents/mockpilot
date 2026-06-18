# Docker Deployment

MockPilot provides a multi-stage Docker build that produces a small Alpine-based image (~50MB). It includes Docker Compose configurations for standalone and PostgreSQL-backed deployments.

## Quick Start

```bash
docker run -d \
  --name mockpilot \
  -p 8080:8080 \
  -p 8081:8081 \
  -e MOCKPILOT_ADMIN_BIND=0.0.0.0 \
  -v mockpilot-data:/data \
  mockpilot/mockpilot:latest
```

> **Admin port in Docker:** the admin API binds to `127.0.0.1` by default, so the
> mapped `-p 8081:8081` is unreachable from the host unless you set
> `MOCKPILOT_ADMIN_BIND=0.0.0.0` (the bundled compose files already do). Because
> that exposes the unauthenticated admin API on the published port, set
> `MOCKPILOT_ADMIN_API_KEY` and only publish `8081` to trusted networks. See
> [Security](../security.md).

## Dockerfile

The Dockerfile uses a multi-stage build:

1. **Builder stage**: Uses `rust:1.83-alpine` to compile the release binary
2. **Runtime stage**: Uses `alpine:3.20` for a minimal runtime image

```dockerfile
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
```

Key features:
- Health check endpoint at `/health` on the admin port
- Data volume at `/data` for SQLite persistence
- Configurable via environment variables
- Runs as the `mockpilot` entrypoint

## Docker Compose: Standalone

Use the standalone Docker Compose file for SQLite-backed deployments:

```yaml
version: "3.8"
services:
  mockpilot:
    build:
      context: ..
      dockerfile: docker/Dockerfile
    ports:
      - "8080:8080"
      - "8081:8081"
    volumes:
      - mockpilot-data:/data
    environment:
      - MOCKPILOT_PORT=8080
      - MOCKPILOT_ADMIN_PORT=8081
      - MOCKPILOT_STORAGE_BACKEND=sqlite
      - MOCKPILOT_STORAGE_PATH=/data/mockpilot.db
    healthcheck:
      test: ["CMD", "wget", "-qO-", "http://localhost:8081/health"]
      interval: 10s
      timeout: 3s
      retries: 3

volumes:
  mockpilot-data:
```

Run:

```bash
cd docker
docker compose up -d
```

## Docker Compose: PostgreSQL

For production deployments with PostgreSQL:

```yaml
version: "3.8"
services:
  mockpilot:
    build:
      context: ..
      dockerfile: docker/Dockerfile
    ports:
      - "8080:8080"
      - "8081:8081"
    environment:
      - MOCKPILOT_PORT=8080
      - MOCKPILOT_ADMIN_PORT=8081
      - MOCKPILOT_STORAGE_BACKEND=postgres
      - MOCKPILOT_POSTGRES_URL=postgresql://mockpilot:mockpilot@postgres:5432/mockpilot
    depends_on:
      postgres:
        condition: service_healthy

  postgres:
    image: postgres:16-alpine
    environment:
      - POSTGRES_USER=mockpilot
      - POSTGRES_PASSWORD=mockpilot
      - POSTGRES_DB=mockpilot
    volumes:
      - postgres-data:/var/lib/postgresql/data
    healthcheck:
      test: ["CMD-SHELL", "pg_isready -U mockpilot"]
      interval: 5s
      timeout: 3s
      retries: 5

volumes:
  postgres-data:
```

Run:

```bash
cd docker
docker compose -f docker-compose.postgres.yml up -d
```

## Environment Variables

| Variable | Default | Description |
|----------|---------|-------------|
| `MOCKPILOT_PORT` | `8080` | Mock server port |
| `MOCKPILOT_ADMIN_PORT` | `8081` | Admin API port |
| `MOCKPILOT_STORAGE_BACKEND` | `sqlite` | Storage backend (`sqlite`, `postgres`, `memory`) |
| `MOCKPILOT_STORAGE_PATH` | `/data/mockpilot.db` | SQLite database path |
| `MOCKPILOT_POSTGRES_URL` | -- | PostgreSQL connection URL |

## Custom Port Configuration

```bash
docker run -d \
  --name mockpilot \
  -p 9090:9090 \
  -p 9091:9091 \
  -e MOCKPILOT_PORT=9090 \
  -e MOCKPILOT_ADMIN_PORT=9091 \
  mockpilot/mockpilot:latest \
  --port 9090 --admin-port 9091
```

## Health Checks

The container includes a built-in health check that polls the `/health` endpoint every 10 seconds:

```bash
docker inspect --format='{{.State.Health.Status}}' mockpilot
# healthy
```

## Building the Image

To build the Docker image locally:

```bash
cd /path/to/mockpilot
docker build -f docker/Dockerfile -t mockpilot:dev .
```

## Volume Mounts

The `/data` volume stores the SQLite database. Mount a host directory for persistent storage:

```bash
docker run -d \
  -v /path/on/host:/data \
  -p 8080:8080 -p 8081:8081 \
  mockpilot/mockpilot:latest
```
