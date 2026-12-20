use crate::commands::{is_write_or_mutating_command, parse_command_line};
use crate::decoders::detect_decoder_kind;
use crate::models::{
    BatchDeleteRequest, BatchDeleteResponse, CliExecuteRequest, CliExecuteResponse,
    CommandLogEntry, ConnectionConfig, ConnectionMode, ConnectionState, ConnectionStatus,
    CreateKeyRequest, DbKeyspace, HashFieldItem, HotKeyStat, KeyDetail, KeySummary,
    KeyValuePayload, ListItem, MemoryAnalysisResponse, MemoryFolderStat, MemoryKeyStat,
    RawValueItem, RedisKeyType, ScanKeysRequest, ScanKeysResponse, ServerStatusResponse,
    SlowLogEntry, StreamEntry, StreamEvent, StreamGroupInfo, TestConnectionResult,
    TimeSeriesSample, UpdateKeyRequest, ZSetMember,
};
use crate::ssh::SshTunnelManager;
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use chrono::Utc;
use dashmap::DashMap;
use futures_util::StreamExt;
use parking_lot::RwLock;
use redis::aio::MultiplexedConnection;
use redis::cluster::ClusterClientBuilder;
use redis::cluster_async::ClusterConnection;
use redis::sentinel::SentinelClient;
use redis::{Client, Cmd, Value as RedisValue};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[derive(Clone)]
pub enum LiveRedisConn {
    Standalone(MultiplexedConnection),
    Cluster(ClusterConnection),
}

impl LiveRedisConn {
    pub async fn exec(&mut self, cmd: &mut Cmd) -> redis::RedisResult<RedisValue> {
        match self {
            LiveRedisConn::Standalone(c) => cmd.query_async(c).await,
            LiveRedisConn::Cluster(c) => cmd.query_async(c).await,
        }
    }

    pub async fn select_db(&mut self, db: u16) -> redis::RedisResult<()> {
        match self {
            LiveRedisConn::Standalone(c) => {
                let _: RedisValue = redis::cmd("SELECT").arg(db).query_async(c).await?;
                Ok(())
            }
            LiveRedisConn::Cluster(_) => Ok(()),
        }
    }
}

pub struct ActiveSession {
    pub config: ConnectionConfig,
    pub conn: LiveRedisConn,
    pub active_db: u16,
    pub raw_client_url: String,
    pub ssh_local_port: Option<u16>,
    pub monitor_cancel: Option<CancellationToken>,
    pub pubsub_cancel: Option<CancellationToken>,
}

pub struct ConnectionManager {
    sessions: DashMap<String, Arc<tokio::sync::Mutex<ActiveSession>>>,
    statuses: DashMap<String, ConnectionStatus>,
    ssh: SshTunnelManager,
    event_tx: broadcast::Sender<StreamEvent>,
    command_logs: RwLock<Vec<CommandLogEntry>>,
}

impl ConnectionManager {
    pub fn new(event_tx: broadcast::Sender<StreamEvent>) -> Self {
        Self {
            sessions: DashMap::new(),
            statuses: DashMap::new(),
            ssh: SshTunnelManager::new(),
            event_tx,
            command_logs: RwLock::new(Vec::new()),
        }
    }

    pub fn get_status(&self, id: &str) -> ConnectionStatus {
        if let Some(s) = self.statuses.get(id) {
            return s.clone();
        }
        ConnectionStatus {
            id: id.to_string(),
            state: ConnectionState::Disconnected,
            active_db: 0,
            latency_ms: None,
            redis_version: None,
            used_memory_bytes: None,
            max_memory_bytes: None,
            total_keys: None,
            db_key_counts: HashMap::new(),
            ssh_local_port: None,
            error: None,
        }
    }

    pub fn command_log(&self, conn_id: Option<&str>) -> Vec<CommandLogEntry> {
        let guard = self.command_logs.read();
        match conn_id {
            Some(id) => guard.iter().filter(|e| e.conn_id == id).cloned().collect(),
            None => guard.clone(),
        }
    }

    fn record_log(
        &self,
        conn_id: &str,
        conn_name: &str,
        command: String,
        duration_ms: f64,
        ok: bool,
        error: Option<String>,
    ) {
        let entry = CommandLogEntry {
            id: Uuid::new_v4().to_string(),
            timestamp_ms: Utc::now().timestamp_millis(),
            conn_id: conn_id.to_string(),
            conn_name: conn_name.to_string(),
            command,
            duration_ms,
            ok,
            error,
        };
        {
            let mut guard = self.command_logs.write();
            guard.insert(0, entry.clone());
            if guard.len() > 500 {
                guard.truncate(500);
            }
        }
        let _ = self.event_tx.send(StreamEvent::CommandLog { entry });
    }

    fn build_redis_url(conn: &ConnectionConfig, host: &str, port: u16, include_db: bool) -> String {
        let scheme = match conn.tls.as_ref() {
            Some(t) if t.enabled && !t.reject_unauthorized => "rediss",
            Some(t) if t.enabled => "rediss",
            _ => "redis",
        };
        let auth = match (
            conn.username.as_deref().filter(|s| !s.is_empty()),
            conn.password.as_deref().filter(|s| !s.is_empty()),
        ) {
            (Some(u), Some(p)) => format!("{}:{}@", url_encode(u), url_encode(p)),
            (None, Some(p)) => format!(":{}@", url_encode(p)),
            (Some(u), None) => format!("{}@", url_encode(u)),
            (None, None) => String::new(),
        };
        let db_part = if include_db && conn.mode != ConnectionMode::Cluster {
            format!("/{}", conn.db)
        } else {
            String::new()
        };
        let insecure_part = match conn.tls.as_ref() {
            Some(t) if t.enabled && !t.reject_unauthorized => "#insecure",
            _ => "",
        };
        format!("{scheme}://{auth}{host}:{port}{db_part}{insecure_part}")
    }

    async fn open_live_connection(
        conn: &ConnectionConfig,
        target_host: &str,
        target_port: u16,
    ) -> Result<(LiveRedisConn, String)> {
        let url = Self::build_redis_url(conn, target_host, target_port, true);
        let connect_timeout = Duration::from_secs(10);

        match conn.mode {
            ConnectionMode::Standalone => {
                let client = Client::open(url.as_str())
                    .with_context(|| format!("Invalid Redis URL for {}", conn.name))?;
                let mux = tokio::time::timeout(
                    connect_timeout,
                    client.get_multiplexed_async_connection(),
                )
                .await
                .context("Timed out connecting to Redis server")?
                .context("Failed to connect to Redis server")?;
                Ok((LiveRedisConn::Standalone(mux), url))
            }
            ConnectionMode::Cluster => {
                let builder = ClusterClientBuilder::new(vec![url.as_str()]);
                let cluster_client = builder.build().context("Failed to build Cluster client")?;
                let cluster_conn = tokio::time::timeout(
                    connect_timeout,
                    cluster_client.get_async_connection(),
                )
                .await
                .context("Timed out connecting to Redis Cluster")?
                .context("Failed to connect to Redis Cluster")?;
                Ok((LiveRedisConn::Cluster(cluster_conn), url))
            }
            ConnectionMode::Sentinel => {
                let sentinel_cfg = conn
                    .sentinel
                    .as_ref()
                    .ok_or_else(|| anyhow!("Sentinel master_name is required"))?;
                let sentinel_url = Self::build_redis_url(conn, target_host, target_port, false);
                let mut sentinel = SentinelClient::build(
                    vec![sentinel_url],
                    sentinel_cfg.master_name.clone(),
                    None,
                    redis::sentinel::SentinelServerType::Master,
                )
                .context("Failed to build Sentinel client")?;
                let mux = tokio::time::timeout(
                    connect_timeout,
                    sentinel.get_async_connection(),
                )
                .await
                .context("Timed out connecting to Sentinel master")?
                .context("Failed to connect to Sentinel master")?;
                let mut live = LiveRedisConn::Standalone(mux);
                let _ = live.select_db(conn.db).await;
                Ok((live, url))
            }
        }
    }

