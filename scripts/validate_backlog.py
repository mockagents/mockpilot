"""Run repeatable local backlog gates; every selected check must succeed."""
from __future__ import annotations
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
CHECKS = {
    "gate-regressions": (".", [sys.executable, "-m", "unittest", "discover", "-s", "scripts", "-p", "test_validate_backlog.py", "-v"]),
    "reset-restart-regressions": (".", [sys.executable, "-m", "unittest", "discover", "-s", "scripts", "-p", "test_storage_reset_qualification.py", "-v"]),
    "smoke-lifecycle": (".", [sys.executable, "-m", "unittest", "discover", "-s", "scripts", "-p", "test_smoke_lifecycle.py", "-v"]),
    "rust": (".", ["cargo", "test", "--workspace", "--locked", "--all-features"]),
    "ui": ("ui", ["npm", "test"]),
    "node": ("testcontainers/node", ["npm", "test"]),
    "python": ("testcontainers/python", [sys.executable, "-m", "pytest", "-q", "-p", "no:cacheprovider", "-m", "not integration"]),
    "go": ("testcontainers/go", ["go", "test", "./..."]),
    "java": ("testcontainers/java", ["mvn", "--batch-mode", "verify"]),
}

# The ordinary all-feature workspace has no database. These two tests are
# explicitly executed against a disposable service by the storage-postgres CI
# job. Keep this exact-name allowlist narrow; no other ignored Rust test is accepted.
RUST_IGNORED_TESTS = {
    "migrations_create_all_tables_and_reopen_without_losing_stubs",
    "plan09_postgres_concurrent_reset_late_failure_and_reopen",
}


def validate_rust_results(output: str) -> list[str]:
    """Reject successful cargo exits that hide skipped or missing test evidence."""
    output = "\n".join(output.splitlines())
    summaries = re.findall(
        r"^test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored;"
        r" (\d+) measured; (\d+) filtered out;", output, re.MULTILINE,
    )
    ignored = re.findall(r"^test (\S+) \.\.\. ignored(?:,.*)?$", output, re.MULTILINE)
    errors = []
    if not summaries or sum(int(row[0]) for row in summaries) == 0:
        errors.append("Rust test output has no successful nonempty test summary")
    for name in ignored:
        if name not in RUST_IGNORED_TESTS:
            errors.append(f"Unexpected ignored Rust test: {name}")
    if len(ignored) != len(set(ignored)):
        errors.append("Rust output contains duplicate ignored test names")
    ignored_total = sum(int(row[2]) for row in summaries)
    if ignored_total != len(ignored):
        errors.append(f"Rust ignored summaries report {ignored_total}, but {len(ignored)} named tests were recorded")
    if any(int(row[1]) or int(row[3]) or int(row[4]) for row in summaries):
        errors.append("Rust workspace results contain failed, measured, or filtered tests")
    return errors

def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--checks", nargs="+", choices=CHECKS, default=["rust", "ui", "python"])
    parser.add_argument("--repeat", type=int, default=2)
    parser.add_argument("--output", type=Path, default=ROOT / "target" / "backlog-validation")
    args = parser.parse_args()
    if args.repeat < 1:
        parser.error("--repeat must be positive")
    args.output.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    env.update(PYTEST_DISABLE_PLUGIN_AUTOLOAD="1", PYTHONDONTWRITEBYTECODE="1", CARGO_TERM_COLOR="never")
    # Unit/build gates must never reset a server inherited from another session.
    # Service conformance is run separately against an explicitly owned stack.
    for name in ("MOCKPILOT_ADMIN_URL", "MOCKPILOT_MOCK_URL", "MOCKPILOT_API_KEY"):
        env.pop(name, None)
    # Exercise this checkout even when another editable SDK is globally installed.
    source = str(ROOT / "testcontainers" / "python" / "src")
    env["PYTHONPATH"] = os.pathsep.join(filter(None, [source, env.get("PYTHONPATH", "")]))
    results = []
    try:
        revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
        dirty = subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT, text=True).splitlines()
    except (OSError, subprocess.CalledProcessError):
        revision, dirty = "unknown", []
    failed = False
    for iteration in range(1, args.repeat + 1):
        for check in args.checks:
            directory, command = CHECKS[check]
            executable = shutil.which(command[0])
            log = args.output / f"{iteration:02d}-{check}.log"
            started = time.monotonic()
            print(f"[{iteration}/{args.repeat}] {check}", flush=True)
            policy_errors = []
            try:
                if executable is None:
                    raise FileNotFoundError(f"Required executable not found: {command[0]}")
                with log.open("w", encoding="utf-8") as stream:
                    result = subprocess.run([executable, *command[1:]], cwd=ROOT / directory,
                                            env=env, stdout=stream, stderr=subprocess.STDOUT,
                                            timeout=1800, check=False)
                code = result.returncode
                if code == 0 and check == "rust":
                    policy_errors = validate_rust_results(log.read_text(encoding="utf-8", errors="replace"))
                    if policy_errors:
                        code = 1
                        with log.open("a", encoding="utf-8") as stream:
                            stream.write("\nQualification policy failed:\n" + "\n".join(policy_errors) + "\n")
            except (OSError, subprocess.TimeoutExpired) as error:
                with log.open("a", encoding="utf-8") as stream:
                    stream.write(str(error) + "\n")
                code = 1
            results.append({"iteration": iteration, "check": check, "exit_code": code,
                            "seconds": round(time.monotonic() - started, 2), "log": str(log),
                            "policy_errors": policy_errors})
            print(f"  {'PASS' if code == 0 else 'FAIL'}: {log}", flush=True)
            if code != 0:
                failed = True
                break
        if failed:
            break
    report = {"revision": revision, "working_tree_changes": dirty, "requested_repeats": args.repeat,
              "checks": args.checks, "success": not failed, "results": results}
    (args.output / "results.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    return 1 if failed else 0

if __name__ == "__main__":
    raise SystemExit(main())
