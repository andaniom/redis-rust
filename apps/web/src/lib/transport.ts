import type {
  AppSettings,
  BatchDeleteRequest,
  BatchDeleteResponse,
  CliExecuteResponse,
  CommandCatalogItem,
  CommandLogEntry,
  ConnectionConfig,
  ConnectionGroup,
  ConnectionStatus,
  CreateKeyRequest,
  CustomFormatter,
  DecodeResponse,
  DecoderKind,
  HotKeyStat,
  KeyDetail,
  KeySummary,
  MemoryAnalysisResponse,
  ProtobufProfile,
  ScanKeysRequest,
  ScanKeysResponse,
  ServerStatusResponse,
  SlowLogEntry,
  StreamEvent,
  TestConnectionResult,
  UpdateKeyRequest,
} from '../types/api';
import { FALLBACK_COMMAND_CATALOG } from './commands';
import {
  DEFAULT_APP_SETTINGS,
  DEMO_COMMAND_LOGS,
  DEMO_CONNECTIONS,
  DEMO_CUSTOM_FORMATTERS,
  DEMO_GROUPS,
  DEMO_HOTKEYS,
  DEMO_KEYS,
  DEMO_MEMORY,
  DEMO_PROTOBUF_PROFILES,
  DEMO_SERVER_STATUS,
  DEMO_SLOWLOG,
  DEMO_STATUSES,
  getDemoKeyDetail,
} from './demoData';
import {
  b64ToBytes,
  formatBinaryDump,
  formatBytes,
  formatHexDump,
  tryPrettyJson,
  utf8ToB64,
} from './spectral';

export interface DecodePayloadRequest {
  raw_b64: string;
  decoder: DecoderKind;
  protobuf_profile_id?: string | null;
  protobuf_message_type?: string | null;
  custom_formatter_id?: string | null;
  over_size_mb?: number;
  force_oversize?: boolean;
}

export interface BatchImportResult {
  executed: number;
  errors: string[];
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<T>(cmd, args);
}

async function httpJson<T>(url: string, init?: RequestInit): Promise<T> {
  const res = await fetch(url, {
    ...init,
    headers: {
      'Content-Type': 'application/json',
      ...(init?.headers ?? {}),
    },
  });
  if (!res.ok) {
    const text = await res.text().catch(() => '');
    let msg = text || `HTTP ${res.status} ${res.statusText}`;
    try {
      const parsed = JSON.parse(text);
      if (parsed && typeof parsed.error === 'string') msg = parsed.error;
      else if (parsed && typeof parsed.message === 'string') msg = parsed.message;
    } catch {
      // keep raw text
    }
    throw new Error(msg);
  }
  if (res.status === 204) return undefined as T;
  const contentType = res.headers.get('content-type') ?? '';
  if (contentType.includes('application/json')) {
    return (await res.json()) as T;
  }
  return (await res.text()) as unknown as T;
}

async function decompressStream(bytes: Uint8Array, format: 'gzip' | 'deflate' | 'deflate-raw'): Promise<Uint8Array> {
  if (typeof DecompressionStream === 'undefined') {
    throw new Error(`Browser DecompressionStream unavailable for ${format}`);
  }
  const ds = new DecompressionStream(format);
  const writer = ds.writable.getWriter();
  const copy = new Uint8Array(bytes.length);
  copy.set(bytes);
  await writer.write(copy);
  await writer.close();
  const out = await new Response(ds.readable).arrayBuffer();
  return new Uint8Array(out);
}

export async function clientSideDecode(req: DecodePayloadRequest): Promise<DecodeResponse> {
  const rawBytes = b64ToBytes(req.raw_b64);
  const thresholdBytes = (req.over_size_mb ?? 20) * 1024 * 1024;
  const oversize = rawBytes.length > thresholdBytes && !req.force_oversize;
  if (oversize) {
    return {
      steps: [
        { label: `Raw Bytes ${formatBytes(rawBytes.length)}`, meta: 'OverSize Guard', active: true },
      ],
      output_text: '',
      output_format: 'oversize',
      detected_kind: req.decoder,
      byte_len: rawBytes.length,
      oversize: true,
      error: `Payload exceeds ${req.over_size_mb ?? 20} MB threshold (${formatBytes(rawBytes.length)}).`,
    };
  }

  const steps = [{ label: `Raw Bytes ${formatBytes(rawBytes.length)}`, meta: `${rawBytes.length} B`, active: false }];
  let workingBytes = rawBytes;
  let kind = req.decoder;

  // Auto-detect gzip (1f 8b) or zlib (78 9c / 78 da / 78 01)
  if (kind === 'auto' && workingBytes.length >= 2) {
    if (workingBytes[0] === 0x1f && workingBytes[1] === 0x8b) {
      try {
        workingBytes = await decompressStream(workingBytes, 'gzip');
        steps.push({ label: 'Gzip Decompress', meta: formatBytes(workingBytes.length), active: false });
      } catch {
        // fallback to raw
      }
    } else if (workingBytes[0] === 0x78 && (workingBytes[1] === 0x9c || workingBytes[1] === 0xda || workingBytes[1] === 0x01)) {
      try {
        workingBytes = await decompressStream(workingBytes, 'deflate');
        steps.push({ label: 'Deflate Decompress', meta: formatBytes(workingBytes.length), active: false });
      } catch {
        // fallback to raw
      }
    }
  } else if (kind === 'gzip' || kind === 'deflate' || kind === 'deflate_raw') {
    const fmt = kind === 'gzip' ? 'gzip' : kind === 'deflate' ? 'deflate' : 'deflate-raw';
    try {
      workingBytes = await decompressStream(workingBytes, fmt);
      steps.push({ label: `${kind.toUpperCase()} Decompress`, meta: formatBytes(workingBytes.length), active: false });
    } catch (err) {
      return {
        steps: [...steps, { label: `${kind} Error`, meta: 'Failed', active: true }],
        output_text: formatHexDump(rawBytes, 4096),
        output_format: 'hex',
        detected_kind: kind,
        byte_len: rawBytes.length,
        oversize: false,
        error: err instanceof Error ? err.message : 'Decompression failed',
      };
    }
  }

  if (kind === 'hex') {
    steps.push({ label: 'Hex View', meta: `${workingBytes.length} B`, active: true });
    return {
      steps,
      output_text: formatHexDump(workingBytes),
      output_format: 'hex',
      detected_kind: 'hex',
      byte_len: rawBytes.length,
      oversize: false,
      error: null,
    };
  }

  if (kind === 'binary') {
    steps.push({ label: 'Binary Bits', meta: `${workingBytes.length * 8} bits`, active: true });
    return {
      steps,
      output_text: formatBinaryDump(workingBytes),
      output_format: 'binary',
      detected_kind: 'binary',
      byte_len: rawBytes.length,
      oversize: false,
      error: null,
    };
  }

  if (
    kind === 'brotli' ||
    kind === 'msgpack' ||
    kind === 'protobuf' ||
    kind === 'php_serialize' ||
    kind === 'java_serialize' ||
    kind === 'pickle' ||
    kind === 'custom'
  ) {
    steps.push({ label: `${kind} (Rust Core Required)`, meta: 'Hex Preview', active: true });
    return {
      steps,
      output_text: formatHexDump(workingBytes, 4096),
      output_format: 'hex',
      detected_kind: kind,
      byte_len: rawBytes.length,
      oversize: false,
      error: `Decoder "${kind}" requires the Rust backend core. Connect Axum/Tauri server for full decoding.`,
    };
  }

  const text = new TextDecoder('utf-8', { fatal: false }).decode(workingBytes);
  const pretty = tryPrettyJson(text);
  if (kind === 'json' || (kind === 'auto' && pretty.valid) || ((kind === 'gzip' || kind === 'deflate' || kind === 'deflate_raw') && pretty.valid)) {
    steps.push({ label: 'JSON Format', meta: pretty.valid ? 'Valid JSON' : 'Invalid JSON', active: true });
    return {
      steps,
      output_text: pretty.formatted,
      output_format: pretty.valid ? 'json' : 'text',
      detected_kind: 'json',
      byte_len: rawBytes.length,
      oversize: false,
      error: kind === 'json' && !pretty.valid ? 'Payload is not valid JSON' : null,
    };
  }

  steps.push({ label: 'UTF-8 Text', meta: `${text.length} chars`, active: true });
  return {
    steps,
    output_text: text,
    output_format: 'text',
    detected_kind: 'text',
    byte_len: rawBytes.length,
    oversize: false,
    error: null,
  };
}

