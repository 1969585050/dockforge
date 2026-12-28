import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview, type DragDropEvent } from "@tauri-apps/api/webview";
import { open, save } from "@tauri-apps/plugin-dialog";
import type {
  AppConfig,
  ComposeAction,
  ContainerAction,
  CreateNetworkRequest,
  CreateStackRequest,
  DockerOverview,
  DockerfileBuildRequest,
  DockerfileRunRequest,
  DroppedPathsInfo,
  ImportStackRequest,
  NetworkConnectionRequest,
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

type FolderResult = { Ok: StackFileEntry[] } | { Err: string };
interface FolderRead {
  path: [string, string];
  resolve: (entries: StackFileEntry[]) => void;
  reject: (error: unknown) => void;
}
let folderReads: FolderRead[] = [];

// 同一轮展开或扫描的目录共用一次 IPC，单目录仍走原接口，逐目录传递错误。
async function flushFolders() {
  const batch = folderReads;
  folderReads = [];
  for (let i = 0; i < batch.length; i += 32) {
    const group = batch.slice(i, i + 32);
    try {
      if (group.length === 1) {
        const [stackName, folder] = group[0].path;
        group[0].resolve(await invoke<StackFileEntry[]>("list_stack_entries", { stackName, folder }));
        continue;
      }
      const results = await invoke<FolderResult[]>("list_stack_folders", { folders: group.map(r => r.path) });
      group.forEach((read, j) => {
        const result = results[j];
        if ("Ok" in result) read.resolve(result.Ok);
        else read.reject(result.Err);
      });
    } catch (err) {
      group.forEach(read => read.reject(err));
    }
  }
}

async function gitRead<T>(signal: AbortSignal | undefined, read: (id: string) => Promise<T>) {
  signal?.throwIfAborted();
  const id = crypto.randomUUID();
  const cancel = () => { void invoke("cancel_git_read", { requestId: id }).catch(() => {}); };
  signal?.addEventListener("abort", cancel, { once: true });
  try {
    return await read(id);
  } finally {
    signal?.removeEventListener("abort", cancel);
  }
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
  refreshStacks: (poll: boolean) => invoke<StackSummary[] | null>("list_stacks", { poll }),
  getStack: (stackName: string) => invoke<StackDetail>("get_stack", { stackName }),
  listStackEntries: (stackName: string, folder: string) =>
    new Promise<StackFileEntry[]>((resolve, reject) => {
      if (!folderReads.length) queueMicrotask(flushFolders);
      folderReads.push({ path: [stackName, folder], resolve, reject });
    }),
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

  getDockerOverview: (poll = false) => invoke<DockerOverview>("get_docker_overview", { poll }),
  containerAction: (
    id: string,
    action: ContainerAction,
    force = false,
    removeVolumes = false,
  ) => invoke<void>("container_action", { id, action, force, removeVolumes }),
  getContainerLogs: (id: string, tail = 200) =>
    invoke<string>("get_container_logs", { id, tail }),
  getComposeProjectLogs: (project: string, tail = 80, service?: string) =>
    invoke<ProjectLogLine[]>("get_compose_project_logs", { project, tail, service }),
  inspectContainer: (id: string) => invoke<string>("inspect_container", { id }),
  exportImages(imageIds: string[], name: string, report: (bytes: number) => void) {
    const progress = new Channel<number>();
    progress.onmessage = report;
    return invoke<string | null>("export_images", { imageIds, name, progress });
  },
  loadImageArchive(path: string, report: (bytes: number) => void) {
    const progress = new Channel<number>();
    progress.onmessage = report;
    return invoke<void>("load_image_archive", { path, progress });
  },
  pickImageArchives: () => open({
    title: "加载 Docker 镜像归档", multiple: true, directory: false,
    filters: [{ name: "Docker 镜像归档", extensions: ["tar", "tgz", "gz", "bz2", "xz", "zst", "zstd"] }],
  }),
  removeImage: (id: string, force = false) => invoke<void>("remove_image", { id, force }),
  removeVolume: (name: string, force = false) => invoke<void>("remove_volume", { name, force }),
  updateNetworkConnection: (request: NetworkConnectionRequest) => invoke<boolean>("update_network_connection", { request }),
  createNetwork: (request: CreateNetworkRequest) => invoke<string>("create_network", { request }),
  removeNetwork: (id: string) => invoke<void>("remove_network", { id }),
  pruneDocker: (pruneVolumes: boolean) => invoke<PruneReport>("prune_docker", { pruneVolumes }),

  // 单次文本请求不带聊天历史，也不授予模型任何工具权限。
  askAi: async (target: { baseUrl: string; model: string }, question: string, signal?: AbortSignal) => {
    signal?.throwIfAborted();
    const requestId = crypto.randomUUID();
    const input = { requestId, ...target, mcp: null, messages: [{ role: "user", content: question }] };
    const output = new Channel<string>();
    let text = "";
    output.onmessage = part => { if (!signal?.aborted) text += part; };
    const stop = () => { void invoke("stop_ai_chat", { requestId }).catch(() => {}); };
    signal?.addEventListener("abort", stop, { once: true });
    try {
      await invoke("ai_chat", { input, output });
      signal?.throwIfAborted();
      return text;
    } finally {
      signal?.removeEventListener("abort", stop);
    }
  },

  gitOverview: () => invoke<GitOverview>("git_overview"),
  gitConflictFile: (path: string) => invoke<GitConflictFile>("git_conflict_file", { path }),
  gitIgnorePlan: (path: string, mode: GitIgnoreMode) =>
    invoke<GitIgnorePlan>("git_ignore_plan", { path, mode }),
  gitAction: (action: GitAction) => invoke<void>("git_action", { action }),
  gitDiff: (path: string, range?: GitRange) => invoke<string>("git_diff", { path, range }),
  gitDiffStream: (path: string, range: GitRange | undefined, signal: AbortSignal, append: (chunk: string) => void) =>
    gitRead(signal, requestId => new Promise<void>((resolve, reject) => {
      const output = new Channel<string | null>();
      output.onmessage = chunk => {
        if (chunk === null) resolve();
        else if (!signal.aborted) append(chunk);
      };
      invoke("git_diff_stream", { path, range, requestId, output }).catch(reject);
    })),
  gitPushPreview: (remote: string) => invoke<GitPushPreview>("git_push_preview", { remote }),
  gitPushFiles: (range: GitRange) => invoke<GitChange[]>("git_push_files", { range }),
  gitHistory: () => invoke<GitCommit[]>("git_history"),
  gitLog: (query: GitLogQuery, offset = 0, signal?: AbortSignal) =>
    gitRead(signal, requestId => invoke<{ rows: GitLogEntry[]; next: number | null }>("git_log",
      { query: { ...query, offset }, requestId })),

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

  onTaskLogs: (handler: (events: TaskLogEvent[]) => void): Promise<UnlistenFn> =>
    listen<TaskLogEvent | TaskLogEvent[]>("dockforge://task-log", ({ payload }) =>
      handler(Array.isArray(payload) ? payload : [payload])),
  onTaskDone: (handler: (event: TaskFinishedEvent) => void): Promise<UnlistenFn> =>
    listen<TaskFinishedEvent>("dockforge://task-done", (e) => handler(e.payload)),
  onDragDrop: (handler: (event: DragDropEvent) => void): Promise<UnlistenFn> =>
    getCurrentWebview().onDragDropEvent((e) => handler(e.payload)),
};
