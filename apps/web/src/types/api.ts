export type EnvironmentKind = 'prod' | 'staging' | 'local' | 'custom';
export type ConnectionMode = 'standalone' | 'cluster' | 'sentinel';
export type ConnectionState = 'disconnected' | 'connecting' | 'connected' | 'scanning' | 'error';

export type RedisKeyType =
  | 'string'
  | 'hash'
  | 'list'
  | 'set'
  | 'zset'
  | 'stream'
  | 'rejson'
  | 'timeseries'
  | 'vector'
  | 'array'
  | 'unknown';

export type DecoderKind =
  | 'auto'
  | 'text'
  | 'json'
  | 'hex'
  | 'binary'
  | 'gzip'
  | 'deflate'
  | 'deflate_raw'
  | 'brotli'
  | 'msgpack'
  | 'protobuf'
  | 'php_serialize'
  | 'java_serialize'
  | 'pickle'
  | 'custom';

export interface SentinelConfig {
  master_name: string;
  node_password?: string | null;
}

export interface SshConfig {
  enabled: boolean;
  host: string;
  port: number;
  username: string;
  password?: string | null;
  private_key_path?: string | null;
  passphrase?: string | null;
  use_ssh_agent: boolean;
  timeout_secs: number;
}

export interface TlsConfig {
  enabled: boolean;
  ca_cert_path?: string | null;
  client_cert_path?: string | null;
  client_key_path?: string | null;
  reject_unauthorized: boolean;
}

export interface ConnectionGroup {
  id: string;
  name: string;
}

export interface ConnectionConfig {
  id: string;
  name: string;
  group_id?: string | null;
  host: string;
  port: number;
  username?: string | null;
  password?: string | null;
  db: number;
  mode: ConnectionMode;
  sentinel?: SentinelConfig | null;
  ssh?: SshConfig | null;
  tls?: TlsConfig | null;
  read_only: boolean;
  environment: EnvironmentKind;
  color_mark?: string | null;
  separator: string;
  db_aliases: Record<number, string>;
  nat_map: Record<string, string>;
}

export interface ConnectionStatus {
  id: string;
  state: ConnectionState;
  active_db: number;
  latency_ms?: number | null;
  redis_version?: string | null;
  used_memory_bytes?: number | null;
  max_memory_bytes?: number | null;
  total_keys?: number | null;
  db_key_counts: Record<number, number>;
  ssh_local_port?: number | null;
  error?: string | null;
}

export interface TestConnectionResult {
  ok: boolean;
  latency_ms?: number | null;
  redis_version?: string | null;
  mode_detected?: string | null;
  message: string;
}

export interface KeySummary {
  key: string;
  key_b64: string;
  key_type: RedisKeyType;
  ttl_secs: number;
  size_bytes?: number | null;
}

export interface ScanKeysRequest {
  db: number;
  pattern: string;
  cursor: string;
  count: number;
  load_all: boolean;
}

export interface ScanKeysResponse {
  next_cursor: string;
  finished: boolean;
  total_db_keys: number;
  keys: KeySummary[];
}

export interface RawValueItem {
  value_b64: string;
  utf8_preview: string;
  is_binary: boolean;
  byte_len: number;
}

export interface HashFieldItem {
  field: string;
  field_b64: string;
  value_b64: string;
  utf8_preview: string;
  is_binary: boolean;
  byte_len: number;
  ttl_secs?: number | null;
}

export interface ListItem {
  index: number;
  value_b64: string;
  utf8_preview: string;
  is_binary: boolean;
  byte_len: number;
}

export interface ZSetMember {
  member: string;
  member_b64: string;
  score: number;
  is_binary: boolean;
}

export interface StreamEntry {
  id: string;
  fields: [string, string][];
}

export interface StreamGroupInfo {
  name: string;
  consumers: number;
  pending: number;
  last_delivered_id: string;
}

export interface TimeSeriesSample {
  timestamp: number;
  value: number;
}

