"""Exercise the reset qualification client against an owned synthetic HTTP peer.

These regressions test the verifier (positive and negative evidence), not the
Rust server or a real database. CI separately runs the actual packaged matrix.
"""
from copy import deepcopy
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import unittest

SCRIPT = Path(__file__).with_name("verify_storage_persistence.py")
COLLECTIONS = {
    "/stubs": ("http", "stubs"),
    "/sse/stubs": ("sse", "stubs"),
    "/websocket/stubs": ("websocket", "stubs"),
    "/graphql/stubs": ("graphql", "stubs"),
    "/grpc/stubs": ("grpc", "stubs"),
    "/contracts": ("contracts", "contracts"),
    "/scenarios": ("scenarios", "scenarios"),
    "/journal?limit=1000": ("journal", "events"),
}
STOPPED = {"active": False, "targetUrl": "", "startedAt": None,
           "interactionsCaptured": 0, "urlFilters": []}


def populated():
    result = {name: [{"id": name}] for name, _ in COLLECTIONS.values()}
    result["scenarios"] = [
        {"name": "flow", "namespace": "fixture", "currentState": "Seen",
         "lastTransitionAt": "before", "states": [{"name": "Started"}, {"name": "Seen"}]}
    ]
    return result


class FixturePeer:
    def __init__(self):
        self.rows = populated()
        self.recording = deepcopy(STOPPED)
        self.requests = []
        self.leave_recording_active = False
        self.mutate_unconfirmed = False
        self.failed_reset = False
        self.resurrect_route = False

    def respond(self, method, path, body):
        self.requests.append((method, path))
        if method == "GET" and path in COLLECTIONS:
            name, field = COLLECTIONS[path]
            return 200, {field: self.rows[name]}
        if method == "GET" and path == "/recording/status":
            return 200, self.recording
        if method == "POST" and path == "/recording/start":
            self.recording = {
                "active": True, "targetUrl": body["targetUrl"], "startedAt": "fixture",
                "interactionsCaptured": 0, "urlFilters": body["urlFilters"],
            }
            return 200, self.recording
        if method == "POST" and path == "/reset?confirm=false":
            if self.mutate_unconfirmed:
                self.rows["contracts"] = []
            return 400, {"error": "confirmation required"}
        if method == "POST" and path == "/reset?confirm=true":
            if self.failed_reset:
                return 500, {"error": "fixture transaction rolled back"}
            for name in self.rows.keys() - {"scenarios"}:
                self.rows[name] = []
            self.rows["scenarios"][0]["currentState"] = "Started"
            self.rows["scenarios"][0]["lastTransitionAt"] = "after"
            if not self.leave_recording_active:
                self.recording = deepcopy(STOPPED)
            return 200, {}
        if method == "GET" and path in {"/storage-persist", "/storage-events"}:
            return (200 if self.resurrect_route else 404), {}
        return 500, {"error": f"unexpected fixture request: {method} {path}"}


class ClientRegressionTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="mockpilot-reset-verifier-test-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.peer = FixturePeer()
        peer = self.peer

        class Handler(BaseHTTPRequestHandler):
            def handle_fixture(self):
                length = int(self.headers.get("Content-Length", "0"))
                body = json.loads(self.rfile.read(length)) if length else None
                status, response = peer.respond(self.command, self.path, body)
                data = json.dumps(response).encode()
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            do_GET = handle_fixture
            do_POST = handle_fixture

            def log_message(self, *_args):
                pass

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.thread = threading.Thread(
            target=self.server.serve_forever, kwargs={"poll_interval": 0.01}, daemon=True
        )
        self.thread.start()
        self.addCleanup(self.stop_server)
        self.url = f"http://127.0.0.1:{self.server.server_port}"
        self.seed = self.root / "seed.json"
        self.seed.write_text(json.dumps(self.peer.rows), encoding="utf-8")

    def stop_server(self):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=5)

    def run_stage(self, stage, backend=None):
        command = [sys.executable, str(SCRIPT), "--admin-url", self.url,
                   "--mock-url", self.url, "--api-key", "fixture-key",
                   "--owned-disposable-server", "--snapshot", str(self.seed),
                   "--stage", stage]
        if backend:
            command.extend(["--backend", backend])
        return subprocess.run(
            command, capture_output=True, text=True, timeout=15,
            env={**os.environ, "NO_PROXY": "127.0.0.1", "no_proxy": "127.0.0.1"},
            check=False,
        )

    def assert_pass(self, result):
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def assert_fail(self, result, message):
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn(message, result.stderr)

    def reset(self):
        self.assert_pass(self.run_stage("reset"))
        self.assertEqual(self.peer.recording, STOPPED)
        self.assertEqual(self.peer.requests.count(("POST", "/reset?confirm=true")), 1)

    def assert_no_restart_receipt(self):
        self.assertFalse((self.root / "reset-restart-result.json").exists())

    def test_durable_reset_survives_restart_for_sqlite_and_postgres(self):
        self.reset()
        # A SQL restart must preserve the exact acknowledged scenario timestamp.
        for backend in ("sqlite", "postgres"):
            with self.subTest(backend=backend):
                self.peer.requests.clear()
                self.assert_pass(self.run_stage("verify-reset", backend))
                self.assertFalse(any(method == "POST" for method, _ in self.peer.requests))
                receipt = json.loads((self.root / "reset-restart-result.json").read_text())
                self.assertTrue(receipt["old_http_and_sse_routes_absent"])
                self.assertEqual(receipt["backend"], backend)
                self.assertEqual(receipt["collections"]["scenarios"], 1)
                (self.root / "reset-restart-result.json").unlink()
                (self.root / "after-reset-restart.json").unlink()

    def test_memory_restart_must_be_fresh(self):
        self.reset()
        self.peer.rows = {name: [] for name in self.peer.rows}
        self.assert_pass(self.run_stage("verify-reset", "memory"))
        receipt = json.loads((self.root / "reset-restart-result.json").read_text())
        self.assertEqual(set(receipt["collections"].values()), {0})

    def test_memory_restart_rejects_retained_scenario(self):
        self.reset()
        self.assert_fail(self.run_stage("verify-reset", "memory"), "did not survive")
        self.assert_no_restart_receipt()

    def test_durable_restart_rejects_resurrection(self):
        self.reset()
        self.peer.rows["contracts"] = [{"id": "old-contract"}]
        self.peer.requests.clear()
        self.assert_fail(self.run_stage("verify-reset", "postgres"), "did not survive")
        self.assert_no_restart_receipt()
        self.assertNotIn(("GET", "/storage-persist"), self.peer.requests)
        self.assertFalse(any(method == "POST" for method, _ in self.peer.requests))

    def test_durable_restart_rejects_scenario_timestamp_drift(self):
        self.reset()
        self.peer.rows["scenarios"][0]["lastTransitionAt"] = "different"
        self.assert_fail(self.run_stage("verify-reset", "sqlite"), "did not survive")
        self.assert_no_restart_receipt()

    def test_reset_rejects_active_recording_after_acknowledgement(self):
        self.peer.leave_recording_active = True
        self.assert_fail(self.run_stage("reset"), "Recording session was not fully cleared")
        self.assertFalse((self.root / "reset-result.json").exists())

    def test_unconfirmed_reset_must_not_mutate_or_continue(self):
        self.peer.mutate_unconfirmed = True
        self.assert_fail(self.run_stage("reset"), "Unconfirmed reset changed stores")
        self.assertNotIn(("POST", "/reset?confirm=true"), self.peer.requests)
        self.assertFalse((self.root / "reset-result.json").exists())

    def test_failed_transaction_has_no_success_receipt(self):
        self.peer.failed_reset = True
        self.assert_fail(self.run_stage("reset"), "Confirmed reset failed")
        self.assertEqual(self.peer.rows, populated())
        self.assertTrue(self.peer.recording["active"])
        self.assertFalse((self.root / "reset-result.json").exists())

    def test_different_seed_is_rejected_before_mutation(self):
        self.peer.rows["contracts"] = [{"id": "different-contract"}]
        self.assert_fail(self.run_stage("reset"), "Reset target differs")
        self.assertFalse(any(method == "POST" for method, _ in self.peer.requests))

    def test_restart_requires_successful_reset_receipt(self):
        self.assert_fail(self.run_stage("verify-reset", "sqlite"), "reset-result.json")
        self.assertEqual(self.peer.requests, [])
        self.assert_no_restart_receipt()

    def test_stale_router_is_detected_even_when_stores_are_empty(self):
        self.reset()
        self.peer.resurrect_route = True
        self.assert_fail(self.run_stage("verify-reset", "sqlite"), "Old HTTP stub resurrected")
        self.assert_no_restart_receipt()

    def test_restart_must_not_resurrect_recording(self):
        self.reset()
        self.peer.recording["active"] = True
        self.assert_fail(self.run_stage("verify-reset", "sqlite"), "Recording session was not fully cleared")
        self.assert_no_restart_receipt()
        self.assertNotIn(("GET", "/storage-persist"), self.peer.requests)

    def test_repeated_reset_does_not_overwrite_success_evidence(self):
        self.reset()
        self.peer.requests.clear()
        self.assert_fail(self.run_stage("reset"), "Choose fresh reset evidence paths")
        self.assertEqual(self.peer.requests, [])



