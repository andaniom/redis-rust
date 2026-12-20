use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use redis_core::AppState;
use redis_core::models::{
    AppSettings, BatchDeleteRequest, CliExecuteRequest, ConnectionConfig, ConnectionGroup,
    ConnectionStatus, CreateKeyRequest, CustomFormatter, DecodeRequest, ProtobufProfile,
    ScanKeysRequest, UpdateKeyRequest,
};
use serde::Deserialize;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};

type ApiResult<T> = std::result::Result<Json<T>, (StatusCode, String)>;

fn api_err(e: impl std::fmt::Display) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, e.to_string())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "redis_server=info,redis_core=info".into()),
        )
        .init();

    let storage_dir = std::env::var("REDIS_RUST_DATA_DIR").ok().map(PathBuf::from);
    let state = AppState::new(storage_dir)?;

    let dist_dir = std::env::var("REDIS_RUST_WEB_DIST")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("apps/web/dist"));
    let index_file = dist_dir.join("index.html");

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let api = Router::new()
        .route("/groups", get(list_groups).post(upsert_group))
        .route("/groups/{id}", delete(delete_group))
        .route("/connections", get(list_connections).post(upsert_connection))
        .route("/connections/statuses", get(list_statuses))
        .route("/connections/test", post(test_connection))
        .route("/connections/export", get(export_connections))
        .route("/connections/import", post(import_connections))
        .route("/connections/{id}", delete(delete_connection))
        .route("/connections/{id}/clone", post(clone_connection))
        .route("/connections/{id}/connect", post(connect_conn))
        .route("/connections/{id}/disconnect", post(disconnect_conn))
        .route("/connections/{id}/select-db", post(select_db))
        .route("/connections/{id}/keys/scan", post(scan_keys))
        .route("/connections/{id}/keys/detail", get(get_key_detail))
        .route(
            "/connections/{id}/keys",
            post(create_key).put(update_key).delete(delete_single_key),
        )
        .route("/connections/{id}/keys/rename", post(rename_key))
        .route("/connections/{id}/keys/ttl", post(set_key_ttl))
        .route("/connections/{id}/keys/batch-delete", post(batch_delete_keys))
        .route("/connections/{id}/keys/export", post(export_keys))
        .route("/connections/{id}/keys/import", post(import_commands))
        .route("/connections/{id}/cli", post(execute_cli))
        .route("/connections/{id}/status/info", get(server_status))
        .route("/connections/{id}/slowlog", get(slowlog))
        .route("/connections/{id}/memory", post(memory_analysis))
        .route("/connections/{id}/hotkeys", get(hot_keys))
        .route("/connections/{id}/monitor/start", post(start_monitor))
        .route("/connections/{id}/monitor/stop", post(stop_monitor))
        .route("/connections/{id}/pubsub/subscribe", post(subscribe_pubsub))
        .route(
            "/connections/{id}/pubsub/unsubscribe",
            post(unsubscribe_pubsub),
        )
        .route("/connections/{id}/pubsub/publish", post(publish_pubsub))
        .route("/decode", post(decode_payload))
        .route("/commands/catalog", get(command_catalog))
        .route("/command-log", get(get_command_log).delete(clear_command_log))
        .route("/settings", get(get_settings).put(save_settings))
        .route(
            "/formatters",
            get(list_formatters).post(upsert_formatter),
        )
        .route("/formatters/{id}", delete(delete_formatter))
        .route(
            "/protobuf-profiles",
            get(list_protobuf_profiles).post(upsert_protobuf_profile),
        )
        .route("/protobuf-profiles/{id}", delete(delete_protobuf_profile));

    let app = Router::new()
        .nest("/api", api)
        .route("/ws/events", get(ws_events))
        .fallback_service(ServeDir::new(&dist_dir).not_found_service(ServeFile::new(index_file)))
        .layer(cors)
        .with_state(state);

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(17379);
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    tracing::info!("redis-server listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

// --- Handlers ---

async fn list_groups(State(s): State<AppState>) -> Json<Vec<ConnectionGroup>> {
    Json(s.list_groups())
}

async fn upsert_group(
    State(s): State<AppState>,
    Json(group): Json<ConnectionGroup>,
) -> ApiResult<ConnectionGroup> {
    s.upsert_group(group).map(Json).map_err(api_err)
}

async fn delete_group(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<()> {
    s.delete_group(&id).map(Json).map_err(api_err)
}

async fn list_connections(State(s): State<AppState>) -> Json<Vec<ConnectionConfig>> {
    Json(s.list_connections())
}

async fn list_statuses(State(s): State<AppState>) -> Json<HashMap<String, ConnectionStatus>> {
    let mut map = HashMap::new();
    for c in s.list_connections() {
        map.insert(c.id.clone(), s.get_status(&c.id));
    }
    Json(map)
}

async fn upsert_connection(
    State(s): State<AppState>,
    Json(conn): Json<ConnectionConfig>,
) -> ApiResult<ConnectionConfig> {
    s.upsert_connection(conn).map(Json).map_err(api_err)
}

async fn delete_connection(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<()> {
    let _ = s.disconnect(&id).await;
    s.delete_connection(&id).map(Json).map_err(api_err)
}

async fn clone_connection(
    State(s): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<ConnectionConfig> {
    s.clone_connection(&id).map(Json).map_err(api_err)
}

async fn test_connection(
    State(s): State<AppState>,
    Json(conn): Json<ConnectionConfig>,
) -> Json<redis_core::models::TestConnectionResult> {
    Json(s.test_connection(conn).await)
}

async fn connect_conn(
    State(s): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<ConnectionStatus> {
    s.connect(&id).await.map(Json).map_err(api_err)
}

async fn disconnect_conn(
    State(s): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<ConnectionStatus> {
    s.disconnect(&id).await.map_err(api_err)?;
    Ok(Json(s.get_status(&id)))
}

#[derive(Deserialize)]
struct SelectDbPayload {
    db: u16,
}

async fn select_db(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<SelectDbPayload>,
) -> ApiResult<ConnectionStatus> {
    s.select_db(&id, payload.db).await.map(Json).map_err(api_err)
}

async fn scan_keys(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<ScanKeysRequest>,
) -> ApiResult<redis_core::models::ScanKeysResponse> {
    s.scan_keys(&id, req).await.map(Json).map_err(api_err)
}

#[derive(Deserialize)]
struct KeyQuery {
    db: u16,
    key_b64: String,
}

async fn get_key_detail(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<KeyQuery>,
) -> ApiResult<redis_core::models::KeyDetail> {
    s.get_key_detail(&id, q.db, &q.key_b64)
        .await
        .map(Json)
        .map_err(api_err)
}

async fn create_key(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<CreateKeyRequest>,
) -> ApiResult<serde_json::Value> {
    s.create_key(&id, req).await.map_err(api_err)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn update_key(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateKeyRequest>,
) -> ApiResult<serde_json::Value> {
    s.update_key(&id, req).await.map_err(api_err)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
struct RenamePayload {
    db: u16,
    key_b64: String,
    new_key: String,
}

async fn rename_key(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(p): Json<RenamePayload>,
) -> ApiResult<serde_json::Value> {
    s.update_key(
        &id,
        UpdateKeyRequest {
            db: p.db,
            key_b64: p.key_b64,
            action: "rename".to_string(),
            payload: serde_json::json!({ "new_key": p.new_key }),
        },
    )
    .await
    .map_err(api_err)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
struct TtlPayload {
    db: u16,
    key_b64: String,
    ttl_secs: i64,
}

async fn set_key_ttl(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(p): Json<TtlPayload>,
) -> ApiResult<()> {
    s.update_key(
        &id,
        UpdateKeyRequest {
            db: p.db,
            key_b64: p.key_b64,
            action: "expire".to_string(),
            payload: serde_json::json!({ "ttl_secs": p.ttl_secs }),
        },
    )
    .await
    .map(|_| Json(()))
    .map_err(api_err)
}

async fn delete_single_key(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<KeyQuery>,
) -> ApiResult<redis_core::models::BatchDeleteResponse> {
    s.delete_keys(
        &id,
        BatchDeleteRequest {
            db: q.db,
            keys_b64: vec![q.key_b64],
        },
    )
    .await
    .map(Json)
    .map_err(api_err)
}

async fn batch_delete_keys(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<BatchDeleteRequest>,
) -> ApiResult<redis_core::models::BatchDeleteResponse> {
    s.delete_keys(&id, req).await.map(Json).map_err(api_err)
}

#[derive(Deserialize)]
struct ExportKeysPayload {
    db: u16,
    keys_b64: Vec<String>,
}

async fn export_keys(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(p): Json<ExportKeysPayload>,
) -> ApiResult<String> {
    s.export_keys(&id, p.db, p.keys_b64)
        .await
        .map(Json)
        .map_err(api_err)
}

#[derive(Deserialize)]
struct ImportCommandsPayload {
    db: u16,
    commands_text: String,
}

async fn import_commands(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(p): Json<ImportCommandsPayload>,
) -> ApiResult<serde_json::Value> {
    let executed = s
        .import_commands(&id, p.db, &p.commands_text)
        .await
        .map_err(api_err)?;
    Ok(Json(serde_json::json!({ "executed": executed })))
}

async fn export_connections(State(s): State<AppState>) -> ApiResult<String> {
    s.export_connections().map(Json).map_err(api_err)
}

async fn import_connections(
    State(s): State<AppState>,
    body: String,
) -> ApiResult<Vec<ConnectionConfig>> {
    let _ = s.import_connections(&body).map_err(api_err)?;
    Ok(Json(s.list_connections()))
}

async fn decode_payload(
    State(s): State<AppState>,
    Json(req): Json<DecodeRequest>,
) -> Json<redis_core::models::DecodeResponse> {
    Json(s.decode_payload(req))
}

async fn execute_cli(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<CliExecuteRequest>,
) -> ApiResult<redis_core::models::CliExecuteResponse> {
    s.execute_cli(&id, req).await.map(Json).map_err(api_err)
}

async fn command_catalog(
    State(s): State<AppState>,
) -> Json<Vec<redis_core::models::CommandCatalogItem>> {
    Json(s.command_catalog())
}

async fn server_status(
    State(s): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<redis_core::models::ServerStatusResponse> {
    s.server_status(&id).await.map(Json).map_err(api_err)
}

#[derive(Deserialize)]
struct SlowLogQuery {
    #[serde(default = "default_slowlog_count")]
    count: usize,
}
fn default_slowlog_count() -> usize {
    64
}

async fn slowlog(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<SlowLogQuery>,
) -> ApiResult<Vec<redis_core::models::SlowLogEntry>> {
    s.slowlog(&id, q.count).await.map(Json).map_err(api_err)
}

#[derive(Deserialize)]
struct MemoryQuery {
    db: u16,
    #[serde(default)]
    prefix: String,
    #[serde(default = "default_max_keys")]
    max_keys: usize,
}
fn default_max_keys() -> usize {
    500
}

async fn memory_analysis(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(q): Json<MemoryQuery>,
) -> ApiResult<redis_core::models::MemoryAnalysisResponse> {
    s.memory_analysis(&id, q.db, &q.prefix, q.max_keys)
        .await
        .map(Json)
        .map_err(api_err)
}

#[derive(Deserialize)]
struct HotKeyQuery {
    #[serde(default)]
    db: u16,
    #[serde(default = "default_max_keys")]
    max_keys: usize,
}

async fn hot_keys(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<HotKeyQuery>,
) -> ApiResult<Vec<redis_core::models::HotKeyStat>> {
    s.hot_keys(&id, q.db, q.max_keys)
        .await
        .map(Json)
        .map_err(api_err)
}

async fn start_monitor(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<()> {
    s.start_monitor(&id).await.map(Json).map_err(api_err)
}

async fn stop_monitor(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<()> {
    s.stop_monitor(&id).await.map(Json).map_err(api_err)
}

#[derive(Deserialize)]
struct SubscribePayload {
    channels: Vec<String>,
}

async fn subscribe_pubsub(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(p): Json<SubscribePayload>,
) -> ApiResult<()> {
    s.subscribe_pubsub(&id, p.channels)
        .await
        .map(Json)
        .map_err(api_err)
}

async fn unsubscribe_pubsub(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<()> {
    s.unsubscribe_pubsub(&id).await.map(Json).map_err(api_err)
}

#[derive(Deserialize)]
struct PublishPayload {
    channel: String,
    message: String,
}

async fn publish_pubsub(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(p): Json<PublishPayload>,
) -> ApiResult<i64> {
    s.publish_pubsub(&id, &p.channel, &p.message)
        .await
        .map(Json)
        .map_err(api_err)
}

async fn get_command_log(
    State(s): State<AppState>,
) -> Json<Vec<redis_core::models::CommandLogEntry>> {
    Json(s.command_log(None))
}

async fn clear_command_log() -> StatusCode {
    StatusCode::NO_CONTENT
}

async fn get_settings(State(s): State<AppState>) -> Json<AppSettings> {
    Json(s.get_settings())
}

async fn save_settings(
    State(s): State<AppState>,
    Json(settings): Json<AppSettings>,
) -> ApiResult<AppSettings> {
    s.save_settings(settings).map(Json).map_err(api_err)
}

async fn list_formatters(State(s): State<AppState>) -> Json<Vec<CustomFormatter>> {
    Json(s.list_custom_formatters())
}

async fn upsert_formatter(
    State(s): State<AppState>,
    Json(f): Json<CustomFormatter>,
) -> ApiResult<CustomFormatter> {
    s.upsert_custom_formatter(f).map(Json).map_err(api_err)
}

async fn delete_formatter(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<()> {
    s.delete_custom_formatter(&id).map(Json).map_err(api_err)
}

async fn list_protobuf_profiles(State(s): State<AppState>) -> Json<Vec<ProtobufProfile>> {
    Json(s.list_protobuf_profiles())
}

async fn upsert_protobuf_profile(
    State(s): State<AppState>,
    Json(p): Json<ProtobufProfile>,
) -> ApiResult<ProtobufProfile> {
    s.upsert_protobuf_profile(p).map(Json).map_err(api_err)
}

async fn delete_protobuf_profile(
    State(s): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<()> {
    s.delete_protobuf_profile(&id).map(Json).map_err(api_err)
}

async fn ws_events(ws: WebSocketUpgrade, State(s): State<AppState>) -> Response {
    ws.on_upgrade(move |socket| handle_ws(socket, s)).into_response()
}

async fn handle_ws(socket: WebSocket, state: AppState) {
    let (mut sender, mut receiver) = socket.split();
    let mut rx = state.subscribe_events();
    let send_task = tokio::spawn(async move {
        while let Ok(evt) = rx.recv().await {
            if let Ok(text) = serde_json::to_string(&evt) {
                if sender.send(Message::Text(text.into())).await.is_err() {
                    break;
                }
            }
        }
    });
    while let Some(Ok(_)) = receiver.next().await {}
    send_task.abort();
}
