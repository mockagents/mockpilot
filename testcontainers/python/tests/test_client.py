"""Unit tests for MockPilotClient using the responses library to mock HTTP."""

from __future__ import annotations

import responses
import pytest

from mockpilot_testcontainers.client import MockPilotClient, MockPilotError, MockPilotClientError

BASE = "http://localhost:8081"


@responses.activate
def test_stub_for():
    stub = {
        "request": {"method": "GET", "url": {"type": "UrlPath", "value": "/api/test"}},
        "response": {"status": 200},
    }
    responses.add(
        responses.POST,
        f"{BASE}/stubs",
        json={"id": "abc-123", **stub},
        status=201,
    )
    client = MockPilotClient(BASE)
    result = client.stub_for(stub)
    assert result == "abc-123"


@responses.activate
def test_list_stubs():
    payload = {"stubs": [{"id": "1"}, {"id": "2"}], "total": 2}
    responses.add(responses.GET, f"{BASE}/stubs", json=payload, status=200)
    client = MockPilotClient(BASE)
    result = client.list_stubs()
    assert result == payload
    assert len(result["stubs"]) == 2


@responses.activate
def test_get_stub():
    stub = {"id": "s1", "request": {"method": "GET"}, "response": {"status": 200}}
    responses.add(responses.GET, f"{BASE}/stubs/s1", json=stub, status=200)
    client = MockPilotClient(BASE)
    result = client.get_stub("s1")
    assert result["id"] == "s1"


@responses.activate
def test_delete_stub():
    responses.add(responses.DELETE, f"{BASE}/stubs/s1", status=200, body="")
    client = MockPilotClient(BASE)
    # delete_stub returns None
    client.delete_stub("s1")
    assert len(responses.calls) == 1
    assert responses.calls[0].request.method == "DELETE"


@responses.activate
def test_batch_create_stubs():
    stubs = [
        {"request": {"method": "GET"}, "response": {"status": 200}},
        {"request": {"method": "POST"}, "response": {"status": 201}},
    ]
    responses.add(
        responses.POST,
        f"{BASE}/stubs/batch",
        json={"created": 2},
        status=200,
    )
    client = MockPilotClient(BASE)
    result = client.batch_create_stubs(stubs)
    assert result == {"created": 2}


@responses.activate
def test_batch_delete_stubs():
    responses.add(
        responses.POST, f"{BASE}/stubs/batch/delete", json={}, status=200
    )
    client = MockPilotClient(BASE)
    client.batch_delete_stubs(["id1", "id2"])
    body = responses.calls[0].request.body
    if isinstance(body, bytes):
        body = body.decode("utf-8")
    assert "id1" in body
    assert "id2" in body


@responses.activate
def test_get_journal():
    payload = {"events": [{"id": "j1"}], "total": 1}
    responses.add(responses.GET, f"{BASE}/journal", json=payload, status=200)
    client = MockPilotClient(BASE)
    result = client.get_journal()
    assert result["total"] == 1
    assert len(result["events"]) == 1


@responses.activate
def test_get_journal_count():
    responses.add(
        responses.GET, f"{BASE}/journal/count", json={"count": 42}, status=200
    )
    client = MockPilotClient(BASE)
    result = client.get_journal_count()
    assert result["count"] == 42


@responses.activate
def test_clear_journal():
    responses.add(responses.DELETE, f"{BASE}/journal", status=200, body="")
    client = MockPilotClient(BASE)
    client.clear_journal()
    assert len(responses.calls) == 1
    assert responses.calls[0].request.method == "DELETE"


@responses.activate
def test_health():
    responses.add(
        responses.GET, f"{BASE}/health", json={"status": "ok"}, status=200
    )
    client = MockPilotClient(BASE)
    result = client.health()
    assert result == {"status": "ok"}


@responses.activate
def test_version():
    responses.add(
        responses.GET,
        f"{BASE}/version",
        json={"version": "0.1.0"},
        status=200,
    )
    client = MockPilotClient(BASE)
    result = client.version()
    assert result["version"] == "0.1.0"


