#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use redis_core::AppState;
use redis_core::models::{
    AppSettings, BatchDeleteRequest, BatchDeleteResponse, CliExecuteRequest, CliExecuteResponse,
    CommandCatalogItem, CommandLogEntry, ConnectionConfig, ConnectionGroup, ConnectionStatus,
    CreateKeyRequest, CustomFormatter, DecodeRequest, DecodeResponse, HotKeyStat, KeyDetail,
    MemoryAnalysisResponse, ProtobufProfile, ScanKeysRequest, ScanKeysResponse,
    ServerStatusResponse, SlowLogEntry, TestConnectionResult, UpdateKeyRequest,
};
use tauri::{Emitter, Manager, State};

type CmdResult<T> = std::result::Result<T, String>;

fn err_str(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
fn list_groups(state: State<'_, AppState>) -> Vec<ConnectionGroup> {
    state.list_groups()
}

#[tauri::command]
fn upsert_group(state: State<'_, AppState>, group: ConnectionGroup) -> CmdResult<ConnectionGroup> {
    state.upsert_group(group).map_err(err_str)
}

#[tauri::command]
fn delete_group(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.delete_group(&id).map_err(err_str)
}

#[tauri::command]
fn list_connections(state: State<'_, AppState>) -> Vec<ConnectionConfig> {
    state.list_connections()
}

#[tauri::command]
fn upsert_connection(
    state: State<'_, AppState>,
    conn: ConnectionConfig,
) -> CmdResult<ConnectionConfig> {
    state.upsert_connection(conn).map_err(err_str)
}

#[tauri::command]
fn clone_connection(state: State<'_, AppState>, id: String) -> CmdResult<ConnectionConfig> {
    state.clone_connection(&id).map_err(err_str)
}

#[tauri::command]
fn delete_connection(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.delete_connection(&id).map_err(err_str)
}

#[tauri::command]
fn export_connections(state: State<'_, AppState>) -> CmdResult<String> {
    state.export_connections().map_err(err_str)
}

#[tauri::command]
fn import_connections(state: State<'_, AppState>, json_text: String) -> CmdResult<usize> {
    state.import_connections(&json_text).map_err(err_str)
}

#[tauri::command]
async fn test_connection(
    state: State<'_, AppState>,
    conn: ConnectionConfig,
) -> CmdResult<TestConnectionResult> {
    Ok(state.test_connection(conn).await)
}

#[tauri::command]
async fn connect(state: State<'_, AppState>, id: String) -> CmdResult<ConnectionStatus> {
    state.connect(&id).await.map_err(err_str)
}

#[tauri::command]
async fn disconnect(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.disconnect(&id).await.map_err(err_str)
}

#[tauri::command]
fn get_status(state: State<'_, AppState>, id: String) -> ConnectionStatus {
    state.get_status(&id)
}

#[tauri::command]
async fn select_db(state: State<'_, AppState>, id: String, db: u16) -> CmdResult<ConnectionStatus> {
    state.select_db(&id, db).await.map_err(err_str)
}

#[tauri::command]
async fn scan_keys(
    state: State<'_, AppState>,
    id: String,
    req: ScanKeysRequest,
) -> CmdResult<ScanKeysResponse> {
    state.scan_keys(&id, req).await.map_err(err_str)
}

#[tauri::command]
async fn get_key_detail(
    state: State<'_, AppState>,
    id: String,
    db: u16,
    key_b64: String,
) -> CmdResult<KeyDetail> {
    state.get_key_detail(&id, db, &key_b64).await.map_err(err_str)
}

#[tauri::command]
async fn create_key(
    state: State<'_, AppState>,
    id: String,
    req: CreateKeyRequest,
) -> CmdResult<()> {
    state.create_key(&id, req).await.map_err(err_str)
}

#[tauri::command]
async fn update_key(
    state: State<'_, AppState>,
    id: String,
    req: UpdateKeyRequest,
) -> CmdResult<()> {
    state.update_key(&id, req).await.map_err(err_str)
}

#[tauri::command]
async fn delete_keys(
    state: State<'_, AppState>,
    id: String,
    req: BatchDeleteRequest,
) -> CmdResult<BatchDeleteResponse> {
    state.delete_keys(&id, req).await.map_err(err_str)
}

#[tauri::command]
async fn export_keys(
    state: State<'_, AppState>,
    id: String,
    db: u16,
    keys_b64: Vec<String>,
) -> CmdResult<String> {
    state.export_keys(&id, db, keys_b64).await.map_err(err_str)
}

#[tauri::command]
async fn import_commands(
    state: State<'_, AppState>,
    id: String,
    db: u16,
    commands_text: String,
) -> CmdResult<usize> {
    state
        .import_commands(&id, db, &commands_text)
        .await
        .map_err(err_str)
}

#[tauri::command]
fn decode_payload(state: State<'_, AppState>, req: DecodeRequest) -> DecodeResponse {
    state.decode_payload(req)
}

#[tauri::command]
async fn execute_cli(
    state: State<'_, AppState>,
    id: String,
    req: CliExecuteRequest,
) -> CmdResult<CliExecuteResponse> {
    state.execute_cli(&id, req).await.map_err(err_str)
}

#[tauri::command]
fn command_catalog(state: State<'_, AppState>) -> Vec<CommandCatalogItem> {
    state.command_catalog()
}

#[tauri::command]
async fn server_status(state: State<'_, AppState>, id: String) -> CmdResult<ServerStatusResponse> {
    state.server_status(&id).await.map_err(err_str)
}

#[tauri::command]
async fn slowlog(
    state: State<'_, AppState>,
    id: String,
    count: usize,
) -> CmdResult<Vec<SlowLogEntry>> {
    state.slowlog(&id, count).await.map_err(err_str)
}

#[tauri::command]
async fn memory_analysis(
    state: State<'_, AppState>,
    id: String,
    db: u16,
    prefix: String,
    max_keys: usize,
) -> CmdResult<MemoryAnalysisResponse> {
    state
        .memory_analysis(&id, db, &prefix, max_keys)
        .await
        .map_err(err_str)
}

#[tauri::command]
async fn hot_keys(
    state: State<'_, AppState>,
    id: String,
    db: u16,
    max_keys: usize,
) -> CmdResult<Vec<HotKeyStat>> {
    state.hot_keys(&id, db, max_keys).await.map_err(err_str)
}

#[tauri::command]
fn command_log(state: State<'_, AppState>, conn_id: Option<String>) -> Vec<CommandLogEntry> {
    state.command_log(conn_id.as_deref())
}

#[tauri::command]
async fn start_monitor(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.start_monitor(&id).await.map_err(err_str)
}

#[tauri::command]
async fn stop_monitor(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.stop_monitor(&id).await.map_err(err_str)
}

#[tauri::command]
async fn subscribe_pubsub(
    state: State<'_, AppState>,
    id: String,
    channels: Vec<String>,
) -> CmdResult<()> {
    state.subscribe_pubsub(&id, channels).await.map_err(err_str)
}

#[tauri::command]
async fn unsubscribe_pubsub(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.unsubscribe_pubsub(&id).await.map_err(err_str)
}

#[tauri::command]
async fn publish_pubsub(
    state: State<'_, AppState>,
    id: String,
    channel: String,
    message: String,
) -> CmdResult<i64> {
    state
        .publish_pubsub(&id, &channel, &message)
        .await
        .map_err(err_str)
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> AppSettings {
    state.get_settings()
}

#[tauri::command]
fn save_settings(state: State<'_, AppState>, settings: AppSettings) -> CmdResult<AppSettings> {
    state.save_settings(settings).map_err(err_str)
}

#[tauri::command]
fn list_custom_formatters(state: State<'_, AppState>) -> Vec<CustomFormatter> {
    state.list_custom_formatters()
}

#[tauri::command]
fn upsert_custom_formatter(
    state: State<'_, AppState>,
    formatter: CustomFormatter,
) -> CmdResult<CustomFormatter> {
    state.upsert_custom_formatter(formatter).map_err(err_str)
}

#[tauri::command]
fn delete_custom_formatter(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.delete_custom_formatter(&id).map_err(err_str)
}

#[tauri::command]
fn list_protobuf_profiles(state: State<'_, AppState>) -> Vec<ProtobufProfile> {
    state.list_protobuf_profiles()
}

#[tauri::command]
fn upsert_protobuf_profile(
    state: State<'_, AppState>,
    profile: ProtobufProfile,
) -> CmdResult<ProtobufProfile> {
    state.upsert_protobuf_profile(profile).map_err(err_str)
}

#[tauri::command]
fn delete_protobuf_profile(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.delete_protobuf_profile(&id).map_err(err_str)
}

fn main() {
    let app_state = AppState::new(None).expect("Failed to initialize redis-core AppState");
    let rx_state = app_state.clone();

    tauri::Builder::default()
        .manage(app_state)
        .setup(move |app| {
            let handle = app.handle().clone();
            let mut rx = rx_state.subscribe_events();
            tauri::async_runtime::spawn(async move {
                while let Ok(evt) = rx.recv().await {
                    let _ = handle.emit("redis-rust-event", evt);
                }
            });
            let _ = app.get_webview_window("main");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_groups,
            upsert_group,
            delete_group,
            list_connections,
            upsert_connection,
            clone_connection,
            delete_connection,
            export_connections,
            import_connections,
            test_connection,
            connect,
            disconnect,
            get_status,
            select_db,
            scan_keys,
            get_key_detail,
            create_key,
            update_key,
            delete_keys,
            export_keys,
            import_commands,
            decode_payload,
            execute_cli,
            command_catalog,
            server_status,
            slowlog,
            memory_analysis,
            hot_keys,
            command_log,
            start_monitor,
            stop_monitor,
            subscribe_pubsub,
            unsubscribe_pubsub,
            publish_pubsub,
            get_settings,
            save_settings,
            list_custom_formatters,
            upsert_custom_formatter,
            delete_custom_formatter,
            list_protobuf_profiles,
            upsert_protobuf_profile,
            delete_protobuf_profile,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
