use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnvironmentKind {
    Prod,
    Staging,
    Local,
    Custom,
}

impl Default for EnvironmentKind {
    fn default() -> Self {
        Self::Local
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionMode {
    Standalone,
    Cluster,
    Sentinel,
}

impl Default for ConnectionMode {
    fn default() -> Self {
        Self::Standalone
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SentinelConfig {
    pub master_name: String,
    pub node_password: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshConfig {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: Option<String>,
    pub private_key_path: Option<String>,
    pub passphrase: Option<String>,
    pub use_ssh_agent: bool,
    pub timeout_secs: u64,
}

impl Default for SshConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            host: String::new(),
            port: 22,
            username: String::new(),
            password: None,
            private_key_path: None,
            passphrase: None,
            use_ssh_agent: false,
            timeout_secs: 15,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TlsConfig {
    pub enabled: bool,
    pub ca_cert_path: Option<String>,
    pub client_cert_path: Option<String>,
    pub client_key_path: Option<String>,
    pub reject_unauthorized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionGroup {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionConfig {
    pub id: String,
    pub name: String,
    pub group_id: Option<String>,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
    pub db: u16,
    pub mode: ConnectionMode,
    pub sentinel: Option<SentinelConfig>,
    pub ssh: Option<SshConfig>,
    pub tls: Option<TlsConfig>,
    pub read_only: bool,
    pub environment: EnvironmentKind,
    pub color_mark: Option<String>,
    pub separator: String,
    #[serde(default)]
    pub db_aliases: HashMap<u16, String>,
    #[serde(default)]
    pub nat_map: HashMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Connected,
    Scanning,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionStatus {
    pub id: String,
    pub state: ConnectionState,
    pub active_db: u16,
    pub latency_ms: Option<f64>,
    pub redis_version: Option<String>,
    pub used_memory_bytes: Option<u64>,
    pub max_memory_bytes: Option<u64>,
    pub total_keys: Option<u64>,
    pub db_key_counts: HashMap<u16, u64>,
    pub ssh_local_port: Option<u16>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestConnectionResult {
    pub ok: bool,
    pub latency_ms: Option<f64>,
    pub redis_version: Option<String>,
    pub mode_detected: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RedisKeyType {
    String,
    Hash,
    List,
    Set,
    Zset,
    Stream,
    Rejson,
    Timeseries,
    Vector,
    Array,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeySummary {
    pub key: String,
    pub key_b64: String,
    pub key_type: RedisKeyType,
    pub ttl_secs: i64,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanKeysRequest {
    pub db: u16,
    pub pattern: String,
    pub cursor: String,
    pub count: usize,
    pub load_all: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanKeysResponse {
    pub next_cursor: String,
    pub finished: bool,
    pub total_db_keys: u64,
    pub keys: Vec<KeySummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyDetail {
    pub key: String,
    pub key_b64: String,
    pub key_type: RedisKeyType,
    pub ttl_secs: i64,
    pub pttl_ms: i64,
    pub encoding: Option<String>,
    pub memory_bytes: Option<u64>,
    pub refcount: Option<u64>,
    pub idle_time_secs: Option<u64>,
    pub value: KeyValuePayload,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawValueItem {
    pub value_b64: String,
    pub utf8_preview: String,
    pub is_binary: bool,
    pub byte_len: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HashFieldItem {
    pub field: String,
    pub field_b64: String,
    pub value_b64: String,
    pub utf8_preview: String,
    pub is_binary: bool,
    pub byte_len: usize,
    pub ttl_secs: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListItem {
    pub index: i64,
    pub value_b64: String,
    pub utf8_preview: String,
    pub is_binary: bool,
    pub byte_len: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZSetMember {
    pub member: String,
    pub member_b64: String,
    pub score: f64,
    pub is_binary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamEntry {
    pub id: String,
    pub fields: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamGroupInfo {
    pub name: String,
    pub consumers: u64,
    pub pending: u64,
    pub last_delivered_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeSeriesSample {
    pub timestamp: i64,
    pub value: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum KeyValuePayload {
    String {
        raw_b64: String,
        utf8_preview: String,
        is_binary: bool,
        byte_len: usize,
        detected_decoder: DecoderKind,
    },
    Hash {
        cursor: String,
        total_len: u64,
        fields: Vec<HashFieldItem>,
    },
    List {
        total_len: u64,
        start: i64,
        stop: i64,
        items: Vec<ListItem>,
    },
    Set {
        cursor: String,
        total_len: u64,
        members: Vec<RawValueItem>,
    },
    Zset {
        cursor: String,
        total_len: u64,
        members: Vec<ZSetMember>,
    },
    Stream {
        total_len: u64,
        last_generated_id: Option<String>,
        entries: Vec<StreamEntry>,
        groups: Vec<StreamGroupInfo>,
    },
    Rejson {
        json_text: String,
        byte_len: usize,
    },
    Timeseries {
        info: serde_json::Value,
        samples: Vec<TimeSeriesSample>,
    },
    Vector {
        info: serde_json::Value,
        items: Vec<serde_json::Value>,
    },
    Array {
        total_len: u64,
        items: Vec<RawValueItem>,
    },
    Empty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecoderKind {
    Auto,
    Text,
    Json,
    Hex,
    Binary,
    Gzip,
    Deflate,
    DeflateRaw,
    Brotli,
    Msgpack,
    Protobuf,
    PhpSerialize,
    JavaSerialize,
    Pickle,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecodeRequest {
    pub raw_b64: String,
    pub decoder: DecoderKind,
    pub protobuf_profile_id: Option<String>,
    pub protobuf_message_type: Option<String>,
    pub custom_formatter_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecodeStep {
    pub label: String,
    pub meta: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecodeResponse {
    pub steps: Vec<DecodeStep>,
    pub output_text: String,
    pub output_format: String,
    pub detected_kind: DecoderKind,
    pub byte_len: usize,
    pub oversize: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateKeyRequest {
    pub db: u16,
    pub key: String,
    pub key_type: RedisKeyType,
    pub ttl_secs: Option<i64>,
    pub value: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateKeyRequest {
    pub db: u16,
    pub key_b64: String,
    pub action: String,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchDeleteRequest {
    pub db: u16,
    pub keys_b64: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchDeleteResponse {
    pub deleted_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CliExecuteRequest {
    pub db: u16,
    pub command_line: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CliExecuteResponse {
    pub command_name: String,
    pub output: String,
    pub duration_ms: f64,
    pub blocked_read_only: bool,
    pub new_db: Option<u16>,
    pub is_error: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandCatalogItem {
    pub name: String,
    pub signatures: Vec<String>,
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbKeyspace {
    pub db: u16,
    pub alias: Option<String>,
    pub keys: u64,
    pub expires: u64,
    pub avg_ttl_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerStatusResponse {
    pub sections: HashMap<String, HashMap<String, String>>,
    pub keyspace: Vec<DbKeyspace>,
    pub role: String,
    pub redis_version: String,
    pub uptime_secs: u64,
    pub connected_clients: u64,
    pub ops_per_sec: u64,
    pub used_memory_bytes: u64,
    pub used_memory_human: String,
    pub max_memory_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlowLogEntry {
    pub id: i64,
    pub timestamp_secs: i64,
    pub duration_us: i64,
    pub command: String,
    pub client_addr: String,
    pub client_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryFolderStat {
    pub prefix: String,
    pub key_count: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryKeyStat {
    pub key: String,
    pub key_type: RedisKeyType,
    pub bytes: u64,
    pub ttl_secs: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryAnalysisResponse {
    pub scanned_keys: u64,
    pub total_bytes: u64,
    pub folders: Vec<MemoryFolderStat>,
    pub top_keys: Vec<MemoryKeyStat>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotKeyStat {
    pub key: String,
    pub key_type: RedisKeyType,
    pub lfu_freq: Option<u64>,
    pub idle_secs: Option<u64>,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandLogEntry {
    pub id: String,
    pub timestamp_ms: i64,
    pub conn_id: String,
    pub conn_name: String,
    pub command: String,
    pub duration_ms: f64,
    pub ok: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomFormatter {
    pub id: String,
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProtobufProfile {
    pub id: String,
    pub name: String,
    pub proto_paths: Vec<String>,
    pub message_types: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub font_family: String,
    pub scan_count: usize,
    pub key_separator: String,
    pub over_size_mb: usize,
    pub language: String,
    pub cli_max_history: usize,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            font_family: "IBM Plex Sans".to_string(),
            scan_count: 500,
            key_separator: ":".to_string(),
            over_size_mb: 20,
            language: "en".to_string(),
            cli_max_history: 200,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum StreamEvent {
    CommandLog { entry: CommandLogEntry },
    MonitorLine { conn_id: String, timestamp: String, line: String },
    PubSubMessage { conn_id: String, channel: String, pattern: Option<String>, payload: String },
}
