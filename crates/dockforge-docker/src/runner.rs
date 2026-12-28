use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

use dockforge_core::{
    ComposeAction, DockForgeError, DockerfileBuildRequest, DockerfileRunRequest, Result,
    TemplateLibraryManager, UninstallStackOptions,
};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub type LogCallback = Arc<dyn Fn(&str, &str) + Send + Sync>;

#[derive(Debug, Clone)]
pub struct TaskExecutionResult {
    pub success: bool,
    pub exit_code: Option<i32>,
    pub command_display: String,
}

#[derive(Debug, Default, Clone)]
pub struct DockerCliRunner;

impl DockerCliRunner {
    pub fn new() -> Self {
        Self
    }

    pub async fn run_command(
        &self,
        program: &str,
        args: &[String],
        cwd: Option<&Path>,
        on_log: LogCallback,
    ) -> Result<TaskExecutionResult> {
        let display = format!("{program} {}", args.join(" "));
        let mut cmd = Command::new(program);
        cmd.args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null());
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = cmd
            .spawn()
            .map_err(|e| DockForgeError::Docker(format!("启动命令失败 ({display}): {e}")))?;

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let out_cb = Arc::clone(&on_log);
        let out_task = tokio::spawn(async move {
            if let Some(out) = stdout {
                let mut lines = BufReader::new(out).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    out_cb("stdout", &line);
                }
            }
        });

        let err_cb = Arc::clone(&on_log);
        let err_task = tokio::spawn(async move {
            if let Some(err) = stderr {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    err_cb("stderr", &line);
                }
            }
        });

        let status = child
            .wait()
            .await
            .map_err(|e| DockForgeError::Docker(format!("等待命令结束失败 ({display}): {e}")))?;

        let _ = out_task.await;
        let _ = err_task.await;

        Ok(TaskExecutionResult {
            success: status.success(),
            exit_code: status.code(),
            command_display: display,
        })
    }
}

pub fn build_compose_args(
    compose_file: Option<&str>,
    project_name: Option<&str>,
    action: ComposeAction,
    service: Option<&str>,
) -> Vec<String> {
    let mut args = vec!["compose".to_string()];
    if let Some(file) = compose_file {
        if !file.trim().is_empty() {
            args.push("-f".to_string());
            args.push(file.trim().to_string());
        }
    }
    if let Some(project) = project_name {
        if !project.trim().is_empty() {
            args.push("-p".to_string());
            args.push(project.trim().to_string());
        }
    }
    match action {
        ComposeAction::Up => args.extend(["up", "-d"].into_iter().map(str::to_string)),
        ComposeAction::UpBuild => {
            args.extend(["up", "-d", "--build"].into_iter().map(str::to_string))
        }
        ComposeAction::Build => args.push("build".to_string()),
        ComposeAction::Pull => args.push("pull".to_string()),
        ComposeAction::Restart => args.push("restart".to_string()),
        ComposeAction::Stop => args.push("stop".to_string()),
        ComposeAction::Down => args.push("down".to_string()),
    }
    if action != ComposeAction::Down {
        if let Some(svc) = service.map(str::trim).filter(|name| !name.is_empty()) {
            // Docker 标签也可提供服务名。明确结束选项解析，避免被当作子命令参数。
            args.extend(["--".to_string(), svc.to_string()]);
        }
    }
    args
}