// In-memory demo store for explicit Demo Sandbox mode
class DemoStore {
  connections: ConnectionConfig[] = structuredClone(DEMO_CONNECTIONS);
  groups: ConnectionGroup[] = structuredClone(DEMO_GROUPS);
  statuses: Record<string, ConnectionStatus> = structuredClone(DEMO_STATUSES);
  keys: KeySummary[] = structuredClone(DEMO_KEYS);
  keyDetails: Record<string, KeyDetail> = {};
  settings: AppSettings = { ...DEFAULT_APP_SETTINGS };
  formatters: CustomFormatter[] = structuredClone(DEMO_CUSTOM_FORMATTERS);
  profiles: ProtobufProfile[] = structuredClone(DEMO_PROTOBUF_PROFILES);
  commandLogs: CommandLogEntry[] = structuredClone(DEMO_COMMAND_LOGS);
  listeners = new Set<(ev: StreamEvent) => void>();
  monitorTimers = new Map<string, number>();

  constructor() {
    for (const k of this.keys) {
      this.keyDetails[k.key] = getDemoKeyDetail(k.key);
    }
  }

  emit(ev: StreamEvent) {
    this.listeners.forEach((fn) => fn(ev));
  }

  logCommand(connId: string, command: string, ok = true, error: string | null = null) {
    const conn = this.connections.find((c) => c.id === connId);
    const entry: CommandLogEntry = {
      id: `log-${Date.now()}-${Math.random().toString(16).slice(2, 6)}`,
      timestamp_ms: Date.now(),
      conn_id: connId,
      conn_name: conn?.name ?? connId,
      command,
      duration_ms: Number((0.4 + Math.random() * 2.2).toFixed(2)),
      ok,
      error,
    };
    this.commandLogs = [entry, ...this.commandLogs].slice(0, 300);
    this.emit({ event: 'command_log', entry });
  }
}

const demo = new DemoStore();

class TransportClient {
  private demoMode =
    typeof window !== 'undefined' &&
    new URLSearchParams(window.location.search).get('demo') === '1';

  isDemoMode(): boolean {
    return this.demoMode;
  }

  setDemoMode(enabled: boolean): void {
    this.demoMode = enabled;
  }

  // Connections & Groups
  async listConnections(): Promise<ConnectionConfig[]> {
    if (this.demoMode) return structuredClone(demo.connections);
    if (isTauriRuntime()) return tauriInvoke<ConnectionConfig[]>('list_connections');
    return httpJson<ConnectionConfig[]>('/api/connections');
  }

  async listGroups(): Promise<ConnectionGroup[]> {
    if (this.demoMode) return structuredClone(demo.groups);
    if (isTauriRuntime()) return tauriInvoke<ConnectionGroup[]>('list_groups');
    return httpJson<ConnectionGroup[]>('/api/groups');
  }

  async listStatuses(): Promise<Record<string, ConnectionStatus>> {
    if (this.demoMode) return structuredClone(demo.statuses);
    if (isTauriRuntime()) return tauriInvoke<Record<string, ConnectionStatus>>('list_statuses');
    return httpJson<Record<string, ConnectionStatus>>('/api/connections/statuses');
  }

  async saveConnection(config: ConnectionConfig): Promise<ConnectionConfig> {
    if (this.demoMode) {
      const idx = demo.connections.findIndex((c) => c.id === config.id);
      if (idx >= 0) demo.connections[idx] = structuredClone(config);
      else {
        demo.connections.push(structuredClone(config));
        demo.statuses[config.id] = {
          id: config.id,
          state: 'disconnected',
          active_db: config.db,
          db_key_counts: {},
        };
      }
      return structuredClone(config);
    }
    if (isTauriRuntime()) return tauriInvoke<ConnectionConfig>('save_connection', { config });
    return httpJson<ConnectionConfig>('/api/connections', {
      method: 'POST',
      body: JSON.stringify(config),
    });
  }

