"""Exercise an installed binary or owned disposable server (Python 3.11+)."""
from __future__ import annotations
import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import re
import socket
import shutil
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
import uuid

ROOT = Path(__file__).resolve().parents[1]
FIXTURES = json.loads((ROOT / "fixtures/admin-contract.json").read_text(encoding="utf-8"))

def request(base, path, method="GET", payload=None, key=None, extra_headers=None):
    headers = {"Content-Type": "application/json", **(extra_headers or {})}
    if key:
        headers["X-API-Key"] = key
    data = json.dumps(payload).encode() if payload is not None else None
    req = urllib.request.Request(base + path, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=5) as response:
            return response.status, response.read(), response.headers
    except urllib.error.HTTPError as error:
        return error.code, error.read(), error.headers

def exercise_openapi(admin, mock, key):
    operation = {
        "parameters": [
            {"name": "mode", "in": "query", "required": True,
             "schema": {"type": "string", "enum": ["new item"]}},
            {"name": "enabled", "in": "query", "schema": {"type": "boolean"}},
            {"name": "X-Tenant", "in": "header", "required": True,
             "schema": {"type": "string", "enum": ["acme"]}},
        ],
        "responses": {"200": {"description": "ok"}},
    }
    spec = {"openapi": "3.0.3", "info": {"title": "smoke", "version": "1"}, "paths": {
        "/imported/{id}": {"get": {"responses": {"200": {"description": "ok"}}}},
        "/constrained/{id}": {"get": operation},
    }}
    status, raw, _ = request(admin, "/openapi/import", "POST", {"spec": json.dumps(spec)}, key)
    assert status == 201 and json.loads(raw)["stubs_created"] == 2, (status, raw)
    assert request(mock, "/imported/42")[0] == 200
    assert request(mock, "/imported/42/extra")[0] == 404
    for path, tenant, expected in [
        ("/constrained/42?mode=new%20item", "acme", 200),
        ("/constrained/alice?mode=new+item&enabled=false", "acme", 200),
        ("/constrained/42?mode=new+item&enabled=invalid", "acme", 404),
        ("/constrained/42", "acme", 404),
        ("/constrained/42?mode=wrong", "acme", 404),
        ("/constrained/42?mode=new+item", None, 404),
        ("/constrained/42?mode=new+item", "other", 404),
        ("/constrained/42/extra?mode=new+item", "acme", 404),
    ]:
        headers = {"x-TeNaNt": tenant} if tenant is not None else {}
        status, raw, _ = request(mock, path, extra_headers=headers)
        assert status == expected, (path, tenant, expected, status, raw)

    def snapshot():
        status, raw, _ = request(admin, "/stubs", key=key)
        assert status == 200, (status, raw)
        stubs = json.loads(raw)
        return stubs["total"], {stub["id"] for stub in stubs["stubs"]}

    before = snapshot()
    valid = {"get": {"responses": {"200": {"description": "ok"}}}}
    invalid_paths = [
        {"get": {"responses": {"200": {"$ref": "#/components/responses/Missing"}}}},
        {"get": {"parameters": [{"name": "mode", "in": "query",
                                 "schema": {"type": "string", "pattern": "["}}],
                 "responses": {"200": {"description": "ok"}}}},
    ]
    invalid_specs = ["openapi: ["]
    for invalid in invalid_paths:
        invalid_specs.append(json.dumps({**spec, "paths": {
            "/atomic-first": valid, "/atomic-second/{id}": invalid,
        }}))
    for invalid in invalid_specs:
        status, raw, _ = request(admin, "/openapi/import", "POST", {"spec": invalid}, key)
        assert status == 400, (status, raw)
        assert snapshot() == before, "Rejected OpenAPI import changed stored stub IDs"
        assert request(mock, "/atomic-first")[0] == 404
        assert request(mock, "/atomic-second/42")[0] == 404
        assert request(mock, "/imported/42")[0] == 200
        assert request(mock, "/constrained/42?mode=new+item",
                       extra_headers={"X-Tenant": "acme"})[0] == 200


