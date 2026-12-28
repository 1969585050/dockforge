use std::io::{Cursor, Read};
use std::time::Duration;

use tauri::{ipc::Channel, AppHandle, State, WebviewWindow};
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::{Mutex, MutexGuard};

// The webview may select a version, but never supplies a URL, signature or executable.
#[derive(Default)]
pub struct Pending(Mutex<Option<Offer>>);

struct Offer {
    update: Update,
    verified: Option<Vec<u8>>,
}

impl Pending {
    fn lock(&self, window: &WebviewWindow) -> Result<MutexGuard<'_, Option<Offer>>, String> {
        if window.label() != "main" || !cfg!(all(windows, target_arch = "x86_64")) {
            return Err("仅支持从 Windows x64 主窗口更新".into());
        }
        self.0
            .try_lock()
            .map_err(|_| "正在处理更新，请稍后重试".into())
    }
}

fn valid_source(version: &str, url: &str) -> bool {
    url == format!("https://github.com/1969585050/dockforge/releases/download/v{version}/DockForge-v{version}-windows-x64.zip")
}

#[tauri::command]
pub async fn check_app_update(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, Pending>,
) -> Result<serde_json::Value, String> {
    let mut slot = state.lock(&window)?;
    *slot = None;
    let updater = app
        .updater_builder()
        .timeout(Duration::from_secs(15))
        .configure_client(|client| client.https_only(true))
        .build()
        .map_err(|e| e.to_string())?;
    let mut info = serde_json::Value::Null;
    if let Some(mut update) = updater
        .check()
        .await
        .map_err(|e| format!("检查更新失败，{e}"))?
    {
        if !valid_source(&update.version, update.download_url.as_str()) {
            return Err("更新包地址与官方版本不符".into());
        }
        info = serde_json::json!({ "version": update.version, "notes": update.body.as_deref().unwrap_or_default() });
        update.timeout = Some(Duration::from_secs(180));
        *slot = Some(Offer {
            update,
            verified: None,
        });
    }
    Ok(serde_json::json!({ "current": app.package_info().version.to_string(), "update": info }))
}

#[tauri::command]
pub async fn download_app_update(
    window: WebviewWindow,
    state: State<'_, Pending>,
    version: String,
    progress: Channel<u8>,
) -> Result<(), String> {
    let mut slot = state.lock(&window)?;
    let offer = slot
        .as_mut()
        .filter(|o| o.update.version == version)
        .ok_or("请重新检查更新")?;
    if offer.verified.is_none() {
        let mut received = 0_u64;
        let mut last = 0;
        // Tauri verifies both the archive signature and its signed version before returning.
        let bytes = offer
            .update
            .download(
                |chunk, total| {
                    received += chunk as u64;
                    if let Some(size) = total.filter(|n| *n > 0) {
                        let percent = (received.saturating_mul(100) / size).min(99) as u8;
                        if percent > last {
                            let _ = progress.send(percent);
                            last = percent;
                        }
                    }
                },
                || {},
            )
            .await
            .map_err(|e| format!("下载或签名校验失败，{e}"))?;
        offer.verified = Some(bytes);
    }
    let _ = progress.send(100);
    Ok(())
}

