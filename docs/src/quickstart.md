# Quickstart

Create a mock endpoint, call it, and inspect the request. Start with a [source installation](installation.md), then run these commands from the repository directory.

## 1. Start MockPilot

=== "Linux / macOS"

    ```bash
    ./target/release/mockpilot start --bind 127.0.0.1 --admin-bind 127.0.0.1
    ```

=== "Windows PowerShell"

    ```powershell
    .\target\release\mockpilot.exe start --bind 127.0.0.1 --admin-bind 127.0.0.1
    ```

Keep this terminal running. Open a second terminal in the same directory for the following steps. The mock server listens on **8080** and the Admin API on **8081**.

## 2. Define a response

Save this as **`hello.json`** in the repository directory:

```json title="hello.json"
{
  "id": "00000000-0000-0000-0000-000000000000",
  "name": "Hello from MockPilot",
  "request": {
    "method": "GET",
    "url": { "type": "UrlPath", "value": "/api/hello" }
  },
  "response": {
    "status": 200,
    "headers": { "Content-Type": ["application/json"] },
    "body": {
      "type": "Json",
      "value": { "message": "Hello from MockPilot" }
    }
  }
}
```

The nil UUID asks the server to assign a new ID. A stub pairs the request to match with the response to return.

## 3. Create the stub

Send the file to the **Admin API**:

=== "Linux / macOS"

    ```bash
    curl --fail --silent --show-error \
      -H "Content-Type: application/json" \
      --data-binary "@hello.json" \
      http://127.0.0.1:8081/stubs
    ```

=== "Windows PowerShell"

    ```powershell
    curl.exe --fail --silent --show-error `
      -H "Content-Type: application/json" `
      --data-binary "@hello.json" `
      http://127.0.0.1:8081/stubs
    ```

The server returns the created stub with its assigned ID.

## 4. Call your mock

Send a request to the **mock server**:

=== "Linux / macOS"

    ```bash
    curl --fail --silent --show-error http://127.0.0.1:8080/api/hello
    ```

=== "Windows PowerShell"

    ```powershell
    curl.exe --fail --silent --show-error http://127.0.0.1:8080/api/hello
    ```

Expected response:

```json
{"message":"Hello from MockPilot"}
```

## 5. Inspect the request

Open [the local dashboard](http://127.0.0.1:8081/__admin/ui) to manage stubs and view requests, or read the journal through the Admin API:

=== "Linux / macOS"

    ```bash
    curl --fail --silent --show-error http://127.0.0.1:8081/journal
    ```

=== "Windows PowerShell"

    ```powershell
    curl.exe --fail --silent --show-error http://127.0.0.1:8081/journal
    ```

The journal includes the request to `/api/hello`. Stop the server with **Ctrl+C** when finished; the default SQLite database keeps your stubs.

## Next steps

- [Stub matching](stub-matching.md): match paths, headers, query parameters, and request bodies.
- [Response templating](response-templating.md): create dynamic responses.
- [Scenarios](scenarios.md): model state changes across requests.
- [OpenAPI import](openapi-import.md): generate stubs from a specification through the Admin API.
- [Admin API reference](api-reference.md): manage mocks from scripts and tests.