  async deleteConnection(id: string): Promise<void> {
    if (this.demoMode) {
      demo.connections = demo.connections.filter((c) => c.id !== id);
      delete demo.statuses[id];
      return;
    }
    if (isTauriRuntime()) return tauriInvoke<void>('delete_connection', { id });
    return httpJson<void>(`/api/connections/${encodeURIComponent(id)}`, { method: 'DELETE' });
  }

  async cloneConnection(id: string): Promise<ConnectionConfig> {
    if (this.demoMode) {
      const src = demo.connections.find((c) => c.id === id);
      if (!src) throw new Error('Connection not found');
      const copy: ConnectionConfig = {
        ...structuredClone(src),
        id: `conn-${Date.now()}`,
        name: `${src.name} (copy)`,
      };
      demo.connections.push(copy);
      demo.statuses[copy.id] = { id: copy.id, state: 'disconnected', active_db: copy.db, db_key_counts: {} };
      return copy;
    }
    if (isTauriRuntime()) return tauriInvoke<ConnectionConfig>('clone_connection', { id });
    return httpJson<ConnectionConfig>(`/api/connections/${encodeURIComponent(id)}/clone`, { method: 'POST' });
  }

  async testConnection(config: ConnectionConfig): Promise<TestConnectionResult> {
    if (this.demoMode) {
      return {
        ok: true,
        latency_ms: 1.4,
        redis_version: '7.4.2',
        mode_detected: config.mode,
        message: `Handshake OK (${config.host}:${config.port}, ${config.mode})`,
      };
    }
    if (isTauriRuntime()) return tauriInvoke<TestConnectionResult>('test_connection', { config });
    return httpJson<TestConnectionResult>('/api/connections/test', {
      method: 'POST',
      body: JSON.stringify(config),
    });
  }

  async connect(id: string): Promise<ConnectionStatus> {
    if (this.demoMode) {
      const conn = demo.connections.find((c) => c.id === id);
      const status: ConnectionStatus = {
        id,
        state: 'connected',
        active_db: conn?.db ?? 0,
        latency_ms: conn?.environment === 'local' ? 0.3 : 2.1,
        redis_version: '7.4.2',
        used_memory_bytes: 1_073_741_824,
        max_memory_bytes: 8_589_934_592,
        total_keys: demo.keys.length,
        db_key_counts: { 0: demo.keys.length },
        ssh_local_port: conn?.ssh?.enabled ? 63791 : null,
        error: null,
      };
      demo.statuses[id] = status;
      demo.logCommand(id, 'PING');
      return structuredClone(status);
    }
    if (isTauriRuntime()) return tauriInvoke<ConnectionStatus>('connect_connection', { id });
    return httpJson<ConnectionStatus>(`/api/connections/${encodeURIComponent(id)}/connect`, { method: 'POST' });
  }

  async disconnect(id: string): Promise<ConnectionStatus> {
    if (this.demoMode) {
      const prev = demo.statuses[id];
      const status: ConnectionStatus = {
        id,
        state: 'disconnected',
        active_db: prev?.active_db ?? 0,
        db_key_counts: {},
      };
      demo.statuses[id] = status;
      return status;
    }
    if (isTauriRuntime()) return tauriInvoke<ConnectionStatus>('disconnect_connection', { id });
    return httpJson<ConnectionStatus>(`/api/connections/${encodeURIComponent(id)}/disconnect`, { method: 'POST' });
  }

  async saveGroup(group: ConnectionGroup): Promise<ConnectionGroup> {
    if (this.demoMode) {
      const idx = demo.groups.findIndex((g) => g.id === group.id);
      if (idx >= 0) demo.groups[idx] = { ...group };
      else demo.groups.push({ ...group });
      return { ...group };
    }
    if (isTauriRuntime()) return tauriInvoke<ConnectionGroup>('save_group', { group });
    return httpJson<ConnectionGroup>('/api/groups', { method: 'POST', body: JSON.stringify(group) });
  }

  async deleteGroup(id: string): Promise<void> {
    if (this.demoMode) {
      demo.groups = demo.groups.filter((g) => g.id !== id);
      demo.connections = demo.connections.map((c) => (c.group_id === id ? { ...c, group_id: null } : c));
      return;
    }
    if (isTauriRuntime()) return tauriInvoke<void>('delete_group', { id });
    return httpJson<void>(`/api/groups/${encodeURIComponent(id)}`, { method: 'DELETE' });
  }

  async exportConnections(): Promise<string> {
    if (this.demoMode) {
      return JSON.stringify({ groups: demo.groups, connections: demo.connections }, null, 2);
    }
    if (isTauriRuntime()) return tauriInvoke<string>('export_connections');
    const data = await httpJson<unknown>('/api/connections/export');
    return typeof data === 'string' ? data : JSON.stringify(data, null, 2);
  }

  async importConnections(payloadJson: string): Promise<ConnectionConfig[]> {
    if (this.demoMode) {
      const parsed = JSON.parse(payloadJson);
      const list: ConnectionConfig[] = Array.isArray(parsed) ? parsed : parsed.connections ?? [];
      for (const c of list) {
        await this.saveConnection(c);
      }
      return this.listConnections();
    }
    if (isTauriRuntime()) return tauriInvoke<ConnectionConfig[]>('import_connections', { payloadJson });
    return httpJson<ConnectionConfig[]>('/api/connections/import', {
      method: 'POST',
      body: payloadJson,
    });
  }

