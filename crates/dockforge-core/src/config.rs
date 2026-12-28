use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{DockForgeError, Result};
use crate::models::{SyncConfig, UiLayoutConfig};
use crate::traits::DockerHostConfig;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub library_dir: String,
    /// 本机项目目录到 Compose 运行目录的映射，绝不写入项目仓库。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub compose_working_dirs: BTreeMap<PathBuf, PathBuf>,
    pub active_host: DockerHostConfig,
    pub sync: SyncConfig,
    pub auto_refresh_seconds: u32,
    #[serde(default)]
    pub layout: UiLayoutConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            library_dir: default_library_dir().to_string_lossy().into_owned(),
            compose_working_dirs: BTreeMap::new(),
            active_host: DockerHostConfig::default(),
            sync: SyncConfig::default(),
            auto_refresh_seconds: 10,
            layout: UiLayoutConfig::default(),
        }
    }
}

pub fn default_config_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("dockforge")
        .join("config.json")
}

pub fn default_library_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".dockforge")
        .join("library")
}

pub fn load_config(path: &Path) -> Result<AppConfig> {
    if !path.exists() {
        return Ok(AppConfig::default());
    }
    let content = fs::read_to_string(path)?;
    let cfg: AppConfig = serde_json::from_str(&content)?;
    Ok(cfg)
}

pub fn save_config(path: &Path, config: &AppConfig) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(config)?;
    fs::write(path, json)?;
    Ok(())
}

pub fn export_layout_file(path: &Path, layout: &UiLayoutConfig) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(&layout.clone().sanitized())?;
    fs::write(path, json)?;
    Ok(())
}

pub fn import_layout_file(path: &Path) -> Result<UiLayoutConfig> {
    if !path.is_file() {
        return Err(DockForgeError::NotFound(format!(
            "布局文件不存在: {}",
            path.to_string_lossy()
        )));
    }
    let raw = fs::read_to_string(path)?;
    let layout: UiLayoutConfig = serde_json::from_str(&raw)
        .map_err(|e| DockForgeError::InvalidInput(format!("布局文件格式无效: {e}")))?;
    Ok(layout.sanitized())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn config_roundtrip_works() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("nested").join("config.json");
        let mut cfg = AppConfig {
            library_dir: dir.path().join("lib").to_string_lossy().into_owned(),
            ..Default::default()
        };
        cfg.sync.remote_url = "https://github.com/user/docker-stacks.git".to_string();

        save_config(&path, &cfg).unwrap();
        let loaded = load_config(&path).unwrap();
        assert_eq!(loaded.library_dir, cfg.library_dir);
        assert_eq!(loaded.sync.remote_url, cfg.sync.remote_url);
    }

    #[test]
    fn load_missing_config_returns_default() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("missing.json");
        let loaded = load_config(&path).unwrap();
        assert_eq!(loaded.auto_refresh_seconds, 10);
        assert_eq!(loaded.layout.sidebar_width, 280);
        assert_eq!(loaded.layout.services_width, None);
    }

    #[test]
    fn loads_legacy_config_without_layout() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("legacy.json");
        let legacy = r#"{
            "libraryDir": "C:\\lib",
            "activeHost": { "type": "local" },
            "sync": {
                "provider": "github",
                "remoteUrl": "",
                "branch": "main",
                "username": "",
                "authMode": "https_token",
                "includeEnvStacks": []
            },
            "autoRefreshSeconds": 15
        }"#;
        fs::write(&path, legacy).unwrap();
        let loaded = load_config(&path).unwrap();
        assert_eq!(loaded.auto_refresh_seconds, 15);
        assert!(loaded.layout.console_widescreen);
        assert!(loaded.layout.sidebar_sections.stacks);
        assert_eq!(loaded.sync.s3_region, "us-east-1");
        assert!(loaded.sync.s3_force_path_style);
    }

    #[test]
    fn layout_export_import_roundtrip_and_sanitizes() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("my-layout.json");
        let mut layout = UiLayoutConfig {
            version: 99,
            sidebar_width: 999,
            services_width: Some(418),
            console_height: 10,
            console_widescreen: false,
            console_expanded: false,
            ..Default::default()
        };
        layout.sidebar_sections.images = true;

        export_layout_file(&file, &layout).unwrap();
        let imported = import_layout_file(&file).unwrap();
        assert_eq!(imported.version, 1);
        assert_eq!(imported.sidebar_width, 560);
        assert_eq!(imported.services_width, Some(418));
        assert_eq!(imported.console_height, 90);
        assert!(!imported.console_widescreen);
        assert!(!imported.console_expanded);
        assert!(imported.sidebar_sections.images);

        let bad = dir.path().join("bad.json");
        fs::write(&bad, "{invalid json").unwrap();
        assert!(import_layout_file(&bad).is_err());
    }
}
