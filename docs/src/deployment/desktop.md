# Desktop App

MockPilot is available as a desktop application built with Tauri 2. The desktop app bundles the full MockPilot server, the admin web UI, and project management into a native application for Windows, macOS, and Linux.

> **Note**: The desktop app is currently in development. This page describes the planned functionality.

## Features

- **One-click server start/stop**: Start and stop MockPilot instances from the system tray
- **Built-in web UI**: The admin dashboard runs embedded in a native window
- **Project management**: Save and switch between multiple mock configurations
- **System tray integration**: Minimize to the system tray with quick access controls
- **Auto-update**: Receive automatic updates when new versions are available

## Installation

Download the installer for your platform from the [releases page](https://github.com/mockpilot/mockpilot/releases):

- **Windows**: `.msi` installer
- **macOS**: `.dmg` disk image
- **Linux**: `.AppImage` or `.deb` package

## Usage

1. Launch MockPilot from your applications menu
2. The server starts automatically on the default ports (8080/8081)
3. The admin dashboard opens in a native window
4. Use the UI to manage stubs, view the request journal, and import OpenAPI specs
5. Minimize to the system tray to keep MockPilot running in the background

## Project Management

The desktop app adds project management on top of the core MockPilot server:

- **Create projects**: Organize stubs into named projects
- **Switch projects**: Quickly switch between different mock configurations
- **Export/Import**: Share projects as files with your team

## Building from Source

The desktop app requires Tauri 2 prerequisites:

```bash
# Install Tauri CLI
cargo install tauri-cli

# Build the desktop app
cd ui
npm install
npm run build
cd ..
cargo tauri build
```

## Configuration

The desktop app stores its configuration in the platform-specific application data directory:

- **Windows**: `%APPDATA%\MockPilot`
- **macOS**: `~/Library/Application Support/MockPilot`
- **Linux**: `~/.config/mockpilot`