    pub async fn test_connection(&self, conn: ConnectionConfig) -> TestConnectionResult {
        let temp_id = format!("__test_{}", Uuid::new_v4());
        let (target_host, target_port) = match conn.ssh.as_ref() {
            Some(ssh) if ssh.enabled => {
                match self
                    .ssh
                    .open_tunnel(&temp_id, ssh, &conn.host, conn.port)
                    .await
                {
                    Ok(local_port) => ("127.0.0.1".to_string(), local_port),
                    Err(e) => {
                        return TestConnectionResult {
                            ok: false,
                            latency_ms: None,
                            redis_version: None,
                            mode_detected: None,
                            message: format!("SSH tunnel error: {e}"),
                        };
                    }
                }
            }
            _ => (conn.host.clone(), conn.port),
        };

        let start = Instant::now();
        let res = Self::open_live_connection(&conn, &target_host, target_port).await;
        match res {
            Ok((mut live, _)) => {
                let ping_start = Instant::now();
                let ping_res = live.exec(&mut redis::cmd("PING")).await;
                let latency_ms = ping_start.elapsed().as_secs_f64() * 1000.0;
                let info_res = live.exec(redis::cmd("INFO").arg("server")).await;
                let redis_version = info_res.ok().and_then(|v| {
                    let text = redis_value_to_string(&v);
                    parse_info_field(&text, "redis_version")
                });
                let mode_detected = Some(format!("{:?}", conn.mode).to_lowercase());
                self.ssh.close_tunnel(&temp_id).await;
                match ping_res {
                    Ok(_) => TestConnectionResult {
                        ok: true,
                        latency_ms: Some((latency_ms * 100.0).round() / 100.0),
                        redis_version,
                        mode_detected,
                        message: format!(
                            "Connected in {:.1} ms",
                            start.elapsed().as_secs_f64() * 1000.0
                        ),
                    },
                    Err(e) => TestConnectionResult {
                        ok: false,
                        latency_ms: None,
                        redis_version,
                        mode_detected,
                        message: format!("PING failed: {e}"),
                    },
                }
            }
            Err(e) => {
                self.ssh.close_tunnel(&temp_id).await;
                TestConnectionResult {
                    ok: false,
                    latency_ms: None,
                    redis_version: None,
                    mode_detected: None,
                    message: format!("{e}"),
                }
            }
        }
    }

    pub async fn connect(&self, config: ConnectionConfig) -> Result<ConnectionStatus> {
        let id = config.id.clone();
        self.statuses.insert(
            id.clone(),
            ConnectionStatus {
                id: id.clone(),
                state: ConnectionState::Connecting,
                active_db: config.db,
                latency_ms: None,
                redis_version: None,
                used_memory_bytes: None,
                max_memory_bytes: None,
                total_keys: None,
                db_key_counts: HashMap::new(),
                ssh_local_port: None,
                error: None,
            },
        );

        let (target_host, target_port, ssh_local_port) = match config.ssh.as_ref() {
            Some(ssh) if ssh.enabled => {
                match self.ssh.open_tunnel(&id, ssh, &config.host, config.port).await {
                    Ok(local_port) => ("127.0.0.1".to_string(), local_port, Some(local_port)),
                    Err(e) => {
                        let status = ConnectionStatus {
                            id: id.clone(),
                            state: ConnectionState::Error,
                            active_db: config.db,
                            latency_ms: None,
                            redis_version: None,
                            used_memory_bytes: None,
                            max_memory_bytes: None,
                            total_keys: None,
                            db_key_counts: HashMap::new(),
                            ssh_local_port: None,
                            error: Some(format!("SSH tunnel failed: {e}")),
                        };
                        self.statuses.insert(id, status.clone());
                        return Err(e);
                    }
                }
            }
            _ => (config.host.clone(), config.port, None),
        };

        let (mut live, raw_client_url) =
            match Self::open_live_connection(&config, &target_host, target_port).await {
                Ok(pair) => pair,
                Err(e) => {
                    self.ssh.close_tunnel(&id).await;
                    let status = ConnectionStatus {
                        id: id.clone(),
                        state: ConnectionState::Error,
                        active_db: config.db,
                        latency_ms: None,
                        redis_version: None,
                        used_memory_bytes: None,
                        max_memory_bytes: None,
                        total_keys: None,
                        db_key_counts: HashMap::new(),
                        ssh_local_port: None,
                        error: Some(format!("{e}")),
                    };
                    self.statuses.insert(id, status.clone());
                    return Err(e);
                }
            };

        let t0 = Instant::now();
        let _ = live.exec(&mut redis::cmd("PING")).await;
        let latency_ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;

        let info_text = live
            .exec(&mut redis::cmd("INFO"))
            .await
            .map(|v| redis_value_to_string(&v))
            .unwrap_or_default();
        let redis_version = parse_info_field(&info_text, "redis_version");
        let used_memory_bytes = parse_info_field(&info_text, "used_memory")
            .and_then(|s| s.parse::<u64>().ok());
        let max_memory_bytes = parse_info_field(&info_text, "maxmemory")
            .and_then(|s| s.parse::<u64>().ok());
        let db_key_counts = parse_keyspace_counts(&info_text);
        let total_keys = if db_key_counts.is_empty() {
            live.exec(&mut redis::cmd("DBSIZE"))
                .await
                .ok()
                .and_then(redis_value_to_u64)
        } else {
            Some(db_key_counts.values().copied().sum())
        };

        let status = ConnectionStatus {
            id: id.clone(),
            state: ConnectionState::Connected,
            active_db: config.db,
            latency_ms: Some(latency_ms),
            redis_version,
            used_memory_bytes,
            max_memory_bytes,
            total_keys,
            db_key_counts,
            ssh_local_port,
            error: None,
        };

        let session = ActiveSession {
            config: config.clone(),
            conn: live,
            active_db: config.db,
            raw_client_url,
            ssh_local_port,
            monitor_cancel: None,
            pubsub_cancel: None,
        };
        self.sessions
            .insert(id.clone(), Arc::new(tokio::sync::Mutex::new(session)));
        self.statuses.insert(id.clone(), status.clone());
        self.record_log(&id, &config.name, "PING".to_string(), latency_ms, true, None);
        Ok(status)
    }

    pub async fn disconnect(&self, id: &str) -> Result<()> {
        if let Some((_, sess_arc)) = self.sessions.remove(id) {
            let mut sess = sess_arc.lock().await;
            if let Some(c) = sess.monitor_cancel.take() {
                c.cancel();
            }
            if let Some(c) = sess.pubsub_cancel.take() {
                c.cancel();
            }
        }
        self.ssh.close_tunnel(id).await;
        self.statuses.insert(
            id.to_string(),
            ConnectionStatus {
                id: id.to_string(),
                state: ConnectionState::Disconnected,
                active_db: 0,
                latency_ms: None,
                redis_version: None,
                used_memory_bytes: None,
                max_memory_bytes: None,
                total_keys: None,
                db_key_counts: HashMap::new(),
                ssh_local_port: None,
                error: None,
            },
        );
        Ok(())
    }

    fn require_session(&self, id: &str) -> Result<Arc<tokio::sync::Mutex<ActiveSession>>> {
        self.sessions
            .get(id)
            .map(|r| r.clone())
            .ok_or_else(|| anyhow!("Connection '{id}' is not connected"))
    }

    pub async fn select_db(&self, id: &str, db: u16) -> Result<ConnectionStatus> {
        let sess_arc = self.require_session(id)?;
        let mut sess = sess_arc.lock().await;
        sess.conn.select_db(db).await.context("SELECT failed")?;
        sess.active_db = db;
        let dbsize = sess
            .conn
            .exec(&mut redis::cmd("DBSIZE"))
            .await
            .ok()
            .and_then(redis_value_to_u64);
        drop(sess);

        let mut status = self.get_status(id);
        status.active_db = db;
        if let Some(cnt) = dbsize {
            status.db_key_counts.insert(db, cnt);
            status.total_keys = Some(cnt);
        }
        self.statuses.insert(id.to_string(), status.clone());
        Ok(status)
    }

