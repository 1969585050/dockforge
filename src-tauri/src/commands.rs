use std::path::PathBuf;
use std::sync::Arc;

use chrono::Utc;
use dockforge_core::{
    config::{export_layout_file, import_layout_file},
    library::classify_dropped_paths as classify_paths_core,
    save_config, AppConfig, ComposeAction, ContainerAction, CreateStackRequest, DockerOverview,
    DockerfileBuildRequest, DockerfileRunRequest, DroppedPathsInfo, EnvironmentCheck,
    ImportStackRequest, ProjectLogLine, PruneReport, StackDetail, StackFileEntry, StackSummary,
    TaskFinishedEvent, TaskLogEvent, TaskStartedResponse, UiLayoutConfig, UninstallStackOptions,
    UploadFilesRequest,
};
use dockforge_docker::{
    build_dockerfile_build_args, build_dockerfile_run_args, check_cli_version, compose_command,
    uninstall_command, DockerEngine, LogCallback,
};
use dockforge_sync::workspace::{
    self, Change, Commit, GitAction, GitOverview, GitRange, PushPreview,
};
use tauri::{AppHandle, Emitter, Manager, State};
use uuid::Uuid;

use crate::AppState;

const EVENT_TASK_LOG: &str = "dockforge://task-log";
const EVENT_TASK_DONE: &str = "dockforge://task-done";

#[tauri::command]
pub async fn get_app_config(state: State<'_, AppState>) -> Result<AppConfig, String> {
    Ok(state.config.lock().await.clone())
}

#[tauri::command]
pub async fn update_app_config(
    state: State<'_, AppState>,
    library_dir: Option<String>,
    auto_refresh_seconds: Option<u32>,
) -> Result<AppConfig, String> {
    let mut cfg = state.config.lock().await;
    if let Some(dir) = library_dir {
        if !dir.trim().is_empty() {
            cfg.library_dir = dir.trim().to_string();
        }
    }
    if let Some(sec) = auto_refresh_seconds {
        cfg.auto_refresh_seconds = sec.clamp(3, 300);
    }
    save_config(&state.config_path, &cfg).map_err(|e| e.to_string())?;
    Ok(cfg.clone())
}

#[tauri::command]
pub async fn save_layout_config(
    state: State<'_, AppState>,
    layout: UiLayoutConfig,
) -> Result<UiLayoutConfig, String> {
    let clean = layout.sanitized();
    let mut cfg = state.config.lock().await;
    cfg.layout = clean.clone();
    save_config(&state.config_path, &cfg).map_err(|e| e.to_string())?;
    Ok(clean)
}

