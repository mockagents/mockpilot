# Installation

Build MockPilot from source to get the CLI, mock server, and embedded web dashboard. These instructions follow the source in the [MockPilot repository](https://github.com/mockagents/mockpilot).

## Prerequisites

- Git.
- Rust and Cargo, with the native compiler tools required by your platform. On Windows, use the MSVC toolchain with the Visual Studio C++ build tools.
- Node.js and npm to build the dashboard.

The build downloads Rust crates and npm dependencies. The commands below use the checked-in dependency lockfiles.

## Build the server and dashboard

=== "Linux / macOS"

    ```bash
    git clone https://github.com/mockagents/mockpilot.git
    cd mockpilot
    npm --prefix ui ci
    npm --prefix ui run build
    cargo build --locked --release -p mockpilot-cli --bin mockpilot
    ./target/release/mockpilot version
    ```

=== "Windows PowerShell"

    ```powershell
    git clone https://github.com/mockagents/mockpilot.git
    Set-Location mockpilot
    npm.cmd --prefix ui ci
    npm.cmd --prefix ui run build
    cargo build --locked --release -p mockpilot-cli --bin mockpilot
    .\target\release\mockpilot.exe version
    ```

Run the commands in order and continue only when each succeeds. The executable is created in `target/release/`; you can run it there without adding it to `PATH`.

!!! important "Build the dashboard first"

    MockPilot embeds `ui/dist/` when Rust compiles. A Rust build can succeed without dashboard assets, but the dashboard route will then show “UI not available.” Build the UI before the server, and rebuild the server after changing the UI.

## Start locally

Run from the repository directory:

=== "Linux / macOS"

    ```bash
    ./target/release/mockpilot start --bind 127.0.0.1 --admin-bind 127.0.0.1
    ```

=== "Windows PowerShell"

    ```powershell
    .\target\release\mockpilot.exe start --bind 127.0.0.1 --admin-bind 127.0.0.1
    ```

| Address | Purpose |
| --- | --- |
| `http://127.0.0.1:8080` | Send requests to your mocks. |
| `http://127.0.0.1:8081` | Manage stubs through the Admin API. |
| `http://127.0.0.1:8081/__admin/ui` | Open the embedded dashboard. |

Both listeners are restricted to your computer in these examples. SQLite stores local data in `mockpilot.db` by default. Stop the server with **Ctrl+C**.

Continue with the [quickstart](quickstart.md) to create and call your first mock. For configuration, ports, and access from other hosts, see [Configuration](configuration.md) and [Security](security.md).
