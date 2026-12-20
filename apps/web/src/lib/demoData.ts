import type {
  AppSettings,
  CommandLogEntry,
  ConnectionConfig,
  ConnectionGroup,
  ConnectionStatus,
  CustomFormatter,
  HotKeyStat,
  KeyDetail,
  KeySummary,
  MemoryAnalysisResponse,
  ProtobufProfile,
  ServerStatusResponse,
  SlowLogEntry,
} from '../types/api';
import { utf8ToB64 } from './spectral';

export const DEFAULT_APP_SETTINGS: AppSettings = {
  font_family: 'IBM Plex Sans',
  scan_count: 500,
  key_separator: ':',
  over_size_mb: 20,
  language: 'en',
  cli_max_history: 200,
};

export const DEMO_GROUPS: ConnectionGroup[] = [
  { id: 'grp-prod', name: 'Production' },
  { id: 'grp-stg', name: 'Staging & Local' },
];

export const DEMO_CONNECTIONS: ConnectionConfig[] = [
  {
    id: 'conn-prod-checkout',
    name: 'prod-checkout-cluster',
    group_id: 'grp-prod',
    host: '10.42.0.18',
    port: 6379,
    username: 'ops_ro',
    password: null,
    db: 0,
    mode: 'cluster',
    sentinel: null,
    ssh: {
      enabled: true,
      host: 'bastion.internal.net',
      port: 22,
      username: 'deploy',
      use_ssh_agent: true,
      timeout_secs: 15,
    },
    tls: {
      enabled: true,
      reject_unauthorized: true,
    },
    read_only: true,
    environment: 'prod',
    color_mark: '#FACC15',
    separator: ':',
    db_aliases: { 0: 'checkout-sessions', 1: 'rate-limits' },
    nat_map: {},
  },
  {
    id: 'conn-prod-sentinel',
    name: 'prod-sessions-sentinel',
    group_id: 'grp-prod',
    host: '10.42.1.90',
    port: 26379,
    username: 'sentinel_ro',
    password: null,
    db: 0,
    mode: 'sentinel',
    sentinel: { master_name: 'sessions-primary', node_password: null },
    ssh: null,
    tls: { enabled: true, reject_unauthorized: true },
    read_only: true,
    environment: 'prod',
    color_mark: '#FACC15',
    separator: ':',
    db_aliases: { 0: 'auth-tokens' },
    nat_map: {},
  },
  {
    id: 'conn-staging',
    name: 'staging-cache',
    group_id: 'grp-stg',
    host: '172.16.4.12',
    port: 6379,
    username: null,
    password: null,
    db: 2,
    mode: 'standalone',
    sentinel: null,
    ssh: null,
    tls: { enabled: true, reject_unauthorized: false },
    read_only: false,
    environment: 'staging',
    color_mark: '#FB923C',
    separator: ':',
    db_aliases: { 0: 'default', 2: 'cart-preview' },
    nat_map: {},
  },
  {
    id: 'conn-local',
    name: 'local-docker',
    group_id: 'grp-stg',
    host: '127.0.0.1',
    port: 6379,
    username: null,
    password: null,
    db: 0,
    mode: 'standalone',
    sentinel: null,
    ssh: null,
    tls: null,
    read_only: false,
    environment: 'local',
    color_mark: '#34D399',
    separator: ':',
    db_aliases: { 0: 'dev-main', 3: 'embeddings' },
    nat_map: {},
  },
];

export const DEMO_STATUSES: Record<string, ConnectionStatus> = {
  'conn-prod-checkout': {
    id: 'conn-prod-checkout',
    state: 'connected',
    active_db: 0,
    latency_ms: 1.8,
    redis_version: '7.4.2',
    used_memory_bytes: 68_934_221_824,
    max_memory_bytes: 137_438_953_472,
    total_keys: 48920,
    db_key_counts: { 0: 42180, 1: 6740 },
    ssh_local_port: 63790,
    error: null,
  },
  'conn-prod-sentinel': {
    id: 'conn-prod-sentinel',
    state: 'disconnected',
    active_db: 0,
    latency_ms: null,
    redis_version: null,
    used_memory_bytes: null,
    max_memory_bytes: null,
    total_keys: null,
    db_key_counts: {},
    ssh_local_port: null,
    error: null,
  },
  'conn-staging': {
    id: 'conn-staging',
    state: 'connected',
    active_db: 2,
    latency_ms: 14.2,
    redis_version: '7.4.1',
    used_memory_bytes: 2_147_483_648,
    max_memory_bytes: 8_589_934_592,
    total_keys: 1432,
    db_key_counts: { 0: 310, 2: 1122 },
    ssh_local_port: null,
    error: null,
  },
  'conn-local': {
    id: 'conn-local',
    state: 'connected',
    active_db: 0,
    latency_ms: 0.2,
    redis_version: '7.4.2',
    used_memory_bytes: 48_234_496,
    max_memory_bytes: 2_147_483_648,
    total_keys: 86,
    db_key_counts: { 0: 74, 3: 12 },
    ssh_local_port: null,
    error: null,
  },
};

