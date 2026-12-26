# MockPilot Testcontainers for Python

A [Testcontainers](https://testcontainers-python.readthedocs.io/) module that spins up isolated [MockPilot](https://github.com/mockpilot/mockpilot) mock-server instances for Python integration tests.

## Installation

```bash
pip install mockpilot-testcontainers
```

For development (includes pytest and responses for unit tests):

```bash
pip install mockpilot-testcontainers[dev]
```

## Quick Start

```python
from mockpilot_testcontainers import MockPilotContainer
import requests

def test_mock_api():
    with MockPilotContainer() as mockpilot:
        # Register a stub
        mockpilot.stub_for({
            "request": {"method": "GET", "urlPath": "/api/users/1"},
            "response": {
                "status": 200,
                "body": '{"id": 1, "name": "Alice"}',
                "headers": {"Content-Type": "application/json"},
            },
        })

        # Send a request to the mock server
        resp = requests.get(f"{mockpilot.get_mock_url()}/api/users/1")
        assert resp.status_code == 200
        assert resp.json()["name"] == "Alice"

        # Verify the request was received
        mockpilot.verify("GET", "/api/users/1")
```

## Client-Only Usage

If you already have a MockPilot instance running (e.g. in Docker Compose or locally), use `MockPilotClient` directly:

```python
from mockpilot_testcontainers import MockPilotClient

client = MockPilotClient("http://localhost:8081")

stub_id = client.stub_for({
    "request": {"method": "GET", "urlPath": "/api/health"},
    "response": {"status": 200, "body": '{"status": "ok"}'},
})

stubs = client.list_stubs()
client.reset()
```

## Container Configuration

```python
MockPilotContainer()                            # defaults: latest image, memory storage
MockPilotContainer(tag="0.1.0")                 # pin image tag
MockPilotContainer(startup_timeout=60)          # custom startup timeout (seconds)
MockPilotContainer(storage_backend="sqlite")    # use SQLite instead of in-memory
```

## Pytest Fixture

```python
import pytest
from mockpilot_testcontainers import MockPilotContainer

@pytest.fixture(scope="session")
def mockpilot():
    with MockPilotContainer() as container:
        yield container

@pytest.fixture(autouse=True)
def _reset(mockpilot):
    yield
    mockpilot.reset()

def test_example(mockpilot):
    mockpilot.stub_for({
        "request": {"method": "GET", "urlPath": "/hello"},
        "response": {"status": 200, "body": "world"},
    })
```

## API Summary

### MockPilotContainer

| Method | Description |
|--------|-------------|
| `get_mock_url()` | Base URL for mock traffic (mapped port) |
| `get_admin_url()` | Base URL for admin API (mapped port) |
| `get_client()` | Returns a `MockPilotClient` for the admin API |
| `stub_for(stub)` | Shorthand to register a stub mapping |
| `import_openapi(spec)` | Import an OpenAPI spec to auto-generate stubs |
| `reset()` | Reset all stubs, journal, and scenarios |
| `verify(method, url)` | Assert requests were received |

### MockPilotClient

| Method | Description |
|--------|-------------|
| `stub_for(stub)` | Register a stub, returns stub ID |
| `list_stubs()` | List all registered stubs |
| `get_stub(id)` | Get a stub by ID |
| `delete_stub(id)` | Delete a stub by ID |
| `batch_create_stubs(stubs)` | Create multiple stubs |
| `batch_delete_stubs(ids)` | Delete multiple stubs |
| `get_journal()` | Get all journal entries |
| `get_journal_count()` | Get journal entry count |
| `get_journal_entry(id)` | Get a single journal entry |
| `clear_journal()` | Delete all journal entries |
| `get_scenarios()` | List all scenarios |
| `reset_scenarios()` | Reset all scenarios |
| `reset_scenario(name)` | Reset a specific scenario |
| `import_openapi(spec)` | Import OpenAPI spec (JSON or YAML) |
| `start_recording(url)` | Start recording proxy |
| `stop_recording()` | Stop recording |
| `get_recording_status()` | Get recording state |
| `verify(method, url)` | Verify requests were received |
| `get_near_misses()` | Get near-miss info |
| `health()` | Health check |
| `version()` | Server version |
| `reset()` | Full server reset |

## Ports

| Port | Purpose |
|------|---------|
| 8080 | Mock server (receives traffic from your application under test) |
| 8081 | Admin API (stub management, journal, scenarios) |

Use `get_mock_url()` and `get_admin_url()` to get the host-mapped URLs.

## Requirements

- Python >= 3.9
- Docker (running and accessible)
- testcontainers >= 4.0

## Wire compatibility and validation

See [the shared conformance instructions](../CONFORMANCE.md) for native payload compatibility, unit/wire tests, and tests against a disposable server using `MOCKPILOT_ADMIN_URL` and `MOCKPILOT_MOCK_URL`.
