use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use chrono::{DateTime, Utc};

use crate::error::{DockForgeError, Result};
use crate::models::{
    CreateStackRequest, DroppedPathsInfo, ImportStackRequest, ProjectKind, StackDetail,
    StackFileEntry, StackSummary, UploadFilesRequest,
};

const COMPOSE_CANDIDATES: &[&str] = &[
    "compose.yaml",
    "compose.yml",
    "docker-compose.yaml",
    "docker-compose.yml",
];

fn is_compose_file(lower: &str) -> bool {
    let Some(stem) = lower
        .strip_suffix(".yaml")
        .or_else(|| lower.strip_suffix(".yml"))
    else {
        return false;
    };
    COMPOSE_CANDIDATES.contains(&lower)
        || stem.ends_with(".compose")
        || ["compose.", "compose-", "docker-compose.", "docker-compose-"]
            .iter()
            .any(|prefix| stem.starts_with(prefix))
}

const DEFAULT_COMPOSE_TEMPLATE: &str = r#"services:
  app:
    image: nginx:alpine
    container_name: sample-app
    ports:
      - "127.0.0.1:8080:80"
    restart: unless-stopped
"#;

const DEFAULT_DOCKERFILE_TEMPLATE: &str = r#"FROM alpine:3.20
WORKDIR /app
CMD ["sh", "-c", "echo 'Hello from DockForge' && sleep infinity"]
"#;

const GITIGNORE_HEADER: &str = "# Managed by DockForge";

pub struct TemplateLibraryManager {
    root: PathBuf,
    working_dirs: BTreeMap<PathBuf, PathBuf>,
}