const sessionJson = JSON.stringify(
  {
    user_id: 'u_88412',
    session_token: 'eyJhbGciOiJFZERTQSIsInR5cCI6IkpXVCJ9.prod_checkout',
    auth_tier: 'mfa_verified',
    issued_at: 1739981042,
    ip_address: '198.51.100.42',
    cart_items: 4,
    read_only_guard: true,
    scopes: ['checkout:read', 'profile:read'],
  },
  null,
  2
);

export const DEMO_KEYS: KeySummary[] = [
  { key: 'session:auth:u_88412', key_b64: utf8ToB64('session:auth:u_88412'), key_type: 'hash', ttl_secs: 862, size_bytes: 942 },
  { key: 'session:auth:u_88419:tok', key_b64: utf8ToB64('session:auth:u_88419:tok'), key_type: 'string', ttl_secs: 3544, size_bytes: 612 },
  { key: 'session:auth:audit_log', key_b64: utf8ToB64('session:auth:audit_log'), key_type: 'stream', ttl_secs: -1, size_bytes: 48200 },
  { key: 'session:auth:active_ips', key_b64: utf8ToB64('session:auth:active_ips'), key_type: 'set', ttl_secs: 7860, size_bytes: 1280 },
  { key: 'session:auth:rate_limit', key_b64: utf8ToB64('session:auth:rate_limit'), key_type: 'zset', ttl_secs: 48, size_bytes: 840 },
  { key: 'session:auth:u_88425:cfg', key_b64: utf8ToB64('session:auth:u_88425:cfg'), key_type: 'rejson', ttl_secs: 86340, size_bytes: 1520 },
  { key: 'queue:webhooks:pending', key_b64: utf8ToB64('queue:webhooks:pending'), key_type: 'list', ttl_secs: -1, size_bytes: 4210 },
  { key: 'metrics:latency:checkout_ms', key_b64: utf8ToB64('metrics:latency:checkout_ms'), key_type: 'timeseries', ttl_secs: -1, size_bytes: 3420 },
  { key: 'embeddings:sku:catalog_v2', key_b64: utf8ToB64('embeddings:sku:catalog_v2'), key_type: 'vector', ttl_secs: -1, size_bytes: 18432 },
  { key: 'session:auth:u_88430', key_b64: utf8ToB64('session:auth:u_88430'), key_type: 'hash', ttl_secs: 665, size_bytes: 780 },
];