/// 读取项目库副本，保留原运行目录中的相对挂载和 .env。
pub fn compose_command(
    library: &TemplateLibraryManager,
    stack: &str,
    file: Option<&str>,
    action: ComposeAction,
    service: Option<&str>,
) -> Result<(PathBuf, Vec<String>)> {
    let name = match file {
        Some(path) => path.to_owned(),
        None => {
            let files = library.get_stack(stack)?.summary.compose_files;
            let [only] = files.as_slice() else {
                return Err(DockForgeError::InvalidInput(
                    "请先选择要操作的 Compose 文件".into(),
                ));
            };
            only.clone()
        }
    };
    let config = library.resolve_stack_file(stack, &name)?;
    let lower = name.to_ascii_lowercase();
    if !config.is_file() || !(lower.ends_with(".yml") || lower.ends_with(".yaml")) {
        return Err(DockForgeError::InvalidInput(format!(
            "无效的 Compose 文件: {name}"
        )));
    }
    let cwd = library.working_dir(stack)?;
    let external = cwd != library.resolve_stack_dir(stack)?;
    let path = if external {
        config.to_string_lossy().into_owned()
    } else {
        name
    };
    let mut args = build_compose_args(Some(&path), Some(stack), action, service);
    if external {
        args.splice(
            1..1,
            [
                "--project-directory".into(),
                cwd.to_string_lossy().into_owned(),
            ],
        );
    }
    Ok((cwd, args))
}

pub fn uninstall_command(
    library: &TemplateLibraryManager,
    opts: &UninstallStackOptions,
) -> Result<(PathBuf, Vec<String>)> {
    let (cwd, mut args) = compose_command(
        library,
        &opts.stack_name,
        opts.compose_file.as_deref(),
        ComposeAction::Down,
        None,
    )?;
    args.push("--remove-orphans".to_string());
    if opts.remove_volumes {
        args.push("--volumes".to_string());
    }
    if opts.remove_local_images {
        args.push("--rmi".to_string());
        args.push("local".to_string());
    }
    Ok((cwd, args))
}

pub fn build_dockerfile_build_args(req: &DockerfileBuildRequest) -> Result<Vec<String>> {
    if req.tag.trim().is_empty() {
        return Err(DockForgeError::InvalidInput("镜像标签不能为空".to_string()));
    }
    let mut args = vec![
        "build".to_string(),
        "-f".to_string(),
        req.dockerfile.trim().to_string(),
        "-t".to_string(),
        req.tag.trim().to_string(),
    ];
    if req.no_cache {
        args.push("--no-cache".to_string());
    }
    if let Some(build_args) = &req.build_args {
        for (k, v) in build_args {
            if !k.trim().is_empty() {
                args.push("--build-arg".to_string());
                args.push(format!("{}={}", k.trim(), v));
            }
        }
    }
    args.push(".".to_string());
    Ok(args)
}

pub fn build_dockerfile_run_args(req: &DockerfileRunRequest) -> Result<Vec<String>> {
    if req.image.trim().is_empty() {
        return Err(DockForgeError::InvalidInput("镜像名称不能为空".to_string()));
    }
    let mut args = vec!["run".to_string()];
    if req.detach {
        args.push("-d".to_string());
    }
    if req.remove_on_exit {
        args.push("--rm".to_string());
    }
    if let Some(name) = &req.container_name {
        if !name.trim().is_empty() {
            args.push("--name".to_string());
            args.push(name.trim().to_string());
        }
    }
    for p in &req.ports {
        if !p.trim().is_empty() {
            args.push("-p".to_string());
            args.push(p.trim().to_string());
        }
    }
    for e in &req.env_vars {
        if !e.trim().is_empty() {
            args.push("-e".to_string());
            args.push(e.trim().to_string());
        }
    }
    args.push(req.image.trim().to_string());
    Ok(args)
}

