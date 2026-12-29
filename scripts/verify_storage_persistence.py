"""Verify all eight stores on an explicitly owned disposable server.

Run ready, then seed on an empty server, restart or replace it with the same
durable storage, then verify using the saved snapshot. No server is discovered.
Only synthetic fixtures are created; seed refuses nonempty stores. The explicit
reset stage calls POST /reset?confirm=true: it deletes HTTP/protocol stubs,
contracts and journal entries, retaining scenario definitions in Started state.
Reset also verifies that an active recording session is stopped. After a forced
process restart, verify-reset compares the actual stores to the acknowledged
reset snapshot (durable backends), or requires a completely empty new memory
instance. Use fresh storage before another seed, because reset retains definitions.
"""
import json
import argparse
import time
import urllib.parse
from pathlib import Path
import sys
import urllib.request
import urllib.error
import uuid

def server_url(value):
    parsed = urllib.parse.urlsplit(value)
    if (parsed.scheme not in ("http", "https") or not parsed.hostname
            or parsed.username or parsed.password or parsed.query or parsed.fragment):
        raise argparse.ArgumentTypeError("Use HTTP(S) URLs without credentials, query, or fragment")
    return value.rstrip("/")

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--admin-url", required=True, type=server_url)
parser.add_argument("--mock-url", required=True, type=server_url)
parser.add_argument("--api-key", required=True, help="Synthetic API key of the owned server")
parser.add_argument("--stage", required=True, choices=("ready", "seed", "verify", "reset", "verify-reset"),
                    help="reset deletes seeded stores and retains scenario definitions in Started state")
parser.add_argument("--snapshot", required=True, type=Path)
parser.add_argument("--backend", choices=("memory", "sqlite", "postgres"),
                    help="Required for verify-reset; must match the owned server configuration")
parser.add_argument("--ready-timeout", type=int, default=30)
parser.add_argument("--owned-disposable-server", action="store_true", required=True,
                    help="Acknowledge that both URLs are your disposable qualification server")
args = parser.parse_args()
if not __debug__:
    parser.error("Run without Python optimization so assertions remain enabled")
if args.stage == "verify-reset" and args.backend is None:
    parser.error("--backend is required for verify-reset")
if not args.api_key:
    parser.error("Use a nonempty synthetic API key")
if not 1 <= args.ready_timeout <= 60:
    parser.error("--ready-timeout must be between 1 and 60 seconds")
ADMIN, MOCK, KEY = args.admin_url, args.mock_url, args.api_key
OUT = args.snapshot.parent
OUT.mkdir(parents=True, exist_ok=True)

class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None

opener = urllib.request.build_opener(NoRedirect())

def request(path, method="GET", payload=None, mock=False, accept=None):
    req = urllib.request.Request((MOCK if mock else ADMIN) + path,
        data=json.dumps(payload).encode() if payload is not None else None,
        headers={"Content-Type":"application/json", **({} if mock else {"X-API-Key":KEY}),
                 **({"Accept":accept} if accept else {})}, method=method)
    try:
        with opener.open(req, timeout=5) as response:
            return response.status, response.read()
    except urllib.error.HTTPError as error:
        return error.code, error.read()

def json_request(path, method="GET", payload=None, expected=200):
    status, raw = request(path, method, payload)
    assert status == expected, (path, status, raw)
    return json.loads(raw)

COLLECTIONS = {
    "http": ("/stubs", "stubs"),
    "sse": ("/sse/stubs", "stubs"),
    "websocket": ("/websocket/stubs", "stubs"),
    "graphql": ("/graphql/stubs", "stubs"),
    "grpc": ("/grpc/stubs", "stubs"),
    "contracts": ("/contracts", "contracts"),
    "scenarios": ("/scenarios", "scenarios"),
    "journal": ("/journal?limit=1000", "events"),
}

def snapshot():
    return {name: sorted(json_request(path)[field], key=lambda row: row.get("id", row.get("name", "")))
        for name, (path, field) in COLLECTIONS.items()}

STOPPED_RECORDING = {
    "active": False, "targetUrl": "", "startedAt": None,
    "interactionsCaptured": 0, "urlFilters": [],
}


def assert_stopped_recording():
    actual = json_request("/recording/status")
    assert actual == STOPPED_RECORDING, "Recording session was not fully cleared"


def scenario_definitions(rows):
    return [{key: value for key, value in row.items()
             if key not in {"currentState", "lastTransitionAt"}} for row in rows]