export function getDemoKeyDetail(key: string): KeyDetail {
  const keyB64 = utf8ToB64(key);
  const summary = DEMO_KEYS.find((k) => k.key === key);
  const keyType = summary?.key_type ?? 'string';

  if (keyType === 'hash') {
    return {
      key,
      key_b64: keyB64,
      key_type: 'hash',
      ttl_secs: summary?.ttl_secs ?? 862,
      pttl_ms: (summary?.ttl_secs ?? 862) * 1000,
      encoding: 'listpack',
      memory_bytes: summary?.size_bytes ?? 942,
      refcount: 1,
      idle_time_secs: 12,
      value: {
        kind: 'hash',
        cursor: '0',
        total_len: 4,
        fields: [
          {
            field: 'profile_json',
            field_b64: utf8ToB64('profile_json'),
            value_b64: utf8ToB64(sessionJson),
            utf8_preview: sessionJson,
            is_binary: false,
            byte_len: sessionJson.length,
            ttl_secs: 862,
          },
          {
            field: 'refresh_token',
            field_b64: utf8ToB64('refresh_token'),
            value_b64: utf8ToB64('rt_live_98fa0218bb71c92a40e1'),
            utf8_preview: 'rt_live_98fa0218bb71c92a40e1',
            is_binary: false,
            byte_len: 28,
            ttl_secs: 86400,
          },
          {
            field: 'mfa_verified',
            field_b64: utf8ToB64('mfa_verified'),
            value_b64: utf8ToB64('true'),
            utf8_preview: 'true',
            is_binary: false,
            byte_len: 4,
            ttl_secs: null,
          },
          {
            field: 'device_fingerprint',
            field_b64: utf8ToB64('device_fingerprint'),
            value_b64: utf8ToB64('fp_darwin_arm64_e4bfbe06'),
            utf8_preview: 'fp_darwin_arm64_e4bfbe06',
            is_binary: false,
            byte_len: 24,
            ttl_secs: 3600,
          },
        ],
      },
    };
  }

  if (keyType === 'stream') {
    return {
      key,
      key_b64: keyB64,
      key_type: 'stream',
      ttl_secs: -1,
      pttl_ms: -1,
      encoding: 'stream',
      memory_bytes: 48200,
      refcount: 1,
      idle_time_secs: 2,
      value: {
        kind: 'stream',
        total_len: 3,
        last_generated_id: '1739981299104-0',
        entries: [
          {
            id: '1739981299104-0',
            fields: [
              ['actor', 'u_88412'],
              ['event', 'checkout.authorized'],
              ['region', 'ap-southeast-3'],
            ],
          },
          {
            id: '1739981280441-0',
            fields: [
              ['actor', 'u_88419'],
              ['event', 'mfa.challenge_passed'],
              ['region', 'ap-southeast-3'],
            ],
          },
          {
            id: '1739981241009-1',
            fields: [
              ['actor', 'u_88402'],
              ['event', 'token.rotated'],
              ['region', 'us-east-1'],
            ],
          },
        ],
        groups: [
          { name: 'audit-sink-cg', consumers: 4, pending: 2, last_delivered_id: '1739981280441-0' },
          { name: 'fraud-scorer-cg', consumers: 2, pending: 0, last_delivered_id: '1739981299104-0' },
        ],
      },
    };
  }

  if (keyType === 'list') {
    return {
      key,
      key_b64: keyB64,
      key_type: 'list',
      ttl_secs: -1,
      pttl_ms: -1,
      encoding: 'quicklist',
      memory_bytes: 4210,
      refcount: 1,
      idle_time_secs: 18,
      value: {
        kind: 'list',
        total_len: 3,
        start: 0,
        stop: 2,
        items: [
          {
            index: 0,
            value_b64: utf8ToB64('{"event":"payment.captured","order_id":"ord_9912"}'),
            utf8_preview: '{"event":"payment.captured","order_id":"ord_9912"}',
            is_binary: false,
            byte_len: 50,
          },
          {
            index: 1,
            value_b64: utf8ToB64('{"event":"inventory.reserved","order_id":"ord_9913"}'),
            utf8_preview: '{"event":"inventory.reserved","order_id":"ord_9913"}',
            is_binary: false,
            byte_len: 52,
          },
          {
            index: 2,
            value_b64: utf8ToB64('{"event":"receipt.queued","order_id":"ord_9914"}'),
            utf8_preview: '{"event":"receipt.queued","order_id":"ord_9914"}',
            is_binary: false,
            byte_len: 48,
          },
        ],
      },
    };
  }

  if (keyType === 'set') {
    return {
      key,
      key_b64: keyB64,
      key_type: 'set',
      ttl_secs: 7860,
      pttl_ms: 7860000,
      encoding: 'listpack',
      memory_bytes: 1280,
      refcount: 1,
      idle_time_secs: 40,
      value: {
        kind: 'set',
        cursor: '0',
        total_len: 4,
        members: [
          { value_b64: utf8ToB64('198.51.100.42'), utf8_preview: '198.51.100.42', is_binary: false, byte_len: 13 },
          { value_b64: utf8ToB64('203.0.113.19'), utf8_preview: '203.0.113.19', is_binary: false, byte_len: 12 },
          { value_b64: utf8ToB64('192.0.2.104'), utf8_preview: '192.0.2.104', is_binary: false, byte_len: 11 },
          { value_b64: utf8ToB64('198.51.100.88'), utf8_preview: '198.51.100.88', is_binary: false, byte_len: 13 },
        ],
      },
    };
  }

  if (keyType === 'zset') {
    return {
      key,
      key_b64: keyB64,
      key_type: 'zset',
      ttl_secs: 48,
      pttl_ms: 48000,
      encoding: 'listpack',
      memory_bytes: 840,
      refcount: 1,
      idle_time_secs: 4,
      value: {
        kind: 'zset',
        cursor: '0',
        total_len: 4,
        members: [
          { member: 'ip:198.51.100.42', member_b64: utf8ToB64('ip:198.51.100.42'), score: 1739981201, is_binary: false },
          { member: 'ip:203.0.113.19', member_b64: utf8ToB64('ip:203.0.113.19'), score: 1739981244, is_binary: false },
          { member: 'ip:192.0.2.104', member_b64: utf8ToB64('ip:192.0.2.104'), score: 1739981289, is_binary: false },
          { member: 'ip:198.51.100.88', member_b64: utf8ToB64('ip:198.51.100.88'), score: 1739981295, is_binary: false },
        ],
      },
    };
  }

  if (keyType === 'rejson') {
    const jsonText = JSON.stringify(
      {
        feature_flags: {
          checkout_v3: true,
          rust_decoder_pipeline: true,
          max_scan_batch: 1000,
        },
        canary_percent: 25,
        updated_by: 'platform-release-bot',
      },
      null,
      2
    );
    return {
      key,
      key_b64: keyB64,
      key_type: 'rejson',
      ttl_secs: 86340,
      pttl_ms: 86340000,
      encoding: 'ReJSON-RL',
      memory_bytes: 1520,
      refcount: 1,
      idle_time_secs: 91,
      value: { kind: 'rejson', json_text: jsonText, byte_len: jsonText.length },
    };
  }

  if (keyType === 'timeseries') {
    const base = Date.now() - 600_000;
    const vals = [1.4, 1.8, 1.6, 2.2, 1.9, 1.5, 2.8, 2.1, 1.7, 1.4, 1.6, 1.8];
    return {
      key,
      key_b64: keyB64,
      key_type: 'timeseries',
      ttl_secs: -1,
      pttl_ms: -1,
      encoding: 'TSDB-TYPE',
      memory_bytes: 3420,
      refcount: 1,
      idle_time_secs: 1,
      value: {
        kind: 'timeseries',
        info: {
          totalSamples: 14400,
          retentionTime: 86400000,
          chunkSize: 4096,
          duplicatePolicy: 'last',
          labels: { service: 'checkout', env: 'prod' },
        },
        samples: vals.map((v, i) => ({ timestamp: base + i * 50_000, value: v })),
      },
    };
  }

  if (keyType === 'vector') {
    return {
      key,
      key_b64: keyB64,
      key_type: 'vector',
      ttl_secs: -1,
      pttl_ms: -1,
      encoding: 'vset',
      memory_bytes: 18432,
      refcount: 1,
      idle_time_secs: 240,
      value: {
        kind: 'vector',
        info: { dimensions: 384, metric: 'cosine', quant: 'int8', elements: 2 },
        items: [
          { element: 'sku:9940', score: 0.9841, attributes: { category: 'hardware' } },
          { element: 'sku:9948', score: 0.9125, attributes: { category: 'optics' } },
        ],
      },
    };
  }

  return {
    key,
    key_b64: keyB64,
    key_type: 'string',
    ttl_secs: summary?.ttl_secs ?? 3544,
    pttl_ms: (summary?.ttl_secs ?? 3544) * 1000,
    encoding: 'embstr',
    memory_bytes: sessionJson.length,
    refcount: 1,
    idle_time_secs: 5,
    value: {
      kind: 'string',
      raw_b64: utf8ToB64(sessionJson),
      utf8_preview: sessionJson,
      is_binary: false,
      byte_len: sessionJson.length,
      detected_decoder: 'json',
    },
  };
}