pub async fn check_cli_version(program: &str, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd.output().await.ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        text.lines().next().map(str::to_string)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn compose_args_match_expected() {
        assert_eq!(
            build_compose_args(Some("compose.yaml"), None, ComposeAction::UpBuild, None),
            vec!["compose", "-f", "compose.yaml", "up", "-d", "--build"]
        );
        assert_eq!(
            build_compose_args(
                Some("compose.yaml"),
                Some("rustfs"),
                ComposeAction::Up,
                Some("volume-permission-helper")
            ),
            vec![
                "compose",
                "-f",
                "compose.yaml",
                "-p",
                "rustfs",
                "up",
                "-d",
                "--",
                "volume-permission-helper"
            ]
        );
        assert_eq!(
            build_compose_args(None, Some("rustfs"), ComposeAction::Down, Some("rustfs")),
            vec!["compose", "-p", "rustfs", "down"]
        );
    }

    #[test]
    fn service_names_are_positional_arguments() {
        assert_eq!(
            build_compose_args(None, Some("demo"), ComposeAction::Stop, Some("--timeout")),
            vec!["compose", "-p", "demo", "stop", "--", "--timeout"]
        );
    }

    #[test]
    fn central_config_keeps_the_external_working_directory() {
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join("demo");
        let source = root.path().join("本机服务");
        std::fs::create_dir(&project).unwrap();
        std::fs::create_dir(&source).unwrap();
        let file = project.join("docker-compose.yml");
        std::fs::write(&file, "services: {}").unwrap();
        let library = TemplateLibraryManager::from_config(&dockforge_core::AppConfig {
            library_dir: root.path().to_string_lossy().into_owned(),
            compose_working_dirs: [(project.clone(), source.clone())].into(),
            ..Default::default()
        });
        let command = || compose_command(&library, "demo", None, ComposeAction::Up, None);
        let (cwd, args) = command().unwrap();
        assert_eq!(cwd, source);
        assert_eq!(
            args,
            [
                "compose",
                "--project-directory",
                source.to_str().unwrap(),
                "-f",
                file.to_str().unwrap(),
                "-p",
                "demo",
                "up",
                "-d"
            ]
        );
        assert_eq!(
            library
                .get_stack("demo")
                .unwrap()
                .summary
                .working_dir
                .as_deref(),
            source.to_str()
        );
        assert!(compose_command(
            &library,
            "demo",
            Some("../other.yml"),
            ComposeAction::Down,
            None
        )
        .is_err());
        std::fs::remove_dir(&source).unwrap();
        assert!(command().is_err());
    }

    #[test]
    fn uninstall_args_include_selected_flags() {
        let root = tempfile::tempdir().unwrap();
        let library = TemplateLibraryManager::new(root.path());
        std::fs::create_dir(root.path().join("rustfs")).unwrap();
        library
            .create_entry("rustfs", "compose.yaml", false)
            .unwrap();
        let (cwd, args) = uninstall_command(
            &library,
            &UninstallStackOptions {
                stack_name: "rustfs".to_string(),
                compose_file: Some("compose.yaml".to_string()),
                remove_volumes: true,
                remove_local_images: true,
                delete_template_dir: false,
            },
        )
        .unwrap();
        assert_eq!(cwd, root.path().join("rustfs"));
        assert_eq!(
            args,
            vec![
                "compose",
                "-f",
                "compose.yaml",
                "-p",
                "rustfs",
                "down",
                "--remove-orphans",
                "--volumes",
                "--rmi",
                "local"
            ]
        );
    }

    #[test]
    fn dockerfile_build_and_run_args_work() {
        let mut build_args = BTreeMap::new();
        build_args.insert("VERSION".to_string(), "1.0".to_string());
        let args = build_dockerfile_build_args(&DockerfileBuildRequest {
            stack_name: "demo".to_string(),
            dockerfile: "Dockerfile".to_string(),
            tag: "demo:latest".to_string(),
            no_cache: true,
            build_args: Some(build_args),
        })
        .unwrap();
        assert_eq!(
            args,
            vec![
                "build",
                "-f",
                "Dockerfile",
                "-t",
                "demo:latest",
                "--no-cache",
                "--build-arg",
                "VERSION=1.0",
                "."
            ]
        );

        let run_args = build_dockerfile_run_args(&DockerfileRunRequest {
            image: "demo:latest".to_string(),
            container_name: Some("demo-run".to_string()),
            ports: vec!["8080:80".to_string()],
            env_vars: vec!["FOO=bar".to_string()],
            detach: true,
            remove_on_exit: false,
        })
        .unwrap();
        assert_eq!(
            run_args,
            vec![
                "run",
                "-d",
                "--name",
                "demo-run",
                "-p",
                "8080:80",
                "-e",
                "FOO=bar",
                "demo:latest"
            ]
        );
    }
}
