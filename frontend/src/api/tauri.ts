import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview, type DragDropEvent } from "@tauri-apps/api/webview";
import { open, save } from "@tauri-apps/plugin-dialog";
import type {
  AppConfig,
  ComposeAction,
  ContainerAction,
  CreateStackRequest,
  DockerOverview,
  DockerfileBuildRequest,
  DockerfileRunRequest,
  DroppedPathsInfo,
  ImportStackRequest,
  ProjectLogLine,
  PruneReport,
  StackDetail,
  StackFileEntry,
  StackSummary,
  GitAction,
  GitConflictFile,
  GitChange,
  GitCommit,
  GitLogEntry,
  GitLogQuery,
  GitIgnoreMode,
  GitIgnorePlan,
  GitOverview,
  GitPushPreview,
  GitRange,
  TaskFinishedEvent,
  TaskLogEvent,
  TaskStartedResponse,
  UiLayoutConfig,
  UninstallStackOptions,
  UploadFilesRequest,
} from "../types/dockforge";

export const isTauriRuntime = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export interface McpProjectChange {
  project: string;
  newName: string | null;
  file: string | null;
}

export const api = {
  checkEnvironment: () => invoke("check_environment"),
  setMcpDirtyProject: (project: string | null) => invoke<void>("set_mcp_dirty_project", { project }),
  onMcpProjectChanged: (handler: (event: McpProjectChange) => void) =>
    listen<McpProjectChange>("dockforge://mcp-project-changed", (e) => handler(e.payload)),
  getAppConfig: () => invoke<AppConfig>("get_app_config"),
  updateAppConfig: (libraryDir?: string, autoRefreshSeconds?: number) =>
    invoke<AppConfig>("update_app_config", { libraryDir, autoRefreshSeconds }),
  saveLayoutConfig: (layout: UiLayoutConfig) =>
    invoke<UiLayoutConfig>("save_layout_config", { layout }),
  exportLayoutToFile: (filePath: string) =>
    invoke<void>("export_layout_to_file", { filePath }),
  importLayoutFromFile: (filePath: string) =>
    invoke<UiLayoutConfig>("import_layout_from_file", { filePath }),
  classifyDroppedPaths: (paths: string[]) =>
    invoke<DroppedPathsInfo>("classify_dropped_paths", { paths }),
  restartApp: () => invoke<void>("restart_app"),

  listStacks: () => invoke<StackSummary[]>("list_stacks"),
  getStack: (stackName: string) => invoke<StackDetail>("get_stack", { stackName }),
  listStackEntries: (stackName: string, folder: string) =>
    invoke<StackFileEntry[]>("list_stack_entries", { stackName, folder }),
  createStackEntry: (stackName: string, relativePath: string, isDirectory: boolean) =>
    invoke<void>("create_stack_entry", { stackName, relativePath, isDirectory }),
  readStackFile: (stackName: string, relativeFile: string) =>
    invoke<string>("read_stack_file", { stackName, relativeFile }),
  saveStackFile: (stackName: string, relativeFile: string, content: string) =>
    invoke<void>("save_stack_file", { stackName, relativeFile, content }),
  deleteStackFile: (stackName: string, relativeFile: string) =>
    invoke<void>("delete_stack_file", { stackName, relativeFile }),
  createStack: (request: CreateStackRequest) => invoke<StackDetail>("create_stack", { request }),
  importStack: (request: ImportStackRequest) => invoke<StackDetail>("import_stack", { request }),
  uploadStackFiles: (request: UploadFilesRequest) =>
    invoke<StackDetail>("upload_stack_files", { request }),
  deleteStack: (stackName: string) => invoke<void>("delete_stack", { stackName }),
  generateEnvExample: (stackName: string) =>
    invoke<string>("generate_env_example", { stackName }),
  openStackFolder: (stackName: string, working = false) => invoke<void>("open_stack_folder", { stackName, working }),
  setStackWorkingDir: (stackName: string, workingDir?: string) =>
    invoke<void>("set_stack_working_dir", { stackName, workingDir }),
  openLibraryFolder: () => invoke<void>("open_library_folder"),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  openServiceWindow: (project: string) => invoke<void>("open_service_window", { project }),
  openContainerTerminal: (id: string) => invoke<void>("open_container_terminal", { id }),

  runComposeAction: (
    stackName: string,
    composeFile: string | undefined,
    action: ComposeAction,
    service?: string,
  ) =>
    invoke<TaskStartedResponse>("run_compose_action", {
      stackName,
      composeFile,
      action,
      service,
    }),
  uninstallStack: (options: UninstallStackOptions) =>
    invoke<TaskStartedResponse>("uninstall_stack", { options }),
  buildDockerfile: (request: DockerfileBuildRequest) =>
    invoke<TaskStartedResponse>("build_dockerfile", { request }),
  runDockerfileContainer: (request: DockerfileRunRequest) =>
    invoke<TaskStartedResponse>("run_dockerfile_container", { request }),

  getDockerOverview: () => invoke<DockerOverview>("get_docker_overview"),
  containerAction: (
    id: string,
    action: ContainerAction,
    force = false,
    removeVolumes = false,
  ) => invoke<void>("container_action", { id, action, force, removeVolumes }),
  getContainerLogs: (id: string, tail = 200) =>
    invoke<string>("get_container_logs", { id, tail }),
  getComposeProjectLogs: (project: string, tail = 80) =>
    invoke<ProjectLogLine[]>("get_compose_project_logs", { project, tail }),
  inspectContainer: (id: string) => invoke<string>("inspect_container", { id }),
  exportImages(imageIds: string[], name: string, report: (bytes: number) => void) {
    const progress = new Channel<number>();
    progress.onmessage = report;
    return invoke<string | null>("export_images", { imageIds, name, progress });
  },
  removeImage: (id: string, force = false) => invoke<void>("remove_image", { id, force }),
  removeVolume: (name: string, force = false) => invoke<void>("remove_volume", { name, force }),
  removeNetwork: (id: string) => invoke<void>("remove_network", { id }),
  pruneDocker: (pruneVolumes: boolean) => invoke<PruneReport>("prune_docker", { pruneVolumes }),

  gitOverview: () => invoke<GitOverview>("git_overview"),
  gitConflictFile: (path: string) => invoke<GitConflictFile>("git_conflict_file", { path }),
  gitIgnorePlan: (path: string, mode: GitIgnoreMode) =>
    invoke<GitIgnorePlan>("git_ignore_plan", { path, mode }),
  gitAction: (action: GitAction) => invoke<void>("git_action", { action }),
  gitDiff: (path: string, range?: GitRange) => invoke<string>("git_diff", { path, range }),
  gitPushPreview: (remote: string) => invoke<GitPushPreview>("git_push_preview", { remote }),
  gitPushFiles: (range: GitRange) => invoke<GitChange[]>("git_push_files", { range }),
  gitHistory: () => invoke<GitCommit[]>("git_history"),
  gitLog: (query: GitLogQuery, offset = 0) =>
    invoke<{ rows: GitLogEntry[]; next: number | null }>("git_log", { query: { ...query, offset } }),

  pickDirectory: async (title = "选择包含 Compose/Dockerfile 的目录"): Promise<string | null> => {
    const selected = await open({ directory: true, multiple: false, title });
    return typeof selected === "string" ? selected : null;
  },

  pickFiles: async (): Promise<string[]> => {
    const selected = await open({
      directory: false,
      multiple: true,
      title: "选择要上传的项目文件",
    });
    if (Array.isArray(selected)) return selected;
    if (typeof selected === "string") return [selected];
    return [];
  },

  pickLayoutSavePath: async (): Promise<string | null> => {
    const selected = await save({
      title: "导出 DockForge 布局配置",
      defaultPath: "dockforge-layout.json",
      filters: [{ name: "JSON", extensions: ["json"] }],
    });
    return typeof selected === "string" ? selected : null;
  },

  pickLayoutOpenPath: async (): Promise<string | null> => {
    const selected = await open({
      directory: false,
      multiple: false,
      title: "导入 DockForge 布局配置",
      filters: [{ name: "JSON", extensions: ["json"] }],
    });
    return typeof selected === "string" ? selected : null;
  },

  onTaskLog: (handler: (event: TaskLogEvent) => void): Promise<UnlistenFn> =>
    listen<TaskLogEvent>("dockforge://task-log", (e) => handler(e.payload)),
  onTaskDone: (handler: (event: TaskFinishedEvent) => void): Promise<UnlistenFn> =>
    listen<TaskFinishedEvent>("dockforge://task-done", (e) => handler(e.payload)),
  onDragDrop: (handler: (event: DragDropEvent) => void): Promise<UnlistenFn> =>
    getCurrentWebview().onDragDropEvent((e) => handler(e.payload)),
};
