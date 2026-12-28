mod ai;
pub mod commands;
mod mcp;
mod snapshots;
mod update;

use std::path::PathBuf;
use std::sync::Arc;

use dockforge_core::config::default_config_path;
use dockforge_core::{load_config, save_config, AppConfig, TemplateLibraryManager};
use dockforge_docker::DockerCliRunner;
use dockforge_sync::{GitSyncEngine, OsKeyringSecretStore};
use tauri_plugin_window_state::StateFlags;
use tokio::sync::Mutex;

pub struct AppState {
    pub config_path: PathBuf,
    pub config: Mutex<AppConfig>,
    pub runner: DockerCliRunner,
    pub sync: GitSyncEngine,
}

impl AppState {
    pub fn new() -> Self {
        let config_path = default_config_path();
        let config = load_config(&config_path).unwrap_or_default();
        let lib = TemplateLibraryManager::new(&config.library_dir);
        let _ = lib.ensure_root();
        let secrets = Arc::new(OsKeyringSecretStore);
        Self {
            config_path,
            config: Mutex::new(config),
            runner: DockerCliRunner::new(),
            sync: GitSyncEngine::new(secrets),
        }
    }

    pub async fn library(&self) -> TemplateLibraryManager {
        let cfg = self.config.lock().await;
        TemplateLibraryManager::from_config(&cfg)
    }

    pub async fn set_working_dir(
        &self,
        project: PathBuf,
        working_dir: Option<PathBuf>,
    ) -> Result<(), String> {
        let mut cfg = self.config.lock().await;
        let mut next = cfg.clone();
        match working_dir {
            Some(dir) if dir != project => {
                if !dir.is_absolute() || !dir.is_dir() {
                    return Err("请选择本机已存在的运行目录".to_owned());
                }
                next.compose_working_dirs.insert(project, dir);
            }
            _ => {
                next.compose_working_dirs.remove(&project);
            }
        }
        if next.compose_working_dirs != cfg.compose_working_dirs {
            save_config(&self.config_path, &next).map_err(|e| e.to_string())?;
            *cfg = next;
        }
        Ok(())
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState::new();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_filter(|label| label == "main")
                .with_state_flags(StateFlags::SIZE | StateFlags::MAXIMIZED)
                .build(),
        )
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(update::Pending::default())
        .manage(snapshots::DockerSnapshots::default())
        .manage(snapshots::LibraryState::default())
        .manage(commands::GitReads::default())
        .manage(state)
        .manage(ai::AiState::default())
        .manage(mcp::McpState::default())
        .invoke_handler(tauri::generate_handler![
            ai::ai_key_status,
            ai::ai_chat,
            ai::stop_ai_chat,
            mcp::mcp_status,
            mcp::start_mcp,
            mcp::stop_mcp,
            mcp::mcp_access_token,
            mcp::set_mcp_dirty_project,
            mcp::desktop::claim_mcp_request,
            mcp::desktop::finish_mcp_request,
            commands::get_app_config,
            commands::update_app_config,
            commands::save_layout_config,
            commands::export_layout_to_file,
            commands::import_layout_from_file,
            commands::classify_dropped_paths,
            commands::restart_app,
            update::check_app_update,
            update::download_app_update,
            update::install_app_update,
            commands::check_environment,
            commands::list_stacks,
            commands::get_stack,
            commands::list_stack_entries,
            commands::list_stack_folders,
            commands::create_stack_entry,
            commands::read_stack_file,
            commands::save_stack_file,
            commands::delete_stack_file,
            commands::create_stack,
            commands::import_stack,
            commands::upload_stack_files,
            commands::delete_stack,
            commands::generate_env_example,
            commands::open_stack_folder,
            commands::set_stack_working_dir,
            commands::open_library_folder,
            commands::open_url,
            commands::open_service_window,
            commands::open_container_terminal,
            commands::run_compose_action,
            commands::uninstall_stack,
            commands::build_dockerfile,
            commands::run_dockerfile_container,
            commands::get_docker_overview,
            commands::container_action,
            commands::get_container_logs,
            commands::get_compose_project_logs,
            commands::inspect_container,
            commands::export_images,
            commands::load_image_archive,
            commands::remove_image,
            commands::remove_volume,
            commands::update_network_connection,
            commands::create_network,
            commands::remove_network,
            commands::prune_docker,
            commands::git_overview,
            commands::git_conflict_file,
            commands::git_ignore_plan,
            commands::git_history,
            commands::git_log,
            commands::cancel_git_read,
            commands::git_diff_stream,
            commands::git_diff,
            commands::git_push_preview,
            commands::git_push_files,
            commands::git_action,
        ])
        .run(tauri::generate_context!())
        .expect("启动 DockForge 桌面应用失败");
}
