# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Tauri v2 + Axum (Rust backend workspace) + React/TypeScript/Vite frontend (runs both as a local native desktop app and as a browser-accessible local web app).

## Users

Primary users are Backend and DevOps engineers debugging local and production Redis servers and clusters daily, where connection safety (read-only mode, SSH tunneling, TLS), high-volume key scanning without UI freezes, and instant payload inspection matter.

## Product Purpose

Deliver a faster, memory-safe Rust reverse-engineered clone of Another Redis Desktop Manager (ARDM) with a redesigned, modern UI/UX, available both as a standalone desktop client and a local web workspace.

## Positioning

Combines ARDM's full-spectrum Redis client capabilities (non-blocking SCAN key trees, multi-format binary/compression decoders, SSH/TLS/Cluster/Sentinel support, and live diagnostics) with a native Rust core and a ground-up UI/UX redesign that eliminates Electron bloat and legacy desktop-form clutter.

## Operating Context

Daily engineering debugging, cache inspection, queue/stream troubleshooting, and production diagnostics across local Docker instances, staging servers, and tunneled production clusters/sentinels.

## Capabilities and Constraints

- **Connection Management:** Connection groups, standalone/cluster/sentinel modes, ACL auth, SSL/TLS, SSH tunnel (password, private key, passphrase, SSH agent), connection testing, cloning, color marks, read-only guardrails, and import/export.
- **Key Browsing & Batch Ops:** Delimiter-based virtual tree view and flat list view, non-blocking `SCAN` loading, pattern filtering with history, custom DB names, key TTL management, and multi-select batch delete/export/import.
- **Data Types & Modules:** String, Hash (including field TTL for Redis >= 7.4), List, Set, Sorted Set (ZSet), Stream (including consumer groups), plus Redis modules (ReJSON, TimeSeries, Vector, Array).
- **Format Viewers & Decoders:** Text, JSON (structured editor), Hex, Binary, Gzip, Deflate, DeflateRaw, Brotli, Msgpack, Protobuf (with schema profiles/bindings), PHP Serialize, Java Serialize, Python Pickle, oversize handling, and custom formatters.
- **CLI & Diagnostics:** Multi-tab workspace, interactive CLI with command autocomplete/tips, Pub/Sub, Execution Log, live Command Monitor, SlowLog, Server Status/Info, Memory Analysis (by key/folder), and HotKeys analysis.
- **Dual Runtime:** Single Rust workspace supporting both Tauri v2 desktop shell and Axum HTTP/WebSocket local web mode with a unified React/TypeScript frontend.
- **Explicitly Undecided:** Final product name (working name: `redis-rust`).

## Product Principles

1. **Non-blocking at scale:** Scanning, decoding, and memory analysis must never freeze the interface even on millions of keys or large payloads.
2. **Production safety first:** Read-only modes, clear environment/color markers, and explicit confirmation on destructive commands prevent accidental prod mutations.
3. **Dual-surface parity:** Core Redis operations and redesigned UI work identically across desktop (Tauri) and browser (Axum web server).
4. **Decoders without guesswork:** Automatically detect or cleanly switch payload encodings (JSON, compressed, binary serialization) without raw escape-sequence clutter.
5. **High-density clarity:** Present multi-tab connections, key trees, and complex data structures with crisp visual hierarchy rather than nested legacy dialogs.