def assert_reset_snapshot(before, after):
    assert set(before) == set(after) == set(COLLECTIONS), "Incomplete storage snapshot"
    assert all(before[name] for name in COLLECTIONS), "Reset requires a populated snapshot"
    for name in COLLECTIONS.keys() - {"scenarios"}:
        assert after[name] == [], ("Reset failed to clear store", name)
    assert scenario_definitions(after["scenarios"]) == scenario_definitions(before["scenarios"]), (
        "Reset removed or changed scenario definitions")
    assert all(row["currentState"] == "Started" for row in after["scenarios"]), (
        "Reset did not restore initial scenario states")


if args.stage == "ready":
    deadline = time.monotonic() + args.ready_timeout
    while time.monotonic() < deadline:
        try:
            if request("/health")[0] == 200:
                print("PASS owned server readiness", flush=True)
                raise SystemExit(0)
        except (OSError, urllib.error.URLError):
            pass
        time.sleep(0.25)
    raise SystemExit("Owned server did not become ready")

if args.stage == "seed":
    assert not args.snapshot.exists(), "Choose a new snapshot path; existing evidence is preserved"
    assert all(not items for items in snapshot().values()), "Seed requires all eight stores empty; nothing was reset"
    http = {"name":"Storage restart probe", "request":{"method":"GET", "url":{"type":"UrlPath", "value":"/storage-persist"}},
        "response":{"status":200, "body":{"type":"Json", "value":{"persisted":True}}},
        "scenario":{"name":"storage-persist", "requiredState":"Started", "newState":"Seen"}}
    json_request("/stubs", "POST", http, 201)
    fixtures = {
        "/sse/stubs": {"urlPattern":"/storage-events", "events":[{"data":"storage-persist", "delayMs":0}], "repeat":False},
        "/websocket/stubs": {"urlPattern":"/storage-ws", "onConnect":"storage-persist", "exchanges":[]},
        "/graphql/stubs": {"operationType":"QUERY", "operationName":{"type":"EqualTo", "value":"Persist"},
            "response":{"status":200, "body":{"type":"Json", "value":{"data":{"persisted":True}}}}},
        "/grpc/stubs": {"service":"qualify.Persist", "method":"Get", "responseJson":{"persisted":True}},
        "/contracts": {"name":"Storage restart contract", "interactions":[], "createdAt":"2026-12-26T00:00:00Z"},
    }
    for path, fixture in fixtures.items():
        fixture["id"] = str(uuid.uuid4())
        json_request(path, "POST", fixture, 201)
    status, raw = request("/storage-persist", mock=True)
    assert status == 200 and json.loads(raw) == {"persisted":True}, (status, raw)
    state = snapshot()
    assert all(state[name] for name in COLLECTIONS), {name:len(items) for name,items in state.items()}
    assert state["scenarios"][0]["currentState"] == "Seen", state["scenarios"]
    args.snapshot.write_text(json.dumps(state, indent=2))
    print("PASS Storage seed: HTTP, SSE, WebSocket, GraphQL, gRPC, contract, scenario and journal", flush=True)
elif args.stage == "verify":
    before = json.loads(args.snapshot.read_text(encoding="utf-8"))
    assert set(before) == set(COLLECTIONS), "Snapshot must contain all eight stores"
    after = snapshot()
    (OUT / "after-restart.json").write_text(json.dumps(after, indent=2))
    for name in COLLECTIONS:
        assert before[name] and before[name] == after[name], ("Restart persistence mismatch", name)
    assert request("/storage-persist", mock=True)[0] == 404, "Persisted scenario must remain in Seen state"
    assert request("/scenarios/storage-persist/reset", "POST", {})[0] == 200
    status, raw = request("/storage-persist", mock=True)
    assert status == 200 and json.loads(raw) == {"persisted":True}, (status, raw)
    status, raw = request("/storage-events", mock=True, accept="text/event-stream")
    assert status == 200 and b"data:storage-persist" in raw.replace(b"data: ", b"data:"), (status, raw)
    (OUT / "persistence-result.json").write_text(json.dumps({"success":True,
        "collections":{name:len(items) for name,items in after.items()},
        "http_scenario_and_sse_served_after_restart":True}, indent=2))
    print("PASS Storage restart: all eight persisted collections identical; scenario/HTTP/SSE behavior verified", flush=True)