export const DEMO_SERVER_STATUS: ServerStatusResponse = {
  role: 'master',
  redis_version: '7.4.2',
  uptime_secs: 1_842_910,
  connected_clients: 184,
  ops_per_sec: 42_810,
  used_memory_bytes: 68_934_221_824,
  used_memory_human: '64.20G',
  max_memory_bytes: 137_438_953_472,
  keyspace: [
    { db: 0, alias: 'checkout-sessions', keys: 42180, expires: 39400, avg_ttl_ms: 1_420_000 },
    { db: 1, alias: 'rate-limits', keys: 6740, expires: 6740, avg_ttl_ms: 42_000 },
  ],
  sections: {
    Server: {
      redis_version: '7.4.2',
      redis_mode: 'cluster',
      os: 'Linux 6.8.0-45-generic x86_64',
      tcp_port: '6379',
      uptime_in_days: '21',
    },
    Memory: {
      used_memory_human: '64.20G',
      used_memory_rss_human: '67.14G',
      mem_fragmentation_ratio: '1.05',
      maxmemory_policy: 'allkeys-lru',
    },
    Stats: {
      total_commands_processed: '8492014421',
      instantaneous_ops_per_sec: '42810',
      keyspace_hits: '8120441002',
      keyspace_misses: '31044012',
    },
    Replication: {
      role: 'master',
      connected_slaves: '2',
    },
  },
};

