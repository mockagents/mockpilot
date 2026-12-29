#!/usr/bin/env bash
# Use only containers/networks/anonymous volumes created by this invocation.
# Run on an isolated Docker host with an already-built MockPilot image.
set -euo pipefail
if [[ $# -ne 2 ]]; then
    echo "Usage: $0 <local-mockpilot-image> <new-evidence-directory>" >&2
    exit 2
fi
image=$1
out=$2
script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
# Published loopback ports must belong to this host. A remote daemon could
# publish the same numeric port on another machine and target an unrelated
# local listener. Restrict this Linux/macOS runner to local Unix sockets.
context=$(docker context show)
context_host=$(docker context inspect --format '{{.Endpoints.docker.Host}}' "$context")
if [[ $context_host != unix://* || ( -n ${DOCKER_HOST:-} && ${DOCKER_HOST} != unix://* ) ]]; then
    echo "Refusing non-local Docker daemon for loopback qualification" >&2
    exit 2
fi
image_id=$(docker image inspect --format '{{.Id}}' "$image")
[[ -n $image_id ]]
mkdir -- "$out"
out=$(cd -- "$out" && pwd)
printf '%s\n' "$image_id" >"$out/image-id.txt"
prefix="mockpilot-plan09-$(python3 -c 'import uuid; print(uuid.uuid4().hex)')"
key=plan09-disposable-key
network_id=
db_id=
app_id=
backend=
cleanup() {
    local primary=$? failed=0
    trap - EXIT
    if [[ -n $app_id ]]; then
        docker logs "$app_id" >"$out/$backend/server.log" 2>&1 || failed=1
        docker rm -fv "$app_id" >/dev/null || failed=1
    fi
    if [[ -n $db_id ]]; then
        docker logs "$db_id" >"$out/postgres-service.log" 2>&1 || failed=1
        docker rm -fv "$db_id" >/dev/null || failed=1
    fi
    if [[ -n $network_id ]]; then
        docker network rm "$network_id" >/dev/null || failed=1
    fi
    if [[ $primary -ne 0 ]]; then
        exit "$primary"
    fi
    exit "$failed"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
network_id=$(docker network create "$prefix")
export NO_PROXY=127.0.0.1,localhost
export no_proxy=$NO_PROXY

for backend in memory sqlite postgres; do
    mkdir -- "$out/$backend"
    extra=()
    if [[ $backend == postgres ]]; then
        # No database port is exposed to the host. Only the new private
        # network and fresh anonymous database volume are used.
        db_id=$(docker create --name "$prefix-db" --network "$network_id" \
            --network-alias db -e POSTGRES_USER=mockpilot \
            -e POSTGRES_PASSWORD=plan09-disposable-password \
            -e POSTGRES_DB=mockpilot postgres:16-alpine)
        docker start "$db_id" >/dev/null
        ready=false
        for attempt in $(seq 1 60); do
            if docker exec "$db_id" pg_isready -h 127.0.0.1 -U mockpilot -d mockpilot; then
                ready=true
                break
            fi
            sleep 1
        done
        [[ $ready == true ]]
        extra=(-e MOCKPILOT_POSTGRES_URL=postgresql://mockpilot:plan09-disposable-password@db:5432/mockpilot)
    fi
    app_id=$(docker create --name "$prefix-$backend" --network "$network_id" \
        -p 127.0.0.1::8080 -p 127.0.0.1::8081 \
        -e MOCKPILOT_ADMIN_API_KEY="$key" -e MOCKPILOT_STORAGE_BACKEND="$backend" \
        "${extra[@]}" "$image_id")
    docker start "$app_id" >/dev/null
    probe() {
        local mock admin
        mock=$(docker port "$app_id" 8080/tcp)
        admin=$(docker port "$app_id" 8081/tcp)
        [[ $mock =~ ^127\.0\.0\.1:[0-9]+$ && $admin =~ ^127\.0\.0\.1:[0-9]+$ ]]
        python3 "$script_dir/verify_storage_persistence.py" \
            --admin-url "http://$admin" --mock-url "http://$mock" --api-key "$key" \
            --owned-disposable-server --snapshot "$out/$backend/seed.json" \
            --backend "$backend" --stage "$1" | tee "$out/$backend/${2:-$1}.log"
    }
    probe ready
    probe seed
    probe reset
    # Test a crash only AFTER acknowledgement, not an indeterminate commit.
    # No graceful shutdown or app-level persistence flush is allowed.
    docker kill --signal=KILL "$app_id" >/dev/null
    exit_code=$(docker wait "$app_id")
    [[ $exit_code == 137 ]]
    printf 'container=%s\nexit=%s\n' "$app_id" "$exit_code" >"$out/$backend/kill.txt"
    docker start "$app_id" >/dev/null
    probe ready ready-after-kill
    probe verify-reset
    docker logs "$app_id" >"$out/$backend/server.log" 2>&1
    docker rm -fv "$app_id" >/dev/null
    app_id=
done