@responses.activate
def test_reset():
    responses.add(responses.POST, f"{BASE}/reset", json={}, status=200)
    client = MockPilotClient(BASE)
    client.reset()
    assert len(responses.calls) == 1
    assert responses.calls[0].request.method == "POST"
    # The destructive endpoint requires explicit confirmation.
    assert "confirm=true" in responses.calls[0].request.url


@responses.activate
def test_import_openapi_json():
    spec = '{"openapi": "3.0.0", "info": {"title": "Test", "version": "1.0"}}'
    responses.add(
        responses.POST,
        f"{BASE}/openapi/import",
        json={"stubs_created": 3},
        status=200,
    )
    client = MockPilotClient(BASE)
    result = client.import_openapi(spec)
    assert result["stubs_created"] == 3
    # JSON spec should use application/json content type
    assert responses.calls[0].request.headers["Content-Type"] == "application/json"


@responses.activate
def test_import_openapi_yaml():
    spec = "openapi: '3.0.0'\ninfo:\n  title: Test\n  version: '1.0'"
    responses.add(
        responses.POST,
        f"{BASE}/openapi/import",
        json={"stubs_created": 2},
        status=200,
    )
    client = MockPilotClient(BASE)
    result = client.import_openapi(spec)
    assert result["stubs_created"] == 2
    assert responses.calls[0].request.headers["Content-Type"] == "application/x-yaml"


@responses.activate
def test_verify_success():
    journal = {
        "events": [
            {"request": {"method": "GET", "url": "/api/users/1"}},
            {"request": {"method": "POST", "url": "/api/users"}},
            {"request": {"method": "GET", "url": "/api/users/2"}},
        ]
    }
    responses.add(responses.GET, f"{BASE}/journal", json=journal, status=200)
    client = MockPilotClient(BASE)
    matches = client.verify("GET", "/api/users")
    # All three have /api/users in the URL, but only two are GET
    assert len(matches) == 2


@responses.activate
def test_verify_failure_raises_assertion():
    journal = {"events": []}
    responses.add(responses.GET, f"{BASE}/journal", json=journal, status=200)
    client = MockPilotClient(BASE)
    with pytest.raises(AssertionError, match="Expected at least 1"):
        client.verify("GET", "/api/missing")


@responses.activate
def test_verify_max_count_exceeded():
    journal = {
        "events": [
            {"request": {"method": "GET", "url": "/api/data"}},
            {"request": {"method": "GET", "url": "/api/data"}},
            {"request": {"method": "GET", "url": "/api/data"}},
        ]
    }
    responses.add(responses.GET, f"{BASE}/journal", json=journal, status=200)
    client = MockPilotClient(BASE)
    with pytest.raises(AssertionError, match="Expected at most 1"):
        client.verify("GET", "/api/data", max_count=1)


@responses.activate
def test_error_handling_raises_mockpilot_error():
    responses.add(
        responses.GET,
        f"{BASE}/stubs",
        json={"error": "internal"},
        status=500,
    )
    client = MockPilotClient(BASE)
    with pytest.raises(MockPilotError) as exc_info:
        client.list_stubs()
    assert exc_info.value.status_code == 500


def test_mockpilot_client_error_is_alias():
    """MockPilotClientError should be the same class as MockPilotError."""
    assert MockPilotClientError is MockPilotError


@responses.activate
def test_get_near_misses():
    payload = {"near_misses": [{"url": "/api/foo", "distance": 0.8}]}
    responses.add(
        responses.GET, f"{BASE}/near-misses", json=payload, status=200
    )
    client = MockPilotClient(BASE)
    result = client.get_near_misses()
    assert len(result["near_misses"]) == 1


@responses.activate
def test_start_recording():
    responses.add(
        responses.POST,
        f"{BASE}/recording/start",
        json={"status": "recording"},
        status=200,
    )
    client = MockPilotClient(BASE)
    result = client.start_recording("https://api.example.com")
    assert result["status"] == "recording"


@responses.activate
def test_get_scenarios():
    payload = {"scenarios": [{"name": "checkout", "state": "Started"}]}
    responses.add(
        responses.GET, f"{BASE}/scenarios", json=payload, status=200
    )
    client = MockPilotClient(BASE)
    result = client.get_scenarios()
    assert result["scenarios"][0]["name"] == "checkout"
