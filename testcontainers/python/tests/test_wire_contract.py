"""Wire contract and opt-in service-backed checks (no container required)."""
import copy
import json
import os
from pathlib import Path

import pytest
import requests
import responses
from mockpilot_testcontainers.client import MockPilotClient
from mockpilot_testcontainers.wire import normalize_stub

FIXTURE = json.loads((Path(__file__).resolve().parents[3] / "fixtures/admin-contract.json").read_text())


@responses.activate
def test_native_and_convenience_payloads_use_server_contract():
    captured = []
    def capture(request):
        captured.append((request.path_url, json.loads(request.body), request.headers.get("X-API-Key")))
        return 201, {"Content-Type": "application/json"}, '{"id":"example"}'
    for path in ("/stubs", "/stubs/batch", "/stubs/batch/delete", "/openapi/import"):
        responses.add_callback(responses.POST, "http://localhost:8081" + path, callback=capture)
    client = MockPilotClient("http://localhost:8081", api_key="test-key")
    native = copy.deepcopy(FIXTURE["createStub"])
    client.stub_for(native)
    assert "id" not in native
    sent = captured[-1][1]
    sent.pop("id")
    assert sent == native
    legacy = {"request": {"method": "POST", "urlPath": "/legacy", "headers": {"X-Test": {"equalTo": "yes"}}, "queryParameters": {"q": {"contains": "value"}}, "bodyPatterns": [{"equalToJson": '{"ok":true}'}]},
              "response": {"status": 201, "body": "created", "headers": {"X-Test": "yes"}, "fixedDelayMilliseconds": 5},
              "scenarioName": "flow", "requiredScenarioState": "Started", "newScenarioState": "Done"}
    client.batch_create_stubs([legacy])
    stub = captured[-1][1]["stubs"][0]
    assert stub["request"]["url"] == {"type": "UrlPath", "value": "/legacy"}
    assert stub["request"]["queryParams"]["q"] == {"type": "Contains", "value": "value"}
    assert stub["request"]["bodyPatterns"][0]["value"]["json"] == {"ok": True}
    assert stub["response"]["body"] == {"type": "Literal", "value": "created"}
    assert stub["response"]["headers"]["X-Test"] == ["yes"]
    assert stub["response"]["delay"] == {"type": "Fixed", "milliseconds": 5}
    assert stub["scenario"] == {"name": "flow", "requiredState": "Started", "newState": "Done"}
    client.batch_delete_stubs(["example"])
    assert captured[-1][1] == {"ids": ["example"]}
    for spec in (FIXTURE["openApiImport"]["spec"], "openapi: '3.0.0'"):
        client.import_openapi(spec)
        assert captured[-1][1] == {"spec": spec}
    assert all(key == "test-key" for _, _, key in captured)


def test_conflicting_aliases_are_rejected_without_mutating_input():
    stub = {"request": {"urlPath": "/a", "urlPattern": ".*"}, "response": {"body": "a"}}
    saved = copy.deepcopy(stub)
    with pytest.raises(ValueError, match="only one URL"):
        normalize_stub(stub)
    assert stub == saved
    with pytest.raises(ValueError, match="native and convenience"):
        normalize_stub({"request": {"headers": {"X-Test": {"type": "Present", "equalTo": "yes"}}}, "response": {}})


@pytest.mark.skipif(not (os.getenv("MOCKPILOT_ADMIN_URL") and os.getenv("MOCKPILOT_MOCK_URL")), reason="Set disposable server URLs to run conformance")
def test_service_conformance():
    client = MockPilotClient(os.environ["MOCKPILOT_ADMIN_URL"], api_key=os.getenv("MOCKPILOT_API_KEY"))
    mock_url = os.environ["MOCKPILOT_MOCK_URL"].rstrip("/")
    client.reset()
    try:
        stub_id = client.stub_for(FIXTURE["createStub"])
        response = requests.get(mock_url + "/api/hello", timeout=5)
        assert response.status_code == 200 and response.json() == {"message": "hello"}
        assert client.get_stub(stub_id)["id"] == stub_id
        batch = client.batch_create_stubs(FIXTURE["batchCreate"]["stubs"])
        ids = [stub["id"] for stub in batch["stubs"]]
        assert len(ids) == 2
        assert requests.get(mock_url + "/second", timeout=5).status_code == 201
        client.batch_delete_stubs(ids)
        assert requests.get(mock_url + "/second", timeout=5).status_code == 404
        client.import_openapi(FIXTURE["openApiImport"]["spec"])
        assert requests.get(mock_url + "/imported", timeout=5).status_code == 200
        assert client.get_journal_count()["count"] >= 4
        client.delete_stub(stub_id)
        assert requests.get(mock_url + "/api/hello", timeout=5).status_code == 404
    finally:
        client.reset()