impl TemplateLibraryManager {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            working_dirs: BTreeMap::new(),
        }
    }

    pub fn from_config(config: &crate::AppConfig) -> Self {
        Self {
            root: PathBuf::from(&config.library_dir),
            working_dirs: config.compose_working_dirs.clone(),
        }
    }

    fn inspect(&self, name: &str, path: &Path) -> Result<StackSummary> {
        let mut summary = inspect_stack_dir(name, path)?;
        summary.working_dir = self
            .working_dirs
            .get(path)
            .map(|p| p.to_string_lossy().into_owned());
        Ok(summary)
    }

    pub fn working_dir(&self, stack: &str) -> Result<PathBuf> {
        let dir = self.resolve_stack_dir(stack)?;
        let working = self.working_dirs.get(&dir).unwrap_or(&dir);
        if !working.is_absolute() || !working.is_dir() {
            return Err(DockForgeError::NotFound(format!(
                "运行目录不可用，请重新选择: {}",
                working.display()
            )));
        }
        Ok(working.clone())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn ensure_root(&self) -> Result<()> {
        fs::create_dir_all(&self.root)?;
        Ok(())
    }

    pub fn list_stacks(&self) -> Result<Vec<StackSummary>> {
        self.ensure_root()?;
        let mut stacks = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let path = entry.path();
            if !entry.file_type()?.is_dir() || is_link(&entry.metadata()?) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            if let Ok(summary) = self.inspect(&name, &path) {
                stacks.push(summary);
            }
        }
        stacks.sort_by_key(|a| a.name.to_lowercase());
        Ok(stacks)
    }

    pub fn get_stack(&self, stack_name: &str) -> Result<StackDetail> {
        let dir = self.resolve_stack_dir(stack_name)?;
        if !dir.is_dir() {
            return Err(DockForgeError::NotFound(format!(
                "项目不存在: {stack_name}"
            )));
        }
        let summary = self.inspect(stack_name, &dir)?;
        let mut files = self.list_entries(stack_name, "")?;
        files.retain(|item| !item.is_directory);
        Ok(StackDetail { summary, files })
    }

    /// 仅查询展开的一层，避免扫描挂载的数据目录。
    pub fn list_entries(&self, stack_name: &str, folder: &str) -> Result<Vec<StackFileEntry>> {
        let dir = if folder.is_empty() {
            self.resolve_stack_dir(stack_name)?
        } else {
            self.resolve_stack_file(stack_name, folder)?
        };
        let mut files = Vec::new();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let meta = entry.metadata()?;
            if name.eq_ignore_ascii_case(".git")
                || is_link(&meta)
                || !(meta.is_dir() || meta.is_file())
            {
                continue;
            }
            files.push(StackFileEntry {
                is_directory: meta.is_dir(),
                is_sensitive: meta.is_file() && is_sensitive_filename(&name),
                name,
                size: meta.len(),
            });
        }
        files.sort_by_cached_key(|item| (!item.is_directory, file_sort_key(&item.name)));
        Ok(files)
    }

    pub fn create_entry(&self, stack_name: &str, relative: &str, is_directory: bool) -> Result<()> {
        let path = self.resolve_stack_file(stack_name, relative)?;
        if !self.root.join(stack_name).is_dir() {
            return Err(DockForgeError::NotFound(format!(
                "项目不存在: {stack_name}"
            )));
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let result = if is_directory {
            fs::create_dir(&path)
        } else {
            fs::File::create_new(&path).map(drop)
        };
        result.map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => DockForgeError::AlreadyExists(relative.to_owned()),
            _ => e.into(),
        })
    }

    pub fn read_file(&self, stack_name: &str, relative_file: &str) -> Result<String> {
        let path = self.resolve_stack_file(stack_name, relative_file)?;
        if !path.is_file() {
            return Err(DockForgeError::NotFound(format!(
                "文件不存在: {stack_name}/{relative_file}"
            )));
        }
        Ok(fs::read_to_string(path)?)
    }

    pub fn write_file(&self, stack_name: &str, relative_file: &str, content: &str) -> Result<()> {
        let path = self.resolve_stack_file(stack_name, relative_file)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, content)?;
        Ok(())
    }

    pub fn delete_file(&self, stack_name: &str, relative_file: &str) -> Result<()> {
        let path = self.resolve_stack_file(stack_name, relative_file)?;
        if !path.is_file() {
            return Err(DockForgeError::NotFound(format!(
                "文件不存在: {stack_name}/{relative_file}"
            )));
        }
        fs::remove_file(path)?;
        Ok(())
    }

    pub fn create_stack(&self, req: CreateStackRequest) -> Result<StackDetail> {
        validate_stack_name(&req.name)?;
        self.ensure_root()?;
        let dir = self.root.join(&req.name);
        if dir.exists() {
            return Err(DockForgeError::AlreadyExists(format!(
                "项目已存在: {}",
                req.name
            )));
        }
        fs::create_dir_all(&dir)?;

        match req.kind {
            ProjectKind::Compose => {
                let compose = req
                    .compose_content
                    .unwrap_or_else(|| DEFAULT_COMPOSE_TEMPLATE.replace("sample-app", &req.name));
                fs::write(dir.join("compose.yaml"), compose)?;
            }
            ProjectKind::Dockerfile => {
                let df = req
                    .dockerfile_content
                    .unwrap_or_else(|| DEFAULT_DOCKERFILE_TEMPLATE.to_string());
                fs::write(dir.join("Dockerfile"), df)?;
            }
            ProjectKind::Hybrid | ProjectKind::Unknown => {
                let compose = req
                    .compose_content
                    .unwrap_or_else(|| DEFAULT_COMPOSE_TEMPLATE.replace("sample-app", &req.name));
                let df = req
                    .dockerfile_content
                    .unwrap_or_else(|| DEFAULT_DOCKERFILE_TEMPLATE.to_string());
                fs::write(dir.join("compose.yaml"), compose)?;
                fs::write(dir.join("Dockerfile"), df)?;
            }
        }

        if let Some(env_content) = req.env_content {
            if !env_content.trim().is_empty() {
                fs::write(dir.join(".env"), env_content)?;
            }
        }

        self.get_stack(&req.name)
    }

    pub fn import_stack(&self, req: ImportStackRequest) -> Result<StackDetail> {
        let source = PathBuf::from(&req.source_dir);
        if !source.is_dir() {
            return Err(DockForgeError::NotFound(format!(
                "源目录不存在: {}",
                req.source_dir
            )));
        }

        let target_name = match req.target_name {
            Some(name) if !name.trim().is_empty() => name.trim().to_string(),
            _ => source
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .ok_or_else(|| DockForgeError::InvalidInput("无法从源目录推导名称".to_string()))?,
        };
        validate_stack_name(&target_name)?;
        self.ensure_root()?;

        let target_dir = self.root.join(&target_name);
        if target_dir.exists() {
            if !req.overwrite {
                return Err(DockForgeError::AlreadyExists(format!(
                    "目标项目已存在: {target_name}"
                )));
            }
            fs::remove_dir_all(&target_dir)?;
        }

        copy_dir_recursive(&source, &target_dir)?;
        self.get_stack(&target_name)
    }

    pub fn upload_files(&self, req: UploadFilesRequest) -> Result<StackDetail> {
        validate_stack_name(&req.stack_name)?;
        if req.file_paths.is_empty() {
            return Err(DockForgeError::InvalidInput(
                "请至少选择一个文件".to_string(),
            ));
        }
        self.ensure_root()?;
        let target_dir = self.root.join(&req.stack_name);
        if !target_dir.exists() {
            if req.create_if_missing {
                fs::create_dir_all(&target_dir)?;
            } else {
                return Err(DockForgeError::NotFound(format!(
                    "项目不存在: {}",
                    req.stack_name
                )));
            }
        }

        for raw in &req.file_paths {
            let src = PathBuf::from(raw);
            if !src.is_file() {
                return Err(DockForgeError::NotFound(format!("文件不存在: {raw}")));
            }
            let file_name = src
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .ok_or_else(|| DockForgeError::InvalidInput(format!("无效文件名: {raw}")))?;
            let rel = validate_relative_path(&file_name)?;
            let dst = target_dir.join(rel);
            if dst.exists() && !req.overwrite {
                return Err(DockForgeError::AlreadyExists(format!(
                    "目标文件已存在: {}/{file_name}",
                    req.stack_name
                )));
            }
            fs::copy(&src, &dst)?;
        }

        self.get_stack(&req.stack_name)
    }

    pub fn delete_stack(&self, stack_name: &str) -> Result<()> {
        let dir = self.resolve_stack_dir(stack_name)?;
        if !dir.exists() {
            return Err(DockForgeError::NotFound(format!(
                "项目不存在: {stack_name}"
            )));
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    pub fn generate_env_example(&self, stack_name: &str) -> Result<String> {
        let env_content = self.read_file(stack_name, ".env")?;
        let example = sanitize_env_to_example(&env_content);
        self.write_file(stack_name, ".env.example", &example)?;
        Ok(example)
    }

    pub fn resolve_stack_dir(&self, stack_name: &str) -> Result<PathBuf> {
        validate_stack_name(stack_name)?;
        let dir = self.root.join(stack_name);
        reject_link(&dir)?;
        Ok(dir)
    }

    pub fn resolve_stack_file(&self, stack_name: &str, relative_file: &str) -> Result<PathBuf> {
        let mut path = self.resolve_stack_dir(stack_name)?;
        let rel = validate_relative_path(relative_file)?;
        for part in &rel {
            let name = part.to_string_lossy();
            if name.eq_ignore_ascii_case(".git") || name.contains(':') || name.ends_with([' ', '.'])
            {
                return Err(DockForgeError::SecurityViolation(format!(
                    "无效的文件或目录名: {name}"
                )));
            }
            path.push(part);
            reject_link(&path)?;
        }
        Ok(path)
    }
}

fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    metadata.is_symlink()
}

