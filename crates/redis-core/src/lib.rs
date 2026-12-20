pub mod client;
pub mod commands;
pub mod decoders;
pub mod models;
pub mod ssh;
pub mod storage;

use crate::client::ConnectionManager;
use crate::commands::command_catalog as build_command_catalog;
use crate::decoders::decode_payload as run_decode_payload;
use crate::models::{
    AppSettings, BatchDeleteRequest, BatchDeleteResponse, CliExecuteRequest, CliExecuteResponse,
    CommandCatalogItem, CommandLogEntry, ConnectionConfig, ConnectionGroup, ConnectionStatus,
    CreateKeyRequest, CustomFormatter, DecodeRequest, DecodeResponse, HotKeyStat, KeyDetail,
    MemoryAnalysisResponse, ProtobufProfile, ScanKeysRequest, ScanKeysResponse,
    ServerStatusResponse, SlowLogEntry, StreamEvent, TestConnectionResult, UpdateKeyRequest,
};
use crate::storage::Storage;
use anyhow::Result;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::broadcast;

#[derive(Clone)]
pub struct AppState {
    storage: Arc<Storage>,
    manager: Arc<ConnectionManager>,
    event_tx: broadcast::Sender<StreamEvent>,
}

impl AppState {
    pub fn new(storage_dir: Option<PathBuf>) -> Result<Self> {
        let storage = Arc::new(Storage::new(storage_dir)?);
        let (event_tx, _) = broadcast::channel(512);
        let manager = Arc::new(ConnectionManager::new(event_tx.clone()));
        Ok(Self {
            storage,
            manager,
            event_tx,
        })
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<StreamEvent> {
        self.event_tx.subscribe()
    }

    // --- Groups & Connections ---

    pub fn list_groups(&self) -> Vec<ConnectionGroup> {
        self.storage.list_groups()
    }

    pub fn upsert_group(&self, group: ConnectionGroup) -> Result<ConnectionGroup> {
        self.storage.upsert_group(group)
    }

    pub fn delete_group(&self, id: &str) -> Result<()> {
        self.storage.delete_group(id)
    }

    pub fn list_connections(&self) -> Vec<ConnectionConfig> {
        self.storage.list_connections()
    }

    pub fn upsert_connection(&self, conn: ConnectionConfig) -> Result<ConnectionConfig> {
        self.storage.upsert_connection(conn)
    }

    pub fn clone_connection(&self, id: &str) -> Result<ConnectionConfig> {
        self.storage.clone_connection(id)
    }

    pub fn delete_connection(&self, id: &str) -> Result<()> {
        self.storage.delete_connection(id)
    }

    pub fn export_connections(&self) -> Result<String> {
        self.storage.export_connections()
    }

    pub fn import_connections(&self, json_text: &str) -> Result<usize> {
        Ok(self.storage.import_connections(json_text)?.len())
    }

    // --- Settings, Formatters & Protobuf ---

    pub fn get_settings(&self) -> AppSettings {
        self.storage.get_settings()
    }

    pub fn save_settings(&self, settings: AppSettings) -> Result<AppSettings> {
        self.storage.save_settings(settings)
    }

    pub fn list_custom_formatters(&self) -> Vec<CustomFormatter> {
        self.storage.list_custom_formatters()
    }

    pub fn upsert_custom_formatter(&self, formatter: CustomFormatter) -> Result<CustomFormatter> {
        self.storage.upsert_custom_formatter(formatter)
    }

    pub fn delete_custom_formatter(&self, id: &str) -> Result<()> {
        self.storage.delete_custom_formatter(id)
    }

    pub fn list_protobuf_profiles(&self) -> Vec<ProtobufProfile> {
        self.storage.list_protobuf_profiles()
    }

    pub fn upsert_protobuf_profile(&self, profile: ProtobufProfile) -> Result<ProtobufProfile> {
        self.storage.upsert_protobuf_profile(profile)
    }

    pub fn delete_protobuf_profile(&self, id: &str) -> Result<()> {
        self.storage.delete_protobuf_profile(id)
    }

    // --- Live Redis Operations ---

    pub async fn test_connection(&self, conn: ConnectionConfig) -> TestConnectionResult {
        self.manager.test_connection(conn).await
    }

    pub async fn connect(&self, id: &str) -> Result<ConnectionStatus> {
        let conn = self
            .storage
            .get_connection(id)
            .ok_or_else(|| anyhow::anyhow!("Connection '{id}' not found"))?;
        self.manager.connect(conn).await
    }

    pub async fn disconnect(&self, id: &str) -> Result<()> {
        self.manager.disconnect(id).await
    }

    pub fn get_status(&self, id: &str) -> ConnectionStatus {
        self.manager.get_status(id)
    }

    pub async fn select_db(&self, id: &str, db: u16) -> Result<ConnectionStatus> {
        self.manager.select_db(id, db).await
    }

    pub async fn scan_keys(&self, id: &str, req: ScanKeysRequest) -> Result<ScanKeysResponse> {
        self.manager.scan_keys(id, req).await
    }

    pub async fn get_key_detail(&self, id: &str, db: u16, key_b64: &str) -> Result<KeyDetail> {
        self.manager.get_key_detail(id, db, key_b64).await
    }

    pub async fn create_key(&self, id: &str, req: CreateKeyRequest) -> Result<()> {
        self.manager.create_key(id, req).await
    }

    pub async fn update_key(&self, id: &str, req: UpdateKeyRequest) -> Result<()> {
        self.manager.update_key(id, req).await
    }

    pub async fn delete_keys(&self, id: &str, req: BatchDeleteRequest) -> Result<BatchDeleteResponse> {
        self.manager.delete_keys(id, req).await
    }

    pub async fn export_keys(&self, id: &str, db: u16, keys_b64: Vec<String>) -> Result<String> {
        self.manager.export_keys(id, db, keys_b64).await
    }

    pub async fn import_commands(&self, id: &str, db: u16, commands_text: &str) -> Result<usize> {
        self.manager.import_commands(id, db, commands_text).await
    }

    pub fn decode_payload(&self, req: DecodeRequest) -> DecodeResponse {
        let formatters = self.storage.list_custom_formatters();
        let profiles = self.storage.list_protobuf_profiles();
        let settings = self.storage.get_settings();
        run_decode_payload(&req, &formatters, &profiles, settings.over_size_mb)
    }

    pub async fn execute_cli(&self, id: &str, req: CliExecuteRequest) -> Result<CliExecuteResponse> {
        self.manager.execute_cli(id, req).await
    }

    pub fn command_catalog(&self) -> Vec<CommandCatalogItem> {
        build_command_catalog()
    }

    pub async fn server_status(&self, id: &str) -> Result<ServerStatusResponse> {
        self.manager.server_status(id).await
    }

    pub async fn slowlog(&self, id: &str, count: usize) -> Result<Vec<SlowLogEntry>> {
        self.manager.slowlog(id, count).await
    }

    pub async fn memory_analysis(
        &self,
        id: &str,
        db: u16,
        prefix: &str,
        max_keys: usize,
    ) -> Result<MemoryAnalysisResponse> {
        self.manager.memory_analysis(id, db, prefix, max_keys).await
    }

    pub async fn hot_keys(&self, id: &str, db: u16, max_keys: usize) -> Result<Vec<HotKeyStat>> {
        self.manager.hot_keys(id, db, max_keys).await
    }

    pub fn command_log(&self, conn_id: Option<&str>) -> Vec<CommandLogEntry> {
        self.manager.command_log(conn_id)
    }

    pub async fn start_monitor(&self, id: &str) -> Result<()> {
        self.manager.start_monitor(id).await
    }

    pub async fn stop_monitor(&self, id: &str) -> Result<()> {
        self.manager.stop_monitor(id).await
    }

    pub async fn subscribe_pubsub(&self, id: &str, channels: Vec<String>) -> Result<()> {
        self.manager.subscribe_pubsub(id, channels).await
    }

    pub async fn unsubscribe_pubsub(&self, id: &str) -> Result<()> {
        self.manager.unsubscribe_pubsub(id).await
    }

    pub async fn publish_pubsub(&self, id: &str, channel: &str, message: &str) -> Result<i64> {
        self.manager.publish_pubsub(id, channel, message).await
    }
}