def exercise(admin, mock, key):
    if key:
        assert request(admin, "/stubs")[0] == 401, "Admin API must require configured key"
    status, raw, _ = request(admin, "/stubs", "POST", FIXTURES["createStub"], key)
    assert status == 201, (status, raw)
    created = json.loads(raw)
    assert created["id"] != "00000000-0000-0000-0000-000000000000"
    status, raw, _ = request(mock, "/api/hello")
    assert status == 200 and json.loads(raw) == {"message": "hello"}, (status, raw)
    status, raw, _ = request(admin, "/stubs/batch", "POST", FIXTURES["batchCreate"], key)
    assert status == 201, (status, raw)
    batch = json.loads(raw)
    assert batch["total"] == 2
    assert request(mock, "/first")[1] == b"first"
    assert request(mock, "/second")[0] == 201
    status, raw, _ = request(admin, "/stubs/batch/delete", "POST", {"ids": [s["id"] for s in batch["stubs"]]}, key)
    assert status == 200 and json.loads(raw)["deleted"] == 2, (status, raw)
    assert request(mock, "/first")[0] == 404
    exercise_openapi(admin, mock, key)
    status, raw, _ = request(admin, "/sse/stubs", "POST", {"id":"00000000-0000-0000-0000-000000000000", "urlPattern":"/events", "events":[], "repeat":True}, key)
    assert status == 422, (status, raw)
    error = json.loads(raw)["error"]
    assert "events" in error and "repeat" in error, error
    assert request(admin, "/reset", "POST", {}, key)[0] == 400
    status, raw, _ = request(admin, "/__admin/ui")
    assert status == 200, (status, raw)
    html = raw.decode()
    sources = re.findall(r'src="([^" ]+\.js)"', html)
    assert sources and all(s.startswith("/__admin/ui/assets/") for s in sources), sources
    for source in sources:
        status, body, headers = request(admin, source)
        assert status == 200 and "javascript" in headers.get("Content-Type", ""), source
    for page in ("stubs", "journal", "callbacks", "errors", "reports", "settings", "import"):
        assert request(admin, f"/__admin/ui/{page}")[0] == 200
    status, raw, _ = request(admin, "/journal/summary?limit=5", key=key)
    assert status == 200, (status, raw)
    events = json.loads(raw)["events"]
    assert events and all(not event["request"]["headers"] for event in events)
    assert all("body" not in (event["response"] or {}) for event in events)
    miss = next(event for event in events if not event["wasMatched"])
    assert miss["response"]["status"] == 404 and miss["durationMs"] is not None
    path = "/journal/" + miss["id"]
    assert request(admin, path, key=key)[0] == 200
    status, raw, _ = request(admin, path + "/near-misses", key=key)
    assert status == 200 and json.loads(raw)["closestStubs"]
    return created["id"]