  // Key Browsing & Operations
  async scanKeys(connId: string, req: ScanKeysRequest): Promise<ScanKeysResponse> {
    if (this.demoMode) {
      const pat = req.pattern.trim() || '*';
      const regex = new RegExp('^' + pat.replace(/[.+^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*').replace(/\?/g, '.') + '$');
      const filtered = demo.keys.filter((k) => regex.test(k.key));
      demo.logCommand(connId, `SCAN ${req.cursor} MATCH ${pat} COUNT ${req.count}`);
      return {
        next_cursor: '0',
        finished: true,
        total_db_keys: demo.statuses[connId]?.total_keys ?? filtered.length,
        keys: filtered,
      };
    }
    if (isTauriRuntime()) return tauriInvoke<ScanKeysResponse>('scan_keys', { connId, req });
    return httpJson<ScanKeysResponse>(`/api/connections/${encodeURIComponent(connId)}/keys/scan`, {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async getKeyDetail(connId: string, db: number, keyB64: string): Promise<KeyDetail> {
    if (this.demoMode) {
      const summary = demo.keys.find((k) => k.key_b64 === keyB64);
      const key = summary?.key ?? '';
      const detail = demo.keyDetails[key] ?? getDemoKeyDetail(key);
      demo.logCommand(connId, `TYPE ${key}`);
      return structuredClone(detail);
    }
    if (isTauriRuntime()) return tauriInvoke<KeyDetail>('get_key_detail', { connId, db, keyB64 });
    return httpJson<KeyDetail>(
      `/api/connections/${encodeURIComponent(connId)}/keys/detail?db=${db}&key_b64=${encodeURIComponent(keyB64)}`
    );
  }

  async createKey(connId: string, req: CreateKeyRequest): Promise<KeyDetail> {
    if (this.demoMode) {
      const conn = demo.connections.find((c) => c.id === connId);
      if (conn?.read_only) throw new Error('Connection is in READ-ONLY mode');
      const keyB64 = utf8ToB64(req.key);
      const summary: KeySummary = {
        key: req.key,
        key_b64: keyB64,
        key_type: req.key_type,
        ttl_secs: req.ttl_secs ?? -1,
        size_bytes: JSON.stringify(req.value).length,
      };
      demo.keys = [summary, ...demo.keys.filter((k) => k.key !== req.key)];
      const base = getDemoKeyDetail(req.key);
      base.key_type = req.key_type;
      base.ttl_secs = req.ttl_secs ?? -1;
      if (req.key_type === 'string') {
        const text = typeof req.value === 'string' ? req.value : JSON.stringify(req.value);
        base.value = {
          kind: 'string',
          raw_b64: utf8ToB64(text),
          utf8_preview: text,
          is_binary: false,
          byte_len: text.length,
          detected_decoder: 'auto',
        };
      } else if (req.key_type === 'rejson') {
        const jsonText = typeof req.value === 'string' ? req.value : JSON.stringify(req.value, null, 2);
        base.value = { kind: 'rejson', json_text: jsonText, byte_len: jsonText.length };
      }
      demo.keyDetails[req.key] = base;
      demo.logCommand(connId, `SET ${req.key}`);
      return structuredClone(base);
    }
    if (isTauriRuntime()) return tauriInvoke<KeyDetail>('create_key', { connId, req });
    return httpJson<KeyDetail>(`/api/connections/${encodeURIComponent(connId)}/keys`, {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async updateKey(connId: string, req: UpdateKeyRequest): Promise<KeyDetail> {
    if (this.demoMode) {
      const conn = demo.connections.find((c) => c.id === connId);
      if (conn?.read_only) throw new Error('Blocked: connection is READ-ONLY');
      const summary = demo.keys.find((k) => k.key_b64 === req.key_b64);
      if (!summary) throw new Error('Key not found');
      const detail = demo.keyDetails[summary.key] ?? getDemoKeyDetail(summary.key);
      const p = req.payload as Record<string, unknown>;
      if (req.action === 'set_string' && detail.value.kind === 'string') {
        const text = String(p.value ?? '');
        detail.value = {
          ...detail.value,
          raw_b64: utf8ToB64(text),
          utf8_preview: text,
          byte_len: text.length,
        };
      } else if (req.action === 'set_rejson' && detail.value.kind === 'rejson') {
        const jsonText = String(p.json_text ?? '{}');
        detail.value = { kind: 'rejson', json_text: jsonText, byte_len: jsonText.length };
      } else if (req.action === 'hset' && detail.value.kind === 'hash') {
        const field = String(p.field ?? '');
        const val = String(p.value ?? '');
        const ttl = typeof p.ttl_secs === 'number' ? p.ttl_secs : null;
        const idx = detail.value.fields.findIndex((f) => f.field === field);
        const item = {
          field,
          field_b64: utf8ToB64(field),
          value_b64: utf8ToB64(val),
          utf8_preview: val,
          is_binary: false,
          byte_len: val.length,
          ttl_secs: ttl,
        };
        if (idx >= 0) detail.value.fields[idx] = item;
        else detail.value.fields.push(item);
        detail.value.total_len = detail.value.fields.length;
      } else if (req.action === 'hdel' && detail.value.kind === 'hash') {
        const field = String(p.field ?? '');
        detail.value.fields = detail.value.fields.filter((f) => f.field !== field);
        detail.value.total_len = detail.value.fields.length;
      } else if (req.action === 'hexpire' && detail.value.kind === 'hash') {
        const field = String(p.field ?? '');
        const ttlSecs = Number(p.ttl_secs ?? -1);
        detail.value.fields = detail.value.fields.map((f) =>
          f.field === field ? { ...f, ttl_secs: ttlSecs < 0 ? null : ttlSecs } : f
        );
      } else if (req.action === 'lpush' && detail.value.kind === 'list') {
        const val = String(p.value ?? '');
        detail.value.items.unshift({
          index: 0,
          value_b64: utf8ToB64(val),
          utf8_preview: val,
          is_binary: false,
          byte_len: val.length,
        });
        detail.value.items = detail.value.items.map((it, i) => ({ ...it, index: i }));
        detail.value.total_len = detail.value.items.length;
      } else if (req.action === 'rpush' && detail.value.kind === 'list') {
        const val = String(p.value ?? '');
        detail.value.items.push({
          index: detail.value.items.length,
          value_b64: utf8ToB64(val),
          utf8_preview: val,
          is_binary: false,
          byte_len: val.length,
        });
        detail.value.total_len = detail.value.items.length;
      } else if (req.action === 'lset' && detail.value.kind === 'list') {
        const index = Number(p.index ?? 0);
        const val = String(p.value ?? '');
        detail.value.items = detail.value.items.map((it) =>
          it.index === index
            ? { ...it, value_b64: utf8ToB64(val), utf8_preview: val, byte_len: val.length }
            : it
        );
      } else if (req.action === 'lrem' && detail.value.kind === 'list') {
        const index = Number(p.index ?? -1);
        detail.value.items = detail.value.items.filter((it) => it.index !== index).map((it, i) => ({ ...it, index: i }));
        detail.value.total_len = detail.value.items.length;
      } else if (req.action === 'sadd' && detail.value.kind === 'set') {
        const member = String(p.member ?? '');
        if (!detail.value.members.some((m) => m.utf8_preview === member)) {
          detail.value.members.push({
            value_b64: utf8ToB64(member),
            utf8_preview: member,
            is_binary: false,
            byte_len: member.length,
          });
        }
        detail.value.total_len = detail.value.members.length;
      } else if (req.action === 'srem' && detail.value.kind === 'set') {
        const member = String(p.member ?? '');
        detail.value.members = detail.value.members.filter((m) => m.utf8_preview !== member);
        detail.value.total_len = detail.value.members.length;
      } else if (req.action === 'zadd' && detail.value.kind === 'zset') {
        const member = String(p.member ?? '');
        const score = Number(p.score ?? 0);
        const idx = detail.value.members.findIndex((m) => m.member === member);
        const row = { member, member_b64: utf8ToB64(member), score, is_binary: false };
        if (idx >= 0) detail.value.members[idx] = row;
        else detail.value.members.push(row);
        detail.value.members.sort((a, b) => a.score - b.score);
        detail.value.total_len = detail.value.members.length;
      } else if (req.action === 'zrem' && detail.value.kind === 'zset') {
        const member = String(p.member ?? '');
        detail.value.members = detail.value.members.filter((m) => m.member !== member);
        detail.value.total_len = detail.value.members.length;
      } else if (req.action === 'xadd' && detail.value.kind === 'stream') {
        const id = p.id && String(p.id) !== '*' ? String(p.id) : `${Date.now()}-0`;
        const fields = (p.fields as [string, string][]) ?? [];
        detail.value.entries.unshift({ id, fields });
        detail.value.total_len = detail.value.entries.length;
      } else if (req.action === 'xdel' && detail.value.kind === 'stream') {
        const id = String(p.id ?? '');
        detail.value.entries = detail.value.entries.filter((e) => e.id !== id);
        detail.value.total_len = detail.value.entries.length;
      }
      demo.keyDetails[summary.key] = detail;
      demo.logCommand(connId, `${req.action.toUpperCase()} ${summary.key}`);
      return structuredClone(detail);
    }
    if (isTauriRuntime()) return tauriInvoke<KeyDetail>('update_key', { connId, req });
    return httpJson<KeyDetail>(`/api/connections/${encodeURIComponent(connId)}/keys`, {
      method: 'PUT',
      body: JSON.stringify(req),
    });
  }

  async renameKey(connId: string, db: number, keyB64: string, newKey: string): Promise<KeyDetail> {
    if (this.demoMode) {
      const conn = demo.connections.find((c) => c.id === connId);
      if (conn?.read_only) throw new Error('Blocked: connection is READ-ONLY');
      const idx = demo.keys.findIndex((k) => k.key_b64 === keyB64);
      if (idx < 0) throw new Error('Key not found');
      const oldKey = demo.keys[idx].key;
      const newB64 = utf8ToB64(newKey);
      demo.keys[idx] = { ...demo.keys[idx], key: newKey, key_b64: newB64 };
      const detail = demo.keyDetails[oldKey] ?? getDemoKeyDetail(oldKey);
      delete demo.keyDetails[oldKey];
      detail.key = newKey;
      detail.key_b64 = newB64;
      demo.keyDetails[newKey] = detail;
      demo.logCommand(connId, `RENAME ${oldKey} ${newKey}`);
      return structuredClone(detail);
    }
    if (isTauriRuntime()) return tauriInvoke<KeyDetail>('rename_key', { connId, db, keyB64, newKey });
    return httpJson<KeyDetail>(`/api/connections/${encodeURIComponent(connId)}/keys/rename`, {
      method: 'POST',
      body: JSON.stringify({ db, key_b64: keyB64, new_key: newKey }),
    });
  }

  async setKeyTtl(connId: string, db: number, keyB64: string, ttlSecs: number): Promise<void> {
    if (this.demoMode) {
      const conn = demo.connections.find((c) => c.id === connId);
      if (conn?.read_only) throw new Error('Blocked: connection is READ-ONLY');
      const summary = demo.keys.find((k) => k.key_b64 === keyB64);
      if (summary) {
        summary.ttl_secs = ttlSecs;
        if (demo.keyDetails[summary.key]) {
          demo.keyDetails[summary.key].ttl_secs = ttlSecs;
          demo.keyDetails[summary.key].pttl_ms = ttlSecs < 0 ? -1 : ttlSecs * 1000;
        }
        demo.logCommand(connId, ttlSecs < 0 ? `PERSIST ${summary.key}` : `EXPIRE ${summary.key} ${ttlSecs}`);
      }
      return;
    }
    if (isTauriRuntime()) return tauriInvoke<void>('set_key_ttl', { connId, db, keyB64, ttlSecs });
    return httpJson<void>(`/api/connections/${encodeURIComponent(connId)}/keys/ttl`, {
      method: 'POST',
      body: JSON.stringify({ db, key_b64: keyB64, ttl_secs: ttlSecs }),
    });
  }

  async deleteKey(connId: string, db: number, keyB64: string): Promise<void> {
    if (this.demoMode) {
      const conn = demo.connections.find((c) => c.id === connId);
      if (conn?.read_only) throw new Error('Blocked: connection is READ-ONLY');
      const found = demo.keys.find((k) => k.key_b64 === keyB64);
      demo.keys = demo.keys.filter((k) => k.key_b64 !== keyB64);
      if (found) {
        delete demo.keyDetails[found.key];
        demo.logCommand(connId, `DEL ${found.key}`);
      }
      return;
    }
    if (isTauriRuntime()) return tauriInvoke<void>('delete_key', { connId, db, keyB64 });
    return httpJson<void>(
      `/api/connections/${encodeURIComponent(connId)}/keys?db=${db}&key_b64=${encodeURIComponent(keyB64)}`,
      { method: 'DELETE' }
    );
  }

  async batchDeleteKeys(connId: string, req: BatchDeleteRequest): Promise<BatchDeleteResponse> {
    if (this.demoMode) {
      const conn = demo.connections.find((c) => c.id === connId);
      if (conn?.read_only) throw new Error('Blocked: connection is READ-ONLY');
      const set = new Set(req.keys_b64);
      const before = demo.keys.length;
      demo.keys = demo.keys.filter((k) => !set.has(k.key_b64));
      const deleted = before - demo.keys.length;
      demo.logCommand(connId, `DEL (${deleted} keys)`);
      return { deleted_count: deleted };
    }
    if (isTauriRuntime()) return tauriInvoke<BatchDeleteResponse>('batch_delete_keys', { connId, req });
    return httpJson<BatchDeleteResponse>(`/api/connections/${encodeURIComponent(connId)}/keys/batch-delete`, {
      method: 'POST',
      body: JSON.stringify(req),
    });
  }

  async exportKeys(connId: string, db: number, keysB64: string[]): Promise<string> {
    if (this.demoMode) {
      const items = keysB64
        .map((b) => demo.keys.find((k) => k.key_b64 === b))
        .filter((x): x is KeySummary => Boolean(x))
        .map((k) => demo.keyDetails[k.key] ?? getDemoKeyDetail(k.key));
      return JSON.stringify(items, null, 2);
    }
    if (isTauriRuntime()) return tauriInvoke<string>('export_keys', { connId, db, keysB64 });
    const data = await httpJson<unknown>(`/api/connections/${encodeURIComponent(connId)}/keys/export`, {
      method: 'POST',
      body: JSON.stringify({ db, keys_b64: keysB64 }),
    });
    return typeof data === 'string' ? data : JSON.stringify(data, null, 2);
  }

  async importBatchCommands(connId: string, db: number, commandsText: string): Promise<BatchImportResult> {
    if (this.demoMode) {
      const conn = demo.connections.find((c) => c.id === connId);
      if (conn?.read_only) throw new Error('Blocked: connection is READ-ONLY');
      const lines = commandsText
        .split('\n')
        .map((l) => l.trim())
        .filter((l) => l && !l.startsWith('#'));
      for (const line of lines) {
        demo.logCommand(connId, line);
      }
      return { executed: lines.length, errors: [] };
    }
    if (isTauriRuntime()) return tauriInvoke<BatchImportResult>('import_batch_commands', { connId, db, commandsText });
    return httpJson<BatchImportResult>(`/api/connections/${encodeURIComponent(connId)}/keys/import`, {
      method: 'POST',
      body: JSON.stringify({ db, commands_text: commandsText }),
    });
  }

  // Decoder Pipeline
  async decodePayload(req: DecodePayloadRequest): Promise<DecodeResponse> {
    if (this.demoMode) {
      return clientSideDecode(req);
    }
    try {
      if (isTauriRuntime()) {
        return await tauriInvoke<DecodeResponse>('decode_payload', { req });
      }
      return await httpJson<DecodeResponse>('/api/decode', {
        method: 'POST',
        body: JSON.stringify(req),
      });
    } catch {
      return clientSideDecode(req);
    }
  }

  // CLI & Command Catalog
  async executeCli(connId: string, db: number, commandLine: string): Promise<CliExecuteResponse> {
    if (this.demoMode) {
      const trimmed = commandLine.trim();
      const parts = trimmed.split(/\s+/);
      const cmd = (parts[0] ?? '').toUpperCase();
      const conn = demo.connections.find((c) => c.id === connId);
      const writeCmds = new Set(['SET', 'DEL', 'HSET', 'HDEL', 'LPUSH', 'RPUSH', 'SADD', 'ZADD', 'XADD', 'FLUSHDB', 'FLUSHALL', 'EXPIRE', 'RENAME']);
      if (conn?.read_only && writeCmds.has(cmd)) {
        demo.logCommand(connId, trimmed, false, 'Blocked by PROD READ-ONLY guard');
        return {
          command_name: cmd,
          output: `ERR command '${cmd}' blocked: connection '${conn.name}' is in READ-ONLY mode.`,
          duration_ms: 0.1,
          blocked_read_only: true,
          is_error: true,
        };
      }
      demo.logCommand(connId, trimmed, true, null);
      if (cmd === 'PING') {
        return { command_name: cmd, output: parts[1] ? `"${parts[1]}"` : 'PONG', duration_ms: 1.1, blocked_read_only: false, is_error: false };
      }
      if (cmd === 'SELECT' && parts[1]) {
        const newDb = Number(parts[1]);
        if (!Number.isNaN(newDb)) {
          return { command_name: cmd, output: 'OK', duration_ms: 0.8, blocked_read_only: false, new_db: newDb, is_error: false };
        }
      }
      if (cmd === 'DBSIZE') {
        return { command_name: cmd, output: `(integer) ${demo.keys.length}`, duration_ms: 0.9, blocked_read_only: false, is_error: false };
      }
      if (cmd === 'INFO') {
        return {
          command_name: cmd,
          output: `# Server\nredis_version:${DEMO_SERVER_STATUS.redis_version}\nrole:${DEMO_SERVER_STATUS.role}\nused_memory_human:${DEMO_SERVER_STATUS.used_memory_human}`,
          duration_ms: 1.6,
          blocked_read_only: false,
          is_error: false,
        };
      }
      return {
        command_name: cmd || 'COMMAND',
        output: `OK (demo sandbox executed: ${trimmed})`,
        duration_ms: 1.2,
        blocked_read_only: false,
        is_error: false,
      };
    }
    if (isTauriRuntime()) {
      return tauriInvoke<CliExecuteResponse>('execute_cli', {
        connId,
        req: { db, command_line: commandLine },
      });
    }
    return httpJson<CliExecuteResponse>(`/api/connections/${encodeURIComponent(connId)}/cli`, {
      method: 'POST',
      body: JSON.stringify({ db, command_line: commandLine }),
    });
  }

  async getCommandCatalog(): Promise<CommandCatalogItem[]> {
    if (this.demoMode) return FALLBACK_COMMAND_CATALOG;
    try {
      if (isTauriRuntime()) return await tauriInvoke<CommandCatalogItem[]>('get_command_catalog');
      return await httpJson<CommandCatalogItem[]>('/api/commands/catalog');
    } catch {
      return FALLBACK_COMMAND_CATALOG;
    }
  }

  // Diagnostics & Server Ops
  async getServerStatus(connId: string): Promise<ServerStatusResponse> {
    if (this.demoMode) return structuredClone(DEMO_SERVER_STATUS);
    if (isTauriRuntime()) return tauriInvoke<ServerStatusResponse>('get_server_status', { connId });
    return httpJson<ServerStatusResponse>(`/api/connections/${encodeURIComponent(connId)}/status/info`);
  }

  async getSlowLog(connId: string, count = 50): Promise<SlowLogEntry[]> {
    if (this.demoMode) return structuredClone(DEMO_SLOWLOG);
    if (isTauriRuntime()) return tauriInvoke<SlowLogEntry[]>('get_slow_log', { connId, count });
    return httpJson<SlowLogEntry[]>(`/api/connections/${encodeURIComponent(connId)}/slowlog?count=${count}`);
  }

  async analyzeMemory(connId: string, db: number, pattern = '*', maxKeys = 1000): Promise<MemoryAnalysisResponse> {
    if (this.demoMode) return structuredClone(DEMO_MEMORY);
    if (isTauriRuntime()) return tauriInvoke<MemoryAnalysisResponse>('analyze_memory', { connId, db, pattern, maxKeys });
    return httpJson<MemoryAnalysisResponse>(`/api/connections/${encodeURIComponent(connId)}/memory`, {
      method: 'POST',
      body: JSON.stringify({ db, pattern, max_keys: maxKeys }),
    });
  }

  async getHotKeys(connId: string, db: number, maxKeys = 500): Promise<HotKeyStat[]> {
    if (this.demoMode) return structuredClone(DEMO_HOTKEYS);
    if (isTauriRuntime()) return tauriInvoke<HotKeyStat[]>('get_hot_keys', { connId, db, maxKeys });
    return httpJson<HotKeyStat[]>(`/api/connections/${encodeURIComponent(connId)}/hotkeys?db=${db}&max_keys=${maxKeys}`);
  }

  async startMonitor(connId: string): Promise<void> {
    if (this.demoMode) {
      if (demo.monitorTimers.has(connId)) return;
      const timer = window.setInterval(() => {
        const samples = [
          '[0 10.42.9.14:51822] "HGETALL" "session:auth:u_88412"',
          '[0 10.42.9.22:44018] "ZSCORE" "session:auth:rate_limit" "ip:198.51.100.42"',
          '[0 10.42.12.7:39110] "XREAD" "COUNT" "10" "STREAMS" "session:auth:audit_log" "1739981299104-0"',
        ];
        demo.emit({
          event: 'monitor_line',
          conn_id: connId,
          timestamp: new Date().toISOString().slice(11, 23),
          line: samples[Math.floor(Math.random() * samples.length)],
        });
      }, 1400);
      demo.monitorTimers.set(connId, timer);
      return;
    }
    if (isTauriRuntime()) return tauriInvoke<void>('start_monitor', { connId });
    return httpJson<void>(`/api/connections/${encodeURIComponent(connId)}/monitor/start`, { method: 'POST' });
  }

  async stopMonitor(connId: string): Promise<void> {
    if (this.demoMode) {
      const t = demo.monitorTimers.get(connId);
      if (t !== undefined) {
        window.clearInterval(t);
        demo.monitorTimers.delete(connId);
      }
      return;
    }
    if (isTauriRuntime()) return tauriInvoke<void>('stop_monitor', { connId });
    return httpJson<void>(`/api/connections/${encodeURIComponent(connId)}/monitor/stop`, { method: 'POST' });
  }

  async subscribePubSub(connId: string, channels: string[], isPattern = false): Promise<void> {
    if (this.demoMode) {
      demo.logCommand(connId, `${isPattern ? 'PSUBSCRIBE' : 'SUBSCRIBE'} ${channels.join(' ')}`);
      return;
    }
    if (isTauriRuntime()) return tauriInvoke<void>('subscribe_pubsub', { connId, channels, isPattern });
    return httpJson<void>(`/api/connections/${encodeURIComponent(connId)}/pubsub/subscribe`, {
      method: 'POST',
      body: JSON.stringify({ channels, is_pattern: isPattern }),
    });
  }

  async unsubscribePubSub(connId: string, channels: string[]): Promise<void> {
    if (this.demoMode) {
      demo.logCommand(connId, `UNSUBSCRIBE ${channels.join(' ')}`);
      return;
    }
    if (isTauriRuntime()) return tauriInvoke<void>('unsubscribe_pubsub', { connId, channels });
    return httpJson<void>(`/api/connections/${encodeURIComponent(connId)}/pubsub/unsubscribe`, {
      method: 'POST',
      body: JSON.stringify({ channels }),
    });
  }

  async publishPubSub(connId: string, channel: string, message: string): Promise<number> {
    if (this.demoMode) {
      const conn = demo.connections.find((c) => c.id === connId);
      if (conn?.read_only) throw new Error('Blocked: PUBLISH disabled in READ-ONLY mode');
      demo.logCommand(connId, `PUBLISH ${channel} ...`);
      demo.emit({ event: 'pub_sub_message', conn_id: connId, channel, pattern: null, payload: message });
      return 1;
    }
    if (isTauriRuntime()) return tauriInvoke<number>('publish_pubsub', { connId, channel, message });
    const res = await httpJson<{ receivers?: number } | number>(
      `/api/connections/${encodeURIComponent(connId)}/pubsub/publish`,
      { method: 'POST', body: JSON.stringify({ channel, message }) }
    );
    return typeof res === 'number' ? res : res.receivers ?? 0;
  }

  async getCommandLog(): Promise<CommandLogEntry[]> {
    if (this.demoMode) return structuredClone(demo.commandLogs);
    if (isTauriRuntime()) return tauriInvoke<CommandLogEntry[]>('get_command_log');
    return httpJson<CommandLogEntry[]>('/api/command-log');
  }

  async clearCommandLog(): Promise<void> {
    if (this.demoMode) {
      demo.commandLogs = [];
      return;
    }
    if (isTauriRuntime()) return tauriInvoke<void>('clear_command_log');
    return httpJson<void>('/api/command-log', { method: 'DELETE' });
  }

  // Settings, Formatters, Protobuf Profiles
  async getSettings(): Promise<AppSettings> {
    if (this.demoMode) return { ...demo.settings };
    if (isTauriRuntime()) return tauriInvoke<AppSettings>('get_settings');
    return httpJson<AppSettings>('/api/settings');
  }

  async saveSettings(settings: AppSettings): Promise<AppSettings> {
    if (this.demoMode) {
      demo.settings = { ...settings };
      return { ...demo.settings };
    }
    if (isTauriRuntime()) return tauriInvoke<AppSettings>('save_settings', { settings });
    return httpJson<AppSettings>('/api/settings', { method: 'PUT', body: JSON.stringify(settings) });
  }

  async listCustomFormatters(): Promise<CustomFormatter[]> {
    if (this.demoMode) return structuredClone(demo.formatters);
    if (isTauriRuntime()) return tauriInvoke<CustomFormatter[]>('list_custom_formatters');
    return httpJson<CustomFormatter[]>('/api/formatters');
  }

  async saveCustomFormatter(formatter: CustomFormatter): Promise<CustomFormatter> {
    if (this.demoMode) {
      const idx = demo.formatters.findIndex((f) => f.id === formatter.id);
      if (idx >= 0) demo.formatters[idx] = { ...formatter };
      else demo.formatters.push({ ...formatter });
      return { ...formatter };
    }
    if (isTauriRuntime()) return tauriInvoke<CustomFormatter>('save_custom_formatter', { formatter });
    return httpJson<CustomFormatter>('/api/formatters', { method: 'POST', body: JSON.stringify(formatter) });
  }

  async deleteCustomFormatter(id: string): Promise<void> {
    if (this.demoMode) {
      demo.formatters = demo.formatters.filter((f) => f.id !== id);
      return;
    }
    if (isTauriRuntime()) return tauriInvoke<void>('delete_custom_formatter', { id });
    return httpJson<void>(`/api/formatters/${encodeURIComponent(id)}`, { method: 'DELETE' });
  }

  async listProtobufProfiles(): Promise<ProtobufProfile[]> {
    if (this.demoMode) return structuredClone(demo.profiles);
    if (isTauriRuntime()) return tauriInvoke<ProtobufProfile[]>('list_protobuf_profiles');
    return httpJson<ProtobufProfile[]>('/api/protobuf-profiles');
  }

  async saveProtobufProfile(profile: ProtobufProfile): Promise<ProtobufProfile> {
    if (this.demoMode) {
      const idx = demo.profiles.findIndex((p) => p.id === profile.id);
      if (idx >= 0) demo.profiles[idx] = { ...profile };
      else demo.profiles.push({ ...profile });
      return { ...profile };
    }
    if (isTauriRuntime()) return tauriInvoke<ProtobufProfile>('save_protobuf_profile', { profile });
    return httpJson<ProtobufProfile>('/api/protobuf-profiles', { method: 'POST', body: JSON.stringify(profile) });
  }

  async deleteProtobufProfile(id: string): Promise<void> {
    if (this.demoMode) {
      demo.profiles = demo.profiles.filter((p) => p.id !== id);
      return;
    }
    if (isTauriRuntime()) return tauriInvoke<void>('delete_protobuf_profile', { id });
    return httpJson<void>(`/api/protobuf-profiles/${encodeURIComponent(id)}`, { method: 'DELETE' });
  }

  // Event Stream subscription (WebSocket or Tauri Event)
  subscribeEvents(onEvent: (ev: StreamEvent) => void): () => void {
    demo.listeners.add(onEvent);

    if (this.demoMode) {
      return () => {
        demo.listeners.delete(onEvent);
      };
    }

    if (isTauriRuntime()) {
      let unlistenFn: (() => void) | null = null;
      let active = true;
      import('@tauri-apps/api/event')
        .then(({ listen }) => listen<StreamEvent>('stream_event', (e) => onEvent(e.payload)))
        .then((fn) => {
          if (active) unlistenFn = fn;
          else fn();
        })
        .catch(() => {
          // Ignore if event bridge unavailable
        });
      return () => {
        active = false;
        demo.listeners.delete(onEvent);
        if (unlistenFn) unlistenFn();
      };
    }

    let ws: WebSocket | null = null;
    let closed = false;
    let reconnectTimer: number | null = null;

    const connectWs = () => {
      if (closed || this.demoMode) return;
      const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
      const url = `${proto}//${window.location.host}/ws/events`;
      try {
        ws = new WebSocket(url);
        ws.onmessage = (msg) => {
          try {
            const parsed = JSON.parse(msg.data) as StreamEvent;
            onEvent(parsed);
          } catch {
            // ignore malformed event
          }
        };
        ws.onclose = () => {
          if (!closed && !this.demoMode) {
            reconnectTimer = window.setTimeout(connectWs, 3000);
          }
        };
        ws.onerror = () => {
          ws?.close();
        };
      } catch {
        // ignore ws errors
      }
    };

    connectWs();

    return () => {
      closed = true;
      demo.listeners.delete(onEvent);
      if (reconnectTimer !== null) window.clearTimeout(reconnectTimer);
      ws?.close();
    };
  }
}

export const api = new TransportClient();