pub fn reject_link(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if is_link(&meta) => Err(DockForgeError::SecurityViolation(
            "不能访问项目内的链接".into(),
        )),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

pub fn classify_dropped_paths(paths: &[String]) -> DroppedPathsInfo {
    let mut info = DroppedPathsInfo::default();
    for raw in paths {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let path = Path::new(trimmed);
        if path.is_dir() {
            info.dirs.push(trimmed.to_string());
        } else if path.is_file() {
            info.files.push(trimmed.to_string());
        }
    }
    info
}

pub fn validate_stack_name(name: &str) -> Result<()> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(DockForgeError::InvalidInput("项目名称不能为空".to_string()));
    }
    if trimmed.starts_with('.') || trimmed.contains('/') || trimmed.contains('\\') {
        return Err(DockForgeError::SecurityViolation(format!(
            "非法的项目名称: {name}"
        )));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(DockForgeError::InvalidInput(
            "项目名称仅支持英文字母、数字、-、_ 和 .".to_string(),
        ));
    }
    Ok(())
}

pub fn validate_relative_path(relative: &str) -> Result<PathBuf> {
    let path = Path::new(relative);
    if relative.trim().is_empty() || path.is_absolute() {
        return Err(DockForgeError::SecurityViolation(format!(
            "禁止访问绝对或空路径: {relative}"
        )));
    }
    let mut clean = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(DockForgeError::SecurityViolation(format!(
                    "检测到越界路径: {relative}"
                )));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(DockForgeError::InvalidInput("文件路径不能为空".to_string()));
    }
    Ok(clean)
}