export const DEMO_SLOWLOG: SlowLogEntry[] = [
  {
    id: 418,
    timestamp_secs: Math.floor(Date.now() / 1000) - 42,
    duration_us: 18420,
    command: 'HGETALL session:auth:legacy_bulk_export',
    client_addr: '10.42.9.14:51822',
    client_name: 'checkout-worker-04',
  },
  {
    id: 417,
    timestamp_secs: Math.floor(Date.now() / 1000) - 190,
    duration_us: 12190,
    command: 'ZRANGEBYSCORE session:auth:rate_limit 0 1739981200',
    client_addr: '10.42.9.22:44018',
    client_name: 'api-gateway-11',
  },
  {
    id: 416,
    timestamp_secs: Math.floor(Date.now() / 1000) - 620,
    duration_us: 10440,
    command: 'XRANGE session:auth:audit_log - + COUNT 5000',
    client_addr: '10.42.12.7:39110',
    client_name: 'audit-exporter',
  },
];

export const DEMO_MEMORY: MemoryAnalysisResponse = {
  scanned_keys: 1240,
  total_bytes: 184_220_912,
  folders: [
    { prefix: 'session:auth', key_count: 842, total_bytes: 112_400_120 },
    { prefix: 'queue:webhooks', key_count: 214, total_bytes: 41_820_400 },
    { prefix: 'embeddings:sku', key_count: 68, total_bytes: 19_410_240 },
    { prefix: 'metrics:latency', key_count: 116, total_bytes: 10_590_152 },
  ],
  top_keys: [
    { key: 'session:auth:audit_log', key_type: 'stream', bytes: 24_820_100, ttl_secs: -1 },
    { key: 'embeddings:sku:catalog_v2', key_type: 'vector', bytes: 18_432_000, ttl_secs: -1 },
    { key: 'queue:webhooks:pending', key_type: 'list', bytes: 9_410_200, ttl_secs: -1 },
    { key: 'session:auth:u_88425:cfg', key_type: 'rejson', bytes: 1_520_400, ttl_secs: 86340 },
    { key: 'session:auth:u_88412', key_type: 'hash', bytes: 942, ttl_secs: 862 },
  ],
};

export const DEMO_HOTKEYS: HotKeyStat[] = [
  { key: 'session:auth:rate_limit', key_type: 'zset', lfu_freq: 248, idle_secs: 0, bytes: 840 },
  { key: 'session:auth:u_88412', key_type: 'hash', lfu_freq: 192, idle_secs: 1, bytes: 942 },
  { key: 'queue:webhooks:pending', key_type: 'list', lfu_freq: 144, idle_secs: 2, bytes: 4210 },
  { key: 'metrics:latency:checkout_ms', key_type: 'timeseries', lfu_freq: 118, idle_secs: 1, bytes: 3420 },
  { key: 'session:auth:u_88425:cfg', key_type: 'rejson', lfu_freq: 64, idle_secs: 14, bytes: 1520 },
];

export const DEMO_COMMAND_LOGS: CommandLogEntry[] = [
  {
    id: 'log-1',
    timestamp_ms: Date.now() - 8200,
    conn_id: 'conn-prod-checkout',
    conn_name: 'prod-checkout-cluster',
    command: 'SCAN 0 MATCH session:auth:* COUNT 500',
    duration_ms: 1.8,
    ok: true,
    error: null,
  },
  {
    id: 'log-2',
    timestamp_ms: Date.now() - 4100,
    conn_id: 'conn-prod-checkout',
    conn_name: 'prod-checkout-cluster',
    command: 'HGETALL session:auth:u_88412',
    duration_ms: 1.4,
    ok: true,
    error: null,
  },
];

export const DEMO_CUSTOM_FORMATTERS: CustomFormatter[] = [
  {
    id: 'fmt-jq',
    name: 'jq compact validator',
    command: 'jq',
    args: ['-S', '.'],
  },
];

export const DEMO_PROTOBUF_PROFILES: ProtobufProfile[] = [
  {
    id: 'pb-checkout',
    name: 'checkout_events_v2',
    proto_paths: ['/opt/protos/checkout.proto'],
    message_types: ['checkout.v2.SessionPayload', 'checkout.v2.WebhookEvent'],
  },
];