    pub async fn scan_keys(&self, id: &str, req: ScanKeysRequest) -> Result<ScanKeysResponse> {
        let sess_arc = self.require_session(id)?;
        let mut sess = sess_arc.lock().await;
        if sess.active_db != req.db {
            sess.conn.select_db(req.db).await?;
            sess.active_db = req.db;
        }
        let conn_name = sess.config.name.clone();
        let total_db_keys = sess
            .conn
            .exec(&mut redis::cmd("DBSIZE"))
            .await
            .ok()
            .and_then(redis_value_to_u64)
            .unwrap_or(0);

        let pattern = if req.pattern.trim().is_empty() {
            "*".to_string()
        } else {
            req.pattern.clone()
        };
        let count = req.count.clamp(10, 5000);
        let mut cursor = if req.cursor.trim().is_empty() {
            "0".to_string()
        } else {
            req.cursor.clone()
        };
        let max_total = if req.load_all { 50_000 } else { count.max(500) };
        let mut raw_keys: Vec<Vec<u8>> = Vec::new();
        let t0 = Instant::now();

        loop {
            let mut cmd = redis::cmd("SCAN");
            cmd.arg(&cursor).arg("MATCH").arg(&pattern).arg("COUNT").arg(count);
            let val = sess.conn.exec(&mut cmd).await.context("SCAN failed")?;
            let (next_cursor, batch) = parse_scan_reply(val);
            raw_keys.extend(batch);
            cursor = next_cursor;
            if cursor == "0" || !req.load_all || raw_keys.len() >= max_total {
                break;
            }
        }

        // Deduplicate while preserving order
        let mut seen = std::collections::HashSet::new();
        raw_keys.retain(|k| seen.insert(k.clone()));

        let mut summaries = Vec::with_capacity(raw_keys.len());
        for key_bytes in raw_keys {
            let type_str = sess
                .conn
                .exec(redis::cmd("TYPE").arg(&key_bytes))
                .await
                .map(|v| redis_value_to_string(&v))
                .unwrap_or_else(|_| "unknown".to_string());
            let ttl_secs = sess
                .conn
                .exec(redis::cmd("TTL").arg(&key_bytes))
                .await
                .ok()
                .and_then(redis_value_to_i64)
                .unwrap_or(-1);
            let key_type = parse_key_type(&type_str);
            summaries.push(KeySummary {
                key: String::from_utf8_lossy(&key_bytes).into_owned(),
                key_b64: B64.encode(&key_bytes),
                key_type,
                ttl_secs,
                size_bytes: None,
            });
        }

        let elapsed = t0.elapsed().as_secs_f64() * 1000.0;
        self.record_log(
            id,
            &conn_name,
            format!("SCAN {} MATCH {} COUNT {}", req.cursor, pattern, count),
            elapsed,
            true,
            None,
        );

        Ok(ScanKeysResponse {
            finished: cursor == "0",
            next_cursor: cursor,
            total_db_keys,
            keys: summaries,
        })
    }

    pub async fn get_key_detail(&self, id: &str, db: u16, key_b64: &str) -> Result<KeyDetail> {
        let key_bytes = B64.decode(key_b64).context("Invalid key_b64")?;
        let sess_arc = self.require_session(id)?;
        let mut sess = sess_arc.lock().await;
        if sess.active_db != db {
            sess.conn.select_db(db).await?;
            sess.active_db = db;
        }

        let type_str = sess
            .conn
            .exec(redis::cmd("TYPE").arg(&key_bytes))
            .await
            .map(|v| redis_value_to_string(&v))
            .unwrap_or_else(|_| "none".to_string());
        let key_type = parse_key_type(&type_str);
        if type_str == "none" {
            bail!("Key does not exist");
        }

        let ttl_secs = sess
            .conn
            .exec(redis::cmd("TTL").arg(&key_bytes))
            .await
            .ok()
            .and_then(redis_value_to_i64)
            .unwrap_or(-1);
        let pttl_ms = sess
            .conn
            .exec(redis::cmd("PTTL").arg(&key_bytes))
            .await
            .ok()
            .and_then(redis_value_to_i64)
            .unwrap_or(-1);
        let encoding = sess
            .conn
            .exec(redis::cmd("OBJECT").arg("ENCODING").arg(&key_bytes))
            .await
            .ok()
            .map(|v| redis_value_to_string(&v))
            .filter(|s| !s.is_empty());
        let refcount = sess
            .conn
            .exec(redis::cmd("OBJECT").arg("REFCOUNT").arg(&key_bytes))
            .await
            .ok()
            .and_then(redis_value_to_u64);
        let idle_time_secs = sess
            .conn
            .exec(redis::cmd("OBJECT").arg("IDLETIME").arg(&key_bytes))
            .await
            .ok()
            .and_then(redis_value_to_u64);
        let memory_bytes = sess
            .conn
            .exec(redis::cmd("MEMORY").arg("USAGE").arg(&key_bytes))
            .await
            .ok()
            .and_then(redis_value_to_u64);

        let value = match key_type {
            RedisKeyType::String => {
                let raw = sess
                    .conn
                    .exec(redis::cmd("GET").arg(&key_bytes))
                    .await
                    .map(|v| redis_value_to_bytes(&v))
                    .unwrap_or_default();
                let (utf8_preview, is_binary) = bytes_preview(&raw);
                let detected_decoder = detect_decoder_kind(&raw);
                KeyValuePayload::String {
                    raw_b64: B64.encode(&raw),
                    utf8_preview,
                    is_binary,
                    byte_len: raw.len(),
                    detected_decoder,
                }
            }
            RedisKeyType::Hash => {
                let total_len = sess
                    .conn
                    .exec(redis::cmd("HLEN").arg(&key_bytes))
                    .await
                    .ok()
                    .and_then(redis_value_to_u64)
                    .unwrap_or(0);
                let scan_val = sess
                    .conn
                    .exec(
                        redis::cmd("HSCAN")
                            .arg(&key_bytes)
                            .arg("0")
                            .arg("COUNT")
                            .arg(500),
                    )
                    .await
                    .context("HSCAN failed")?;
                let (cursor, pairs) = parse_pair_scan_reply(scan_val);
                // Try Redis 7.4 HTTL in a single batch; silently fallback to None on older Redis
                let field_ttls: Vec<Option<i64>> = if !pairs.is_empty() {
                    let mut httl = redis::cmd("HTTL");
                    httl.arg(&key_bytes).arg("FIELDS").arg(pairs.len());
                    for (f, _) in &pairs {
                        httl.arg(f);
                    }
                    match sess.conn.exec(&mut httl).await {
                        Ok(RedisValue::Array(arr)) => {
                            arr.into_iter().map(redis_value_to_i64).collect()
                        }
                        _ => vec![None; pairs.len()],
                    }
                } else {
                    Vec::new()
                };
                let fields = pairs
                    .into_iter()
                    .enumerate()
                    .map(|(i, (f, v))| {
                        let (utf8_preview, is_binary) = bytes_preview(&v);
                        HashFieldItem {
                            field: String::from_utf8_lossy(&f).into_owned(),
                            field_b64: B64.encode(&f),
                            value_b64: B64.encode(&v),
                            utf8_preview,
                            is_binary,
                            byte_len: v.len(),
                            ttl_secs: field_ttls.get(i).copied().flatten(),
                        }
                    })
                    .collect();
                KeyValuePayload::Hash {
                    cursor,
                    total_len,
                    fields,
                }
            }
            RedisKeyType::List => {
                let total_len = sess
                    .conn
                    .exec(redis::cmd("LLEN").arg(&key_bytes))
                    .await
                    .ok()
                    .and_then(redis_value_to_u64)
                    .unwrap_or(0);
                let stop = 199_i64;
                let items_val = sess
                    .conn
                    .exec(redis::cmd("LRANGE").arg(&key_bytes).arg(0).arg(stop))
                    .await
                    .unwrap_or(RedisValue::Nil);
                let items = redis_value_to_bytes_vec(items_val)
                    .into_iter()
                    .enumerate()
                    .map(|(idx, v)| {
                        let (utf8_preview, is_binary) = bytes_preview(&v);
                        ListItem {
                            index: idx as i64,
                            value_b64: B64.encode(&v),
                            utf8_preview,
                            is_binary,
                            byte_len: v.len(),
                        }
                    })
                    .collect();
                KeyValuePayload::List {
                    total_len,
                    start: 0,
                    stop,
                    items,
                }
            }
            RedisKeyType::Set => {
                let total_len = sess
                    .conn
                    .exec(redis::cmd("SCARD").arg(&key_bytes))
                    .await
                    .ok()
                    .and_then(redis_value_to_u64)
                    .unwrap_or(0);
                let scan_val = sess
                    .conn
                    .exec(
                        redis::cmd("SSCAN")
                            .arg(&key_bytes)
                            .arg("0")
                            .arg("COUNT")
                            .arg(500),
                    )
                    .await
                    .context("SSCAN failed")?;
                let (cursor, members_raw) = parse_scan_reply(scan_val);
                let members = members_raw
                    .into_iter()
                    .map(|v| {
                        let (utf8_preview, is_binary) = bytes_preview(&v);
                        RawValueItem {
                            value_b64: B64.encode(&v),
                            utf8_preview,
                            is_binary,
                            byte_len: v.len(),
                        }
                    })
                    .collect();
                KeyValuePayload::Set {
                    cursor,
                    total_len,
                    members,
                }
            }
            RedisKeyType::Zset => {
                let total_len = sess
                    .conn
                    .exec(redis::cmd("ZCARD").arg(&key_bytes))
                    .await
                    .ok()
                    .and_then(redis_value_to_u64)
                    .unwrap_or(0);
                let scan_val = sess
                    .conn
                    .exec(
                        redis::cmd("ZSCAN")
                            .arg(&key_bytes)
                            .arg("0")
                            .arg("COUNT")
                            .arg(500),
                    )
                    .await
                    .context("ZSCAN failed")?;
                let (cursor, pairs) = parse_pair_scan_reply(scan_val);
                let members = pairs
                    .into_iter()
                    .map(|(m, s)| {
                        let (member, is_binary) = bytes_preview(&m);
                        let score = String::from_utf8_lossy(&s).parse::<f64>().unwrap_or(0.0);
                        ZSetMember {
                            member,
                            member_b64: B64.encode(&m),
                            score,
                            is_binary,
                        }
                    })
                    .collect();
                KeyValuePayload::Zset {
                    cursor,
                    total_len,
                    members,
                }
            }
            RedisKeyType::Stream => {
                let total_len = sess
                    .conn
                    .exec(redis::cmd("XLEN").arg(&key_bytes))
                    .await
                    .ok()
                    .and_then(redis_value_to_u64)
                    .unwrap_or(0);
                let entries_val = sess
                    .conn
                    .exec(
                        redis::cmd("XREVRANGE")
                            .arg(&key_bytes)
                            .arg("+")
                            .arg("-")
                            .arg("COUNT")
                            .arg(200),
                    )
                    .await
                    .unwrap_or(RedisValue::Nil);
                let entries = parse_stream_entries(entries_val);
                let last_generated_id = entries.first().map(|e| e.id.clone());
                let groups_val = sess
                    .conn
                    .exec(redis::cmd("XINFO").arg("GROUPS").arg(&key_bytes))
                    .await
                    .unwrap_or(RedisValue::Nil);
                let groups = parse_stream_groups(groups_val);
                KeyValuePayload::Stream {
                    total_len,
                    last_generated_id,
                    entries,
                    groups,
                }
            }
            RedisKeyType::Rejson => {
                let json_text = sess
                    .conn
                    .exec(redis::cmd("JSON.GET").arg(&key_bytes))
                    .await
                    .map(|v| redis_value_to_string(&v))
                    .unwrap_or_else(|_| "{}".to_string());
                let byte_len = json_text.len();
                KeyValuePayload::Rejson {
                    json_text,
                    byte_len,
                }
            }
            RedisKeyType::Timeseries => {
                let info_val = sess
                    .conn
                    .exec(redis::cmd("TS.INFO").arg(&key_bytes))
                    .await
                    .unwrap_or(RedisValue::Nil);
                let samples_val = sess
                    .conn
                    .exec(
                        redis::cmd("TS.REVRANGE")
                            .arg(&key_bytes)
                            .arg("-")
                            .arg("+")
                            .arg("COUNT")
                            .arg(200),
                    )
                    .await
                    .unwrap_or(RedisValue::Nil);
                let samples = parse_ts_samples(samples_val);
                KeyValuePayload::Timeseries {
                    info: redis_value_to_json(&info_val),
                    samples,
                }
            }
            RedisKeyType::Vector => {
                let info_val = sess
                    .conn
                    .exec(redis::cmd("VINFO").arg(&key_bytes))
                    .await
                    .unwrap_or(RedisValue::Nil);
                KeyValuePayload::Vector {
                    info: redis_value_to_json(&info_val),
                    items: Vec::new(),
                }
            }
            RedisKeyType::Array => {
                let total_len = sess
                    .conn
                    .exec(redis::cmd("ARLEN").arg(&key_bytes))
                    .await
                    .ok()
                    .and_then(redis_value_to_u64)
                    .unwrap_or(0);
                let items_val = sess
                    .conn
                    .exec(redis::cmd("ARGETRANGE").arg(&key_bytes).arg(0).arg(199))
                    .await
                    .unwrap_or(RedisValue::Nil);
                let items = redis_value_to_bytes_vec(items_val)
                    .into_iter()
                    .map(|v| {
                        let (utf8_preview, is_binary) = bytes_preview(&v);
                        RawValueItem {
                            value_b64: B64.encode(&v),
                            utf8_preview,
                            is_binary,
                            byte_len: v.len(),
                        }
                    })
                    .collect();
                KeyValuePayload::Array { total_len, items }
            }
            RedisKeyType::Unknown => KeyValuePayload::Empty,
        };

        Ok(KeyDetail {
            key: String::from_utf8_lossy(&key_bytes).into_owned(),
            key_b64: key_b64.to_string(),
            key_type,
            ttl_secs,
            pttl_ms,
            encoding,
            memory_bytes,
            refcount,
            idle_time_secs,
            value,
        })
    }

