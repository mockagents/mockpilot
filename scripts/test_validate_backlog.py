"""Regressions for qualification gates that must fail despite tool exit zero."""
from __future__ import annotations

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import validate_backlog


PASSED = "test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.1s\n"
PG_IGNORED = (
    "test migrations_create_all_tables_and_reopen_without_losing_stubs ... ignored, requires disposable PostgreSQL\n"
    "test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.0s\n"
)

PLAN09_PG_IGNORED = PG_IGNORED.replace(
    "migrations_create_all_tables_and_reopen_without_losing_stubs",
    "plan09_postgres_concurrent_reset_late_failure_and_reopen",
)
DATABASE_IGNORES = PG_IGNORED + PLAN09_PG_IGNORED


class RustPolicyTests(unittest.TestCase):
    def test_only_named_postgres_opt_ins_are_allowed(self):
        for output in (PG_IGNORED, PLAN09_PG_IGNORED, DATABASE_IGNORES):
            with self.subTest(output=output):
                self.assertEqual(validate_backlog.validate_rust_results(PASSED + output), [])

    def test_similar_plan09_test_name_is_not_allowlisted(self):
        output = PASSED + DATABASE_IGNORES + PLAN09_PG_IGNORED.replace(
            "plan09_postgres_concurrent_reset_late_failure_and_reopen",
            "plan09_postgres_concurrent_reset_late_failure_and_reopen_extra",
        )
        self.assertIn(
            "Unexpected ignored Rust test: plan09_postgres_concurrent_reset_late_failure_and_reopen_extra",
            validate_backlog.validate_rust_results(output),
        )

    def test_running_all_tests_without_ignores_is_allowed(self):
        self.assertEqual(validate_backlog.validate_rust_results(PASSED), [])

    def test_unexpected_ignored_test_fails(self):
        output = PASSED + PG_IGNORED.replace(
            "migrations_create_all_tables_and_reopen_without_losing_stubs", "reset_isolation"
        )
        self.assertIn("Unexpected ignored Rust test: reset_isolation", validate_backlog.validate_rust_results(output))

    def test_unnamed_ignored_doctest_fails(self):
        output = PASSED + "test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.0s\n"
        self.assertTrue(validate_backlog.validate_rust_results(output))

    def test_duplicate_allowlisted_names_fail(self):
        for ignored in (PG_IGNORED, PLAN09_PG_IGNORED):
            with self.subTest(ignored=ignored):
                self.assertTrue(validate_backlog.validate_rust_results(PASSED + DATABASE_IGNORES + ignored))

    def test_empty_or_filtered_run_cannot_pass(self):
        for output in ("", "Finished successfully\n", PASSED.replace("12 passed", "0 passed"),
                       PASSED.replace("0 filtered out", "12 filtered out")):
            with self.subTest(output=output):
                self.assertTrue(validate_backlog.validate_rust_results(output))

    def test_windows_line_endings_are_accepted(self):
        self.assertEqual(validate_backlog.validate_rust_results((PASSED + DATABASE_IGNORES).replace("\n", "\r\n")), [])


class RunnerPolicyTests(unittest.TestCase):
    def test_allowlisted_opt_in_runs_every_repeat_and_records_success(self):
        def fake_run(command, **kwargs):
            kwargs["stdout"].write(PASSED + DATABASE_IGNORES)
            return subprocess.CompletedProcess(command, 0)

        with tempfile.TemporaryDirectory() as directory:
            with patch.object(sys, "argv", ["validate_backlog.py", "--checks", "rust", "--repeat", "2", "--output", directory]), \
                 patch.object(validate_backlog.subprocess, "check_output", side_effect=["revision\n", ""]), \
                 patch.object(validate_backlog.shutil, "which", return_value=sys.executable), \
                 patch.object(validate_backlog.subprocess, "run", side_effect=fake_run) as run:
                self.assertEqual(validate_backlog.main(), 0)
            self.assertEqual(run.call_count, 2)
            report = json.loads((Path(directory) / "results.json").read_text())
            self.assertTrue(report["success"])
            self.assertEqual([row["iteration"] for row in report["results"]], [1, 2])
            for result in report["results"]:
                self.assertEqual(result["exit_code"], 0)
                self.assertEqual(result["policy_errors"], [])
                self.assertEqual(Path(result["log"]).read_text(), PASSED + DATABASE_IGNORES)

    def test_successful_tool_with_unexpected_ignore_stops_repeats_and_saves_evidence(self):
        output = PASSED + PG_IGNORED.replace(
            "migrations_create_all_tables_and_reopen_without_losing_stubs", "reset_isolation"
        )
        def fake_run(command, **kwargs):
            kwargs["stdout"].write(output)
            return subprocess.CompletedProcess(command, 0)

        with tempfile.TemporaryDirectory() as directory:
            destination = Path(directory)
            with patch.object(sys, "argv", ["validate_backlog.py", "--checks", "rust", "--repeat", "2", "--output", directory]), \
                 patch.object(validate_backlog.subprocess, "check_output", side_effect=["revision\n", ""]), \
                 patch.object(validate_backlog.shutil, "which", return_value=sys.executable), \
                 patch.object(validate_backlog.subprocess, "run", side_effect=fake_run) as run:
                self.assertEqual(validate_backlog.main(), 1)
            self.assertEqual(run.call_count, 1)
            report = json.loads((destination / "results.json").read_text())
            self.assertFalse(report["success"])
            self.assertEqual(report["requested_repeats"], 2)
            self.assertEqual(len(report["results"]), 1)
            self.assertIn("Unexpected ignored Rust test: reset_isolation", report["results"][0]["policy_errors"])
            log = (destination / "01-rust.log").read_text()
            self.assertIn(output, log)
            self.assertIn("Qualification policy failed:", log)


if __name__ == "__main__":
    unittest.main()