fn executable(bytes: &[u8]) -> Result<Vec<u8>, String> {
    const LIMIT: u64 = 128 * 1024 * 1024;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let entry = archive
        .by_name("DockForge/DockForge.exe")
        .map_err(|_| "更新包缺少主程序")?;
    if entry.size() == 0 || entry.size() > LIMIT {
        return Err("主程序大小异常".into());
    }
    let mut data = Vec::new();
    entry
        .take(LIMIT + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    let pe = data
        .get(60..64)
        .and_then(|s| s.try_into().ok())
        .map(u32::from_le_bytes)
        .unwrap_or_default() as usize;
    if data.len() as u64 > LIMIT
        || !data.starts_with(b"MZ")
        || !data
            .get(pe..)
            .is_some_and(|s| s.starts_with(b"PE\0\0\x64\x86"))
    {
        return Err("更新包中的主程序不是有效的 Windows x64 文件".into());
    }
    Ok(data)
}

fn replace_portable(bytes: &[u8]) -> Result<(), String> {
    let binary = executable(bytes)?;
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = tempfile::tempdir_in(current.parent().ok_or("无法定位程序目录")?)
        .map_err(|e| format!("请将 DockForge 解压到可写目录再更新，{e}"))?;
    let replacement = dir.path().join("new.exe");
    let backup = dir.path().join("previous.exe");
    std::fs::write(&replacement, binary).map_err(|e| e.to_string())?;
    std::fs::copy(&current, &backup).map_err(|e| e.to_string())?;
    if let Err(e) = self_replace::self_replace(&replacement) {
        if !current.exists() && std::fs::rename(&backup, &current).is_err() {
            return Err(format!(
                "替换失败，旧版已保存在 {}，{e}",
                dir.keep().display()
            ));
        }
        return Err(format!("替换程序失败，{e}"));
    }
    Ok(())
}

#[tauri::command]
pub async fn install_app_update(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, Pending>,
    version: String,
) -> Result<(), String> {
    if cfg!(debug_assertions) {
        return Err("开发模式不替换程序".into());
    }
    let mut slot = state.lock(&window)?;
    let bytes = slot
        .as_mut()
        .filter(|o| o.update.version == version)
        .and_then(|o| o.verified.take())
        .ok_or("请先下载并验证更新包")?;
    tauri::async_runtime::spawn_blocking(move || replace_portable(&bytes))
        .await
        .map_err(|e| e.to_string())??;
    *slot = None;
    app.request_restart();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_official_portable_asset_for_the_announced_version_is_allowed() {
        let url = "https://github.com/1969585050/dockforge/releases/download/v1.2.3/DockForge-v1.2.3-windows-x64.zip";
        assert!(valid_source("1.2.3", url));
        assert!(!valid_source("1.2.4", url));
        assert!(!valid_source(
            "1.2.3",
            &url.replace("github.com", "example.com")
        ));
        assert!(!valid_source("1.2.3", &url.replace("https:", "http:")));
    }

    #[test]
    fn rejects_invalid_or_unexpected_packages() {
        assert!(executable(b"broken").is_err());
        let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        archive
            .start_file(
                "DockForge/DockForge.exe",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
        std::io::Write::write_all(&mut archive, b"not a Windows executable").unwrap();
        let data = archive.finish().unwrap().into_inner();
        assert!(executable(&data).is_err());
    }

    #[tokio::test]
    #[ignore = "requires the signed release to be public on GitHub"]
    async fn verify_published_update() {
        let dir = std::path::PathBuf::from(std::env::var_os("DOCKFORGE_TEST_RELEASE").unwrap());
        let app = tauri::test::mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(tauri::generate_context!())
            .unwrap();
        let builder = || {
            app.updater_builder()
                .configure_client(|client| client.https_only(true))
                .timeout(Duration::from_secs(120))
        };
        assert!(builder().build().unwrap().check().await.unwrap().is_none());
        let update = builder()
            .version_comparator(|_, _| true)
            .build()
            .unwrap()
            .check()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(update.version, env!("CARGO_PKG_VERSION"));
        assert!(valid_source(&update.version, update.download_url.as_str()));
        let zip = update.download(|_, _| {}, || {}).await.unwrap();
        let expected = std::fs::read(dir.join("DockForge/DockForge.exe")).unwrap();
        assert!(executable(&zip).unwrap() == expected);
    }

    #[test]
    #[ignore = "requires a locally signed release"]
    fn verify_release_and_reject_modified_package() {
        let dir = std::path::PathBuf::from(std::env::var_os("DOCKFORGE_TEST_RELEASE").unwrap());
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join("latest.json")).unwrap()).unwrap();
        let app = tauri::test::mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(tauri::generate_context!())
            .unwrap();
        let updater = app
            .updater_builder()
            .version_comparator(|_, _| true)
            .build()
            .unwrap();
        let update = updater.restore_update(manifest.clone()).unwrap().unwrap();
        assert!(valid_source(&update.version, update.download_url.as_str()));
        let mut bytes = std::fs::read(
            dir.join(
                update
                    .download_url
                    .path_segments()
                    .unwrap()
                    .next_back()
                    .unwrap(),
            ),
        )
        .unwrap();
        update.verify(&bytes).unwrap();
        let payload = executable(&bytes).unwrap();
        assert_eq!(
            payload,
            std::fs::read(dir.join("DockForge/DockForge.exe")).unwrap()
        );
        let mut wrong = manifest;
        wrong["version"] = serde_json::json!("99.0.0");
        assert!(updater
            .restore_update(wrong)
            .unwrap()
            .unwrap()
            .verify(&bytes)
            .is_err());
        bytes[0] ^= 1;
        assert!(update.verify(&bytes).is_err());
    }
}
