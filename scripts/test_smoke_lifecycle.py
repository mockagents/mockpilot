"""Regression checks for owned-process cleanup and preserved smoke diagnostics."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
import urllib.error

import smoke_backlog as smoke


class SmokeLifecycleTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory(prefix="mockpilot-lifecycle-test-")
        self.root = Path(self.directory.name)
        self.children = []
        self.real_popen = subprocess.Popen

    def tearDown(self):
        # These handles come only from processes created by this test.
        for child in self.children:
            if child.poll() is None:
                child.kill()
                child.wait(timeout=5)
        self.directory.cleanup()

    def sleeping_server(self, command, **kwargs):
        child = self.real_popen([sys.executable, "-c", "import time; time.sleep(60)"], **kwargs)
        self.children.append(child)
        return child

    def tracked_process(self, *args, **kwargs):
        child = self.real_popen(*args, **kwargs)
        self.children.append(child)
        return child

    def assert_stopped(self):
        self.assertEqual(len(self.children), 1)
        self.assertIsNotNone(self.children[0].poll())

    def test_unexpected_readiness_error_terminates_owned_child(self):
        path = self.root / "server.log"
        original = ValueError("readiness probe failed")
        with path.open("w", encoding="utf-8") as log:
            with patch.object(smoke.subprocess, "Popen", side_effect=self.sleeping_server):
                with patch.object(smoke, "request", side_effect=original):
                    with self.assertRaises(ValueError) as caught:
                        smoke.start(Path(sys.executable), self.root, 1, 2, "", log)
        self.assertIs(caught.exception, original)
        self.assert_stopped()
        evidence = path.read_text(encoding="utf-8")
        self.assertIn(f"Started owned server PID {self.children[0].pid}", evidence)
        self.assertIn(f"Owned server PID {self.children[0].pid} exited with", evidence)

    def test_readiness_deadline_terminates_owned_child(self):
        with (self.root / "server.log").open("w", encoding="utf-8") as log:
            with patch.object(smoke.subprocess, "Popen", side_effect=self.sleeping_server):
                with patch.object(smoke, "request", side_effect=urllib.error.URLError("unavailable")):
                    with self.assertRaisesRegex(RuntimeError, "did not become ready"):
                        smoke.start(Path(sys.executable), self.root, 1, 2, "", log, readiness_timeout=0.01)
        self.assert_stopped()

    def test_failure_after_readiness_preserves_error_and_stops_child(self):
        original = AssertionError("CLI workflow failed")
        with (self.root / "server.log").open("w", encoding="utf-8") as log:
            with patch.object(smoke.subprocess, "Popen", side_effect=self.sleeping_server):
                with patch.object(smoke, "request", return_value=(200, b"{}", {})):
                    with self.assertRaises(AssertionError) as caught:
                        with smoke.owned_server(Path(sys.executable), self.root, 1, 2, "", log):
                            raise original
        self.assertIs(caught.exception, original)
        self.assert_stopped()

    def test_cli_timeout_terminates_child_and_keeps_redacted_log(self):
        key = "lifecycle-fixture-key"
        log = self.root / "cli.log"
        command = [sys.executable, "-u", "-c", f"import time; print('{key}', flush=True); time.sleep(60)"]
        with patch.object(smoke.subprocess, "Popen", side_effect=self.tracked_process):
            with self.assertRaises(subprocess.TimeoutExpired):
                smoke.run_logged_command(command, self.root, os.environ.copy(), key, log,
                    "fixture import", timeout=0.2)
        self.assert_stopped()
        evidence = log.read_text(encoding="utf-8")
        self.assertIn("fixture import timed out", evidence)
        self.assertNotIn(key, evidence)

    def test_workspace_cleanup_failure_retains_both_errors(self):
        original = RuntimeError("primary CLI timeout")
        cleanup = PermissionError("fixture WinError 32 file is locked")
        directory = None
        try:
            with patch.object(smoke.shutil, "rmtree", side_effect=cleanup):
                with self.assertRaises(BaseExceptionGroup) as caught:
                    with smoke.temporary_workspace() as directory:
                        raise original
            self.assertEqual(caught.exception.exceptions, (original, cleanup))
            self.assertTrue(directory.is_dir())
        finally:
            if directory is not None:
                resolved = directory.resolve()
                self.assertEqual(resolved.parent, Path(tempfile.gettempdir()).resolve())
                self.assertTrue(resolved.name.startswith("mockpilot-smoke-"))
                shutil.rmtree(resolved)


if __name__ == "__main__":
    unittest.main()