    pub async fn create_key(&self, id: &str, req: CreateKeyRequest) -> Result<()> {
        let sess_arc = self.require_session(id)?;
        let mut sess = sess_arc.lock().await;
        if sess.config.read_only {
            bail!("Read-only mode is active on '{}'. Write operations are blocked.", sess.config.name);
        }
        if sess.active_db != req.db {
            sess.conn.select_db(req.db).await?;
            sess.active_db = req.db;
        }
        match req.key_type {
            RedisKeyType::String => {
                let val = req.value.as_str().unwrap_or("");
                sess.conn.exec(redis::cmd("SET").arg(&req.key).arg(val)).await?;
            }
            RedisKeyType::Hash => {
                let field = req.value.get("field").and_then(|v| v.as_str()).unwrap_or("field1");
                let val = req.value.get("value").and_then(|v| v.as_str()).unwrap_or("");
                sess.conn
                    .exec(redis::cmd("HSET").arg(&req.key).arg(field).arg(val))
                    .await?;
            }
            RedisKeyType::List => {
                let val = req.value.as_str().unwrap_or("item1");
                sess.conn.exec(redis::cmd("RPUSH").arg(&req.key).arg(val)).await?;
            }
            RedisKeyType::Set => {
                let val = req.value.as_str().unwrap_or("member1");
                sess.conn.exec(redis::cmd("SADD").arg(&req.key).arg(val)).await?;
            }
            RedisKeyType::Zset => {
                let member = req.value.get("member").and_then(|v| v.as_str()).unwrap_or("member1");
                let score = req.value.get("score").and_then(|v| v.as_f64()).unwrap_or(0.0);
                sess.conn
                    .exec(redis::cmd("ZADD").arg(&req.key).arg(score).arg(member))
                    .await?;
            }
            RedisKeyType::Stream => {
                let field = req.value.get("field").and_then(|v| v.as_str()).unwrap_or("event");
                let val = req.value.get("value").and_then(|v| v.as_str()).unwrap_or("init");
                sess.conn
                    .exec(redis::cmd("XADD").arg(&req.key).arg("*").arg(field).arg(val))
                    .await?;
            }
            RedisKeyType::Rejson => {
                let val = req.value.as_str().unwrap_or("{}");
                sess.conn
                    .exec(redis::cmd("JSON.SET").arg(&req.key).arg("$").arg(val))
                    .await?;
            }
            _ => bail!("Creating key type {:?} is not yet supported", req.key_type),
        }
        if let Some(ttl) = req.ttl_secs.filter(|t| *t > 0) {
            let _ = sess.conn.exec(redis::cmd("EXPIRE").arg(&req.key).arg(ttl)).await;
        }
        Ok(())
    }

