# Client conformance checks

The clients send MockPilot's tagged request/response schema. Node and Python accept both native definitions and their documented convenience fields. Java builders and Go structs translate their convenience fields at the HTTP boundary. This is not a general WireMock import facility: unsupported server features still return server errors. Ambiguous URL/body aliases are rejected by the Node/Python/Go translators instead of silently choosing one.

Canonical fixtures live in `../fixtures/admin-contract.json`. All four suites check serialized HTTP payloads and support an optional real-server workflow covering create/call/get, batch creation/deletion, import, journal where exposed, deletion and confirmed reset.

Run unit/wire tests from the corresponding directory:

| Directory | Command |
| --- | --- |
| `testcontainers/python` | `PYTHONPATH=src python -m pytest tests/test_client.py tests/test_wire_contract.py` |
| `testcontainers/node` | `npm ci && npm test` |
| `testcontainers/go` | `go test ./...` |
| `testcontainers/java` | `mvn test` |

Service tests are skipped unless **both** `MOCKPILOT_ADMIN_URL` and `MOCKPILOT_MOCK_URL` are set. Point them at a disposable MockPilot instance; these tests reset its state before and after each run. Set `MOCKPILOT_API_KEY` if that instance requires admin authentication. Run the language suites sequentially against a shared instance, or give each suite its own instance.

PowerShell example:

```powershell
$env:MOCKPILOT_ADMIN_URL = 'http://127.0.0.1:18081'
$env:MOCKPILOT_MOCK_URL = 'http://127.0.0.1:18080'
# Run the suite from its language directory.
# For Python, also set $env:PYTHONPATH = 'src' to use this checkout.
```

No container engine is needed for the explicitly configured service tests. Container wrappers separately set `MOCKPILOT_ADMIN_BIND=0.0.0.0` inside their container so published admin ports can be reached. Host exposure remains controlled by the container runtime's port mapping; this does not change standalone server bind defaults. These service tests do not qualify container startup, platform packaging, or all protocol features.

To run all four suites sequentially against one owned, disposable instance on Windows:

```powershell
./testcontainers/run-conformance.ps1 `
  -AdminUrl 'http://127.0.0.1:18081' -MockUrl 'http://127.0.0.1:18080' `
  -CacheRoot 'C:/workspace/mockpilot-toolcache' `
  -JavaHome 'C:/Program Files/Java/jdk-24'
```

The URL arguments are mandatory. The script never discovers or starts a server. It resets the explicitly supplied instance through the tests. `MOCKPILOT_API_KEY` supplies an optional key, or use `-ApiKey`; the summary records only whether a key was supplied. `-JavaHome` is optional and overrides `JAVA_HOME` for this run. All modified environment variables are restored. Dependencies must already be installed (`npm ci` and Python's `dev` dependencies); Go and Maven may fetch dependencies into the writable cache. Logs and `results.json` go under the cache by default; choose `-LogDirectory` to relocate them. Any failed suite produces a nonzero exit code after the remaining suites finish. Use `-ValidateOnly` to check arguments and command availability without contacting the service.
