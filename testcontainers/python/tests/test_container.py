"""Integration tests for MockPilotContainer (require Docker)."""

from __future__ import annotations

import pytest
import requests

pytestmark = pytest.mark.integration


def test_container_starts_and_healthy():
    from mockpilot_testcontainers import MockPilotContainer

    with MockPilotContainer() as mockpilot:
        client = mockpilot.get_client()
        result = client.health()
        assert result.get("status") == "ok"


def test_create_and_match_stub():
    from mockpilot_testcontainers import MockPilotContainer

    with MockPilotContainer() as mockpilot:
        mockpilot.stub_for(
            {
                "request": {
                    "method": "GET",
                    "url": {"type": "UrlPath", "value": "/api/users/1"},
                },
                "response": {
                    "status": 200,
                    "body": {"type": "Json", "value": {"id": 1, "name": "Alice"}},
                },
            }
        )
        resp = requests.get(f"{mockpilot.get_mock_url()}/api/users/1")
        assert resp.status_code == 200
        assert resp.json() == {"id": 1, "name": "Alice"}


def test_verify_request_received():
    from mockpilot_testcontainers import MockPilotContainer

    with MockPilotContainer() as mockpilot:
        mockpilot.stub_for(
            {
                "request": {"method": "GET", "url": {"type": "UrlPath", "value": "/api/ping"}},
                "response": {"status": 200, "body": "pong"},
            }
        )
        requests.get(f"{mockpilot.get_mock_url()}/api/ping")
        matches = mockpilot.verify("GET", "/api/ping")
        assert len(matches) >= 1


def test_reset_clears_stubs():
    from mockpilot_testcontainers import MockPilotContainer

    with MockPilotContainer() as mockpilot:
        client = mockpilot.get_client()
        mockpilot.stub_for(
            {
                "request": {"method": "GET", "url": {"type": "UrlPath", "value": "/api/temp"}},
                "response": {"status": 200},
            }
        )
        mockpilot.reset()
        stubs = client.list_stubs()
        # After reset the stub list should be empty
        if isinstance(stubs, dict):
            assert stubs.get("total", 0) == 0 or len(stubs.get("stubs", [])) == 0
        elif isinstance(stubs, list):
            assert len(stubs) == 0


def test_version_returns_info():
    from mockpilot_testcontainers import MockPilotContainer

    with MockPilotContainer() as mockpilot:
        client = mockpilot.get_client()
        result = client.version()
        assert "version" in result