elif args.stage == "reset":
    assert not any((OUT / name).exists() for name in (
        "before-reset.json", "after-reset.json", "reset-result.json"
    )), "Choose fresh reset evidence paths"
    seeded = json.loads(args.snapshot.read_text(encoding="utf-8"))
    assert set(seeded) == set(COLLECTIONS), "A complete seed snapshot is required before reset"
    before = snapshot()
    assert all(before[name] for name in COLLECTIONS), "Reset qualification requires fixtures in all eight stores"
    # Refuse to clear a different server or data added since the owned seed.
    # Journal contents can grow during verify; definitions must still be ours.
    for name in COLLECTIONS.keys() - {"journal", "scenarios"}:
        assert {row["id"] for row in before[name]} == {row["id"] for row in seeded[name]}, (
            "Reset target differs from owned seed", name)
    assert scenario_definitions(before["scenarios"]) == scenario_definitions(seeded["scenarios"]), "Unexpected scenario definitions"
    assert any(row["currentState"] != "Started" for row in before["scenarios"]), "A transitioned scenario is required to verify reset"
    # Exercise the real recording endpoint, but never proxy to an upstream.
    # The reserved .invalid name and unmatched filter are synthetic; no mock
    # requests occur until the reset/restart verifier sees recording stopped.
    assert_stopped_recording()
    active = json_request("/recording/start", "POST", {
        "targetUrl": "https://plan09.invalid",
        "urlFilters": ["/qualification-never-proxy"],
        "sensitiveHeaders": ["X-Qualification-Secret"],
    })
    assert active["active"] is True and active["targetUrl"] == "https://plan09.invalid"
    assert active["urlFilters"] == ["/qualification-never-proxy"]
    assert active["startedAt"] is not None and active["interactionsCaptured"] == 0
    # The unconfirmed reset must leave both persisted and session state intact.
    assert request("/reset?confirm=false", "POST", {})[0] == 400
    assert snapshot() == before, "Unconfirmed reset changed stores"
    assert json_request("/recording/status") == active, "Unconfirmed reset changed recording"
    (OUT / "before-reset.json").write_text(json.dumps(before, indent=2))
    status, _ = request("/reset?confirm=true", "POST", {})
    assert status == 200, ("Confirmed reset failed", status)
    after = snapshot()
    (OUT / "after-reset.json").write_text(json.dumps(after, indent=2))
    assert_reset_snapshot(before, after)
    assert_stopped_recording()
    result = {"success": True, "cleared_stores": sorted(COLLECTIONS.keys() - {"scenarios"}),
              "retained_scenarios": len(after["scenarios"]), "scenario_state": "Started",
              "recording_stopped": True}
    (OUT / "reset-result.json").write_text(json.dumps(result, indent=2))
    print("PASS confirmed reset: all seven stores cleared, scenarios retained, recording stopped", flush=True)
elif args.stage == "verify-reset":
    assert not any((OUT / name).exists() for name in (
        "after-reset-restart.json", "reset-restart-result.json"
    )), "Choose fresh restart evidence paths"
    # Only read evidence produced by a successful acknowledged reset. The
    # caller owns the restart; this stage must never perform another reset.
    receipt = json.loads((OUT / "reset-result.json").read_text(encoding="utf-8"))
    assert receipt.get("success") is True and receipt.get("recording_stopped") is True
    before = json.loads((OUT / "before-reset.json").read_text(encoding="utf-8"))
    acknowledged = json.loads((OUT / "after-reset.json").read_text(encoding="utf-8"))
    assert_reset_snapshot(before, acknowledged)
    actual = snapshot()
    (OUT / "after-reset-restart.json").write_text(json.dumps(actual, indent=2))
    expected = ({name: [] for name in COLLECTIONS}
                if args.backend == "memory" else acknowledged)
    assert actual == expected, ("Reset state did not survive process restart", args.backend)
    assert_stopped_recording()
    # Check routing only after verifying the empty journal. This fresh request
    # may legitimately create an unmatched entry; it cannot resurrect a stub.
    assert request("/storage-persist", mock=True)[0] == 404, "Old HTTP stub resurrected"
    assert request("/storage-events", mock=True, accept="text/event-stream")[0] == 404, (
        "Old SSE stub resurrected")
    assert json_request("/stubs")["stubs"] == [], "Restart probe resurrected a stub"
    (OUT / "reset-restart-result.json").write_text(json.dumps({
        "success": True, "backend": args.backend, "collections": {
            name: len(rows) for name, rows in actual.items()},
        "recording_stopped": True, "old_http_and_sse_routes_absent": True,
    }, indent=2))
    print(f"PASS {args.backend} acknowledged reset survived process restart", flush=True)
else:
    raise SystemExit("Unknown stage")
