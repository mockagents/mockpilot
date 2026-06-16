Icons need to be generated with `cargo tauri icon`.

Place a source icon (1024x1024 PNG) in this directory and run:

```bash
cargo tauri icon icons/source-icon.png
```

This will generate all required icon sizes:
- 32x32.png
- 128x128.png
- 128x128@2x.png
- icon.icns (macOS)
- icon.ico (Windows)
- icon.png (Linux/tray)