def run_logged_command(command, directory, env, key, log_path, label, timeout=45):
    """Keep bounded CLI diagnostics even when subprocess.run kills a timed-out child."""
    try:
        result = subprocess.run(command, cwd=directory, env=env,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
            encoding="utf-8", errors="replace", timeout=timeout,
            creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
    except subprocess.TimeoutExpired as error:
        output = error.output or ""
        if isinstance(output, bytes):
            output = output.decode("utf-8", errors="replace")
        safe_output = output.replace(key, "[REDACTED]") if key else output
        with log_path.open("a", encoding="utf-8") as log:
            log.write(f"{label} timed out after {timeout}s; child terminated by subprocess.run\n{safe_output}\n")
        raise
    safe_output = result.stdout.replace(key, "[REDACTED]") if key else result.stdout
    with log_path.open("a", encoding="utf-8") as log:
        log.write(f"{label} exit={result.returncode}\n{safe_output}\n")
    assert not key or key not in result.stdout, "CLI output exposed the configured API key"
    return result.returncode, safe_output


def exercise_cli(binary, directory, admin, mock, key, log_path):
    """Use the running cycle's custom port and key; never start another server."""
    env = {name:value for name,value in os.environ.items() if not name.startswith("MOCKPILOT_")}
    env["MOCKPILOT_ADMIN_URL"] = admin
    if key:
        env["MOCKPILOT_ADMIN_API_KEY"] = key

    def run_cli(arguments, authenticated=True):
        command_env = dict(env)
        if not authenticated:
            command_env.pop("MOCKPILOT_ADMIN_API_KEY", None)
        return run_logged_command([str(binary), *arguments, "--timeout-secs", "5"],
            directory, command_env, key, log_path,
            f"{arguments[0]} authenticated={authenticated}")

    status, raw, _ = request(admin, "/stubs", key=key)
    assert status == 200, (status, raw)
    before = json.loads(raw)
    imported_id = str(uuid.uuid4())
    fixture = {
        "id": imported_id,
        "name": "CLI round trip",
        "request": {"method":"GET", "url":{"type":"UrlPath", "value":"/cli-roundtrip"}},
        "response": {"status":200, "body":{"type":"Json", "value":{"source":"cli"}}},
    }
    fixture_path = directory / "cli-input.json"
    fixture_path.write_text(json.dumps(fixture), encoding="utf-8")
    code, output = run_cli(["import", str(fixture_path)])
    assert code == 0, (code, output)
    status, raw, _ = request(admin, "/stubs", key=key)
    assert status == 200, (status, raw)
    after = json.loads(raw)
    assert after["total"] == before["total"] + 1, after
    assert any(stub["id"] == imported_id for stub in after["stubs"]), after
    status, raw, _ = request(mock, "/cli-roundtrip")
    assert status == 200 and json.loads(raw) == {"source":"cli"}, (status, raw)

    export_path = directory / "cli-export.json"
    code, output = run_cli(["export", "--output", str(export_path)])
    assert code == 0, (code, output)
    exported = json.loads(export_path.read_text(encoding="utf-8"))
    assert len(exported) == after["total"] == len(after["stubs"])
    assert {stub["id"] for stub in exported} == {stub["id"] for stub in after["stubs"]}

    if key:
        denied_path = directory / "cli-unauthorized-export.json"
        code, output = run_cli(["export", "--output", str(denied_path)], authenticated=False)
        assert code != 0 and "401" in output, (code, output)
        assert not denied_path.exists(), "Unauthorized export must not create a file"
        code, output = run_cli(["import", str(fixture_path)], authenticated=False)
        assert code != 0 and "401" in output, (code, output)
        status, raw, _ = request(admin, "/stubs", key=key)
        assert status == 200 and json.loads(raw)["total"] == after["total"], (status, raw)
    return imported_id

def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]

def start(binary, directory, mock_port, admin_port, key, logfile, readiness_timeout=20):
    env = {k:v for k,v in os.environ.items() if not k.startswith("MOCKPILOT_")}
    env.update(MOCKPILOT_BIND="127.0.0.1", MOCKPILOT_ADMIN_BIND="127.0.0.1",
        MOCKPILOT_PORT=str(mock_port), MOCKPILOT_ADMIN_PORT=str(admin_port),
        MOCKPILOT_STORAGE_BACKEND="sqlite", MOCKPILOT_STORAGE_PATH=str(directory / "smoke.db"))
    if key:
        env["MOCKPILOT_ADMIN_API_KEY"] = key
    process = subprocess.Popen([str(binary), "start"], cwd=directory, env=env,
        stdout=logfile, stderr=subprocess.STDOUT,
        creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0)
    try:
        logfile.write(f"Started owned server PID {process.pid} on mock={mock_port} admin={admin_port}\n")
        logfile.flush()
        deadline = time.monotonic() + readiness_timeout
        while time.monotonic() < deadline:
            if process.poll() is not None:
                raise RuntimeError(f"Server PID {process.pid} exited before readiness: {process.returncode}")
            try:
                if request(f"http://127.0.0.1:{admin_port}", "/health")[0] == 200:
                    return process
            except (OSError, urllib.error.URLError):
                pass
            time.sleep(0.1)
        raise RuntimeError(f"Server PID {process.pid} did not become ready within {readiness_timeout}s")
    except BaseException as original:
        # start() owns the handle until it returns, including readiness exceptions.
        cleanup_preserving_error(lambda: stop(process, logfile), original)
        raise


def stop(process, logfile=None):
    if process is not None:
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=5)
        if logfile is not None:
            logfile.write(f"Owned server PID {process.pid} exited with {process.returncode}\n")
            logfile.flush()


def cleanup_preserving_error(cleanup, original=None):
    try:
        cleanup()
    except BaseException as cleanup_error:
        if original is not None:
            raise BaseExceptionGroup("Smoke failed and cleanup also failed",
                [original, cleanup_error]) from None
        raise