pub fn is_sensitive_filename(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower == ".env"
        || (lower.starts_with(".env.") && lower != ".env.example" && lower != ".env.sample")
        || lower.ends_with(".key")
        || lower.ends_with(".pem")
        || lower.ends_with(".p12")
        || lower.ends_with(".pfx")
}

pub fn sanitize_env_to_example(content: &str) -> String {
    let mut lines = Vec::new();
    for raw_line in content.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            lines.push(raw_line.to_string());
            continue;
        }
        if let Some((key, _)) = raw_line.split_once('=') {
            let key_clean = key.trim();
            if key_clean.is_empty() {
                lines.push(raw_line.to_string());
            } else {
                lines.push(format!("{key_clean}="));
            }
        } else {
            lines.push(raw_line.to_string());
        }
    }
    let mut out = lines.join("\n");
    if content.ends_with('\n') || !out.is_empty() {
        out.push('\n');
    }
    out
}

/// 刷新项目根目录的 `.gitignore`，默认忽略所有 `.env` 文件，仅放行白名单服务。
pub fn ensure_library_gitignore(library_dir: &Path, include_env_stacks: &[String]) -> Result<()> {
    fs::create_dir_all(library_dir)?;
    let mut lines = vec![
        GITIGNORE_HEADER.to_string(),
        ".env".to_string(),
        "**/.env".to_string(),
        ".env.*".to_string(),
        "*.key".to_string(),
        "*.pem".to_string(),
        "*.p12".to_string(),
        "*.pfx".to_string(),
        "!.env.example".to_string(),
        "!.env.sample".to_string(),
        "!**/.env.example".to_string(),
    ];

    let mut allowed: Vec<String> = include_env_stacks
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && validate_stack_name(s).is_ok())
        .collect();
    allowed.sort();
    allowed.dedup();
    for stack in allowed {
        lines.push(format!("!{stack}/.env"));
    }

    let content = format!("{}\n", lines.join("\n"));
    fs::write(library_dir.join(".gitignore"), content)?;
    Ok(())
}

fn inspect_stack_dir(name: &str, dir: &Path) -> Result<StackSummary> {
    let mut compose_files = Vec::new();
    let mut dockerfiles = Vec::new();
    let mut has_env = false;
    let mut has_env_example = false;
    let mut file_count = 0usize;
    let mut latest_modified = None;

    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if is_link(&entry.metadata()?) {
            continue;
        }
        file_count += 1;
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let lower = file_name.to_lowercase();

        if is_compose_file(&lower) {
            compose_files.push(file_name.clone());
        } else if lower == "dockerfile" || lower.ends_with(".dockerfile") {
            dockerfiles.push(file_name.clone());
        }

        if file_name == ".env" {
            has_env = true;
        } else if file_name == ".env.example" {
            has_env_example = true;
        }

        if let Ok(meta) = entry.metadata() {
            if let Ok(mod_time) = meta.modified() {
                if latest_modified.is_none_or(|cur| mod_time > cur) {
                    latest_modified = Some(mod_time);
                }
            }
        }
    }

    compose_files.sort();
    dockerfiles.sort();

    let kind = match (!compose_files.is_empty(), !dockerfiles.is_empty()) {
        (true, true) => ProjectKind::Hybrid,
        (true, false) => ProjectKind::Compose,
        (false, true) => ProjectKind::Dockerfile,
        (false, false) => ProjectKind::Unknown,
    };

    let updated_at = latest_modified.map(|t| {
        let dt: DateTime<Utc> = t.into();
        dt.to_rfc3339()
    });

    Ok(StackSummary {
        name: name.to_string(),
        path: dir.to_string_lossy().into_owned(),
        working_dir: None,
        kind,
        compose_files,
        dockerfiles,
        has_env,
        has_env_example,
        file_count,
        updated_at,
    })
}

