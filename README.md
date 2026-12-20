# redis-rust

A fast, memory-safe Rust reverse-engineered clone of [Another Redis Desktop Manager](https://github.com/qishibo/AnotherRedisDesktopManager) featuring a ground-up **Emission Rail** UI/UX redesign.

Built from a single Rust workspace so it runs identically as **both**:
- A **local web app** (`redis-server` via Axum HTTP/WebSocket + React/TypeScript UI)
- A **standalone native desktop app** (`redis-rust-tauri` via Tauri v2 with embedded UI, no local dev port required)

![redis-rust Emission Rail Workspace](.impeccable/reference/stitch/workspace-screen.png)

---

## Highlights & Feature Matrix

| Category | Capabilities |
| --- | --- |
| **Connection Management** | Standalone, **Cluster**, and **Sentinel** modes; ACL username/password auth; **SSL/TLS** (`rustls` + custom CA / client certs / insecure toggle); **SSH Tunnel** (`russh` with OpenSSH `ssh -N -L` fallback, passphrase, and SSH agent); groups; cloning; color marks; live test connection; JSON import/export |
| **Production Safety** | Persistent `PROD · READ-ONLY` header lock (doubled `#FACC15` hairline), strict server-side read-only command blocking for writes, deletes, imports, `PUBLISH`, and mutating CLI commands |
| **Key Explorer** | Non-blocking `SCAN` with pattern history & pagination (`SCAN Next` / `Load All`), delimiter-based (`:`) **Tree View** and **Flat List View**, multi-select batch delete/export, DB `0..15` switcher with custom aliases |
| **Redis Data Types & Modules** | `String`, `Hash` (with **Redis 7.4 `HTTL` field TTL** support), `List`, `Set`, `Sorted Set (ZSet)`, `Stream` (Entries & Consumer Groups), `ReJSON`, `TimeSeries`, `Vector`, and `Array` |
| **15 Format Decoders** | `Auto` (chained **Gzip / Deflate → JSON** pipeline), `Text`, `JSON`, `Hex`, `Binary`, `Gzip`, `Deflate`, `DeflateRaw`, `Brotli`, `Msgpack`, `Protobuf` (schema profiles + raw wire fallback), `PHP Serialize`, `Java Serialize`, `Pickle`, and `Custom` formatters — with **OverSize** guard |
| **CLI & Diagnostics** | Interactive CLI with ARDM command-catalog autocomplete & shell-quoted arg parsing, history navigation (`↑`/`↓`), live **Command Log**, **Monitor**, **Pub/Sub**, **SlowLog**, **Server Status** (`INFO` & keyspace), **Memory Analysis** (grouped by prefix/folder), and **HotKeys** |
| **Dual Runtime Transport** | Frontend (`apps/web/src/lib/transport.ts`) auto-detects **Tauri v2 IPC** (`invoke` + `redis-rust-event`) vs **Axum REST + WebSocket** (`/api/*` + `/ws/events`) |

---

## Architecture

```mermaid
flowchart LR
    UI["apps/web\nReact 19 + TypeScript + Vite\n(Emission Rail UI)"]
    Tauri["src-tauri\nTauri v2 Desktop Wrapper\n(dev.redisrust.desktop)"]
    Axum["crates/redis-server\nAxum HTTP + WebSocket Server\n(127.0.0.1:17379)"]
    Core["crates/redis-core\nShared Rust Engine (AppState)"]
    Redis[("Redis Standalone /\nCluster / Sentinel\n(+ SSH / TLS)")]

    UI <-->|"Tauri IPC\ninvoke / events"| Tauri
    UI <-->|"REST /api/*\nWS /ws/events"| Axum
    Tauri --> Core
    Axum --> Core
    Core <-->|"redis-rs / russh / rustls"| Redis
```

### Workspace Structure

```text
redis-rust/
├── crates/
│   ├── redis-core/          # Shared Rust engine (models, commands, decoders, ssh, storage, client)
│   │   └── src/
│   │       ├── lib.rs       # AppState facade
│   │       ├── models.rs    # Frozen serde contracts shared with frontend
│   │       ├── client.rs    # ConnectionManager, SCAN, CRUD, CLI, Monitor, Pub/Sub, diagnostics
│   │       ├── commands.rs  # ARDM command catalog & read-only mutation guard
│   │       ├── decoders.rs  # 15 payload decoders + Auto chaining + OverSize guard
│   │       ├── ssh.rs       # russh tunnel manager + OpenSSH fallback
│   │       └── storage.rs   # Atomic JSON persistence (groups, connections, settings, formatters)
│   └── redis-server/        # Axum HTTP + WebSocket server serving /api/*, /ws/events & apps/web/dist
├── src-tauri/               # Tauri v2 desktop wrapper & Emission Rail icons (.png / .icns)
├── apps/web/                # React 19 + TypeScript + Vite UI (Emission Rail design system)
├── PRODUCT.md               # Product truth & scope
└── DESIGN.md                # Emission Rail design tokens & typography
```

---

## Emission Rail Design System

See [DESIGN.md](DESIGN.md) for full tokens. Surfaces use a matte charcoal continuum (`#121417` → `#16181d` → `#1a1d22`), bone-ivory ink (`#eae6df`), `1px` graphite structural borders (`#262a33`), and dark input wells (`#0e1013`). Typography pairs **IBM Plex Sans**, **Space Grotesk**, and **JetBrains Mono** (`tabular-nums`).

| Wavelength | Color | Role |
| --- | --- | --- |
| `405nm` | `#A78BFA` | `STM` (Stream) |
| `436nm` | `#818CF8` | `VEC` / `ARR` (Vector, Array) |
| `486nm` | `#38BDF8` | `STR` / `LST` / `SCAN` |
| `546nm` | `#34D399` | `SET` / `TS` / Local connected |
| `589nm` | `#FACC15` | `HSH` (Hash) & **doubled `3px double #FACC15`** Prod Read-Only lock |
| `615nm` | `#FB923C` | `ZST` (Sorted Set) / Staging |
| `656nm` | `#F87171` | `JSN` (ReJSON) / Critical / Delete |

---

## Prerequisites

- **Rust** `1.85+` (Edition 2024) & `cargo`
- **Node.js** `20+` & `npm`
- **macOS / Linux / Windows** native webview toolchain if building the Tauri desktop app

---

## Quick Start

### 1. Local Web App (Axum + Built UI)

```bash
cd apps/web
npm install
npm run build
cd ../..

cargo run -p redis-server
# Open http://127.0.0.1:17379
```

### 2. Frontend Dev Mode

```bash
cd apps/web
npm run dev
# Opens on http://localhost:14273 (proxies /api & /ws to http://127.0.0.1:17379)
```

### 3. Standalone Desktop App (Tauri v2)

Build with `tauri/custom-protocol` so the UI is **embedded directly inside the binary** (no dev server or local HTTP port required):

```bash
# Build frontend first
cd apps/web && npm install && npm run build && cd ../..

# Debug standalone binary
cargo build -p redis-rust-tauri --features tauri/custom-protocol
./target/debug/redis-rust-tauri

# Or optimized release binary
cargo build -p redis-rust-tauri --release --features tauri/custom-protocol
```

---

## Environment Variables (`redis-server`)

| Variable | Default | Description |
| --- | --- | --- |
| `PORT` | `17379` | HTTP/WebSocket listen port on `127.0.0.1` |
| `REDIS_RUST_WEB_DIST` | `apps/web/dist` | Path to compiled frontend static assets |
| `REDIS_RUST_DATA_DIR` | OS local data dir (`redis-rust/`) | Directory for atomic JSON config persistence |
| `RUST_LOG` | `redis_server=info,redis_core=info` | Tracing log filter |

---

## API Overview (`redis-server`)

- **Connections & Groups:** `GET/POST /api/connections`, `DELETE /api/connections/{id}`, `POST /api/connections/{id}/{clone,connect,disconnect,select-db}`, `POST /api/connections/test`, `GET /api/connections/statuses`, `GET /api/connections/export`, `POST /api/connections/import`, `GET/POST /api/groups`, `DELETE /api/groups/{id}`
- **Keys:** `POST /api/connections/{id}/keys/scan`, `GET /api/connections/{id}/keys/detail`, `POST/PUT/DELETE /api/connections/{id}/keys`, `POST /api/connections/{id}/keys/{rename,ttl,batch-delete,export,import}`
- **Decoders & CLI:** `POST /api/decode`, `POST /api/connections/{id}/cli`, `GET /api/commands/catalog`, `GET /api/command-log`
- **Diagnostics & Streaming:** `GET /api/connections/{id}/status/info`, `GET /api/connections/{id}/slowlog`, `POST /api/connections/{id}/memory`, `GET /api/connections/{id}/hotkeys`, `POST /api/connections/{id}/monitor/{start,stop}`, `POST /api/connections/{id}/pubsub/{subscribe,unsubscribe,publish}`, `GET /ws/events`
- **Settings & Extensions:** `GET/PUT /api/settings`, `GET/POST /api/formatters`, `DELETE /api/formatters/{id}`, `GET/POST /api/protobuf-profiles`, `DELETE /api/protobuf-profiles/{id}`

---

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `⌘K` / `Ctrl+K` | Open Command Palette (jump to connections & keys) |
| `⌘R` / `Ctrl+R` | Refresh active `SCAN` key list & open key detail |
| `↑` / `↓` (in CLI) | Cycle interactive CLI command history |
| `Escape` | Close active modal or Command Palette |

---

## Roadmap

- Add comprehensive unit & integration tests in `crates/redis-core` (decoders, read-only guard, CLI tokenizer, storage round-trip).
- Add signed macOS `.app` / `.dmg` and cross-platform release CI builds via GitHub Actions.
- Expand inline CRUD editors for Hash/List/Set/ZSet/Stream entries.
- Add TimeSeries SVG sparkline chart and Vector similarity explorer.

---

## Credits & License

Inspired by [Another Redis Desktop Manager](https://github.com/qishibo/AnotherRedisDesktopManager).

Licensed under the [MIT License](https://opensource.org/licenses/MIT).