export type KeyValuePayload =
  | {
      kind: 'string';
      raw_b64: string;
      utf8_preview: string;
      is_binary: boolean;
      byte_len: number;
      detected_decoder: DecoderKind;
    }
  | { kind: 'hash'; cursor: string; total_len: number; fields: HashFieldItem[] }
  | { kind: 'list'; total_len: number; start: number; stop: number; items: ListItem[] }
  | { kind: 'set'; cursor: string; total_len: number; members: RawValueItem[] }
  | { kind: 'zset'; cursor: string; total_len: number; members: ZSetMember[] }
  | {
      kind: 'stream';
      total_len: number;
      last_generated_id?: string | null;
      entries: StreamEntry[];
      groups: StreamGroupInfo[];
    }
  | { kind: 'rejson'; json_text: string; byte_len: number }
  | { kind: 'timeseries'; info: unknown; samples: TimeSeriesSample[] }
  | { kind: 'vector'; info: unknown; items: unknown[] }
  | { kind: 'array'; total_len: number; items: RawValueItem[] }
  | { kind: 'empty' };

export interface KeyDetail {
  key: string;
  key_b64: string;
  key_type: RedisKeyType;
  ttl_secs: number;
  pttl_ms: number;
  encoding?: string | null;
  memory_bytes?: number | null;
  refcount?: number | null;
  idle_time_secs?: number | null;
  value: KeyValuePayload;
}

export interface DecodeStep {
  label: string;
  meta: string;
  active: boolean;
}

export interface DecodeResponse {
  steps: DecodeStep[];
  output_text: string;
  output_format: string;
  detected_kind: DecoderKind;
  byte_len: number;
  oversize: boolean;
  error?: string | null;
}

export interface CliExecuteResponse {
  command_name: string;
  output: string;
  duration_ms: number;
  blocked_read_only: boolean;
  new_db?: number | null;
  is_error: boolean;
}

export interface CommandCatalogItem {
  name: string;
  signatures: string[];
  category: string;
}

export interface DbKeyspace {
  db: number;
  alias?: string | null;
  keys: number;
  expires: number;
  avg_ttl_ms: number;
}

export interface ServerStatusResponse {
  sections: Record<string, Record<string, string>>;
  keyspace: DbKeyspace[];
  role: string;
  redis_version: string;
  uptime_secs: number;
  connected_clients: number;
  ops_per_sec: number;
  used_memory_bytes: number;
  used_memory_human: string;
  max_memory_bytes: number;
}

export interface SlowLogEntry {
  id: number;
  timestamp_secs: number;
  duration_us: number;
  command: string;
  client_addr: string;
  client_name: string;
}

export interface MemoryFolderStat {
  prefix: string;
  key_count: number;
  total_bytes: number;
}

export interface MemoryKeyStat {
  key: string;
  key_type: RedisKeyType;
  bytes: number;
  ttl_secs: number;
}

export interface MemoryAnalysisResponse {
  scanned_keys: number;
  total_bytes: number;
  folders: MemoryFolderStat[];
  top_keys: MemoryKeyStat[];
}

export interface HotKeyStat {
  key: string;
  key_type: RedisKeyType;
  lfu_freq?: number | null;
  idle_secs?: number | null;
  bytes: number;
}

export interface CommandLogEntry {
  id: string;
  timestamp_ms: number;
  conn_id: string;
  conn_name: string;
  command: string;
  duration_ms: number;
  ok: boolean;
  error?: string | null;
}

export interface CustomFormatter {
  id: string;
  name: string;
  command: string;
  args: string[];
}

export interface ProtobufProfile {
  id: string;
  name: string;
  proto_paths: string[];
  message_types: string[];
}

export interface AppSettings {
  font_family: string;
  scan_count: number;
  key_separator: string;
  over_size_mb: number;
  language: string;
  cli_max_history: number;
}

export type StreamEvent =
  | { event: 'command_log'; entry: CommandLogEntry }
  | { event: 'monitor_line'; conn_id: string; timestamp: string; line: string }
  | {
      event: 'pub_sub_message';
      conn_id: string;
      channel: string;
      pattern?: string | null;
      payload: string;
    };

export interface CreateKeyRequest {
  db: number;
  key: string;
  key_type: RedisKeyType;
  ttl_secs?: number | null;
  value: unknown;
}

export interface UpdateKeyRequest {
  db: number;
  key_b64: string;
  action: string;
  payload: Record<string, unknown>;
}

export interface BatchDeleteRequest {
  db: number;
  keys_b64: string[];
}

export interface BatchDeleteResponse {
  deleted_count: number;
}
