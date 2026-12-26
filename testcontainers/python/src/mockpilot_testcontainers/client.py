"""HTTP client for the MockPilot admin API."""

from __future__ import annotations

from typing import Any, Optional
from urllib.parse import quote

import requests

from .wire import normalize_stub


class MockPilotError(Exception):
    """Raised when the MockPilot admin API returns an error."""

    def __init__(self, message: str, status_code: Optional[int] = None) -> None:
        super().__init__(message)
        self.status_code = status_code


# Keep old name as alias for backwards compat
MockPilotClientError = MockPilotError


class MockPilotClient:
    """HTTP client for the MockPilot admin API.

    Provides methods for managing stubs, querying the journal, controlling
    scenarios, importing OpenAPI specs, and resetting server state.

    Args:
        admin_url: The MockPilot admin URL (e.g. ``http://localhost:8081``).
        timeout: Request timeout in seconds (default 10).
    """

    def __init__(self, admin_url: str, timeout: int = 10, *, api_key: Optional[str] = None) -> None:
        self._base_url = admin_url.rstrip("/")
        self._timeout = timeout
        self._session = requests.Session()
        if api_key:
            self._session.headers["X-API-Key"] = api_key

    # ---- Stubs ----

    def stub_for(self, stub: dict[str, Any]) -> str:
        """Register a stub mapping.

        Args:
            stub: A dict with ``request`` and ``response`` keys.

        Returns:
            The stub ID assigned by MockPilot.
        """
        data = self._post("/stubs", json=normalize_stub(stub))
        if isinstance(data, dict) and "id" in data:
            return data["id"]
        return str(data)

    def list_stubs(self) -> Any:
        """Retrieve all registered stubs."""
        return self._get("/stubs")

    def get_stub(self, stub_id: str) -> Any:
        """Retrieve a single stub by ID."""
        return self._get(f"/stubs/{stub_id}")

    def delete_stub(self, stub_id: str) -> None:
        """Delete a single stub by ID."""
        self._delete(f"/stubs/{stub_id}")

    def batch_create_stubs(self, stubs: list[dict[str, Any]]) -> Any:
        """Create multiple stubs in a single batch."""
        return self._post("/stubs/batch", json={"stubs": [normalize_stub(stub) for stub in stubs]})

    def batch_delete_stubs(self, ids: list[str]) -> None:
        """Delete multiple stubs by ID in a single batch."""
        self._post("/stubs/batch/delete", json={"ids": ids})

    # ---- Journal ----

    def get_journal(self) -> Any:
        """Retrieve all journal (request log) entries."""
        return self._get("/journal")

    def get_journal_count(self) -> Any:
        """Return the count of journal entries."""
        return self._get("/journal/count")

    def get_journal_entry(self, entry_id: str) -> Any:
        """Retrieve a single journal entry by ID."""
        return self._get(f"/journal/{entry_id}")

    def clear_journal(self) -> None:
        """Delete all journal entries."""
        self._delete("/journal")

    # ---- Scenarios ----

    def get_scenarios(self) -> Any:
        """List all scenarios."""
        return self._get("/scenarios")

    def reset_scenarios(self) -> None:
        """Reset all scenarios to their initial state."""
        self._post("/scenarios/reset")

    def reset_scenario(self, name: str) -> None:
        """Reset a specific scenario by name."""
        self._post(f"/scenarios/{quote(name, safe='')}/reset")

    # ---- OpenAPI ----

    def import_openapi(self, spec: str) -> Any:
        """Import an OpenAPI spec to auto-generate stubs.

        Args:
            spec: The OpenAPI spec as a JSON or YAML string.

        Returns:
            The response from the import endpoint.
        """
        return self._post("/openapi/import", json={"spec": spec})

    # ---- System ----

    def health(self) -> Any:
        """Check server health."""
        return self._get("/health")

    def version(self) -> Any:
        """Return server version."""
        return self._get("/version")

    def reset(self) -> None:
        """Reset all stubs, journal, and scenarios."""
        # The server requires explicit confirmation on this destructive endpoint.
        self._post("/reset?confirm=true")

    # ---- Recording ----

    def start_recording(self, target_url: str, *, url_filters: Optional[list[str]] = None, sensitive_headers: Optional[list[str]] = None) -> Any:
        """Start recording requests to a target URL."""
        body: dict[str, Any] = {"targetUrl": target_url}
        if url_filters is not None:
            body["urlFilters"] = url_filters
        if sensitive_headers is not None:
            body["sensitiveHeaders"] = sensitive_headers
        return self._post("/recording/start", json=body)

    def stop_recording(self) -> Any:
        """Stop recording and return stats."""
        return self._post("/recording/stop")

    def get_recording_status(self) -> Any:
        """Get current recording state."""
        return self._get("/recording/status")

    # ---- Verification ----

    def verify(self, method: str, url: str, *, min_count: int = 1, max_count: Optional[int] = None) -> list[dict[str, Any]]:
        """Verify that requests matching method and url were received.

        Args:
            method: HTTP method (GET, POST, etc.).
            url: URL substring to match against journal entries.
            min_count: Minimum expected matches (default 1).
            max_count: Maximum expected matches (None = no upper bound).

        Returns:
            List of matching journal entries.

        Raises:
            AssertionError: If the count is outside the expected range.
        """
        data = self._get("/journal")
        events: list[dict[str, Any]] = []
        if isinstance(data, dict):
            events = data.get("events", [])
        elif isinstance(data, list):
            events = data
        matches = [
            e for e in events
            if e.get("request", {}).get("method", "").upper() == method.upper()
            and url in e.get("request", {}).get("url", "")
        ]
        count = len(matches)
        if count < min_count:
            raise AssertionError(
                f"Expected at least {min_count} request(s) for {method} {url}, "
                f"but found {count}"
            )
        if max_count is not None and count > max_count:
            raise AssertionError(
                f"Expected at most {max_count} request(s) for {method} {url}, "
                f"but found {count}"
            )
        return matches

    def get_near_misses(self) -> Any:
        """Get near-miss information for unmatched requests."""
        return self._get("/near-misses")

    # ---- Internal HTTP helpers ----

    def _get(self, path: str) -> Any:
        resp = self._session.get(
            f"{self._base_url}{path}", timeout=self._timeout
        )
        self._check_response(resp, "GET", path)
        return self._parse_json(resp)

    def _post(
        self, path: str, json: Any = None
    ) -> Any:
        resp = self._session.post(
            f"{self._base_url}{path}",
            json=json if json is not None else {},
            timeout=self._timeout,
        )
        self._check_response(resp, "POST", path)
        return self._parse_json(resp)

    def _post_raw(self, path: str, data: str, content_type: str) -> Any:
        resp = self._session.post(
            f"{self._base_url}{path}",
            data=data.encode("utf-8"),
            headers={"Content-Type": content_type},
            timeout=self._timeout,
        )
        self._check_response(resp, "POST", path)
        return self._parse_json(resp)

    def _delete(self, path: str) -> None:
        resp = self._session.delete(
            f"{self._base_url}{path}", timeout=self._timeout
        )
        self._check_response(resp, "DELETE", path)

    def _check_response(
        self, resp: requests.Response, method: str, path: str
    ) -> None:
        if not resp.ok:
            raise MockPilotClientError(
                f"MockPilot admin API returned {resp.status_code} for "
                f"{method} {path}: {resp.text}",
                status_code=resp.status_code,
            )

    def _parse_json(self, resp: requests.Response) -> Any:
        text = resp.text
        if not text:
            return None
        try:
            return resp.json()
        except ValueError:
            return text