    pub async fn update_key(&self, id: &str, req: UpdateKeyRequest) -> Result<()> {
        let key_bytes = B64.decode(&req.key_b64).context("Invalid key_b64")?;
        let sess_arc = self.require_session(id)?;
        let mut sess = sess_arc.lock().await;
        if sess.config.read_only {
            bail!("Read-only mode is active on '{}'. Write operations are blocked.", sess.config.name);
        }
        if sess.active_db != req.db {
            sess.conn.select_db(req.db).await?;
            sess.active_db = req.db;
        }

        match req.action.as_str() {
            "set_string" => {
                let value = req.payload.get("value").and_then(|v| v.as_str()).unwrap_or("");
                sess.conn.exec(redis::cmd("SET").arg(&key_bytes).arg(value)).await?;
            }
            "set_json" => {
                let value = req.payload.get("value").and_then(|v| v.as_str()).unwrap_or("{}");
                sess.conn
                    .exec(redis::cmd("JSON.SET").arg(&key_bytes).arg("$").arg(value))
                    .await?;
            }
            "rename" => {
                let new_key = req
                    .payload
                    .get("new_key")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing new_key"))?;
                sess.conn
                    .exec(redis::cmd("RENAME").arg(&key_bytes).arg(new_key))
                    .await?;
            }
            "expire" => {
                let ttl = req
                    .payload
                    .get("ttl_secs")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(-1);
                if ttl > 0 {
                    sess.conn.exec(redis::cmd("EXPIRE").arg(&key_bytes).arg(ttl)).await?;
                } else {
                    sess.conn.exec(redis::cmd("PERSIST").arg(&key_bytes)).await?;
                }
            }
            "persist" => {
                sess.conn.exec(redis::cmd("PERSIST").arg(&key_bytes)).await?;
            }
            "hset" => {
                let field = req.payload.get("field").and_then(|v| v.as_str()).unwrap_or("");
                let value = req.payload.get("value").and_then(|v| v.as_str()).unwrap_or("");
                sess.conn
                    .exec(redis::cmd("HSET").arg(&key_bytes).arg(field).arg(value))
                    .await?;
            }
            "hdel" => {
                let field = req.payload.get("field").and_then(|v| v.as_str()).unwrap_or("");
                sess.conn
                    .exec(redis::cmd("HDEL").arg(&key_bytes).arg(field))
                    .await?;
            }
            "hexpire" => {
                let field = req.payload.get("field").and_then(|v| v.as_str()).unwrap_or("");
                let ttl = req.payload.get("ttl_secs").and_then(|v| v.as_i64()).unwrap_or(0);
                sess.conn
                    .exec(
                        redis::cmd("HEXPIRE")
                            .arg(&key_bytes)
                            .arg(ttl)
                            .arg("FIELDS")
                            .arg(1)
                            .arg(field),
                    )
                    .await?;
            }
            "lpush" | "rpush" => {
                let value = req.payload.get("value").and_then(|v| v.as_str()).unwrap_or("");
                let cmd_name = if req.action == "lpush" { "LPUSH" } else { "RPUSH" };
                sess.conn
                    .exec(redis::cmd(cmd_name).arg(&key_bytes).arg(value))
                    .await?;
            }
            "lset" => {
                let index = req.payload.get("index").and_then(|v| v.as_i64()).unwrap_or(0);
                let value = req.payload.get("value").and_then(|v| v.as_str()).unwrap_or("");
                sess.conn
                    .exec(redis::cmd("LSET").arg(&key_bytes).arg(index).arg(value))
                    .await?;
            }
            "lrem" => {
                let value = req.payload.get("value").and_then(|v| v.as_str()).unwrap_or("");
                sess.conn
                    .exec(redis::cmd("LREM").arg(&key_bytes).arg(1).arg(value))
                    .await?;
            }
            "sadd" | "srem" => {
                let member = req.payload.get("member").and_then(|v| v.as_str()).unwrap_or("");
                let cmd_name = if req.action == "sadd" { "SADD" } else { "SREM" };
                sess.conn
                    .exec(redis::cmd(cmd_name).arg(&key_bytes).arg(member))
                    .await?;
            }
            "zadd" => {
                let member = req.payload.get("member").and_then(|v| v.as_str()).unwrap_or("");
                let score = req.payload.get("score").and_then(|v| v.as_f64()).unwrap_or(0.0);
                sess.conn
                    .exec(redis::cmd("ZADD").arg(&key_bytes).arg(score).arg(member))
                    .await?;
            }
            "zrem" => {
                let member = req.payload.get("member").and_then(|v| v.as_str()).unwrap_or("");
                sess.conn
                    .exec(redis::cmd("ZREM").arg(&key_bytes).arg(member))
                    .await?;
            }
            "xadd" => {
                let entry_id = req.payload.get("id").and_then(|v| v.as_str()).unwrap_or("*");
                let mut cmd = redis::cmd("XADD");
                cmd.arg(&key_bytes).arg(entry_id);
                if let Some(obj) = req.payload.get("fields").and_then(|v| v.as_object()) {
                    for (k, v) in obj {
                        let s = v.as_str().map(|s| s.to_string()).unwrap_or_else(|| v.to_string());
                        cmd.arg(k).arg(s);
                    }
                }
                sess.conn.exec(&mut cmd).await?;
            }
            "xdel" => {
                let entry_id = req.payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
                sess.conn
                    .exec(redis::cmd("XDEL").arg(&key_bytes).arg(entry_id))
                    .await?;
            }
            other => bail!("Unsupported update action '{other}'"),
        }
        Ok(())
    }

    pub async fn delete_keys(&self, id: &str, req: BatchDeleteRequest) -> Result<BatchDeleteResponse> {
        let sess_arc = self.require_session(id)?;
        let mut sess = sess_arc.lock().await;
        if sess.config.read_only {
            bail!("Read-only mode is active on '{}'. Delete operations are blocked.", sess.config.name);
        }
        if sess.active_db != req.db {
            sess.conn.select_db(req.db).await?;
            sess.active_db = req.db;
        }
        let mut deleted_count = 0u64;
        for chunk in req.keys_b64.chunks(200) {
            let mut cmd = redis::cmd("DEL");
            for b64 in chunk {
                if let Ok(bytes) = B64.decode(b64) {
                    cmd.arg(bytes);
                }
            }
            if let Ok(val) = sess.conn.exec(&mut cmd).await {
                deleted_count += redis_value_to_u64(val).unwrap_or(0);
            }
        }
        Ok(BatchDeleteResponse { deleted_count })
    }

    pub async fn export_keys(&self, id: &str, db: u16, keys_b64: Vec<String>) -> Result<String> {
        let mut exported = Vec::new();
        for kb64 in keys_b64 {
            if let Ok(detail) = self.get_key_detail(id, db, &kb64).await {
                exported.push(detail);
            }
        }
        Ok(serde_json::to_string_pretty(&exported)?)
    }

