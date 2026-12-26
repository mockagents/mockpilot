"""MockPilot Testcontainers module."""

from __future__ import annotations

from typing import Any, Optional

from testcontainers.core.container import DockerContainer
from testcontainers.core.waiting_utils import wait_for_logs

from mockpilot_testcontainers.client import MockPilotClient

DEFAULT_IMAGE = "mockpilot/mockpilot"
DEFAULT_TAG = "latest"
MOCK_PORT = 8080
ADMIN_PORT = 8081


class MockPilotContainer(DockerContainer):
    """Testcontainers module for MockPilot API mock server.

    Starts a MockPilot container exposing two ports: one for mock traffic
    (default 8080) and one for the admin API (default 8081). The container
    is considered ready when the admin health endpoint responds with HTTP 200.

    Example::

        with MockPilotContainer() as mockpilot:
            client = mockpilot.get_client()
            client.stub_for({
                "request": {"method": "GET", "urlPath": "/api/hello"},
                "response": {"status": 200, "body": '{"message": "hello"}'}
            })
            mock_url = mockpilot.get_mock_url()
    """

    def __init__(
        self,
        image: str = DEFAULT_IMAGE,
        tag: str = DEFAULT_TAG,
        mock_port: int = MOCK_PORT,
        admin_port: int = ADMIN_PORT,
        startup_timeout: int = 30,
        storage_backend: str = "memory",
        **kwargs: Any,
    ) -> None:
        super().__init__(f"{image}:{tag}", **kwargs)
        self._mock_port = mock_port
        self._admin_port = admin_port
        self._startup_timeout = startup_timeout
        self._client: Optional[MockPilotClient] = None

        self.with_exposed_ports(mock_port, admin_port)
        self.with_env("MOCKPILOT_PORT", str(mock_port))
        self.with_env("MOCKPILOT_ADMIN_PORT", str(admin_port))
        self.with_env("MOCKPILOT_ADMIN_BIND", "0.0.0.0")
        self.with_env("MOCKPILOT_STORAGE_BACKEND", storage_backend)

    def start(self) -> MockPilotContainer:
        """Start the container and wait for the health endpoint to respond."""
        super().start()
        self._wait_for_health()
        return self

    def _wait_for_health(self) -> None:
        """Wait until the admin health endpoint returns HTTP 200."""
        import time
        import requests

        admin_url = self.get_admin_url()
        deadline = time.monotonic() + self._startup_timeout

        while time.monotonic() < deadline:
            try:
                resp = requests.get(f"{admin_url}/health", timeout=2)
                if resp.status_code == 200:
                    return
            except requests.ConnectionError:
                pass
            time.sleep(0.5)

        raise TimeoutError(
            f"MockPilot container did not become healthy within "
            f"{self._startup_timeout} seconds"
        )

    def get_mock_url(self) -> str:
        """Returns the base URL for mock traffic.

        Returns:
            The mock URL, e.g. ``http://localhost:32789``.
        """
        host = self.get_container_host_ip()
        port = self.get_exposed_port(self._mock_port)
        return f"http://{host}:{port}"

    def get_admin_url(self) -> str:
        """Returns the base URL for the admin API.

        Returns:
            The admin URL, e.g. ``http://localhost:32790``.
        """
        host = self.get_container_host_ip()
        port = self.get_exposed_port(self._admin_port)
        return f"http://{host}:{port}"

    def get_client(self) -> MockPilotClient:
        """Returns a lazily-created admin API client.

        Returns:
            A :class:`MockPilotClient` pointing at this container.
        """
        if self._client is None:
            self._client = MockPilotClient(self.get_admin_url())
        return self._client

    def stub_for(self, stub: dict[str, Any]) -> str:
        """Shorthand to register a stub mapping.

        Args:
            stub: The stub mapping dict (must contain ``request`` and ``response`` keys).

        Returns:
            The stub ID assigned by MockPilot.
        """
        return self.get_client().stub_for(stub)

    def import_openapi(self, spec: str) -> dict[str, Any]:
        """Import an OpenAPI specification to auto-generate stubs.

        Args:
            spec: The OpenAPI spec as a JSON or YAML string.

        Returns:
            The response from the import endpoint.
        """
        return self.get_client().import_openapi(spec)

    def reset(self) -> None:
        """Reset all stubs, journal entries, and scenarios."""
        self.get_client().reset()

    def verify(self, method: str, url: str, *, min_count: int = 1, max_count: Optional[int] = None) -> list[dict[str, Any]]:
        """Verify that requests matching method and url were received."""
        return self.get_client().verify(method, url, min_count=min_count, max_count=max_count)
