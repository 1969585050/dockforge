use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectKind {
    Compose,
    Dockerfile,
    Hybrid,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StackSummary {
    pub name: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_dir: Option<String>,
    pub kind: ProjectKind,
    pub compose_files: Vec<String>,
    pub dockerfiles: Vec<String>,
    pub has_env: bool,
    pub has_env_example: bool,
    pub file_count: usize,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StackFileEntry {
    pub name: String,
    #[serde(default)]
    pub is_directory: bool,
    pub size: u64,
    pub is_sensitive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StackDetail {
    pub summary: StackSummary,
    pub files: Vec<StackFileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateStackRequest {
    pub name: String,
    pub kind: ProjectKind,
    pub compose_content: Option<String>,
    pub dockerfile_content: Option<String>,
    pub env_content: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportStackRequest {
    pub source_dir: String,
    pub target_name: Option<String>,
    pub overwrite: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadFilesRequest {
    pub stack_name: String,
    pub file_paths: Vec<String>,
    pub create_if_missing: bool,
    pub overwrite: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DroppedPathsInfo {
    pub dirs: Vec<String>,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComposeAction {
    Up,
    UpBuild,
    Build,
    Pull,
    Restart,
    Stop,
    Down,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallStackOptions {
    pub stack_name: String,
    pub compose_file: Option<String>,
    pub remove_volumes: bool,
    pub remove_local_images: bool,
    pub delete_template_dir: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DockerfileBuildRequest {
    pub stack_name: String,
    pub dockerfile: String,
    pub tag: String,
    pub no_cache: bool,
    pub build_args: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DockerfileRunRequest {
    pub image: String,
    pub container_name: Option<String>,
    pub ports: Vec<String>,
    pub env_vars: Vec<String>,
    pub detach: bool,
    pub remove_on_exit: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContainerAction {
    Start,
    Stop,
    Restart,
    Remove,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortMapping {
    pub ip: Option<String>,
    pub private_port: u16,
    pub public_port: Option<u16>,
    pub protocol: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerMount {
    #[serde(default)]
    pub kind: String,
    pub source: String,
    pub destination: String,
    pub writable: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerNetwork {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub addresses: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerInfo {
    pub id: String,
    #[serde(default)]
    pub network_mode: Option<String>,
    #[serde(default)]
    pub image_id: String,
    #[serde(default)]
    pub networks: Vec<ContainerNetwork>,
    pub short_id: String,
    pub name: String,
    pub image: String,
    pub state: String,
    pub status: String,
    pub health: Option<String>,
    pub compose_project: Option<String>,
    pub compose_service: Option<String>,
    #[serde(default)]
    pub compose_working_dir: Option<String>,
    #[serde(default)]
    pub compose_config_files: Vec<String>,
    #[serde(default)]
    pub mounts: Vec<ContainerMount>,
    pub ports: Vec<PortMapping>,
    pub created: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageInfo {
    pub id: String,
    pub short_id: String,
    pub repo_tags: Vec<String>,
    pub size: i64,
    pub created: i64,
    pub containers: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeInfo {
    pub name: String,
    pub driver: String,
    pub mountpoint: String,
    pub created_at: Option<String>,
    pub compose_project: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkInfo {
    pub id: String,
    pub short_id: String,
    pub name: String,
    pub driver: String,
    pub scope: String,
    pub internal: bool,
    #[serde(default)]
    pub subnets: Vec<String>,
    #[serde(default)]
    pub gateways: Vec<String>,
    pub compose_project: Option<String>,
    #[serde(default)]
    pub compose_network: Option<String>,
    #[serde(default)]
    pub connectable: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateNetworkRequest {
    pub name: String,
    pub subnet: Option<String>,
    pub gateway: Option<String>,
    pub internal: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkConnectionRequest {
    pub disconnect: bool,
    pub container_id: String,
    pub network_id: String,
    pub network_name: String,
    pub compose: Option<ComposeNetworkEdit>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposeNetworkEdit {
    pub stack: String,
    pub service: String,
    pub file: String,
    pub original: String,
    pub content: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DockerOverview {
    pub connected: bool,
    pub server_version: Option<String>,
    pub api_version: Option<String>,
    pub error: Option<String>,
    pub containers: Vec<ContainerInfo>,
    pub images: Vec<ImageInfo>,
    pub volumes: Vec<VolumeInfo>,
    pub networks: Vec<NetworkInfo>,
}

impl DockerOverview {
    pub fn disconnected(error: impl std::fmt::Display) -> Self {
        Self {
            error: Some(error.to_string()),
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PruneReport {
    pub containers_deleted: usize,
    pub images_deleted: usize,
    pub volumes_deleted: usize,
    pub networks_deleted: usize,
    pub space_reclaimed: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentCheck {
    pub docker_cli: Option<String>,
    pub docker_compose: Option<String>,
    pub git_cli: Option<String>,
    pub docker_engine_connected: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GitProvider {
    #[default]
    Github,
    Gitea,
    Gitee,
    S3,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMode {
    #[default]
    HttpsToken,
    Ssh,
}

fn default_s3_region() -> String {
    "us-east-1".to_string()
}

fn default_s3_prefix() -> String {
    "library".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncConfig {
    pub provider: GitProvider,
    pub remote_url: String,
    pub branch: String,
    pub username: String,
    pub auth_mode: AuthMode,
    pub include_env_stacks: Vec<String>,
    pub commit_author_name: Option<String>,
    pub commit_author_email: Option<String>,
    #[serde(default)]
    pub s3_endpoint: String,
    #[serde(default = "default_s3_region")]
    pub s3_region: String,
    #[serde(default)]
    pub s3_bucket: String,
    #[serde(default = "default_s3_prefix")]
    pub s3_prefix: String,
    #[serde(default)]
    pub s3_access_key: String,
    #[serde(default = "default_true")]
    pub s3_force_path_style: bool,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            provider: GitProvider::Github,
            remote_url: String::new(),
            branch: "main".to_string(),
            username: String::new(),
            auth_mode: AuthMode::HttpsToken,
            include_env_stacks: Vec::new(),
            commit_author_name: None,
            commit_author_email: None,
            s3_endpoint: String::new(),
            s3_region: default_s3_region(),
            s3_bucket: String::new(),
            s3_prefix: default_s3_prefix(),
            s3_access_key: String::new(),
            s3_force_path_style: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncConfigView {
    pub config: SyncConfig,
    pub has_token: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub git_available: bool,
    pub initialized: bool,
    pub remote_url: Option<String>,
    pub branch: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    pub changed_files: Vec<String>,
    pub has_conflicts: bool,
    pub has_token: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskLogEvent {
    pub task_id: String,
    pub title: String,
    pub stream: String,
    pub line: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskFinishedEvent {
    pub task_id: String,
    pub title: String,
    pub success: bool,
    pub exit_code: Option<i32>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskStartedResponse {
    pub task_id: String,
    pub title: String,
    pub command: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectLogLine {
    pub container_id: String,
    pub container_name: String,
    pub line: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SidebarSectionsState {
    #[serde(default = "default_true")]
    pub stacks: bool,
    #[serde(default = "default_true")]
    pub containers: bool,
    #[serde(default)]
    pub images: bool,
    #[serde(default)]
    pub volumes: bool,
    #[serde(default)]
    pub networks: bool,
}

fn default_true() -> bool {
    true
}

impl Default for SidebarSectionsState {
    fn default() -> Self {
        Self {
            stacks: true,
            containers: true,
            images: false,
            volumes: false,
            networks: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiLayoutConfig {
    #[serde(default = "default_layout_version")]
    pub version: u32,
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub services_width: Option<u32>,
    #[serde(default = "default_console_height")]
    pub console_height: u32,
    #[serde(default = "default_true")]
    pub console_widescreen: bool,
    #[serde(default = "default_true")]
    pub console_expanded: bool,
    #[serde(default)]
    pub sidebar_sections: SidebarSectionsState,
}

fn default_layout_version() -> u32 {
    1
}

fn default_sidebar_width() -> u32 {
    280
}

fn default_console_height() -> u32 {
    170
}

impl Default for UiLayoutConfig {
    fn default() -> Self {
        Self {
            version: default_layout_version(),
            sidebar_width: default_sidebar_width(),
            services_width: None,
            console_height: default_console_height(),
            console_widescreen: true,
            console_expanded: true,
            sidebar_sections: SidebarSectionsState::default(),
        }
    }
}

impl UiLayoutConfig {
    pub fn sanitized(mut self) -> Self {
        self.version = default_layout_version();
        self.sidebar_width = self.sidebar_width.clamp(180, 560);
        self.services_width = self.services_width.map(|width| width.clamp(144, 1200));
        self.console_height = self.console_height.clamp(90, 480);
        self
    }
}
