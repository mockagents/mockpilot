"""Run repeatable local backlog gates; every selected check must succeed."""
from __future__ import annotations
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
CHECKS = {
    "smoke-lifecycle": (".", [sys.executable, "-m", "unittest", "discover", "-s", "scripts", "-p", "test_smoke_lifecycle.py", "-v"]),
    "rust": (".", ["cargo", "test", "--workspace", "--locked", "--all-features"]),
    "ui": ("ui", ["npm", "test"]),
    "node": ("testcontainers/node", ["npm", "test"]),
    "python": ("testcontainers/python", [sys.executable, "-m", "pytest", "-q", "-p", "no:cacheprovider", "-m", "not integration"]),
    "go": ("testcontainers/go", ["go", "test", "./..."]),
    "java": ("testcontainers/java", ["mvn", "--batch-mode", "verify"]),
}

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
    env.update(PYTEST_DISABLE_PLUGIN_AUTOLOAD="1", PYTHONDONTWRITEBYTECODE="1")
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
            try:
                if executable is None:
                    raise FileNotFoundError(f"Required executable not found: {command[0]}")
                with log.open("w", encoding="utf-8") as stream:
                    result = subprocess.run([executable, *command[1:]], cwd=ROOT / directory,
                                            env=env, stdout=stream, stderr=subprocess.STDOUT,
                                            timeout=1800, check=False)
                code = result.returncode
            except (OSError, subprocess.TimeoutExpired) as error:
                with log.open("a", encoding="utf-8") as stream:
                    stream.write(str(error) + "\n")
                code = 1
            results.append({"iteration": iteration, "check": check, "exit_code": code,
                            "seconds": round(time.monotonic() - started, 2), "log": str(log)})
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
