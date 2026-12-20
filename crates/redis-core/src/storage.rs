use crate::models::{
    AppSettings, ConnectionConfig, ConnectionGroup, CustomFormatter, ProtobufProfile,
};
use anyhow::{Context, Result};
use parking_lot::RwLock;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Default)]
struct StorageData {
    groups: Vec<ConnectionGroup>,
    connections: Vec<ConnectionConfig>,
    settings: AppSettings,
    formatters: Vec<CustomFormatter>,
    protobuf_profiles: Vec<ProtobufProfile>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ConnectionBundle {
    #[serde(default)]
    groups: Vec<ConnectionGroup>,
    connections: Vec<ConnectionConfig>,
}

pub struct Storage {
    dir: PathBuf,
    data: RwLock<StorageData>,
}

impl Storage {
    pub fn new(storage_dir: Option<PathBuf>) -> Result<Self> {
        let dir = match storage_dir {
            Some(d) => d,
            None => dirs::data_local_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("redis-rust"),
        };
        fs::create_dir_all(&dir)
            .with_context(|| format!("Failed to create storage directory {}", dir.display()))?;

        let groups: Vec<ConnectionGroup> = read_json_or_default(&dir.join("groups.json"))?;
        let connections: Vec<ConnectionConfig> =
            read_json_or_default(&dir.join("connections.json"))?;
        let settings: AppSettings = read_json_or_default(&dir.join("settings.json"))?;
        let formatters: Vec<CustomFormatter> = read_json_or_default(&dir.join("formatters.json"))?;
        let protobuf_profiles: Vec<ProtobufProfile> =
            read_json_or_default(&dir.join("protobuf_profiles.json"))?;

        Ok(Self {
            dir,
            data: RwLock::new(StorageData {
                groups,
                connections,
                settings,
                formatters,
                protobuf_profiles,
            }),
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn list_groups(&self) -> Vec<ConnectionGroup> {
        self.data.read().groups.clone()
    }

    pub fn upsert_group(&self, mut group: ConnectionGroup) -> Result<ConnectionGroup> {
        if group.id.trim().is_empty() {
            group.id = Uuid::new_v4().to_string();
        }
        let mut guard = self.data.write();
        if let Some(existing) = guard.groups.iter_mut().find(|g| g.id == group.id) {
            *existing = group.clone();
        } else {
            guard.groups.push(group.clone());
        }
        write_json_atomic(&self.dir.join("groups.json"), &guard.groups)?;
        Ok(group)
    }

    pub fn delete_group(&self, id: &str) -> Result<()> {
        let mut guard = self.data.write();
        guard.groups.retain(|g| g.id != id);
        write_json_atomic(&self.dir.join("groups.json"), &guard.groups)?;

        let mut modified_conns = false;
        for conn in &mut guard.connections {
            if conn.group_id.as_deref() == Some(id) {
                conn.group_id = None;
                modified_conns = true;
            }
        }
        if modified_conns {
            write_json_atomic(&self.dir.join("connections.json"), &guard.connections)?;
        }
        Ok(())
    }

    pub fn list_connections(&self) -> Vec<ConnectionConfig> {
        self.data.read().connections.clone()
    }

    pub fn get_connection(&self, id: &str) -> Option<ConnectionConfig> {
        self.data
            .read()
            .connections
            .iter()
            .find(|c| c.id == id)
            .cloned()
    }

    pub fn upsert_connection(&self, mut conn: ConnectionConfig) -> Result<ConnectionConfig> {
        if conn.id.trim().is_empty() {
            conn.id = Uuid::new_v4().to_string();
        }
        let mut guard = self.data.write();
        if let Some(existing) = guard.connections.iter_mut().find(|c| c.id == conn.id) {
            *existing = conn.clone();
        } else {
            guard.connections.push(conn.clone());
        }
        write_json_atomic(&self.dir.join("connections.json"), &guard.connections)?;
        Ok(conn)
    }

    pub fn clone_connection(&self, id: &str) -> Result<ConnectionConfig> {
        let mut guard = self.data.write();
        let source = guard
            .connections
            .iter()
            .find(|c| c.id == id)
            .cloned()
            .with_context(|| format!("Connection '{id}' not found"))?;
        let mut cloned = source;
        cloned.id = Uuid::new_v4().to_string();
        cloned.name = format!("{} (Copy)", cloned.name);
        guard.connections.push(cloned.clone());
        write_json_atomic(&self.dir.join("connections.json"), &guard.connections)?;
        Ok(cloned)
    }

    pub fn delete_connection(&self, id: &str) -> Result<()> {
        let mut guard = self.data.write();
        guard.connections.retain(|c| c.id != id);
        write_json_atomic(&self.dir.join("connections.json"), &guard.connections)?;
        Ok(())
    }

    pub fn export_connections(&self) -> Result<String> {
        let guard = self.data.read();
        let bundle = ConnectionBundle {
            groups: guard.groups.clone(),
            connections: guard.connections.clone(),
        };
        serde_json::to_string_pretty(&bundle).context("Failed to serialize connections bundle")
    }

    pub fn import_connections(&self, json_text: &str) -> Result<Vec<ConnectionConfig>> {
        let (incoming_groups, incoming_conns) =
            if let Ok(bundle) = serde_json::from_str::<ConnectionBundle>(json_text) {
                (bundle.groups, bundle.connections)
            } else {
                let conns: Vec<ConnectionConfig> = serde_json::from_str(json_text)
                    .context("Invalid connections JSON format")?;
                (Vec::new(), conns)
            };

        let mut guard = self.data.write();
        for mut group in incoming_groups {
            if group.id.trim().is_empty() {
                group.id = Uuid::new_v4().to_string();
            }
            if let Some(existing) = guard.groups.iter_mut().find(|g| g.id == group.id) {
                *existing = group;
            } else {
                guard.groups.push(group);
            }
        }

        let mut imported = Vec::with_capacity(incoming_conns.len());
        for mut conn in incoming_conns {
            if conn.id.trim().is_empty() {
                conn.id = Uuid::new_v4().to_string();
            }
            if let Some(existing) = guard.connections.iter_mut().find(|c| c.id == conn.id) {
                *existing = conn.clone();
            } else {
                guard.connections.push(conn.clone());
            }
            imported.push(conn);
        }

        write_json_atomic(&self.dir.join("groups.json"), &guard.groups)?;
        write_json_atomic(&self.dir.join("connections.json"), &guard.connections)?;
        Ok(imported)
    }

    pub fn get_settings(&self) -> AppSettings {
        self.data.read().settings.clone()
    }

    pub fn save_settings(&self, settings: AppSettings) -> Result<AppSettings> {
        let mut guard = self.data.write();
        guard.settings = settings.clone();
        write_json_atomic(&self.dir.join("settings.json"), &guard.settings)?;
        Ok(settings)
    }

    pub fn list_custom_formatters(&self) -> Vec<CustomFormatter> {
        self.data.read().formatters.clone()
    }

    pub fn upsert_custom_formatter(&self, mut formatter: CustomFormatter) -> Result<CustomFormatter> {
        if formatter.id.trim().is_empty() {
            formatter.id = Uuid::new_v4().to_string();
        }
        let mut guard = self.data.write();
        if let Some(existing) = guard.formatters.iter_mut().find(|f| f.id == formatter.id) {
            *existing = formatter.clone();
        } else {
            guard.formatters.push(formatter.clone());
        }
        write_json_atomic(&self.dir.join("formatters.json"), &guard.formatters)?;
        Ok(formatter)
    }

    pub fn delete_custom_formatter(&self, id: &str) -> Result<()> {
        let mut guard = self.data.write();
        guard.formatters.retain(|f| f.id != id);
        write_json_atomic(&self.dir.join("formatters.json"), &guard.formatters)?;
        Ok(())
    }

    pub fn list_protobuf_profiles(&self) -> Vec<ProtobufProfile> {
        self.data.read().protobuf_profiles.clone()
    }

    pub fn upsert_protobuf_profile(&self, mut profile: ProtobufProfile) -> Result<ProtobufProfile> {
        if profile.id.trim().is_empty() {
            profile.id = Uuid::new_v4().to_string();
        }
        let mut guard = self.data.write();
        if let Some(existing) = guard
            .protobuf_profiles
            .iter_mut()
            .find(|p| p.id == profile.id)
        {
            *existing = profile.clone();
        } else {
            guard.protobuf_profiles.push(profile.clone());
        }
        write_json_atomic(
            &self.dir.join("protobuf_profiles.json"),
            &guard.protobuf_profiles,
        )?;
        Ok(profile)
    }

    pub fn delete_protobuf_profile(&self, id: &str) -> Result<()> {
        let mut guard = self.data.write();
        guard.protobuf_profiles.retain(|p| p.id != id);
        write_json_atomic(
            &self.dir.join("protobuf_profiles.json"),
            &guard.protobuf_profiles,
        )?;
        Ok(())
    }
}

fn read_json_or_default<T: DeserializeOwned + Default>(path: &Path) -> Result<T> {
    if !path.exists() {
        return Ok(T::default());
    }
    let content = fs::read_to_string(path)
        .with_context(|| format!("Failed to read {}", path.display()))?;
    if content.trim().is_empty() {
        return Ok(T::default());
    }
    serde_json::from_str(&content)
        .with_context(|| format!("Failed to parse JSON in {}", path.display()))
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let serialized = serde_json::to_string_pretty(value)
        .with_context(|| format!("Failed to serialize data for {}", path.display()))?;
    let tmp_name = format!(
        "{}.tmp.{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("data.json"),
        Uuid::new_v4()
    );
    let tmp_path = path.with_file_name(tmp_name);
    fs::write(&tmp_path, serialized)
        .with_context(|| format!("Failed to write temporary file {}", tmp_path.display()))?;
    fs::rename(&tmp_path, path).with_context(|| {
        let _ = fs::remove_file(&tmp_path);
        format!("Failed to replace {}", path.display())
    })?;
    Ok(())
}
