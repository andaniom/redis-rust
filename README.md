# redis-rust

A fast, memory-safe Rust reverse-engineered clone of [Another Redis Desktop Manager](https://github.com/qishibo/AnotherRedisDesktopManager) with a ground-up **Emission Rail** UI/UX redesign.

Runs as **both** a local web app (Axum HTTP/WebSocket backend + React/TypeScript UI) and a standalone native desktop app (Tauri v2 wrapper over the same `redis-core` engine).

## Features
- **Connection Management:** Standalone, Cluster, and Sentinel modes; ACL auth; SSL/TLS; SSH tunnel (`russh` with OpenSSH fallback & SSH agent); connection groups; cloning; color marks; import/export; live test connection; and **Read-Only safety locks** (`PROD · READ-ONLY`).
- **Key Explorer & Data Types:** Non-blocking `SCAN` with pattern history, delimiter-based virtual Tree view and Flat list view, multi-select batch delete/export, String, Hash (with Redis 7.4 `HTTL` field TTL support), List, Set, Sorted Set (ZSet), Stream (Entries & Consumer Groups), ReJSON, TimeSeries, Vector, and Array.
- **15 Format Decoders:** `Auto` (chained Gzip/Deflate → JSON), Text, JSON, Hex, Binary, Gzip, Deflate, DeflateRaw, Brotli, Msgpack, Protobuf, PHP Serialize, Java Serialize, Pickle, and Custom formatters — with OverSize guard.
- **CLI & Diagnostics:** Interactive CLI with command-catalog autocomplete and history, live Command Log, Monitor, Pub/Sub, SlowLog, Server Status (`INFO` & Keyspace), Memory Analysis (by prefix/folder), and HotKeys analysis.
- **Emission Rail UI/UX:** Deep charcoal continuum (`#121417` → `#1A1D22`), bone-ivory ink (`#EAE6DF`), 1px graphite structural rules (`#262A33`), `IBM Plex Sans` + `Space Grotesk` + `JetBrains Mono` tabular numerals, 7 spectral emission hairlines per Redis data type, and `⌘K` Command Palette.

## Workspace Structure
- `crates/redis-core`: Shared Rust engine (`models`, `commands`, `decoders`, `ssh`, `storage`, `client`, `AppState`).
- `crates/redis-server`: Axum REST + WebSocket server (`/api/*`, `/ws/events`, static `apps/web/dist`).
- `src-tauri`: Tauri v2 desktop wrapper exposing the same `AppState` via IPC commands & events (`dev.redisrust.desktop`).
- `apps/web`: React 19 + TypeScript + Vite frontend with dual transport (auto-detects Tauri IPC vs Axum HTTP/WebSocket).
- `DESIGN.md` & `PRODUCT.md`: Durable design tokens and product truth.

## Quick Start

### 1. Local Web App (Axum + UI)
```bash
cd apps/web && npm install && npm run build
cd ../..
cargo run -p redis-server
# Open http://127.0.0.1:17379
```

### 2. Frontend Dev Mode
```bash
cd apps/web && npm run dev
# Opens on http://localhost:14273 (proxies /api & /ws to 127.0.0.1:17379)
```

### 3. Standalone Desktop App (Tauri v2)
```bash
# Build embedded standalone binary (no dev server port needed)
cargo build -p redis-rust-tauri --features tauri/custom-protocol
./target/debug/redis-rust-tauri

# Or release build
cargo build -p redis-rust-tauri --release --features tauri/custom-protocol
```

## License
MIT
