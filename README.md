# OpenWorship

Fast, lightweight Rust + Svelte church presentation engine with zero-migration OpenLP SQLite compatibility (`songs.sqlite`, `bibles/*.sqlite`, `custom.sqlite`, `songusage.sqlite`).

## Views
- `/control` — Desktop & Mobile Operator Console + Web Remote (with LAN QR code)
- `/display` — 4-Layer Projector Output (double-click for fullscreen; Smart Reflow + readability scrim + next-slide preloading)
- `/stage` — High-contrast Stage Monitor (Current + Next + Clock + Preacher Countdown + Private Messages + ChordPro toggle)
- `/obs` — Transparent 2-Line Lower-Thirds for OBS Browser Source

## Build & Run
```bash
# 1. Build embedded Svelte frontend
cd web && npm install && npm run build && cd ..

# 2. Build & run single binary
cargo run --release -- --data-dir "/path/to/openlp/Data" --port 4317
```
If `--data-dir` is omitted, OpenWorship auto-detects your local OpenLP `Data` folder.

## Live Hotkeys (`/control`)
- `Ctrl/Cmd + K` — Omni-Search Command Palette (`Enter` = Preview, `Shift+Enter` = Live)
- `←` / `→` or `Space` — Previous / Next slide (with seamless Bible verse stepping)
- `1`–`9` — Jump to Verse 1–9 (`V1`–`V9`)
- `C` — Jump to Chorus · `B` — Jump to Bridge
- `X` — Toggle Black Screen · `L` — Toggle Theme/Logo
- `Ctrl/Cmd + Z` — Live Undo