#[tauri::command]
pub async fn export_layout_to_file(
    state: State<'_, AppState>,
    file_path: String,
) -> Result<(), String> {
    let layout = state.config.lock().await.layout.clone();
    export_layout_file(PathBuf::from(file_path).as_path(), &layout).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn import_layout_from_file(
    state: State<'_, AppState>,
    file_path: String,
) -> Result<UiLayoutConfig, String> {
    let layout =
        import_layout_file(PathBuf::from(file_path).as_path()).map_err(|e| e.to_string())?;
    let mut cfg = state.config.lock().await;
    cfg.layout = layout.clone();
    save_config(&state.config_path, &cfg).map_err(|e| e.to_string())?;
    Ok(layout)
}

#[tauri::command]
pub async fn classify_dropped_paths(paths: Vec<String>) -> Result<DroppedPathsInfo, String> {
    Ok(classify_paths_core(&paths))
}

#[tauri::command]
pub fn restart_app(app: AppHandle) -> Result<(), String> {
    app.request_restart();
    Ok(())
}

#[tauri::command]
pub async fn check_environment() -> Result<EnvironmentCheck, String> {
    let docker_cli = check_cli_version("docker", &["--version"]).await;
    let docker_compose = check_cli_version("docker", &["compose", "version"]).await;
    let git_cli = check_cli_version("git", &["--version"]).await;
    let docker_engine_connected = match DockerEngine::connect_local() {
        Ok(engine) => engine.ping_version().await.is_ok(),
        Err(_) => false,
    };
    Ok(EnvironmentCheck {
        docker_cli,
        docker_compose,
        git_cli,
        docker_engine_connected,
    })
}

#[tauri::command]
pub async fn list_stacks(state: State<'_, AppState>) -> Result<Vec<StackSummary>, String> {
    state
        .library()
        .await
        .list_stacks()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_stack(
    state: State<'_, AppState>,
    stack_name: String,
) -> Result<StackDetail, String> {
    state
        .library()
        .await
        .get_stack(&stack_name)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_stack_entries(
    state: State<'_, AppState>,
    stack_name: String,
    folder: String,
) -> Result<Vec<StackFileEntry>, String> {
    Ok(state.library().await.list_entries(&stack_name, &folder)?)
}

#[tauri::command]
pub async fn create_stack_entry(
    state: State<'_, AppState>,
    stack_name: String,
    relative_path: String,
    is_directory: bool,
) -> Result<(), String> {
    Ok(state
        .library()
        .await
        .create_entry(&stack_name, &relative_path, is_directory)?)
}

#[tauri::command]
pub async fn read_stack_file(
    state: State<'_, AppState>,
    stack_name: String,
    relative_file: String,
) -> Result<String, String> {
    state
        .library()
        .await
        .read_file(&stack_name, &relative_file)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn save_stack_file(
    state: State<'_, AppState>,
    stack_name: String,
    relative_file: String,
    content: String,
) -> Result<(), String> {
    state
        .library()
        .await
        .write_file(&stack_name, &relative_file, &content)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_stack_file(
    state: State<'_, AppState>,
    stack_name: String,
    relative_file: String,
) -> Result<(), String> {
    state
        .library()
        .await
        .delete_file(&stack_name, &relative_file)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn create_stack(
    state: State<'_, AppState>,
    request: CreateStackRequest,
) -> Result<StackDetail, String> {
    state
        .library()
        .await
        .create_stack(request)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn import_stack(
    state: State<'_, AppState>,
    request: ImportStackRequest,
) -> Result<StackDetail, String> {
    state
        .library()
        .await
        .import_stack(request)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn upload_stack_files(
    state: State<'_, AppState>,
    request: UploadFilesRequest,
) -> Result<StackDetail, String> {
    state
        .library()
        .await
        .upload_files(request)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_stack(state: State<'_, AppState>, stack_name: String) -> Result<(), String> {
    let lib = state.library().await;
    let project = lib
        .resolve_stack_dir(&stack_name)
        .map_err(|e| e.to_string())?;
    lib.delete_stack(&stack_name).map_err(|e| e.to_string())?;
    state.set_working_dir(project, None).await
}

#[tauri::command]
pub async fn set_stack_working_dir(
    state: State<'_, AppState>,
    stack_name: String,
    working_dir: Option<PathBuf>,
) -> Result<(), String> {
    let project = state
        .library()
        .await
        .resolve_stack_dir(&stack_name)
        .map_err(|e| e.to_string())?;
    if !project.is_dir() {
        return Err("项目不存在".into());
    }
    state.set_working_dir(project, working_dir).await
}

#[tauri::command]
pub async fn generate_env_example(
    state: State<'_, AppState>,
    stack_name: String,
) -> Result<String, String> {
    state
        .library()
        .await
        .generate_env_example(&stack_name)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn open_stack_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    stack_name: String,
    working: Option<bool>,
) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let lib = state.library().await;
    let dir = if working.unwrap_or(false) {
        lib.working_dir(&stack_name)
    } else {
        lib.resolve_stack_dir(&stack_name)
    }
    .map_err(|e| e.to_string())?;
    app.opener()
        .open_path(dir.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|e| format!("打开目录失败: {e}"))
}

#[tauri::command]
pub async fn open_library_folder(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let lib = state.library().await;
    lib.ensure_root().map_err(|e| e.to_string())?;
    app.opener()
        .open_path(lib.root().to_string_lossy().into_owned(), None::<&str>)
        .map_err(|e| format!("打开项目根目录失败: {e}"))
}

#[tauri::command]
pub async fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let trimmed = url.trim();
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err("仅支持打开 http:// 或 https:// 地址".to_string());
    }
    app.opener()
        .open_url(trimmed, None::<&str>)
        .map_err(|e| format!("打开地址失败: {e}"))
}

#[tauri::command]
pub async fn open_service_window(
    window: tauri::WebviewWindow,
    project: String,
) -> Result<(), String> {
    let project = project.trim();
    dockforge_core::library::validate_stack_name(project).map_err(|e| e.to_string())?;
    let label = format!("service-{}", hex::encode(project));
    if let Some(existing) = window.get_webview_window(&label) {
        existing.unminimize().map_err(|e| e.to_string())?;
        return existing.set_focus().map_err(|e| e.to_string());
    }
    let url = tauri::WebviewUrl::App(format!("index.html#service/{project}").into());
    tauri::WebviewWindowBuilder::new(window.app_handle(), label, url)
        .parent(&window)
        .map_err(|e| e.to_string())?
        .title(format!("{project} · 服务 · DockForge"))
        .inner_size(840.0, 500.0)
        .min_inner_size(430.0, 220.0)
        .build()
        .map(|_| ())
        .map_err(|e| format!("无法打开服务窗口: {e}"))
}

#[tauri::command]
pub async fn open_container_terminal(id: String) -> Result<(), String> {
    if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("无效的容器 ID".into());
    }
    // 只允许 Docker 返回的完整 ID，以独立参数传入固定的交互式命令。
    #[cfg(windows)]
    let mut command = {
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        let mut command = tokio::process::Command::new("docker.exe");
        command.creation_flags(CREATE_NEW_CONSOLE);
        command
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut command = tokio::process::Command::new("x-terminal-emulator");
        command.args(["-e", "docker"]);
        command
    };
    let mut terminal = command
        .args(["exec", "-it", &id, "sh"])
        .spawn()
        .map_err(|e| format!("无法创建容器终端: {e}"))?;
    tauri::async_runtime::spawn(async move {
        let _ = terminal.wait().await;
    });
    Ok(())
}

#[tauri::command]
pub async fn run_compose_action(
    app: AppHandle,
    state: State<'_, AppState>,
    stack_name: String,
    compose_file: Option<String>,
    action: ComposeAction,
    service: Option<String>,
) -> Result<TaskStartedResponse, String> {
    let svc_ref = service.as_deref().filter(|s| !s.trim().is_empty());
    let (dir, args) = compose_command(
        &state.library().await,
        &stack_name,
        compose_file.as_deref(),
        action,
        svc_ref,
    )
    .map_err(|e| e.to_string())?;
    let title = match svc_ref {
        Some(svc) => format!("{stack_name}/{svc} · {action:?}"),
        None => format!("{stack_name} · {action:?}"),
    };
    Ok(spawn_docker_task(
        app,
        state.runner.clone(),
        title,
        args,
        Some(dir),
        None,
    ))
}

#[tauri::command]
pub async fn uninstall_stack(
    app: AppHandle,
    state: State<'_, AppState>,
    options: UninstallStackOptions,
) -> Result<TaskStartedResponse, String> {
    let lib = state.library().await;
    let (dir, args) = uninstall_command(&lib, &options).map_err(|e| e.to_string())?;
    let title = format!("{} · 清理卸载", options.stack_name);
    let cleanup_dir = if options.delete_template_dir {
        // 运行目录可能在项目库之外，卸载只能删除项目库内的副本。
        Some(
            lib.resolve_stack_dir(&options.stack_name)
                .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };
    Ok(spawn_docker_task(
        app,
        state.runner.clone(),
        title,
        args,
        Some(dir),
        cleanup_dir,
    ))
}

#[tauri::command]
pub async fn build_dockerfile(
    app: AppHandle,
    state: State<'_, AppState>,
    request: DockerfileBuildRequest,
) -> Result<TaskStartedResponse, String> {
    let dir = state
        .library()
        .await
        .resolve_stack_dir(&request.stack_name)
        .map_err(|e| e.to_string())?;
    let args = build_dockerfile_build_args(&request).map_err(|e| e.to_string())?;
    let title = format!("{} · 构建 {}", request.stack_name, request.tag);
    Ok(spawn_docker_task(
        app,
        state.runner.clone(),
        title,
        args,
        Some(dir),
        None,
    ))
}

#[tauri::command]
pub async fn run_dockerfile_container(
    app: AppHandle,
    state: State<'_, AppState>,
    request: DockerfileRunRequest,
) -> Result<TaskStartedResponse, String> {
    let args = build_dockerfile_run_args(&request).map_err(|e| e.to_string())?;
    let title = format!("运行镜像 · {}", request.image);
    Ok(spawn_docker_task(
        app,
        state.runner.clone(),
        title,
        args,
        None,
        None,
    ))
}

#[tauri::command]
pub async fn get_docker_overview() -> Result<DockerOverview, String> {
    match DockerEngine::connect_local() {
        Ok(engine) => Ok(engine.overview().await),
        Err(err) => Ok(DockerOverview {
            connected: false,
            server_version: None,
            api_version: None,
            error: Some(err.to_string()),
            containers: Vec::new(),
            images: Vec::new(),
            volumes: Vec::new(),
            networks: Vec::new(),
        }),
    }
}

#[tauri::command]
pub async fn container_action(
    id: String,
    action: ContainerAction,
    force: Option<bool>,
    remove_volumes: Option<bool>,
) -> Result<(), String> {
    let engine = DockerEngine::connect_local().map_err(|e| e.to_string())?;
    engine
        .container_action(
            &id,
            action,
            force.unwrap_or(false),
            remove_volumes.unwrap_or(false),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_container_logs(id: String, tail: Option<usize>) -> Result<String, String> {
    let engine = DockerEngine::connect_local().map_err(|e| e.to_string())?;
    engine
        .container_logs(&id, tail.unwrap_or(200))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_compose_project_logs(
    project: String,
    tail: Option<usize>,
) -> Result<Vec<ProjectLogLine>, String> {
    let engine = DockerEngine::connect_local().map_err(|e| e.to_string())?;
    engine
        .compose_project_logs(&project, tail.unwrap_or(80))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn inspect_container(id: String) -> Result<String, String> {
    let engine = DockerEngine::connect_local().map_err(|e| e.to_string())?;
    engine
        .inspect_container(&id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn export_images(
    window: tauri::WebviewWindow,
    image_ids: Vec<String>,
    name: String,
    progress: tauri::ipc::Channel<u64>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;

    let stem: String = name
        .chars()
        .take(96)
        .map(|c| {
            if c.is_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let Some(file) = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("打包并下载 Docker 镜像")
        .set_file_name(format!("{}-images.tar", stem.trim_matches('.')))
        .add_filter("Docker 镜像归档", &["tar"])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = file.into_path().map_err(|err| err.to_string())?;
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("tar"))
    {
        return Err("请用 .tar 扩展名保存 Docker 镜像".into());
    }
    let engine = DockerEngine::connect_local().map_err(|e| e.to_string())?;
    engine
        .export_images(&image_ids, &path, |bytes| {
            let _ = progress.send(bytes);
        })
        .await
        .map_err(|e| e.to_string())?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
pub async fn remove_image(id: String, force: Option<bool>) -> Result<(), String> {
    let engine = DockerEngine::connect_local().map_err(|e| e.to_string())?;
    engine
        .remove_image(&id, force.unwrap_or(false))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn remove_volume(name: String, force: Option<bool>) -> Result<(), String> {
    let engine = DockerEngine::connect_local().map_err(|e| e.to_string())?;
    engine
        .remove_volume(&name, force.unwrap_or(false))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn remove_network(id: String) -> Result<(), String> {
    let engine = DockerEngine::connect_local().map_err(|e| e.to_string())?;
    engine.remove_network(&id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn prune_docker(prune_volumes: bool) -> Result<PruneReport, String> {
    let engine = DockerEngine::connect_local().map_err(|e| e.to_string())?;
    engine
        .prune_resources(prune_volumes)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_overview(state: State<'_, AppState>) -> Result<GitOverview, String> {
    Ok(workspace::overview(state.library().await.root()).await?)
}

#[tauri::command]
pub async fn git_conflict_file(
    state: State<'_, AppState>,
    path: String,
) -> Result<workspace::ConflictFile, String> {
    Ok(workspace::conflict_file(state.library().await.root(), &path).await?)
}

#[tauri::command]
pub async fn git_ignore_plan(
    state: State<'_, AppState>,
    path: String,
    mode: workspace::IgnoreMode,
) -> Result<workspace::IgnorePlan, String> {
    Ok(workspace::ignore_plan(state.library().await.root(), &path, mode).await?)
}

#[tauri::command]
pub async fn git_history(state: State<'_, AppState>) -> Result<Vec<Commit>, String> {
    Ok(workspace::history(state.library().await.root()).await?)
}

#[tauri::command]
pub async fn git_log(
    state: State<'_, AppState>,
    query: workspace::LogQuery,
) -> Result<workspace::LogPage, String> {
    Ok(workspace::log_page(state.library().await.root(), query).await?)
}

#[tauri::command]
pub async fn git_diff(
    state: State<'_, AppState>,
    path: String,
    range: Option<GitRange>,
) -> Result<String, String> {
    let library = state.library().await;
    Ok(match range {
        Some(revisions) => revisions.patch(library.root(), &path).await?,
        None => workspace::diff(library.root(), &path).await?,
    })
}

#[tauri::command]
pub async fn git_push_preview(
    state: State<'_, AppState>,
    remote: String,
) -> Result<PushPreview, String> {
    let cfg = state.config.lock().await.clone();
    Ok(state
        .sync
        .push_preview(std::path::Path::new(&cfg.library_dir), &cfg.sync, &remote)
        .await?)
}

#[tauri::command]
pub async fn git_push_files(
    state: State<'_, AppState>,
    range: GitRange,
) -> Result<Vec<Change>, String> {
    Ok(range.changes(state.library().await.root()).await?)
}

#[tauri::command]
pub async fn git_action(state: State<'_, AppState>, action: GitAction) -> Result<(), String> {
    let cfg = state.config.lock().await.clone();
    state
        .sync
        .git_action(std::path::Path::new(&cfg.library_dir), &cfg.sync, action)
        .await
        .map_err(|err| match err {
            dockforge_core::DockForgeError::Sync(message) => message,
            other => other.to_string(),
        })
}

fn spawn_docker_task(
    app: AppHandle,
    runner: dockforge_docker::DockerCliRunner,
    title: String,
    args: Vec<String>,
    cwd: Option<PathBuf>,
    delete_dir_on_success: Option<PathBuf>,
) -> TaskStartedResponse {
    let task_id = Uuid::new_v4().to_string();
    let command = format!("docker {}", args.join(" "));
    let task_id_clone = task_id.clone();
    let title_clone = title.clone();
    let command_clone = command.clone();

    tokio::spawn(async move {
        let _ = app.emit(
            EVENT_TASK_LOG,
            TaskLogEvent {
                task_id: task_id_clone.clone(),
                title: title_clone.clone(),
                stream: "system".to_string(),
                line: format!("$ {command_clone}"),
                timestamp: Utc::now().to_rfc3339(),
            },
        );

        let app_for_log = app.clone();
        let tid_log = task_id_clone.clone();
        let title_log = title_clone.clone();
        let cb: LogCallback = Arc::new(move |stream: &str, line: &str| {
            let _ = app_for_log.emit(
                EVENT_TASK_LOG,
                TaskLogEvent {
                    task_id: tid_log.clone(),
                    title: title_log.clone(),
                    stream: stream.to_string(),
                    line: line.to_string(),
                    timestamp: Utc::now().to_rfc3339(),
                },
            );
        });

        let result = runner
            .run_command("docker", &args, cwd.as_deref(), cb)
            .await;

        let finished = match result {
            Ok(exec) => {
                let mut msg = if exec.success {
                    "执行完成".to_string()
                } else {
                    format!("命令退出码: {:?}", exec.exit_code)
                };
                if exec.success {
                    if let Some(dir) = delete_dir_on_success {
                        match std::fs::remove_dir_all(&dir) {
                            Ok(()) => {
                                msg = "已卸载容器并删除本地项目目录".to_string();
                                if let Err(e) =
                                    app.state::<AppState>().set_working_dir(dir, None).await
                                {
                                    msg.push_str(&format!("，清除运行目录记录失败: {e}"));
                                }
                            }
                            Err(e) => {
                                msg = format!("容器已卸载，但删除项目目录失败: {e}");
                            }
                        }
                    }
                }
                TaskFinishedEvent {
                    task_id: task_id_clone,
                    title: title_clone,
                    success: exec.success,
                    exit_code: exec.exit_code,
                    message: msg,
                }
            }
            Err(err) => TaskFinishedEvent {
                task_id: task_id_clone,
                title: title_clone,
                success: false,
                exit_code: None,
                message: err.to_string(),
            },
        };

        let _ = app.emit(EVENT_TASK_DONE, finished);
    });

    TaskStartedResponse {
        task_id,
        title,
        command,
    }
}