@contextmanager
def owned_server(*args, **kwargs):
    process = start(*args, **kwargs)
    original = None
    try:
        yield process
    except BaseException as error:
        original = error
        raise
    finally:
        logfile = kwargs.get("logfile", args[5] if len(args) > 5 else None)
        cleanup_preserving_error(lambda: stop(process, logfile), original)


@contextmanager
def temporary_workspace():
    temporary_root = Path(tempfile.gettempdir()).resolve()
    directory = Path(tempfile.mkdtemp(prefix="mockpilot-smoke-", dir=temporary_root)).resolve()
    original = None
    try:
        yield directory
    except BaseException as error:
        original = error
        raise
    finally:
        # Do not hide cleanup failures or let them replace the primary failure.
        def remove_owned_workspace():
            resolved = directory.resolve()
            if resolved.parent != temporary_root or not resolved.name.startswith("mockpilot-smoke-"):
                raise RuntimeError(f"Refusing cleanup outside the owned temporary root: {resolved}")
            shutil.rmtree(resolved)
        cleanup_preserving_error(remove_owned_workspace, original)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--admin-url")
    parser.add_argument("--mock-url")
    parser.add_argument("--api-key", default="backlog-disposable-test-key")
    parser.add_argument("--repeat", type=int, default=2)
    parser.add_argument("--output", type=Path, default=ROOT / "target" / "backlog-validation" / "smoke")
    args = parser.parse_args()
    if not __debug__:
        parser.error("Run without Python optimization so smoke assertions remain enabled")
    if args.repeat < 1:
        parser.error("--repeat must be positive")
    if args.binary is None:
        if not args.admin_url or not args.mock_url:
            parser.error("Supply --binary or both URLs for an owned disposable server")
        for iteration in range(args.repeat):
            exercise(args.admin_url, args.mock_url, args.api_key)
            assert request(args.admin_url, "/reset?confirm=true", "POST", {}, args.api_key)[0] == 200
            print(f"PASS disposable server cycle {iteration + 1}", flush=True)
        return
    binary = args.binary.resolve(strict=True)
    evidence = args.output / str(time.time_ns())
    evidence.mkdir(parents=True, exist_ok=True)
    for iteration in range(args.repeat):
        saved = evidence / f"server-cycle-{iteration + 1:02d}.log"
        cli_log = evidence / f"cli-cycle-{iteration + 1:02d}.log"
        # Logs are evidence, not disposable database files. Inherited Windows
        # handles must not make temporary-directory cleanup delete/mask them.
        try:
            with saved.open("w", encoding="utf-8") as log:
                with temporary_workspace() as directory:
                    mock_port, admin_port = free_port(), free_port()
                    while admin_port == mock_port:
                        admin_port = free_port()
                    mock, admin = f"http://127.0.0.1:{mock_port}", f"http://127.0.0.1:{admin_port}"
                    with owned_server(binary, directory, mock_port, admin_port, args.api_key, log):
                        created_id = exercise(admin, mock, args.api_key)
                        imported_id = exercise_cli(binary, directory, admin, mock, args.api_key, cli_log)
                    with owned_server(binary, directory, mock_port, admin_port, args.api_key, log):
                        assert request(admin, f"/stubs/{created_id}", key=args.api_key)[0] == 200
                        assert request(mock, "/api/hello")[0] == 200
                        assert request(mock, "/imported/42")[0] == 200
                        assert request(mock, "/constrained/42?mode=new+item",
                                       extra_headers={"X-Tenant": "acme"})[0] == 200
                        assert request(mock, "/constrained/42?mode=new+item")[0] == 404
                        assert request(admin, f"/stubs/{imported_id}", key=args.api_key)[0] == 200
                        assert json.loads(request(mock, "/cli-roundtrip")[1]) == {"source":"cli"}
                        assert request(admin, "/reset?confirm=true", "POST", {}, args.api_key)[0] == 200
                        assert request(mock, "/api/hello")[0] == 404
            print(f"PASS binary cycle {iteration + 1}: auth, native API, OpenAPI, UI assets, CLI import/export, persistence, reset", flush=True)
        finally:
            print(f"Server log: {saved}", flush=True)
            if cli_log.exists():
                print(f"CLI log: {cli_log}", flush=True)

if __name__ == "__main__":
    main()