class DockerOrchestrationTests(unittest.TestCase):
    """Fake CLI subprocesses only: verify the wrapper never touches other IDs."""

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="mockpilot-reset-docker-test-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.log = self.root / "commands.jsonl"
        bin_dir = self.root / "bin"
        bin_dir.mkdir()

        docker = bin_dir / "docker"
        docker.write_text(f"#!{sys.executable}\n" + r"""
import json, os, sys
args = sys.argv[1:]
with open(os.environ["FAKE_LOG"], "a") as log:
    log.write(json.dumps(["docker", *args]) + "\n")
if args[:2] == ["context", "show"]:
    print("fixture-context")
elif args[:2] == ["context", "inspect"]:
    print(os.environ.get("FAKE_CONTEXT_HOST", "unix:///fixture.sock"))
elif args[:2] == ["image", "inspect"]:
    print("sha256:fixture-image-id")
elif args[:2] == ["network", "create"]:
    print("owned-network-id")
elif args[0] == "create":
    print(args[args.index("--name") + 1] + "-id")
elif args[0] == "port":
    print("127.0.0.1:18080" if args[2] == "8080/tcp" else "127.0.0.1:18081")
elif args[0] == "wait":
    print(os.environ.get("FAKE_EXIT", "137"))
""", encoding="utf-8")
        docker.chmod(0o700)

        python = bin_dir / "python3"
        python.write_text(f"#!{sys.executable}\n" + r"""
import json, os, sys
args = sys.argv[1:]
if args[0] == "-c":
    os.execv(sys.executable, [sys.executable, *args])
stage = args[args.index("--stage") + 1]
backend = args[args.index("--backend") + 1]
with open(os.environ["FAKE_LOG"], "a") as log:
    log.write(json.dumps(["probe", backend, stage]) + "\n")
if stage == "verify-reset" and backend == os.environ.get("FAKE_FAILURE"):
    sys.exit(9)
""", encoding="utf-8")
        python.chmod(0o700)
        self.env = {**os.environ, "PATH": str(bin_dir) + os.pathsep + os.environ["PATH"],
                    "FAKE_LOG": str(self.log)}
        for name in ("FAKE_EXIT", "FAKE_FAILURE", "FAKE_CONTEXT_HOST", "DOCKER_HOST"):
            self.env.pop(name, None)

    def run_wrapper(self, **variables):
        result = subprocess.run(
            ["bash", str(SCRIPT.with_name("qualify_reset_restart.sh")),
             "mockpilot-ci", str(self.root / "evidence")],
            env={**self.env, **variables}, capture_output=True, text=True, timeout=20,
            check=False,
        )
        self.calls = [json.loads(line) for line in self.log.read_text().splitlines()]
        return result

    def assert_only_owned_resources_removed(self):
        created = [call[call.index("--name") + 1] + "-id" for call in self.calls
                   if call[:2] == ["docker", "create"]]
        removed = [call[-1] for call in self.calls if call[:3] == ["docker", "rm", "-fv"]]
        self.assertCountEqual(created, removed)
        self.assertIn(["docker", "network", "rm", "owned-network-id"], self.calls)

    def test_all_backends_kill_then_restart_and_verify(self):
        result = self.run_wrapper()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual([call[1] for call in self.calls
                          if call[0] == "probe" and call[2] == "verify-reset"],
                         ["memory", "sqlite", "postgres"])
        for backend in ("memory", "sqlite", "postgres"):
            kill = next(call for call in self.calls if call[:3] ==
                        ["docker", "kill", "--signal=KILL"] and call[-1].endswith(backend + "-id"))
            wait = ["docker", "wait", kill[-1]]
            start = ["docker", "start", kill[-1]]
            self.assertLess(self.calls.index(["probe", backend, "reset"]), self.calls.index(kill))
            self.assertLess(self.calls.index(kill), self.calls.index(wait))
            restart = self.calls.index(start, self.calls.index(wait) + 1)
            self.assertLess(restart, self.calls.index(["probe", backend, "verify-reset"]))
        self.assert_only_owned_resources_removed()

    def test_remote_docker_context_is_rejected_without_creation(self):
        for variables in ({"FAKE_CONTEXT_HOST": "ssh://fixture"}, {"DOCKER_HOST": "tcp://fixture:2376"}):
            with self.subTest(variables=variables):
                if self.log.exists():
                    self.log.unlink()
                result = self.run_wrapper(**variables)
                self.assertEqual(result.returncode, 2, result.stderr)
                self.assertIn("Refusing non-local Docker daemon", result.stderr)
                self.assertFalse(any(call[:2] in (["docker", "create"], ["docker", "network"])
                                     for call in self.calls))

    def test_unexpected_exit_fails_before_restart(self):
        result = self.run_wrapper(FAKE_EXIT="0")
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(sum(call[:2] == ["docker", "start"] for call in self.calls), 1)
        self.assertFalse(any(call[0] == "probe" and call[2] == "verify-reset" for call in self.calls))
        self.assert_only_owned_resources_removed()

    def test_verification_failure_preserves_exit_and_cleans_owned_ids(self):
        result = self.run_wrapper(FAKE_FAILURE="sqlite")
        self.assertEqual(result.returncode, 9, result.stderr)
        self.assertNotIn(["probe", "postgres", "ready"], self.calls)
        self.assert_only_owned_resources_removed()


if __name__ == "__main__":
    unittest.main()