fn file_sort_key(name: &str) -> (u8, String) {
    let lower = name.to_lowercase();
    let priority = if is_compose_file(&lower) {
        0
    } else if lower == "dockerfile" || lower.ends_with(".dockerfile") {
        1
    } else if lower == ".env" {
        2
    } else if lower == ".env.example" {
        3
    } else {
        4
    };
    (priority, lower)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == ".git" {
            continue;
        }
        let src_path = entry.path();
        let dst_path = dst.join(&name);
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else if src_path.is_file() {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn create_list_read_write_and_delete_stack() {
        let root = tempdir().unwrap();
        let mgr = TemplateLibraryManager::new(root.path());

        let created = mgr
            .create_stack(CreateStackRequest {
                name: "rustfs".to_string(),
                kind: ProjectKind::Compose,
                compose_content: None,
                dockerfile_content: None,
                env_content: Some("PORT=19000\nSECRET=topsecret\n".to_string()),
            })
            .unwrap();

        assert_eq!(created.summary.kind, ProjectKind::Compose);
        assert!(created.summary.has_env);

        let list = mgr.list_stacks().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "rustfs");

        let example = mgr.generate_env_example("rustfs").unwrap();
        assert_eq!(example, "PORT=\nSECRET=\n");

        mgr.write_file("rustfs", "README.md", "# RustFS").unwrap();
        assert_eq!(mgr.read_file("rustfs", "README.md").unwrap(), "# RustFS");

        mgr.delete_file("rustfs", "README.md").unwrap();
        assert!(mgr.read_file("rustfs", "README.md").is_err());

        mgr.delete_stack("rustfs").unwrap();
        assert!(mgr.list_stacks().unwrap().is_empty());
    }

    #[test]
    fn import_stack_detects_hybrid_project() {
        let src = tempdir().unwrap();
        let lib = tempdir().unwrap();
        fs::write(src.path().join("compose.yaml"), "services: {}\n").unwrap();
        fs::write(src.path().join("Dockerfile"), "FROM alpine\n").unwrap();
        fs::write(src.path().join(".env"), "KEY=val\n").unwrap();

        let mgr = TemplateLibraryManager::new(lib.path());
        let imported = mgr
            .import_stack(ImportStackRequest {
                source_dir: src.path().to_string_lossy().into_owned(),
                target_name: Some("my-hybrid".to_string()),
                overwrite: false,
            })
            .unwrap();

        assert_eq!(imported.summary.kind, ProjectKind::Hybrid);
        assert_eq!(imported.summary.compose_files, vec!["compose.yaml"]);
        assert_eq!(imported.summary.dockerfiles, vec!["Dockerfile"]);
    }

    #[test]
    fn lists_one_level_and_creates_nested_entries_without_overwriting() {
        let root = tempdir().unwrap();
        let mgr = TemplateLibraryManager::new(root.path());
        fs::create_dir(root.path().join("app")).unwrap();
        mgr.create_entry("app", ".data/空目录", true).unwrap();
        let file = ".data/配置 文件/test.json";
        mgr.create_entry("app", file, false).unwrap();
        mgr.write_file("app", file, "saved").unwrap();
        assert!(mgr.create_entry("app", file, false).is_err());
        assert!(mgr.create_entry("app", ".data/空目录", true).is_err());
        assert_eq!(mgr.read_file("app", file).unwrap(), "saved");
        let entries = mgr.list_entries("app", "").unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, ".data");
        assert!(entries[0].is_directory);
        assert!(mgr.list_entries("app", ".data/空目录").unwrap().is_empty());
        let files = mgr.list_entries("app", ".data/配置 文件").unwrap();
        assert_eq!(files[0].name, "test.json");
        assert!(!files[0].is_directory);
        assert!(mgr.get_stack("app").unwrap().files.is_empty());
        for path in [
            "../other",
            ".git/config",
            ".data/../secret",
            "a/.Git/HEAD",
            "",
        ] {
            assert!(mgr.create_entry("app", path, false).is_err());
            assert!(mgr.list_entries("app", path).is_err() || path.is_empty());
        }
        assert!(mgr.create_entry("missing", "file", false).is_err());
    }

    #[test]
    fn blocks_path_traversal() {
        let lib = tempdir().unwrap();
        let mgr = TemplateLibraryManager::new(lib.path());
        assert!(mgr.read_file("../escape", "a.txt").is_err());
        assert!(mgr.read_file("demo", "../secret.txt").is_err());
        assert!(mgr.write_file("demo", "/etc/passwd", "x").is_err());
        assert!(mgr.delete_file("demo", "../secret.txt").is_err());
    }

    #[test]
    fn upload_files_creates_appends_and_checks_conflicts() {
        let src = tempdir().unwrap();
        let lib = tempdir().unwrap();
        let compose_path = src.path().join("compose.yaml");
        let env_path = src.path().join(".env");
        fs::write(&compose_path, "services:\n  web:\n    image: nginx\n").unwrap();
        fs::write(&env_path, "PORT=8080\n").unwrap();

        let mgr = TemplateLibraryManager::new(lib.path());
        let created = mgr
            .upload_files(UploadFilesRequest {
                stack_name: "web-demo".to_string(),
                file_paths: vec![compose_path.to_string_lossy().into_owned()],
                create_if_missing: true,
                overwrite: false,
            })
            .unwrap();
        assert_eq!(created.summary.kind, ProjectKind::Compose);
        assert_eq!(created.files.len(), 1);

        let updated = mgr
            .upload_files(UploadFilesRequest {
                stack_name: "web-demo".to_string(),
                file_paths: vec![env_path.to_string_lossy().into_owned()],
                create_if_missing: false,
                overwrite: false,
            })
            .unwrap();
        assert_eq!(updated.files.len(), 2);

        assert!(mgr
            .upload_files(UploadFilesRequest {
                stack_name: "web-demo".to_string(),
                file_paths: vec![env_path.to_string_lossy().into_owned()],
                create_if_missing: false,
                overwrite: false,
            })
            .is_err());
    }

    #[test]
    fn classify_dropped_paths_separates_dirs_and_files() {
        let root = tempdir().unwrap();
        let sub = root.path().join("rustfs");
        fs::create_dir_all(&sub).unwrap();
        let file = root.path().join("compose.yaml");
        fs::write(&file, "services: {}\n").unwrap();
        let missing = root.path().join("missing.yaml");

        let info = classify_dropped_paths(&[
            sub.to_string_lossy().into_owned(),
            file.to_string_lossy().into_owned(),
            missing.to_string_lossy().into_owned(),
        ]);
        assert_eq!(info.dirs.len(), 1);
        assert_eq!(info.files.len(), 1);
    }

    #[test]
    fn sanitize_env_preserves_comments_and_blanks() {
        let input = "# comment\n\nDB_USER=admin\nDB_PASS=123=456\n";
        let out = sanitize_env_to_example(input);
        assert_eq!(out, "# comment\n\nDB_USER=\nDB_PASS=\n");
    }

    #[test]
    fn private_keys_and_env_variants_are_sensitive_and_ignored_by_default() {
        let lib = tempdir().unwrap();
        ensure_library_gitignore(lib.path(), &[]).unwrap();
        let rules = fs::read_to_string(lib.path().join(".gitignore")).unwrap();
        for ext in ["p12", "pfx", "pem", "key"] {
            assert!(is_sensitive_filename(&format!("client.{ext}")));
            assert!(rules.lines().any(|line| line == format!("*.{ext}")));
        }
        assert!(rules.lines().any(|line| line == ".env.*"));
        for sample in [".env.example", ".env.sample"] {
            assert!(!is_sensitive_filename(sample));
            assert!(rules.lines().any(|line| line == format!("!{sample}")));
        }
    }

    #[test]
    fn gitignore_respects_env_allowlist() {
        let lib = tempdir().unwrap();
        ensure_library_gitignore(lib.path(), &["dev-tools".to_string()]).unwrap();
        let content = fs::read_to_string(lib.path().join(".gitignore")).unwrap();
        assert!(content.contains("**/.env"));
        assert!(content.contains("!**/.env.example"));
        assert!(content.contains("!dev-tools/.env"));
    }
}