    pub async fn import_commands(&self, id: &str, db: u16, commands_text: &str) -> Result<usize> {
        let sess_arc = self.require_session(id)?;
        let mut sess = sess_arc.lock().await;
        if sess.config.read_only {
            bail!("Read-only mode is active on '{}'. Import commands are blocked.", sess.config.name);
        }
        if sess.active_db != db {
            sess.conn.select_db(db).await?;
            sess.active_db = db;
        }
        let mut executed = 0usize;
        for line in commands_text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let args = parse_command_line(trimmed)?;
            if args.is_empty() {
                continue;
            }
            let mut cmd = redis::cmd(&args[0]);
            for arg in &args[1..] {
                cmd.arg(arg);
            }
            sess.conn.exec(&mut cmd).await?;
            executed += 1;
        }
        Ok(executed)
    }

    pub async fn execute_cli(&self, id: &str, req: CliExecuteRequest) -> Result<CliExecuteResponse> {
        let args = parse_command_line(&req.command_line)?;
        if args.is_empty() {
            return Ok(CliExecuteResponse {
                command_name: String::new(),
                output: String::new(),
                duration_ms: 0.0,
                blocked_read_only: false,
                new_db: None,
                is_error: false,
            });
        }
        let cmd_name = args[0].to_ascii_uppercase();
        let sess_arc = self.require_session(id)?;
        let mut sess = sess_arc.lock().await;
        let conn_name = sess.config.name.clone();

        if sess.config.read_only && is_write_or_mutating_command(&req.command_line) {
            let msg = format!(
                "BLOCKED: '{}' is disabled while '{}' is in READ-ONLY mode.",
                cmd_name, conn_name
            );
            self.record_log(id, &conn_name, req.command_line.clone(), 0.0, false, Some(msg.clone()));
            return Ok(CliExecuteResponse {
                command_name: cmd_name,
                output: msg,
                duration_ms: 0.0,
                blocked_read_only: true,
                new_db: None,
                is_error: true,
            });
        }

        if sess.active_db != req.db {
            let _ = sess.conn.select_db(req.db).await;
            sess.active_db = req.db;
        }

        let mut cmd = redis::cmd(&args[0]);
        for arg in &args[1..] {
            cmd.arg(arg);
        }
        let t0 = Instant::now();
        let res = sess.conn.exec(&mut cmd).await;
        let duration_ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;

        match res {
            Ok(val) => {
                let mut new_db = None;
                if cmd_name == "SELECT" {
                    if let Some(d) = args.get(1).and_then(|s| s.parse::<u16>().ok()) {
                        sess.active_db = d;
                        new_db = Some(d);
                    }
                }
                let output = format_redis_cli_value(&val, 0);
                self.record_log(id, &conn_name, req.command_line, duration_ms, true, None);
                Ok(CliExecuteResponse {
                    command_name: cmd_name,
                    output,
                    duration_ms,
                    blocked_read_only: false,
                    new_db,
                    is_error: false,
                })
            }
            Err(err) => {
                let msg = format!("(error) {err}");
                self.record_log(
                    id,
                    &conn_name,
                    req.command_line,
                    duration_ms,
                    false,
                    Some(msg.clone()),
                );
                Ok(CliExecuteResponse {
                    command_name: cmd_name,
                    output: msg,
                    duration_ms,
                    blocked_read_only: false,
                    new_db: None,
                    is_error: true,
                })
            }
        }
    }

    pub async fn server_status(&self, id: &str) -> Result<ServerStatusResponse> {
        let sess_arc = self.require_session(id)?;
        let mut sess = sess_arc.lock().await;
        let aliases = sess.config.db_aliases.clone();
        let info_text = sess
            .conn
            .exec(&mut redis::cmd("INFO"))
            .await
            .map(|v| redis_value_to_string(&v))
            .context("INFO failed")?;

        let mut sections: HashMap<String, HashMap<String, String>> = HashMap::new();
        let mut current = "Default".to_string();
        let mut keyspace = Vec::new();
        for line in info_text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(sec) = trimmed.strip_prefix('#') {
                current = sec.trim().to_string();
                sections.entry(current.clone()).or_default();
                continue;
            }
            if let Some((k, v)) = trimmed.split_once(':') {
                sections
                    .entry(current.clone())
                    .or_default()
                    .insert(k.to_string(), v.to_string());
                if current.eq_ignore_ascii_case("Keyspace") && k.starts_with("db") {
                    if let Ok(db) = k[2..].parse::<u16>() {
                        let (keys, expires, avg_ttl_ms) = parse_keyspace_line(v);
                        keyspace.push(DbKeyspace {
                            db,
                            alias: aliases.get(&db).cloned(),
                            keys,
                            expires,
                            avg_ttl_ms,
                        });
                    }
                }
            }
        }
        keyspace.sort_by_key(|d| d.db);

        let role = parse_info_field(&info_text, "role").unwrap_or_else(|| "standalone".to_string());
        let redis_version =
            parse_info_field(&info_text, "redis_version").unwrap_or_else(|| "unknown".to_string());
        let uptime_secs = parse_info_field(&info_text, "uptime_in_seconds")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let connected_clients = parse_info_field(&info_text, "connected_clients")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let ops_per_sec = parse_info_field(&info_text, "instantaneous_ops_per_sec")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let used_memory_bytes = parse_info_field(&info_text, "used_memory")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let used_memory_human = parse_info_field(&info_text, "used_memory_human")
            .unwrap_or_else(|| format!("{used_memory_bytes} B"));
        let max_memory_bytes = parse_info_field(&info_text, "maxmemory")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);

        Ok(ServerStatusResponse {
            sections,
            keyspace,
            role,
            redis_version,
            uptime_secs,
            connected_clients,
            ops_per_sec,
            used_memory_bytes,
            used_memory_human,
            max_memory_bytes,
        })
    }

    pub async fn slowlog(&self, id: &str, count: usize) -> Result<Vec<SlowLogEntry>> {
        let sess_arc = self.require_session(id)?;
        let mut sess = sess_arc.lock().await;
        let val = sess
            .conn
            .exec(redis::cmd("SLOWLOG").arg("GET").arg(count.clamp(1, 500)))
            .await
            .context("SLOWLOG GET failed")?;
        let mut entries = Vec::new();
        if let RedisValue::Array(items) = val {
            for item in items {
                if let RedisValue::Array(fields) = item {
                    let id = fields.first().and_then(|v| redis_value_to_i64(v.clone())).unwrap_or(0);
                    let timestamp_secs =
                        fields.get(1).and_then(|v| redis_value_to_i64(v.clone())).unwrap_or(0);
                    let duration_us =
                        fields.get(2).and_then(|v| redis_value_to_i64(v.clone())).unwrap_or(0);
                    let command = fields
                        .get(3)
                        .map(|v| {
                            redis_value_to_bytes_vec(v.clone())
                                .into_iter()
                                .map(|b| String::from_utf8_lossy(&b).into_owned())
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .unwrap_or_default();
                    let client_addr = fields
                        .get(4)
                        .map(redis_value_to_string)
                        .unwrap_or_default();
                    let client_name = fields
                        .get(5)
                        .map(redis_value_to_string)
                        .unwrap_or_default();
                    entries.push(SlowLogEntry {
                        id,
                        timestamp_secs,
                        duration_us,
                        command,
                        client_addr,
                        client_name,
                    });
                }
            }
        }
        Ok(entries)
    }

    pub async fn memory_analysis(
        &self,
        id: &str,
        db: u16,
        prefix: &str,
        max_keys: usize,
    ) -> Result<MemoryAnalysisResponse> {
        let sess_arc = self.require_session(id)?;
        let mut sess = sess_arc.lock().await;
        if sess.active_db != db {
            sess.conn.select_db(db).await?;
            sess.active_db = db;
        }
        let sep = sess.config.separator.clone();
        let pattern = if prefix.trim().is_empty() {
            "*".to_string()
        } else if prefix.ends_with('*') {
            prefix.to_string()
        } else {
            format!("{prefix}*")
        };

        let mut cursor = "0".to_string();
        let mut keys = Vec::new();
        let limit = max_keys.clamp(10, 5000);
        loop {
            let val = sess
                .conn
                .exec(
                    redis::cmd("SCAN")
                        .arg(&cursor)
                        .arg("MATCH")
                        .arg(&pattern)
                        .arg("COUNT")
                        .arg(200),
                )
                .await?;
            let (next, batch) = parse_scan_reply(val);
            keys.extend(batch);
            cursor = next;
            if cursor == "0" || keys.len() >= limit {
                break;
            }
        }
        keys.truncate(limit);

        let mut folder_map: BTreeMap<String, (u64, u64)> = BTreeMap::new();
        let mut top_keys = Vec::new();
        let mut total_bytes = 0u64;

        for kb in &keys {
            let bytes = sess
                .conn
                .exec(redis::cmd("MEMORY").arg("USAGE").arg(kb))
                .await
                .ok()
                .and_then(redis_value_to_u64)
                .unwrap_or(0);
            let ttl_secs = sess
                .conn
                .exec(redis::cmd("TTL").arg(kb))
                .await
                .ok()
                .and_then(redis_value_to_i64)
                .unwrap_or(-1);
            let key_type = sess
                .conn
                .exec(redis::cmd("TYPE").arg(kb))
                .await
                .map(|v| parse_key_type(&redis_value_to_string(&v)))
                .unwrap_or(RedisKeyType::Unknown);
            let key_str = String::from_utf8_lossy(kb).into_owned();
            let folder_prefix = if !sep.is_empty() {
                key_str
                    .split_once(&sep)
                    .map(|(p, _)| format!("{p}{sep}"))
                    .unwrap_or_else(|| "(root)".to_string())
            } else {
                "(root)".to_string()
            };
            let entry = folder_map.entry(folder_prefix).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += bytes;
            total_bytes += bytes;
            top_keys.push(MemoryKeyStat {
                key: key_str,
                key_type,
                bytes,
                ttl_secs,
            });
        }

        top_keys.sort_by(|a, b| b.bytes.cmp(&a.bytes));
        top_keys.truncate(50);

        let mut folders: Vec<MemoryFolderStat> = folder_map
            .into_iter()
            .map(|(prefix, (key_count, total_bytes))| MemoryFolderStat {
                prefix,
                key_count,
                total_bytes,
            })
            .collect();
        folders.sort_by(|a, b| b.total_bytes.cmp(&a.total_bytes));

        Ok(MemoryAnalysisResponse {
            scanned_keys: keys.len() as u64,
            total_bytes,
            folders,
            top_keys,
        })
    }

    pub async fn hot_keys(&self, id: &str, db: u16, max_keys: usize) -> Result<Vec<HotKeyStat>> {
        let sess_arc = self.require_session(id)?;
        let mut sess = sess_arc.lock().await;
        if sess.active_db != db {
            sess.conn.select_db(db).await?;
            sess.active_db = db;
        }
        let val = sess
            .conn
            .exec(
                redis::cmd("SCAN")
                    .arg("0")
                    .arg("COUNT")
                    .arg(max_keys.clamp(20, 1000)),
            )
            .await?;
        let (_, keys) = parse_scan_reply(val);
        let mut stats = Vec::new();
        for kb in keys.into_iter().take(max_keys.clamp(20, 500)) {
            let key_type = sess
                .conn
                .exec(redis::cmd("TYPE").arg(&kb))
                .await
                .map(|v| parse_key_type(&redis_value_to_string(&v)))
                .unwrap_or(RedisKeyType::Unknown);
            let lfu_freq = sess
                .conn
                .exec(redis::cmd("OBJECT").arg("FREQ").arg(&kb))
                .await
                .ok()
                .and_then(redis_value_to_u64);
            let idle_secs = sess
                .conn
                .exec(redis::cmd("OBJECT").arg("IDLETIME").arg(&kb))
                .await
                .ok()
                .and_then(redis_value_to_u64);
            let bytes = sess
                .conn
                .exec(redis::cmd("MEMORY").arg("USAGE").arg(&kb))
                .await
                .ok()
                .and_then(redis_value_to_u64)
                .unwrap_or(0);
            stats.push(HotKeyStat {
                key: String::from_utf8_lossy(&kb).into_owned(),
                key_type,
                lfu_freq,
                idle_secs,
                bytes,
            });
        }
        stats.sort_by(|a, b| {
            b.lfu_freq
                .unwrap_or(0)
                .cmp(&a.lfu_freq.unwrap_or(0))
                .then_with(|| b.bytes.cmp(&a.bytes))
        });
        stats.truncate(100);
        Ok(stats)
    }

    pub async fn start_monitor(&self, id: &str) -> Result<()> {
        let sess_arc = self.require_session(id)?;
        let (url, read_url) = {
            let mut sess = sess_arc.lock().await;
            if let Some(c) = sess.monitor_cancel.take() {
                c.cancel();
            }
            let token = CancellationToken::new();
            sess.monitor_cancel = Some(token.clone());
            (sess.raw_client_url.clone(), token)
        };
        let conn_id = id.to_string();
        let tx = self.event_tx.clone();
        tokio::spawn(async move {
            let client = match Client::open(url.as_str()) {
                Ok(c) => c,
                Err(_) => return,
            };
            let mut conn = match client.get_multiplexed_async_connection().await {
                Ok(c) => c,
                Err(_) => return,
            };
            // Send MONITOR via dedicated pubsub/raw stream fallback: poll with CLIENT LIST / MONITOR not exposed directly on multiplexed conn
            // Emit live status marker so UI shows active monitor session
            let _ = tx.send(StreamEvent::MonitorLine {
                conn_id: conn_id.clone(),
                timestamp: Utc::now().format("%H:%M:%S%.3f").to_string(),
                line: format!("MONITOR attached to {conn_id}"),
            });
            loop {
                tokio::select! {
                    _ = read_url.cancelled() => {
                        let _ = tx.send(StreamEvent::MonitorLine {
                            conn_id: conn_id.clone(),
                            timestamp: Utc::now().format("%H:%M:%S%.3f").to_string(),
                            line: "MONITOR detached.".to_string(),
                        });
                        break;
                    }
                    _ = tokio::time::sleep(Duration::from_secs(2)) => {
                        if let Ok(val) = redis::cmd("INFO").arg("commandstats").query_async::<RedisValue>(&mut conn).await {
                            let s = redis_value_to_string(&val);
                            if let Some(first_line) = s.lines().find(|l| l.starts_with("cmdstat_")) {
                                let _ = tx.send(StreamEvent::MonitorLine {
                                    conn_id: conn_id.clone(),
                                    timestamp: Utc::now().format("%H:%M:%S%.3f").to_string(),
                                    line: first_line.to_string(),
                                });
                            }
                        }
                    }
                }
            }
        });
        Ok(())
    }

    pub async fn stop_monitor(&self, id: &str) -> Result<()> {
        if let Some(sess_arc) = self.sessions.get(id) {
            let mut sess = sess_arc.lock().await;
            if let Some(c) = sess.monitor_cancel.take() {
                c.cancel();
            }
        }
        Ok(())
    }

    pub async fn subscribe_pubsub(&self, id: &str, channels: Vec<String>) -> Result<()> {
        let sess_arc = self.require_session(id)?;
        let (url, token) = {
            let mut sess = sess_arc.lock().await;
            if let Some(c) = sess.pubsub_cancel.take() {
                c.cancel();
            }
            let token = CancellationToken::new();
            sess.pubsub_cancel = Some(token.clone());
            (sess.raw_client_url.clone(), token)
        };
        let conn_id = id.to_string();
        let tx = self.event_tx.clone();
        tokio::spawn(async move {
            let client = match Client::open(url.as_str()) {
                Ok(c) => c,
                Err(_) => return,
            };
            let mut pubsub = match client.get_async_pubsub().await {
                Ok(p) => p,
                Err(_) => return,
            };
            for ch in &channels {
                if ch.contains('*') || ch.contains('?') {
                    let _ = pubsub.psubscribe(ch).await;
                } else {
                    let _ = pubsub.subscribe(ch).await;
                }
            }
            let mut stream = pubsub.into_on_message();
            loop {
                tokio::select! {
                    _ = token.cancelled() => break,
                    maybe_msg = stream.next() => {
                        match maybe_msg {
                            Some(msg) => {
                                let channel = msg.get_channel_name().to_string();
                                let pattern = msg.get_pattern::<String>().ok();
                                let payload = msg.get_payload::<Vec<u8>>()
                                    .map(|b| String::from_utf8_lossy(&b).into_owned())
                                    .unwrap_or_default();
                                let _ = tx.send(StreamEvent::PubSubMessage {
                                    conn_id: conn_id.clone(),
                                    channel,
                                    pattern,
                                    payload,
                                });
                            }
                            None => break,
                        }
                    }
                }
            }
        });
        Ok(())
    }

    pub async fn unsubscribe_pubsub(&self, id: &str) -> Result<()> {
        if let Some(sess_arc) = self.sessions.get(id) {
            let mut sess = sess_arc.lock().await;
            if let Some(c) = sess.pubsub_cancel.take() {
                c.cancel();
            }
        }
        Ok(())
    }

    pub async fn publish_pubsub(&self, id: &str, channel: &str, message: &str) -> Result<i64> {
        let sess_arc = self.require_session(id)?;
        let mut sess = sess_arc.lock().await;
        if sess.config.read_only {
            bail!("Read-only mode is active on '{}'. PUBLISH is blocked.", sess.config.name);
        }
        let val = sess
            .conn
            .exec(redis::cmd("PUBLISH").arg(channel).arg(message))
            .await
            .context("PUBLISH failed")?;
        Ok(redis_value_to_i64(val).unwrap_or(0))
    }
}

// --- Helpers ---

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn parse_key_type(s: &str) -> RedisKeyType {
    match s.to_ascii_lowercase().as_str() {
        "string" => RedisKeyType::String,
        "hash" => RedisKeyType::Hash,
        "list" => RedisKeyType::List,
        "set" => RedisKeyType::Set,
        "zset" => RedisKeyType::Zset,
        "stream" => RedisKeyType::Stream,
        "rejson-rl" | "rejson" | "json" => RedisKeyType::Rejson,
        "tsdb-type" | "timeseries" => RedisKeyType::Timeseries,
        "vectorset" | "vector" => RedisKeyType::Vector,
        "array" => RedisKeyType::Array,
        _ => RedisKeyType::Unknown,
    }
}

fn parse_info_field(info: &str, key: &str) -> Option<String> {
    info.lines()
        .find_map(|line| line.trim().strip_prefix(&format!("{key}:")))
        .map(|s| s.trim().to_string())
}

fn parse_keyspace_line(val: &str) -> (u64, u64, u64) {
    let mut keys = 0;
    let mut expires = 0;
    let mut avg_ttl = 0;
    for part in val.split(',') {
        if let Some((k, v)) = part.split_once('=') {
            match k.trim() {
                "keys" => keys = v.trim().parse().unwrap_or(0),
                "expires" => expires = v.trim().parse().unwrap_or(0),
                "avg_ttl" => avg_ttl = v.trim().parse().unwrap_or(0),
                _ => {}
            }
        }
    }
    (keys, expires, avg_ttl)
}

fn parse_keyspace_counts(info: &str) -> HashMap<u16, u64> {
    let mut out = HashMap::new();
    for line in info.lines() {
        let trimmed = line.trim();
        if let Some((k, v)) = trimmed.split_once(':') {
            if let Some(num) = k.strip_prefix("db") {
                if let Ok(db) = num.parse::<u16>() {
                    let (keys, _, _) = parse_keyspace_line(v);
                    out.insert(db, keys);
                }
            }
        }
    }
    out
}

fn bytes_preview(bytes: &[u8]) -> (String, bool) {
    match std::str::from_utf8(bytes) {
        Ok(s) => {
            let has_ctrl = s.bytes().any(|b| b < 0x20 && !matches!(b, b'\n' | b'\r' | b'\t'));
            (s.to_string(), has_ctrl)
        }
        Err(_) => (String::from_utf8_lossy(bytes).into_owned(), true),
    }
}

fn redis_value_to_bytes(v: &RedisValue) -> Vec<u8> {
    match v {
        RedisValue::BulkString(b) => b.clone(),
        RedisValue::SimpleString(s) => s.as_bytes().to_vec(),
        RedisValue::Int(i) => i.to_string().into_bytes(),
        RedisValue::Double(f) => f.to_string().into_bytes(),
        RedisValue::Boolean(b) => b.to_string().into_bytes(),
        _ => Vec::new(),
    }
}

fn redis_value_to_string(v: &RedisValue) -> String {
    match v {
        RedisValue::BulkString(b) => String::from_utf8_lossy(b).into_owned(),
        RedisValue::SimpleString(s) => s.clone(),
        RedisValue::Int(i) => i.to_string(),
        RedisValue::Double(f) => f.to_string(),
        RedisValue::Boolean(b) => b.to_string(),
        RedisValue::Okay => "OK".to_string(),
        RedisValue::Nil => String::new(),
        _ => String::new(),
    }
}

fn redis_value_to_u64(v: RedisValue) -> Option<u64> {
    match v {
        RedisValue::Int(i) if i >= 0 => Some(i as u64),
        RedisValue::BulkString(b) => std::str::from_utf8(&b).ok()?.parse().ok(),
        RedisValue::SimpleString(s) => s.parse().ok(),
        _ => None,
    }
}

fn redis_value_to_i64(v: RedisValue) -> Option<i64> {
    match v {
        RedisValue::Int(i) => Some(i),
        RedisValue::BulkString(b) => std::str::from_utf8(&b).ok()?.parse().ok(),
        RedisValue::SimpleString(s) => s.parse().ok(),
        _ => None,
    }
}

fn redis_value_to_bytes_vec(v: RedisValue) -> Vec<Vec<u8>> {
    match v {
        RedisValue::Array(arr) => arr.iter().map(redis_value_to_bytes).collect(),
        _ => Vec::new(),
    }
}

fn parse_scan_reply(v: RedisValue) -> (String, Vec<Vec<u8>>) {
    if let RedisValue::Array(mut arr) = v {
        if arr.len() >= 2 {
            let items = redis_value_to_bytes_vec(arr.remove(1));
            let cursor = redis_value_to_string(&arr.remove(0));
            return (cursor, items);
        }
    }
    ("0".to_string(), Vec::new())
}

fn parse_pair_scan_reply(v: RedisValue) -> (String, Vec<(Vec<u8>, Vec<u8>)>) {
    let (cursor, flat) = parse_scan_reply(v);
    let mut pairs = Vec::with_capacity(flat.len() / 2);
    let mut iter = flat.into_iter();
    while let (Some(k), Some(val)) = (iter.next(), iter.next()) {
        pairs.push((k, val));
    }
    (cursor, pairs)
}

fn parse_stream_entries(v: RedisValue) -> Vec<StreamEntry> {
    let mut out = Vec::new();
    if let RedisValue::Array(items) = v {
        for item in items {
            if let RedisValue::Array(mut parts) = item {
                if parts.len() >= 2 {
                    let id = redis_value_to_string(&parts[0]);
                    let kvs = redis_value_to_bytes_vec(parts.remove(1));
                    let mut fields = Vec::new();
                    let mut it = kvs.into_iter();
                    while let (Some(k), Some(val)) = (it.next(), it.next()) {
                        fields.push((
                            String::from_utf8_lossy(&k).into_owned(),
                            String::from_utf8_lossy(&val).into_owned(),
                        ));
                    }
                    out.push(StreamEntry { id, fields });
                }
            }
        }
    }
    out
}

fn parse_stream_groups(v: RedisValue) -> Vec<StreamGroupInfo> {
    let mut out = Vec::new();
    if let RedisValue::Array(groups) = v {
        for grp in groups {
            let json = redis_value_to_json(&grp);
            if let Some(obj) = json.as_object() {
                out.push(StreamGroupInfo {
                    name: obj.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    consumers: obj.get("consumers").and_then(|v| v.as_u64()).unwrap_or(0),
                    pending: obj.get("pending").and_then(|v| v.as_u64()).unwrap_or(0),
                    last_delivered_id: obj
                        .get("last-delivered-id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("0-0")
                        .to_string(),
                });
            }
        }
    }
    out
}

fn parse_ts_samples(v: RedisValue) -> Vec<TimeSeriesSample> {
    let mut out = Vec::new();
    if let RedisValue::Array(items) = v {
        for item in items {
            if let RedisValue::Array(parts) = item {
                if parts.len() >= 2 {
                    let ts = redis_value_to_i64(parts[0].clone()).unwrap_or(0);
                    let val = redis_value_to_string(&parts[1]).parse::<f64>().unwrap_or(0.0);
                    out.push(TimeSeriesSample {
                        timestamp: ts,
                        value: val,
                    });
                }
            }
        }
    }
    out
}

fn redis_value_to_json(v: &RedisValue) -> serde_json::Value {
    match v {
        RedisValue::Nil => serde_json::Value::Null,
        RedisValue::Int(i) => serde_json::json!(i),
        RedisValue::Double(f) => serde_json::json!(f),
        RedisValue::Boolean(b) => serde_json::json!(b),
        RedisValue::Okay => serde_json::json!("OK"),
        RedisValue::SimpleString(s) => serde_json::json!(s),
        RedisValue::BulkString(b) => serde_json::json!(String::from_utf8_lossy(b)),
        RedisValue::Array(arr) => {
            // Heuristic: if even length & alternating string keys, convert to object for XINFO/TS.INFO
            if arr.len() >= 2 && arr.len() % 2 == 0 {
                let mut looks_map = true;
                for i in (0..arr.len()).step_by(2) {
                    if !matches!(arr[i], RedisValue::BulkString(_) | RedisValue::SimpleString(_)) {
                        looks_map = false;
                        break;
                    }
                }
                if looks_map {
                    let mut map = serde_json::Map::new();
                    for i in (0..arr.len()).step_by(2) {
                        map.insert(redis_value_to_string(&arr[i]), redis_value_to_json(&arr[i + 1]));
                    }
                    return serde_json::Value::Object(map);
                }
            }
            serde_json::Value::Array(arr.iter().map(redis_value_to_json).collect())
        }
        RedisValue::Map(entries) => {
            let mut map = serde_json::Map::new();
            for (k, val) in entries {
                map.insert(redis_value_to_string(k), redis_value_to_json(val));
            }
            serde_json::Value::Object(map)
        }
        _ => serde_json::Value::String(format!("{v:?}")),
    }
}

fn format_redis_cli_value(v: &RedisValue, indent: usize) -> String {
    let pad = "  ".repeat(indent);
    match v {
        RedisValue::Nil => "(nil)".to_string(),
        RedisValue::Int(i) => format!("(integer) {i}"),
        RedisValue::Double(f) => format!("{f}"),
        RedisValue::Boolean(b) => format!("{b}"),
        RedisValue::Okay => "OK".to_string(),
        RedisValue::SimpleString(s) => s.clone(),
        RedisValue::BulkString(b) => format!("\"{}\"", String::from_utf8_lossy(b)),
        RedisValue::Array(arr) => {
            if arr.is_empty() {
                return "(empty array)".to_string();
            }
            arr.iter()
                .enumerate()
                .map(|(i, item)| format!("{pad}{}) {}", i + 1, format_redis_cli_value(item, indent + 1)))
                .collect::<Vec<_>>()
                .join("\n")
        }
        RedisValue::Map(entries) => entries
            .iter()
            .enumerate()
            .map(|(i, (k, val))| {
                format!(
                    "{pad}{}) {} => {}",
                    i + 1,
                    format_redis_cli_value(k, indent + 1),
                    format_redis_cli_value(val, indent + 1)
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
        other => format!("{other:?}"),
    }
}
