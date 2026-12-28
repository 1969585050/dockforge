<script setup lang="ts">
import { computed, defineAsyncComponent, nextTick, reactive, onBeforeUnmount, onMounted, ref, shallowRef, toRefs, useTemplateRef, watch } from "vue";
import {
  Folder,
  FolderSearch,
  Download,
  GitBranch,
  GitCommitHorizontal,
  Layers,
  MoreHorizontal,
  Network,
  Plus,
  RefreshCw,
  Server,
  Sparkles,
  Upload,
} from "lucide-vue-next";
import SidebarTree from "./components/SidebarTree.vue";
import UpdateDialog from "./components/UpdateDialog.vue";
import { updateBackend } from "./api/update";
import { useAppUpdate } from "./composables/useAppUpdate";
import ComposeFinder from "./components/ComposeFinder.vue";
import { composeLocations, composeFileFor, type ComposeLocation } from "./utils/compose";
import NewEntryDialog from "./components/NewEntryDialog.vue";
import StackWorkspace from "./components/StackWorkspace.vue";
import DockerViewTabs from "./components/DockerViewTabs.vue";
import ImageLibrary from "./components/ImageLibrary.vue";
import { networkRemovalProblem, type NetworkDrop } from "./utils/networkTopology";
import CreateNetworkDialog from "./components/CreateNetworkDialog.vue";
import { dockerViews, type DockerView } from "./types/dockforge";
import CommitPanel from "./components/CommitPanel.vue";
import GitToolbar from "./components/GitToolbar.vue";
import McpPanel from "./components/McpPanel.vue";
import McpDesktop from "./components/McpDesktop.vue";
import { safePath, type Desktop } from "./mcp/registry";
import GitDiff from "./components/GitDiff.vue";
import GitLog from "./components/GitLog.vue";
import GitTrackingDialog from "./components/GitTrackingDialog.vue";
import GitIgnoreDialog from "./components/GitIgnoreDialog.vue";
import GitRollbackDialog from "./components/GitRollbackDialog.vue";
import { useGit } from "./composables/useGit";
import { canRollback, fileStatusLookup, trackingAction } from "./utils/git";
import NewStackModal from "./components/NewStackModal.vue";
import TaskConsole from "./components/TaskConsole.vue";
import ServiceTree from "./components/ServiceTree.vue";
import ServiceTabs from "./components/ServiceTabs.vue";
import { composeMenu } from "./utils/serviceMenu";
import { useWorkspaceLayout } from "./composables/useWorkspaceLayout";
import ContextMenu from "./components/ContextMenu.vue";
import { api, isTauriRuntime, type McpProjectChange } from "./api/tauri";
import type {
  ComposeAction,
  ContainerAction,
  ContainerInfo,
  DockerOverview,
  DockerfileBuildRequest,
  EntryLocation,
  NetworkInfo,
  ProjectKind,
  ServiceSelection,
  ServiceTab,
  StackDetail,
  StackSummary,
  TaskLogEvent,
  UninstallStackOptions,
} from "./types/dockforge";
import {
  extractContainerEndpoints,
  formatBytes,
} from "./utils/grouping";
import {
  buildContextMenuItems,
  entryParent,
  gitFilePath,
  type ContextMenuTarget,
} from "./utils/contextMenu";
import ProjectPath from "./components/ProjectPath.vue";
import { defaultLayoutConfig, nextSidebar, type Sidebar } from "./utils/layout";
import { refreshQueue } from "./utils/refresh";
import { appendTaskLogs } from "./utils/consoleFormat";

const stacks = shallowRef<StackSummary[]>([]);
const overview = shallowRef<DockerOverview>({
  connected: false,
  containers: [],
  images: [],
  volumes: [],
  networks: [],
});
const selectedStackName = ref<string | null>(null);
const selectedStackDetail = ref<StackDetail | null>(null);
const serviceSelected = ref<ServiceSelection>(null);
const serviceTabs = useTemplateRef<InstanceType<typeof ServiceTabs>>("serviceTabs");

const refreshing = ref(false);
const taskRunning = ref(false);
const activeTaskTitle = ref("");
const logs = shallowRef<TaskLogEvent[]>([]);
const { layout, workspace, resetWorkspace, aiOpen, aiWidth, gitHeight, setAiWidth, shellStyle,
  loadLayout, applyLayout, startResize, resetSize } = useWorkspaceLayout();
const { sidebar, showHistory, consoleActiveTab, viewTabs, activeView } = toRefs(workspace);
const containerBusy = ref(false);

const activeComposeProject = computed<string | null>(() => {
  const svc = serviceSelected.value;
  if (svc?.kind === "compose") return svc.project;
  if (svc) return null;
  if (selectedStackName.value) {
    const stack = selectedStackDetail.value?.summary;
    return stack && (stack.composeFiles.length || stackWorkspaceRef.value?.selectedCompose) ? stack.name : null;
  }
  const firstComposeContainer = overview.value.containers.find((c) => c.composeProject?.trim());
  if (firstComposeContainer?.composeProject) return firstComposeContainer.composeProject;
  return stacks.value.find((s) => s.composeFiles.length > 0)?.name ?? null;
});

watch(serviceSelected, (item) => {
  workspace.service = item;
  if (item?.kind !== "container" && consoleActiveTab.value === "inspect") {
    consoleActiveTab.value = "logs";
  }
});

const AiPanel = defineAsyncComponent(() => import("./components/AiPanel.vue"));
const mcpPanel = useTemplateRef<InstanceType<typeof McpPanel>>("mcpPanel");
const aiSettingsRequest = shallowRef(0);
const mainStage = useTemplateRef<HTMLDivElement>("mainStage");
const showLayoutMenu = ref(false);
const layoutMenuRef = useTemplateRef<HTMLElement>("layoutMenuRef");

function handleLayoutMenuOutside(e: MouseEvent) {
  if (!showLayoutMenu.value) return;
  if (layoutMenuRef.value && layoutMenuRef.value.contains(e.target as Node)) return;
  showLayoutMenu.value = false;
}

function handleLayoutMenuEsc(e: KeyboardEvent) {
  if (showLayoutMenu.value && e.key === "Escape") {
    showLayoutMenu.value = false;
  }
}

async function handleExportLayout() {
  showLayoutMenu.value = false;
  try {
    const filePath = await api.pickLayoutSavePath();
    if (!filePath) return;
    await api.saveLayoutConfig(layout.value);
    await api.exportLayoutToFile(filePath);
    notify({ kind: "success", text: "布局已导出为 JSON 文件" });
  } catch (err) {
    notify({ kind: "error", text: String(err) });
  }
}

async function handleImportLayout() {
  showLayoutMenu.value = false;
  try {
    const filePath = await api.pickLayoutOpenPath();
    if (!filePath) return;
    const imported = await api.importLayoutFromFile(filePath);
    applyLayout(imported);
    notify({ kind: "success", text: "已导入并应用布局配置" });
  } catch (err) {
    notify({ kind: "error", text: String(err) });
  }
}

async function handleResetLayout() {
  showLayoutMenu.value = false;
  const defaults = defaultLayoutConfig();
  applyLayout(defaults);
  resetWorkspace();
  projectTree.value?.collapseAll();
  resetSize("git");
  resetSize("ai");
  serviceSelected.value = null;
  previewPath.value = "";
  try {
    await api.saveLayoutConfig(defaults);
    notify({ kind: "success", text: "已恢复默认布局" });
  } catch (err) {
    notify({ kind: "error", text: String(err) });
  }
}

const showNewModal = ref(false);
const newModalMode = ref<"create" | "import" | "upload">("create");
const newModalKind = ref<ProjectKind>("compose");
const newModalFiles = ref<string[]>([]);
const newModalSourceDir = ref("");
const importSource = shallowRef<ComposeLocation>();
const finder = ref<string | null>(null);
const locations = computed(() => composeLocations(stacks.value, overview.value.containers));
const dragOverlay = ref<{ visible: boolean; label: string }>({ visible: false, label: "" });
const showPruneModal = ref(false);
const pruneVolumes = ref(false);

const newEntry = shallowRef<EntryLocation>();
const projectTree = useTemplateRef<InstanceType<typeof SidebarTree>>("projectTree");

const stackWorkspaceRef = useTemplateRef<InstanceType<typeof StackWorkspace>>("stackWorkspaceRef");
const showCommit = computed(() => sidebar.value === "commit");

function toggleSidebar(panel: Sidebar) {
  sidebar.value = nextSidebar(sidebar.value, panel);
  if (showCommit.value) void refreshGit();
}
const previewPath = shallowRef("");
const NetworkTopology = defineAsyncComponent(() => import("./components/NetworkTopology.vue"));
const networkTopology = useTemplateRef<InstanceType<typeof NetworkTopology>>("networkTopology");
const imageLibrary = useTemplateRef<InstanceType<typeof ImageLibrary>>("imageLibrary");
const NetworkConnectionDialog = defineAsyncComponent(() => import("./components/NetworkConnectionDialog.vue"));
const networkDrop = shallowRef<NetworkDrop>();
const creatingNetwork = shallowRef(false);
const showingDiff = computed(() => showCommit.value && !!previewPath.value);
function viewOverview(view: DockerView) {
  return computed<DockerOverview>(previous =>
    !showingDiff.value && activeView.value === view ? overview.value : previous ?? overview.value);
}
const networkOverview = viewOverview("networks");
const imageOverview = viewOverview("images");

function openDockerView(view: DockerView) {
  previewPath.value = "";
  if (!viewTabs.value.includes(view)) viewTabs.value.push(view);
  activeView.value = view;
  if (view === "networks") networkTopology.value?.showAll();
}

function inspectResource(kind: "container" | "network" | "image", id: string) {
  handleSelectService({ kind, id }, "dashboard");
}

const commitPanel = useTemplateRef<InstanceType<typeof CommitPanel>>("commitPanel");
const gitToolbar = useTemplateRef<InstanceType<typeof GitToolbar>>("gitToolbar");
const rollbackPaths = shallowRef<string[]>();
const ruleDialog = shallowRef<{ path: string; ignored: boolean; force: boolean }>();
const {
  repo, busy: gitBusy, error: gitError, activity: gitActivity, refresh: refreshGit, run: runGit,
  branchRefresh, addPolicy, tracking, offerTracking, answerTracking,
} = useGit({
  notify,
  hasUnsavedChanges: () => Boolean(stackWorkspaceRef.value?.isDirty),
  reloadFiles: reloadProjectFiles,
});
const fileStatus = computed(() => fileStatusLookup(repo.value));
watch(previewPath, path => {
  const git = repo.value;
  workspace.gitPreview = path && git?.head ? { path, head: git.head, branch: git.branch } : null;
});

watch(
  () => stackWorkspaceRef.value?.isDirty ? selectedStackName.value : null,
  (project) => {
    if (isTauriRuntime()) {
      void api.setMcpDirtyProject(project).catch((e) => notify({ kind: "error", text: String(e) }));
    }
  },
  { immediate: true },
);

async function openCommit(path?: string) {
  sidebar.value = "commit";
  await refreshGit();
  await nextTick();
  if (showCommit.value) commitPanel.value?.focusCommit(path);
}

function openRollback(paths: string[]) {
  if (gitBusy.value || !repo.value || repo.value.hasConflicts) return;
  if (repo.value.changes.some(file => canRollback(file) && (!paths.length || paths.includes(file.path)))) {
    rollbackPaths.value = paths;
  }
}

function openBottom(history: boolean) {
  showHistory.value = history;
  layout.value.consoleExpanded = true;
  if (history) void branchRefresh.refresh();
}

function toggleBottom(history: boolean) {
  if (layout.value.consoleExpanded && showHistory.value === history) {
    layout.value.consoleExpanded = false;
    showHistory.value = false;
    return;
  }
  openBottom(history);
}

// Git、MCP 和定时刷新共用读队列，后发请求不能抢先覆盖项目列表。
let stackReads = Promise.resolve();
function readStacks(poll: boolean) {
  const read = stackReads.then(() => api.refreshStacks(poll));
  stackReads = read.then(next => { if (next) stacks.value = next; }, () => {});
  return read;
}

async function reloadProjectFiles(change?: McpProjectChange) {
  if (!change) previewPath.value = "";
  const next = await readStacks(false);
  if (!next) return;
  void projectTree.value?.refresh();
  if (change && selectedStackName.value && change.project !== selectedStackName.value) return;
  if (stackWorkspaceRef.value?.isDirty) return;
  const file = stackWorkspaceRef.value?.activeFile;
  if (change?.newName && next.some((s) => s.name === change.newName)) {
    await handleSelectStack(change.newName);
    return;
  }
  if (!next.some((s) => s.name === selectedStackName.value)) {
    selectedStackName.value = null;
    selectedStackDetail.value = null;
    if (next.length) await handleSelectStack(next[0].name);
    return;
  }
  await refreshSelectedStack();
  await nextTick();
  if (stackWorkspaceRef.value?.isDirty || (change?.file && file && change.file !== file)) return;
  await stackWorkspaceRef.value?.reloadFiles();
}

const menuState = ref<{
  open: boolean;
  x: number;
  y: number;
  target: ContextMenuTarget | null;
}>({ open: false, x: 0, y: 0, target: null });

const menuItems = computed(() => {
  const target = menuState.value.target;
  if (!menuState.value.open || !target) return [];
  if (target.kind === "compose") {
    return composeMenu(target.project, stacks.value, overview.value, taskRunning.value || containerBusy.value);
  }
  const path = gitFilePath(target);
  const action = trackingAction(repo.value, path, fileStatus.value);
  const items = buildContextMenuItems(target, action, repo.value?.changes.find(f => f.path === path));
  if (!repo.value?.operation) return items;
  const operation = { id: "git:operation", label: repo.value.hasConflicts ? "解决冲突…" : "继续 Git 操作…" };
  if (target.kind === "git_change") return [operation];
  return items.map(item => {
    if (item.id === "stack_root:commit") return operation;
    if (item.id === "project:git") return { ...item, children: [operation] };
    return item;
  });
});

const confirmDelete = ref<{
  title: string;
  description: string;
  confirmLabel?: string;
  action: () => Promise<void>;
} | null>(null);

const toast = ref<{ kind: "success" | "error"; text: string } | null>(null);
let toastTimer: number | null = null;
let unlistenLog: (() => void) | null = null;
let unlistenDone: (() => void) | null = null;
let unlistenDragDrop: (() => void) | null = null;
let unlistenMcp: (() => void) | null = null;
let pollTimer: number | null = null;

function notify(payload: { kind: "success" | "error"; text: string }) {
  toast.value = payload;
  if (toastTimer) window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    toast.value = null;
  }, 3600);
}

async function refreshWorkspace() {
  void branchRefresh.refresh();
  await refreshAll(false);
  await projectTree.value?.refresh();
}

let initialProject = true;
async function refreshProjects(poll: boolean, refreshTree: boolean) {
  const next = await readStacks(poll);
  if (!next) return;
  if (refreshTree) await projectTree.value?.refresh();
  if (next === stacks.value && !selectedStackName.value && next.length) {
    const saved = initialProject && next.find(stack => stack.path === workspace.editor.project);
    const restoring = initialProject;
    initialProject = false;
    await handleSelectStack(saved ? saved.name : next[0].name, undefined, restoring);
  }
}

const refresh = refreshQueue(async mode => {
  if (!isTauriRuntime()) return;
  refreshing.value = true;
  try {
    const results = await Promise.allSettled([
      api.getDockerOverview(mode === "poll").then(value => { overview.value = value; }),
      mode !== "docker" && refreshProjects(mode === "poll", mode === "all"),
      mode === "all" && refreshGit(),
    ]);
    for (const result of results) {
      if (result.status === "rejected") notify({ kind: "error", text: String(result.reason) });
    }
  } finally {
    refreshing.value = false;
  }
});

function refreshAll(includeGit = true) {
  return refresh(includeGit ? "all" : "projects");
}

async function networkCreated(id: string, name: string) {
  creatingNetwork.value = false;
  notify({ kind: "success", text: "已创建网络 " + name });
  await refresh("docker");
  await networkTopology.value?.revealNetwork(id);
}

function requestNetworkRemoval(network: NetworkInfo) {
  const reason = networkRemovalProblem(network, overview.value.containers);
  if (reason) return notify({ kind: "error", text: reason });
  const { id, name } = network;
  confirmDelete.value = {
    title: "删除网络 · " + name,
    description: "将删除 Docker 网络 " + name + "（" + network.shortId + "）。保留各项目的 Compose 配置。",
    action: async () => {
      await api.removeNetwork(id);
      notify({ kind: "success", text: "已删除网络 " + name });
      if (serviceSelected.value?.kind === "network" && serviceSelected.value.id === id) {
        serviceSelected.value = null;
      }
      await refresh("docker");
    },
  };
}

function networkFailed(text: string) {
  networkDrop.value = undefined;
  notify({ kind: "error", text });
}

async function networkUpdated(message: string, file?: { project: string; file: string }) {
  networkDrop.value = undefined;
  notify({ kind: "success", text: message });
  try {
    await Promise.all([
      refresh("docker"),
      file && reloadProjectFiles({ ...file, newName: null }),
      file && refreshGit(),
    ]);
  } catch (error) {
    notify({ kind: "error", text: "网络连接已更新，刷新项目失败。" + String(error) });
  }
}

async function refreshSelectedStack() {
  if (selectedStackName.value) await handleSelectStack(selectedStackName.value);
}

let projectRequest = 0;
async function handleSelectStack(name: string, file?: string, restoring = false) {
  if (!restoring && (file || name !== selectedStackName.value)) activeView.value = null;
  const request = ++projectRequest;
  if (file && name === selectedStackName.value && stackWorkspaceRef.value) {
    const editor = stackWorkspaceRef.value;
    if (editor.activeFile !== file) await editor.selectFile(file);
    if (editor.activeFile === file) serviceSelected.value = null;
    return;
  }
  try {
    const detail = await api.getStack(name);
    if (request !== projectRequest) return;
    if (name !== selectedStackName.value && stackWorkspaceRef.value?.isDirty) {
      notify({ kind: "error", text: "请先保存当前文件，再切换项目" });
      return;
    }
    if (name !== selectedStackName.value) serviceSelected.value = null;
    selectedStackName.value = name;
    selectedStackDetail.value = detail;
    if (file) {
      await nextTick();
      await stackWorkspaceRef.value?.selectFile(file);
    }
  } catch (err) {
    notify({ kind: "error", text: String(err) });
  }
}

function handleSelectService(item: ServiceSelection, tab?: ServiceTab) {
  const keepDashboard = item?.kind === serviceSelected.value?.kind && consoleActiveTab.value === "dashboard";
  serviceSelected.value = item;
  if (item) {
    openBottom(false);
    const hasLogs = item.kind === "container" || item.kind === "compose";
    consoleActiveTab.value = tab ?? (hasLogs && !keepDashboard ? "logs" : "dashboard");
  }
}

async function runContainerAction(container: ContainerInfo, action: Exclude<ContainerAction, "remove">) {
  if (containerBusy.value) return;
  containerBusy.value = true;
  try {
    await api.containerAction(container.id, action);
    const label = { start: "启动", stop: "停止", restart: "重启" }[action];
    notify({ kind: "success", text: `已${label} ${container.name}` });
    await refresh("docker");
  } catch (err) {
    notify({ kind: "error", text: String(err) });
  } finally {
    containerBusy.value = false;
  }
}

async function handleOpenUrl(url: string) {
  try {
    await api.openUrl(url);
  } catch (err) {
    notify({ kind: "error", text: String(err) });
  }
}

async function handleComposeAction(payload: {
  stackName: string;
  composeFile?: string;
  action: ComposeAction;
  service?: string;
}) {
  if (taskRunning.value) return;
  if (!payload.composeFile) {
    finder.value = payload.stackName;
    return;
  }
  try {
    serviceSelected.value = { kind: "compose", project: payload.stackName, service: payload.service };
    openBottom(false);
    consoleActiveTab.value = "console";
    taskRunning.value = true;
    const res = await api.runComposeAction(
      payload.stackName,
      payload.composeFile,
      payload.action,
      payload.service,
    );
    activeTaskTitle.value = res.title;
  } catch (err) {
    taskRunning.value = false;
    notify({ kind: "error", text: String(err) });
  }
}

async function runProjectAction(project: string | null, action: ComposeAction, file?: string, service?: string) {
  if (!project || taskRunning.value || containerBusy.value) return;
  const stack = stacks.value.find(s => s.name === project);
  const composeFile = stack && (file ? stack.composeFiles.find(f => f === file) : selectedConfig(stack));
  if (!composeFile) {
    finder.value = project;
    return;
  }
  if (!overview.value.connected) return notify({ kind: "error", text: "Docker 未连接" });
  if (action === "up" && selectedStackName.value === project && stackWorkspaceRef.value?.isDirty) {
    return notify({ kind: "error", text: "请先保存当前项目的更改，再部署" });
  }
  const run = () => handleComposeAction({ stackName: project, composeFile, action, service });
  if (action !== "down") return run();
  if (service) return;
  confirmDelete.value = {
    title: "下线 · " + project,
    description: `将使用 ${project}/${composeFile} 停止并移除项目容器和网络，保留数据卷和项目文件。容器可写层中的数据将丢失。`,
    confirmLabel: "确认下线",
    action: run,
  };
}

async function handleServiceMenu(project: string, id: string) {
  const [action, ...parts] = id.slice("compose:".length).split(":");
  const value = parts.join(":");
  if (action === "up" || action === "restart" || action === "stop" || action === "down") {
    return runProjectAction(project, action, value);
  }
  if (action === "source" || action === "file") return openComposeProject(project, value);
  if (action === "import") {
    finder.value = project;
    return;
  }
  if (action === "project" || action === "items" || action === "types") {
    return serviceTabs.value?.open(project, action);
  }
  try {
    if (action === "open_folder" || action === "open_working") await api.openStackFolder(project, action === "open_working");
    if (action === "window") await api.openServiceWindow(project);
    if (action === "terminal" && overview.value.containers.some(c =>
      c.composeProject === project && c.id === value && c.state === "running")) {
      await api.openContainerTerminal(value);
    }
  } catch (err) {
    notify({ kind: "error", text: String(err) });
  }
}

async function handleUninstall(options: UninstallStackOptions) {
  try {
    taskRunning.value = true;
    const res = await api.uninstallStack(options);
    activeTaskTitle.value = res.title;
    if (options.deleteTemplateDir && selectedStackName.value === options.stackName) {
      selectedStackName.value = null;
      selectedStackDetail.value = null;
    }
  } catch (err) {
    taskRunning.value = false;
    notify({ kind: "error", text: String(err) });
  }
}

async function handleBuildDockerfile(request: DockerfileBuildRequest) {
  try {
    taskRunning.value = true;
    const res = await api.buildDockerfile(request);
    activeTaskTitle.value = res.title;
  } catch (err) {
    taskRunning.value = false;
    notify({ kind: "error", text: String(err) });
  }
}

async function handlePrune() {
  showPruneModal.value = false;
  try {
    const report = await api.pruneDocker(pruneVolumes.value);
    notify({
      kind: "success",
      text: `已清理：容器 ${report.containersDeleted} / 镜像 ${report.imagesDeleted} / 卷 ${report.volumesDeleted} / 网络 ${report.networksDeleted}（释放 ${formatBytes(report.spaceReclaimed)}）`,
    });
    await refresh("docker");
  } catch (err) {
    notify({ kind: "error", text: String(err) });
  }
}

async function handleStackCreated(name: string, created: string[] = []) {
  notify({ kind: "success", text: `已添加项目 ${name}` });
  await refreshAll();
  await handleSelectStack(name);
  if (created.length) offerTracking(created.map(file => name + "/" + file));
}

function handleContextMenu(payload: { x: number; y: number; target: ContextMenuTarget }) {
  menuState.value = {
    open: true,
    x: payload.x,
    y: payload.y,
    target: payload.target,
  };
}

async function copyText(text: string, label: string) {
  try {
    await navigator.clipboard.writeText(text);
    notify({ kind: "success", text: `已复制${label}` });
  } catch (err) {
    notify({ kind: "error", text: `复制失败: ${String(err)}` });
  }
}

async function executeConfirmDelete() {
  const pending = confirmDelete.value;
  if (!pending) return;
  confirmDelete.value = null;
  try {
    await pending.action();
  } catch (err) {
    notify({ kind: "error", text: String(err) });
  }
}

function selectedConfig(stack: StackSummary) {
  return composeFileFor(stack, selectedStackName.value === stack.name ? stackWorkspaceRef.value?.activeFile : undefined);
}

function addGitFile(path: string) {
  const action = trackingAction(repo.value, path, fileStatus.value);
  if (action === "track") void runGit({ kind: "track", paths: [path] });
  if (action === "ignored" || action === "protected") {
    ruleDialog.value = { path, ignored: action === "ignored", force: true };
  }
}

function onWorkspaceShortcut(event: KeyboardEvent) {
  if (!(event.ctrlKey || event.metaKey) || event.isComposing || event.repeat || event.defaultPrevented ||
      document.querySelector(".modal-backdrop, [role=dialog]")) return;
  const key = event.key.toLowerCase();
  if (event.altKey && !event.shiftKey && key === "n" && repo.value?.initialized) {
    event.preventDefault();
    gitToolbar.value?.newBranch();
  } else if (event.altKey && !event.shiftKey && (key === "a" || key === "z")) {
    event.preventDefault();
    if (showCommit.value) {
      if (key === "a") commitPanel.value?.trackSelection();
      else commitPanel.value?.openRollback();
      return;
    }
    const file = stackWorkspaceRef.value?.activeFile;
    if (!file || !selectedStackName.value) return;
    const path = selectedStackName.value + "/" + file;
    if (key === "a") addGitFile(path);
    if (key === "z") openRollback([path]);
  } else if (key === "k" && !(event.altKey && event.shiftKey)) {
    event.preventDefault();
    if (event.shiftKey) gitToolbar.value?.openPush();
    else if (event.altKey && showCommit.value) commitPanel.value?.commitAndPush();
    else void openCommit();
  } else if (!event.altKey && !event.shiftKey && key === "t" && repo.value?.initialized) {
    event.preventDefault();
    gitToolbar.value?.openPull();
  } else if (!event.altKey && !event.shiftKey && key === "p") {
    event.preventDefault();
    finder.value = "";
  }
}

async function openComposeProject(project: string, file?: string) {
  const rows = locations.value.filter(row => row.name === project && (!file || row.managedFile === file));
  if (rows.length !== 1 || !rows[0].managedFile) {
    finder.value = project;
    return;
  }
  const selected = serviceSelected.value;
  const sameProject = selected?.kind === "compose" ? selected.project === project :
    selected?.kind === "container" && overview.value.containers.some(c => c.id === selected.id && c.composeProject === project);
  await selectLocation(rows[0]);
  if (!serviceSelected.value && sameProject) serviceSelected.value = selected;
}

async function openPath(name: string, file: string) {
  await handleSelectStack(name, file);
  if (selectedStackName.value === name && stackWorkspaceRef.value?.activeFile === file) {
    previewPath.value = "";
    if (sidebar.value === "project") await projectTree.value?.locate(name, file);
  }
}

async function selectLocation(row: ComposeLocation) {
  finder.value = null;
  if (!row.managedFile) {
    openNewStackModal("upload", "compose", { files: [row.path], source: row });
    return;
  }
  sidebar.value = "project";
  await openPath(row.name, row.managedFile);
}

function openNewStackModal(
  mode: "create" | "import" | "upload" = "create",
  kind: ProjectKind = "compose",
  prefill?: { files?: string[]; sourceDir?: string; source?: ComposeLocation },
) {
  importSource.value = prefill?.source;
  newModalMode.value = mode;
  newModalKind.value = kind;
  newModalFiles.value = prefill?.files ?? [];
  newModalSourceDir.value = prefill?.sourceDir ?? "";
  showNewModal.value = true;
}

function isPointInMainStage(position: { x: number; y: number }): boolean {
  const bounds = mainStage.value?.getBoundingClientRect();
  if (!bounds) return false;
  const scale = window.devicePixelRatio || 1;
  const x = position.x / scale;
  const y = position.y / scale;
  return x >= bounds.left && x < bounds.right && y >= bounds.top && y < bounds.bottom;
}

function droppingImages(inMainStage: boolean) {
  return inMainStage && activeView.value === "images" && !showingDiff.value;
}

function computeDropLabel(inMainStage: boolean): string {
  if (droppingImages(inMainStage)) return "松开鼠标，确认加载 Docker 镜像归档";
  if (inMainStage && selectedStackName.value) {
    return `松开鼠标，上传到项目「${selectedStackName.value}」`;
  }
  return "松开鼠标，导入项目或上传文件";
}

function extractBaseName(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

async function handleNativeDrop(paths: string[], inMainStage: boolean) {
  if (paths.length === 0) return;
  // 镜像页独立接收归档，避免把大文件写入背景中仍打开的项目。
  if (droppingImages(inMainStage)) {
    imageLibrary.value?.requestLoad(paths);
    return;
  }
  try {
    const info = await api.classifyDroppedPaths(paths);
    if (info.dirs.length === 0 && info.files.length === 0) {
      notify({ kind: "error", text: "未检测到有效的文件或文件夹" });
      return;
    }

    // 处理拖入的目录
    if (info.dirs.length > 0) {
      let lastImported = "";
      for (const dir of info.dirs) {
        try {
          const detail = await api.importStack({ sourceDir: dir, overwrite: false });
          lastImported = detail.summary.name;
        } catch (err) {
          const msg = String(err);
          if (msg.includes("已存在")) {
            openNewStackModal("import", "compose", { sourceDir: dir });
            notify({ kind: "error", text: `${msg}，请改名或勾选覆盖` });
            return;
          }
          notify({ kind: "error", text: msg });
        }
      }
      if (lastImported) {
        notify({ kind: "success", text: `已导入项目 ${lastImported}` });
        await refreshAll();
        await handleSelectStack(lastImported);
      }
    }

    // 处理拖入的文件
    if (info.files.length > 0) {
      const targetStack = inMainStage ? selectedStackName.value : null;
      if (targetStack && selectedStackDetail.value) {
        const existing = new Set(selectedStackDetail.value.files.map((f) => f.name.toLowerCase()));
        const hasConflict = info.files.some((p) => existing.has(extractBaseName(p).toLowerCase()));
        if (!hasConflict) {
          await api.uploadStackFiles({
            stackName: targetStack,
            filePaths: info.files,
            createIfMissing: false,
            overwrite: false,
          });
          const firstBase = extractBaseName(info.files[0]);
          notify({ kind: "success", text: `已拖入 ${info.files.length} 个文件到 ${targetStack}` });
          await refreshSelectedStack();
          await refreshAll();
          await nextTick();
          stackWorkspaceRef.value?.selectFile(firstBase);
          return;
        }
      }
      openNewStackModal("upload", "compose", { files: info.files });
    }
  } catch (err) {
    notify({ kind: "error", text: String(err) });
  }
}

async function handleRestartApp() {
  try {
    await api.saveLayoutConfig(layout.value);
    await api.restartApp();
  } catch (err) {
    notify({ kind: "error", text: `重启失败: ${String(err)}` });
  }
}

async function uploadFilesToStack(stackName: string) {
  try {
    const filePaths = await api.pickFiles();
    if (filePaths.length === 0) return;
    await api.uploadStackFiles({
      stackName,
      filePaths,
      createIfMissing: false,
      overwrite: true,
    });
    const firstBase = filePaths[0].split(/[\\/]/).filter(Boolean).pop() ?? "";
    notify({ kind: "success", text: `已上传 ${filePaths.length} 个文件到 ${stackName}` });
    await handleSelectStack(stackName);
    await refreshAll();
    if (firstBase) {
      await nextTick();
      stackWorkspaceRef.value?.selectFile(firstBase);
    }
  } catch (err) {
    notify({ kind: "error", text: String(err) });
  }
}

async function generateEnvExample(stackName: string) {
  try {
    await api.generateEnvExample(stackName);
    await Promise.all([refreshSelectedStack(), projectTree.value?.refresh(), refreshGit()]);
    notify({ kind: "success", text: `已生成 ${stackName}/.env.example` });
  } catch (err) {
    notify({ kind: "error", text: String(err) });
  }
}

async function handleEntryCreated(path: string) {
  const location = newEntry.value;
  newEntry.value = undefined;
  if (!location) return;
  const { stackName, isDirectory } = location;
  await Promise.all([refreshGit(), projectTree.value?.refresh()]);
  const canSwitch = !stackWorkspaceRef.value?.isDirty;
  if (canSwitch || stackName === selectedStackName.value) {
    await handleSelectStack(stackName);
    await nextTick();
    if (!isDirectory && canSwitch && stackName === selectedStackName.value) {
      await stackWorkspaceRef.value?.selectFile(path);
    }
  }
  await projectTree.value?.locate(stackName, path, isDirectory);
  if (!isDirectory) offerTracking([stackName + "/" + path]);
  if (!tracking.value) notify({ kind: "success", text: "已创建 " + stackName + "/" + path });
}

async function handleContextMenuSelect(itemId: string) {
  const target = menuState.value.target;
  if (!target) return;
  if (target.kind === "compose") return handleServiceMenu(target.project, itemId);

  if (itemId === "git:operation") return gitToolbar.value?.openOperation(gitFilePath(target));
  if (itemId === "git:commit") return openCommit(gitFilePath(target));
  if (itemId === "git:rollback") return openRollback([gitFilePath(target)]);
  if (itemId === "git:diff") {
    sidebar.value = "commit";
    previewPath.value = gitFilePath(target);
    return;
  }
  if (itemId === "git:ignore" || itemId === "git:unignore") {
    ruleDialog.value = { path: gitFilePath(target), ignored: itemId === "git:unignore", force: false };
    return;
  }
  if (itemId === "git:track" || itemId === "git:forceAdd") return addGitFile(gitFilePath(target));
  if (itemId === "git:untrack") {
    tracking.value = { kind: "untrack", path: gitFilePath(target) };
    return;
  }
  if (itemId === "stack_root:commit") return openCommit();
  if (itemId === "stack_root:history") return openBottom(true);
  if (itemId === "stack_root:refresh") {
    await refreshAll();
    await refreshSelectedStack();
    return;
  }
  if (itemId === "entry:new_file" || itemId === "entry:new_folder") {
    const parent = entryParent(target);
    if (parent) newEntry.value = { ...parent, isDirectory: itemId === "entry:new_folder" };
    return;
  }
  if (target.kind === "stack_dir" && itemId === "stack_dir:copy_path") {
    await copyText([target.stack.path, target.folder].join("/").replaceAll("/", "\\"), "目录路径");
    return;
  }

  if (target.kind === "stack_root") {
    if (itemId === "stack_root:new_compose") {
      openNewStackModal("create", "compose");
    } else if (itemId === "stack_root:new_dockerfile") {
      openNewStackModal("create", "dockerfile");
    } else if (itemId === "stack_root:upload_files") {
      openNewStackModal("upload", "compose");
    } else if (itemId === "stack_root:import") {
      openNewStackModal("import", "compose");
    } else if (itemId === "stack_root:open_library") {
      try {
        await api.openLibraryFolder();
      } catch (err) {
        notify({ kind: "error", text: String(err) });
      }
    }
    return;
  }

  if (target.kind === "stack_file") {
    const { stackName, stackPath, fileName } = target;
    if (itemId === "stack_file:open") {
      await handleSelectStack(stackName, fileName);
    } else if (itemId === "stack_file:upload_files") {
      await uploadFilesToStack(stackName);
    } else if (itemId === "stack_file:save") {
      await stackWorkspaceRef.value?.saveCurrentFile();
    } else if (itemId === "stack_file:copy_path") {
      await copyText([stackPath, fileName].join("/").replaceAll("/", "\\"), "文件路径");
    } else if (itemId === "stack_file:gen_env_example") {
      await generateEnvExample(stackName);
    } else if (itemId === "stack_file:delete") {
      confirmDelete.value = {
        title: `删除文件 · ${fileName}`,
        description: `将永久删除 ${stackName}/${fileName}。`,
        action: async () => {
          await api.deleteStackFile(stackName, fileName);
          notify({ kind: "success", text: `已删除 ${fileName}` });
          if (stackName === selectedStackName.value) {
            await refreshSelectedStack();
            await stackWorkspaceRef.value?.forgetFile(fileName);
          }
          await refreshAll();
        },
      };
    }
    return;
  }

  if (target.kind === "editor") {
    const { stackName, fileName, serviceName } = target;
    if (itemId === "editor:start_service" && serviceName) {
      await handleComposeAction({ stackName, composeFile: fileName, action: "up", service: serviceName });
    } else if (itemId === "editor:restart_service" && serviceName) {
      await handleComposeAction({ stackName, composeFile: fileName, action: "restart", service: serviceName });
    } else if (itemId === "editor:stop_service" && serviceName) {
      await handleComposeAction({ stackName, composeFile: fileName, action: "stop", service: serviceName });
    } else if (itemId === "editor:up_all") {
      await handleComposeAction({ stackName, composeFile: fileName, action: "up" });
    } else if (itemId === "editor:up_build") {
      await handleComposeAction({ stackName, composeFile: fileName, action: "up_build" });
    } else if (itemId === "editor:pull") {
      await handleComposeAction({ stackName, composeFile: fileName, action: "pull" });
    } else if (itemId === "editor:stop_all") {
      await handleComposeAction({ stackName, composeFile: fileName, action: "stop" });
    } else if (itemId === "editor:down") {
      await handleComposeAction({ stackName, composeFile: fileName, action: "down" });
    } else if (itemId === "editor:uninstall") {
      stackWorkspaceRef.value?.openUninstallModal();
    } else if (itemId === "editor:build_dockerfile") {
      await handleBuildDockerfile({
        stackName,
        dockerfile: fileName,
        tag: `${stackName.toLowerCase()}:latest`,
        noCache: false,
      });
    } else if (itemId === "editor:undo") {
      stackWorkspaceRef.value?.undoEditor();
    } else if (itemId === "editor:redo") {
      stackWorkspaceRef.value?.redoEditor();
    } else if (itemId === "editor:cut") {
      const text = stackWorkspaceRef.value?.cutEditorSelection() ?? "";
      if (text) await copyText(text, "选中内容");
    } else if (itemId === "editor:copy") {
      const text = stackWorkspaceRef.value?.getEditorSelectedText() ?? "";
      if (text) await copyText(text, "选中内容");
    } else if (itemId === "editor:paste") {
      try {
        const text = await navigator.clipboard.readText();
        stackWorkspaceRef.value?.pasteEditorText(text);
      } catch (err) {
        notify({ kind: "error", text: `粘贴失败: ${String(err)}` });
      }
    } else if (itemId === "editor:select_all") {
      stackWorkspaceRef.value?.selectAllEditor();
    } else if (itemId === "editor:save") {
      await stackWorkspaceRef.value?.saveCurrentFile();
    } else if (itemId === "editor:find") {
      stackWorkspaceRef.value?.openEditorFind();
    }
    return;
  }

  if (target.kind === "stack_files_bar") {
    if (itemId === "stack_files_bar:upload_files") {
      await uploadFilesToStack(target.stackName);
    } else if (itemId === "stack_files_bar:open_folder") {
      try {
        await api.openStackFolder(target.stackName);
      } catch (err) {
        notify({ kind: "error", text: String(err) });
      }
    } else if (itemId === "stack_files_bar:refresh") {
      await refreshSelectedStack();
      await refreshAll();
    }
    return;
  }

  if (target.kind === "stack") {
    const { stack } = target;
    const composeFile = selectedConfig(stack);
    if (itemId === "stack:up") {
      await handleComposeAction({ stackName: stack.name, composeFile, action: "up" });
    } else if (itemId === "stack:up_build") {
      await handleComposeAction({ stackName: stack.name, composeFile, action: "up_build" });
    } else if (itemId === "stack:pull") {
      await handleComposeAction({ stackName: stack.name, composeFile, action: "pull" });
    } else if (itemId === "stack:restart") {
      await handleComposeAction({ stackName: stack.name, composeFile, action: "restart" });
    } else if (itemId === "stack:stop") {
      await handleComposeAction({ stackName: stack.name, composeFile, action: "stop" });
    } else if (itemId === "stack:uninstall") {
      if (!composeFile) {
        finder.value = stack.name;
        return;
      }
      await handleSelectStack(stack.name);
      await nextTick();
      if (selectedStackName.value === stack.name) stackWorkspaceRef.value?.openUninstallModal();
    } else if (itemId === "stack:upload_files") {
      await uploadFilesToStack(stack.name);
    } else if (itemId === "stack:working_dir" || itemId === "stack:reset_dir") {
      try {
        const dir = itemId === "stack:working_dir" ? await api.pickDirectory("选择 Compose 运行目录") : undefined;
        if (dir === null) return;
        await api.setStackWorkingDir(stack.name, dir);
        await refreshAll();
        if (selectedStackName.value === stack.name) await refreshSelectedStack();
        notify({ kind: "success", text: "运行目录已设为 " + (dir ?? stack.path) });
      } catch (err) {
        notify({ kind: "error", text: String(err) });
      }
    } else if (itemId === "stack:open_folder" || itemId === "stack:open_working") {
      try {
        await api.openStackFolder(stack.name, itemId === "stack:open_working");
      } catch (err) {
        notify({ kind: "error", text: String(err) });
      }
    } else if (itemId === "stack:gen_env_example") {
      await generateEnvExample(stack.name);
    } else if (itemId === "stack:delete") {
      confirmDelete.value = {
        title: `删除项目 · ${stack.name}`,
        description: `将永久删除本地项目目录 ${stack.path}（不会自动停止正在运行的容器）。`,
        action: async () => {
          await api.deleteStack(stack.name);
          notify({ kind: "success", text: `已删除项目 ${stack.name}` });
          if (selectedStackName.value === stack.name) {
            selectedStackName.value = null;
            selectedStackDetail.value = null;
          }
          await refreshAll();
        },
      };
    }
    return;
  }

  if (target.kind === "container") {
    const { container } = target;
    const action = itemId.slice("container:".length);
    try {
      if (action === "start" || action === "stop" || action === "restart") {
        await runContainerAction(container, action);
      } else if (itemId.startsWith("container:open_url:")) {
        await handleOpenUrl(itemId.slice("container:open_url:".length));
      } else if (itemId === "container:copy_urls") {
        const urls = extractContainerEndpoints(container.ports).map((e) => e.url);
        if (urls.length > 0) await copyText(urls.join("\n"), "访问地址");
      } else if (action === "logs" || action === "dashboard" || action === "inspect") {
        handleSelectService({ kind: "container", id: container.id }, action);
      } else if (itemId === "container:copy_id") {
        await copyText(container.shortId, "容器 ID");
      } else if (itemId === "container:remove") {
        confirmDelete.value = {
          title: `删除容器 · ${container.name}`,
          description: `将强制删除容器 ${container.name}（${container.shortId}）。`,
          action: async () => {
            await api.containerAction(container.id, "remove", true, false);
            notify({ kind: "success", text: `已删除容器 ${container.name}` });
            if (serviceSelected.value?.kind === "container" && serviceSelected.value.id === container.id) {
              serviceSelected.value = null;
            }
            await refresh("docker");
          },
        };
      }
    } catch (err) {
      notify({ kind: "error", text: String(err) });
    }
    return;
  }

  if (target.kind === "image") {
    const label = target.image.repoTags[0] || target.image.shortId;
    if (itemId === "image:copy_name") {
      await copyText(label, "镜像名");
    } else if (itemId === "image:remove") {
      confirmDelete.value = {
        title: `删除镜像 · ${label}`,
        description: `将强制删除镜像 ${label}（${target.image.shortId}）。`,
        action: async () => {
          await api.removeImage(target.image.id, true);
          notify({ kind: "success", text: `已删除镜像 ${label}` });
          if (serviceSelected.value?.kind === "image" && serviceSelected.value.id === target.image.id) {
            serviceSelected.value = null;
          }
          await refresh("docker");
        },
      };
    }
    return;
  }

  if (target.kind === "volume") {
    const { name } = target.volume;
    if (itemId === "volume:copy_name") {
      await copyText(name, "数据卷名");
    } else if (itemId === "volume:remove") {
      confirmDelete.value = {
        title: `删除数据卷 · ${name}`,
        description: `将强制删除数据卷 ${name}，卷内数据不可恢复。`,
        action: async () => {
          await api.removeVolume(name, true);
          notify({ kind: "success", text: `已删除数据卷 ${name}` });
          if (serviceSelected.value?.kind === "volume" && serviceSelected.value.name === name) {
            serviceSelected.value = null;
          }
          await refresh("docker");
        },
      };
    }
    return;
  }

  if (target.kind === "network") {
    if (itemId === "network:copy_name") {
      await copyText(target.network.name, "网络名");
    } else if (itemId === "network:remove") {
      requestNetworkRemoval(target.network);
    }
  }
}

function setPolling(seconds: number) {
  if (pollTimer) window.clearInterval(pollTimer);
  pollTimer = window.setInterval(() => {
    if (!taskRunning.value) void refresh("poll");
  }, Math.min(300, Math.max(3, seconds || 10)) * 1000);
}

const desktop: Desktop = {
  state: () => ({
    project: selectedStackName.value, file: stackWorkspaceRef.value?.activeFile, dirty: !!stackWorkspaceRef.value?.isDirty,
    service: serviceSelected.value, serviceTab: consoleActiveTab.value, taskRunning: taskRunning.value,
    task: activeTaskTitle.value, dockerConnected: overview.value.connected, aiOpen: aiOpen.value,
  }),
  mcpSettings: () => mcpPanel.value?.saved,
  configureMcp: enabled => mcpPanel.value?.configure(enabled),
  stopMcp: (restart, port) => mcpPanel.value?.scheduleStop(restart, port),
  setPolling,
  refresh: refreshAll,
  filesChanged: async () => { await reloadProjectFiles(); await refreshGit(); },
  assertIdle() {
    if (taskRunning.value || containerBusy.value || gitBusy.value) throw new Error("工作区正在执行任务");
    if (stackWorkspaceRef.value?.isDirty) throw new Error("请先保存当前文件");
  },
  layout: () => ({ ...layout.value, aiOpen: aiOpen.value, aiWidth: aiWidth.value }),
  async applyLayout({ aiOpen: open, aiWidth: width, ...options }) {
    const next = { ...layout.value, ...options, sidebarSections: { ...layout.value.sidebarSections, ...options.sidebarSections } };
    applyLayout(await api.saveLayoutConfig(next));
    if (open !== undefined) aiOpen.value = open;
    if (width !== undefined) setAiWidth(width);
    return desktop.layout();
  },
  openPanel(panel, query) {
    switch (panel) {
      case "project": sidebar.value = "project"; break;
      case "commit": return openCommit();
      case "history": openBottom(true); break;
      case "services": openBottom(false); break;
      case "aiSettings": aiSettingsRequest.value++; aiOpen.value = true; break;
      case "ai": aiOpen.value = true; break;
      case "mcp": mcpPanel.value?.open(); break;
      case "newProject": openNewStackModal("create"); break;
      case "importProject": openNewStackModal("import"); break;
      case "upload": openNewStackModal("upload"); break;
      case "prune": showPruneModal.value = true; break;
      case "composeFinder": finder.value = query ?? ""; break;
    }
  },
  async selectProject(name, file) {
    sidebar.value = "project";
    await handleSelectStack(name, file);
    if (selectedStackName.value !== name || (file && stackWorkspaceRef.value?.activeFile !== file)) {
      throw new Error("项目或文件未切换，请核对路径和编辑器状态");
    }
  },
  selectService: handleSelectService,
  search: query => locations.value.filter(item => item.search.includes(query.trim().toLowerCase())),
  console: count => logs.value.slice(-count).map(item => item.line),
  clearConsole: () => { logs.value = []; },
  async editor(operation, text) {
    const editor = stackWorkspaceRef.value;
    if (!editor?.activeFile || (showCommit.value && previewPath.value)) throw new Error("请先打开要操作的文件");
    safePath(editor.activeFile);
    switch (operation) {
      case "save":
        await editor.saveCurrentFile();
        if (editor.isDirty) throw new Error("保存失败");
        break;
      case "find": editor.openEditorFind(); break;
      case "undo": editor.undoEditor(); break;
      case "redo": editor.redoEditor(); break;
      case "selectAll": editor.selectAllEditor(); break;
      case "selection": return editor.getEditorSelectedText();
      case "replaceSelection": editor.pasteEditorText(text ?? ""); break;
      case "reload": desktop.assertIdle(); await editor.reloadFiles(); break;
    }
  },
  trackTask(started) {
    taskRunning.value = true;
    activeTaskTitle.value = started.title;
    openBottom(false);
    consoleActiveTab.value = "console";
  },
  runGit,
  setAddPolicy: policy => { addPolicy.value = policy; },
};

const updates = reactive(useAppUpdate(updateBackend, () => desktop.assertIdle(), () => api.saveLayoutConfig(layout.value)));

onMounted(async () => {
  window.addEventListener("keydown", onWorkspaceShortcut);
  window.addEventListener("mousedown", handleLayoutMenuOutside, true);
  window.addEventListener("keydown", handleLayoutMenuEsc);
  if (!isTauriRuntime()) {
    notify({ kind: "error", text: "请通过 Tauri 桌面程序 dockforge-app.exe 运行" });
    return;
  }
  void updates.check(true);
  try {
    const cfg = await api.getAppConfig();
    setPolling(cfg?.autoRefreshSeconds);
    if (cfg?.layout) {
      loadLayout(cfg.layout);
    }
  } catch {
    // fallback to localStorage layout
  }
  unlistenMcp = await api.onMcpProjectChanged((change) => {
    void refreshGit();
    void reloadProjectFiles(change).catch((e) => notify({ kind: "error", text: String(e) }));
  });
  unlistenLog = await api.onTaskLogs((batch) => {
    logs.value = appendTaskLogs(logs.value, batch);
  });
  unlistenDone = await api.onTaskDone((evt) => {
    taskRunning.value = false;
    activeTaskTitle.value = evt.title;
    logs.value = appendTaskLogs(logs.value, [{
      taskId: evt.taskId,
      title: evt.title,
      stream: "system",
      line: `${evt.success ? "✓" : "✗"} ${evt.title} · ${evt.message}`,
      timestamp: new Date().toISOString(),
    }]);
    notify({
      kind: evt.success ? "success" : "error",
      text: `${evt.title}: ${evt.message}`,
    });
    void refreshAll();
  });
  unlistenDragDrop = await api.onDragDrop((evt) => {
    if (evt.type === "enter" || evt.type === "over") {
      dragOverlay.value = {
        visible: true,
        label: computeDropLabel(isPointInMainStage(evt.position)),
      };
    } else if (evt.type === "drop") {
      dragOverlay.value = { visible: false, label: "" };
      void handleNativeDrop(evt.paths, isPointInMainStage(evt.position));
    } else {
      dragOverlay.value = { visible: false, label: "" };
    }
  });
  await refreshAll();
  const preview = workspace.gitPreview;
  const git = repo.value;
  if (preview && !previewPath.value) {
    if (git?.head === preview.head && git.branch === preview.branch &&
        git.changes.some(file => file.path === preview.path && !file.sensitive && !["!", "U"].includes(file.status))) {
      previewPath.value = preview.path;
    } else workspace.gitPreview = null;
  }
  // 项目和 Docker 清单并行加载完成后再恢复资源，失效的 ID 不应触发读取。
  const saved = workspace.service;
  const docker = overview.value;
  if (saved && !serviceSelected.value) {
    const exists = saved.kind === "compose"
      ? stacks.value.some(s => s.name === saved.project) || docker.containers.some(c => c.composeProject === saved.project)
      : saved.kind === "volume" ? docker.volumes.some(v => v.name === saved.name)
      : saved.kind === "image" ? docker.images.some(i => i.id === saved.id)
      : saved.kind === "network" ? docker.networks.some(n => n.id === saved.id)
      : docker.containers.some(c => c.id === saved.id);
    if (exists) serviceSelected.value = saved;
    else if (docker.connected) workspace.service = null;
  }
  if (consoleActiveTab.value === "inspect" && serviceSelected.value?.kind !== "container") consoleActiveTab.value = "logs";
  if (!pollTimer) setPolling(10);
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onWorkspaceShortcut);
  window.removeEventListener("mousedown", handleLayoutMenuOutside, true);
  window.removeEventListener("keydown", handleLayoutMenuEsc);
  if (unlistenLog) unlistenLog();
  if (unlistenDone) unlistenDone();
  if (unlistenDragDrop) unlistenDragDrop();
  unlistenMcp?.();
  if (pollTimer) window.clearInterval(pollTimer);
  if (toastTimer) window.clearTimeout(toastTimer);
});
</script>

<template>
  <div class="app-shell" :style="shellStyle">
    <header class="topbar">
      <div class="topbar-left">
        <span class="brand">
          <Server :size="15" style="color: var(--accent)" />
          DockForge
        </span>
        <span class="engine-status" :class="overview.connected ? 'ok' : 'err'">
          <span class="dot" :class="overview.connected ? 'ok' : 'err'" />
          {{ overview.connected ? overview.serverVersion ?? "已连接" : "离线" }}
        </span>
        <GitToolbar
          ref="gitToolbar"
          v-model:add-policy="addPolicy"
          :repo="repo" :busy="gitBusy" :error="gitError" :run="runGit"
          :branch-refresh="branchRefresh" @refresh="refreshGit" @commit="openCommit" @history="openBottom(true)"
        />
      </div>
      <div class="topbar-right">
        <button class="btn-ghost btn-icon" title="查找 Compose (Ctrl+P)" @click="finder = ''"><FolderSearch :size="16" /></button>
        <div class="resource-switch" role="group" aria-label="Docker 资源视图">
          <button class="btn-ghost btn-sm topology-toggle" title="查看全部容器的网络拓扑"
            :aria-pressed="activeView === 'networks' && !showingDiff" @click="openDockerView('networks')">
            <Network :size="15" /> 网络拓扑
          </button>
          <button class="btn-ghost btn-sm images-toggle" title="查看全部镜像"
            :aria-pressed="activeView === 'images' && !showingDiff" @click="openDockerView('images')">
            <Layers :size="15" /> 镜像管理
          </button>
        </div>
        <button class="btn-ghost btn-sm ai-toggle" title="AI 助手" aria-controls="ai-panel"
          :aria-expanded="aiOpen" @click="aiOpen = !aiOpen">
          <Sparkles :size="14" /> AI 助手
        </button>
        <McpPanel ref="mcpPanel" />
        <button
          class="btn-ghost btn-icon"
          title="添加或导入项目"
          @click="openNewStackModal('create', 'compose')"
        >
          <Plus :size="15" />
        </button>
        <button
          class="btn-ghost btn-icon"
          :disabled="refreshing"
          title="刷新"
          @click="refreshWorkspace"
        >
          <RefreshCw :size="14" />
        </button>
        <button v-if="updates.offer" class="btn-ghost btn-icon" :title="'可更新到 v' + updates.offer.version"
          @click="updates.check()"><Download :size="16" color="#76acff" /></button>
        <div ref="layoutMenuRef" class="popover-anchor">
          <button
            class="btn-ghost btn-icon"
            title="更多"
            @click="showLayoutMenu = !showLayoutMenu"
          >
            <MoreHorizontal :size="15" />
          </button>
          <div v-if="showLayoutMenu" class="popover-menu" role="menu">
            <button
              type="button"
              class="context-menu-item"
              :disabled="!overview.connected"
              role="menuitem"
              @click="
                showLayoutMenu = false;
                pruneVolumes = false;
                showPruneModal = true;
              "
            >
              清理闲置资源...
            </button>
            <div class="context-menu-sep" />
            <button type="button" class="context-menu-item" role="menuitem" @click="handleExportLayout">
              导出布局 (.json)
            </button>
            <button type="button" class="context-menu-item" role="menuitem" @click="handleImportLayout">
              导入布局 (.json)
            </button>
            <button type="button" class="context-menu-item" role="menuitem" @click="handleResetLayout">
              恢复默认布局
            </button>
            <div class="context-menu-sep" />
            <button type="button" class="context-menu-item" role="menuitem" @click="showLayoutMenu = false; updates.check()">
              {{ updates.offer ? '更新到 v' + updates.offer.version : '检查更新…' }}
            </button>
            <button type="button" class="context-menu-item" role="menuitem" @click="showLayoutMenu = false; handleRestartApp()">
              重启软件
            </button>
          </div>
        </div>
      </div>
    </header>

    <nav class="tool-rail" aria-label="工具窗口">
      <button :aria-pressed="sidebar === 'project'" @click="toggleSidebar('project')">
        <Folder :size="18" />项目
      </button>
      <button :aria-pressed="showCommit" :title="'提交 · ' + (repo?.changes.length ?? 0) + ' 个更改文件'" @click="toggleSidebar('commit')">
        <GitCommitHorizontal :size="18" /><span>提交</span>
        <span v-if="repo?.changes.length" class="changes-count">{{ repo.changes.length }}</span>
      </button>
      <button class="tools-bottom" :aria-pressed="layout.consoleExpanded && !showHistory" @click="toggleBottom(false)">
        <Layers :size="18" />服务
      </button>
      <button :aria-pressed="layout.consoleExpanded && showHistory" @click="toggleBottom(true)">
        <GitBranch :size="18" />Git
      </button>
    </nav>

    <div class="workspace-body" :class="{ 'console-narrow': !showHistory && !layout.consoleWidescreen, 'sidebar-closed': !sidebar, 'bottom-closed': !layout.consoleExpanded }"
      :style="showHistory ? { '--console-height': gitHeight + 'px' } : undefined">
      <CommitPanel
        ref="commitPanel"
        v-show="showCommit"
        :visible="showCommit" :dirty="stackWorkspaceRef?.isDirty ?? false"
        v-model:preview="previewPath"
        :repo="repo" :busy="gitBusy" :error="gitError" :run="runGit"
        @refresh="refreshGit"
        @push="gitToolbar?.openPush()"
        @operation="gitToolbar?.openOperation($event)"
        @rollback="openRollback"
        @context-menu="(e, path) => handleContextMenu({ x: e.clientX, y: e.clientY, target: { kind: 'git_change', path } })"
      />
      <SidebarTree
        ref="projectTree"
        v-show="sidebar === 'project'"
        v-model:sections="layout.sidebarSections"
        :stacks="stacks"
        :selected-stack="selectedStackName"
        :active-file="stackWorkspaceRef?.activeFile ?? ''"
        :dirty="stackWorkspaceRef?.isDirty ?? false"
        :file-status="fileStatus"
        @new-entry="newEntry = $event"
        @select-stack="handleSelectStack"
        @context-menu="handleContextMenu"
      />

      <div
        v-if="sidebar"
        class="splitter-v"
        title="拖拽调节宽度，双击重置"
        @mousedown.left.prevent="startResize('sidebar', $event)"
        @dblclick="resetSize('sidebar')"
      />

      <div ref="mainStage" class="main-stage">
        <GitDiff v-if="showingDiff" :path="previewPath" :refresh="repo" @close="previewPath = ''" />
        <StackWorkspace
          v-if="selectedStackName && selectedStackDetail"
          v-show="!showingDiff"
          :background="!!activeView" @show-file="activeView = null"
          ref="stackWorkspaceRef"
          :detail="selectedStackDetail"
          :file-status="fileStatus"
          :busy="taskRunning"
          @compose-action="handleComposeAction"
          @uninstall="handleUninstall"
          @build-dockerfile="handleBuildDockerfile"
          @context-menu="handleContextMenu"
          @generate-env-example="generateEnvExample"
          @saved="refreshGit"
          @notify="notify"
        >
          <DockerViewTabs v-model:tabs="viewTabs" v-model:active="activeView" />
        </StackWorkspace>
        <div v-else-if="!showingDiff && viewTabs.length" class="file-tabs">
          <DockerViewTabs v-model:tabs="viewTabs" v-model:active="activeView" />
        </div>

        <section v-if="!showingDiff && !activeView && !selectedStackDetail" class="main-pane">
          <div class="empty-state">
            <Server :size="36" style="opacity: 0.35" />
            <div>从左侧选择项目</div>
            <button class="btn-primary" @click="openNewStackModal('create', 'compose')">
              <Plus :size="14" /> 添加项目
            </button>
          </div>
        </section>
        <NetworkTopology v-if="viewTabs.includes('networks')" v-show="!showingDiff && activeView === 'networks'"
          ref="networkTopology" :overview="networkOverview" :refreshing="activeView === 'networks' && refreshing"
          :busy="containerBusy || taskRunning || gitBusy || !!networkDrop" @connection="networkDrop = $event" @notify="notify"
          @create="creatingNetwork = true" @remove="requestNetworkRemoval"
          @refresh="refresh('docker')" @inspect="inspectResource" />
        <ImageLibrary v-if="viewTabs.includes('images')" ref="imageLibrary" v-show="!showingDiff && activeView === 'images'"
          :overview="imageOverview" :refreshing="activeView === 'images' && refreshing" @refresh="refresh('docker')" @inspect="inspectResource" @notify="notify" />
      </div>

      <div
        v-if="layout.consoleExpanded"
        class="splitter-h"
        title="拖拽调节高度，双击重置"
        @mousedown.left.prevent="startResize(showHistory ? 'git' : 'console', $event)"
        @dblclick="resetSize(showHistory ? 'git' : 'console')"
      />

      <GitLog
        v-if="showHistory"
        :repo="repo" :error="gitError" :busy="gitBusy" :run="runGit" :activity="gitActivity"
        @clear="gitActivity = []"
        @copy="copyText($event, '提交哈希')"
        @branch="gitToolbar?.newBranch($event)" @checkout="gitToolbar?.checkout($event)"
        @integrate="(method, source) => gitToolbar?.integrate(method, source)"
        @remotes="gitToolbar?.openRemotes()"
        @close="toggleBottom(true)" @refresh="branchRefresh.refresh" @commit="openCommit"
      />
      <TaskConsole
        v-show="layout.consoleExpanded && !showHistory"
        v-model:widescreen="layout.consoleWidescreen"
        v-model:expanded="layout.consoleExpanded"
        v-model:active-tab="consoleActiveTab"
        :logs="logs"
        :active-title="activeTaskTitle"
        :running="taskRunning"
        :project-name="activeComposeProject"
        :overview="overview"
        :service-selected="serviceSelected"
        :container-busy="containerBusy"
        @clear="logs = []"
        @container-action="runContainerAction"
        @open-project="openComposeProject"
        @refresh-overview="refreshAll"
        @select-service="handleSelectService"
        @open-view="openDockerView"
        @project-action="(action, service) => runProjectAction(activeComposeProject, action, undefined, service)"
        @select-container="(id) => handleSelectService({ kind: 'container', id })"
        @open-url="handleOpenUrl"
        @notify="notify"
      >
        <template #tabs>
          <ServiceTabs ref="serviceTabs" :overview="overview" :selected="serviceSelected"
            @select="handleSelectService($event, 'logs')" />
        </template>
        <template #tree>
          <ServiceTree
            v-model:sections="layout.sidebarSections"
            :stacks="stacks"
            :overview="overview"
            :selected="serviceSelected"
            :menu-project="menuState.open && menuState.target?.kind === 'compose' ? menuState.target.project : undefined"
            @locate="openComposeProject"
            @stop-project="runProjectAction($event, 'stop')"
            @select="handleSelectService"
            @open-view="openDockerView"
            @context-menu="handleContextMenu"
          />
          <div class="splitter-v services-divider" role="separator" aria-orientation="vertical"
            aria-label="服务树宽度" title="拖动调整服务树宽度，双击重置"
            @mousedown.left.prevent="startResize('services', $event)" @dblclick="resetSize('services')" />
        </template>
      </TaskConsole>
    </div>

    <ProjectPath :resource="activeView ? dockerViews[activeView] : undefined" :project="selectedStackName" :path="stackWorkspaceRef?.activeFile ?? ''"
      :preview="showCommit ? previewPath : ''" :meta="stackWorkspaceRef?.editorMeta ?? ''"
      :file-status="fileStatus" @open="openPath" />

    <McpDesktop :desktop="desktop" />
    <div v-if="aiOpen" class="splitter-v ai-splitter" title="拖拽调整 AI 面板宽度，双击重置"
      @mousedown.left.prevent="startResize('ai', $event)" @dblclick="resetSize('ai')" />
    <KeepAlive>
      <AiPanel v-if="aiOpen"
        :mcp="mcpPanel?.running ?? null" :settings-request="aiSettingsRequest"
        @open-mcp="mcpPanel?.open()" @changed="refreshAll(false)"
        :file-name="showCommit && previewPath ? '' : stackWorkspaceRef?.activeFile ?? ''"
        :file-content="stackWorkspaceRef?.fileContent ?? ''"
        :container-id="serviceSelected?.kind === 'container' ? serviceSelected.id : undefined"
        :project-name="activeComposeProject"
        :console-logs="consoleActiveTab === 'console' ? logs : undefined"
        @close="aiOpen = false"
      />
    </KeepAlive>

    <ComposeFinder v-if="finder !== null" :locations="locations" :initial="finder"
      @close="finder = null" @select="selectLocation" @copy="copyText($event, 'Compose 文件路径')" />
    <NewStackModal
      :open="showNewModal"
      :initial-mode="newModalMode"
      :initial-kind="newModalKind"
      :initial-files="newModalFiles"
      :initial-source-dir="newModalSourceDir"
      :source="importSource"
      @close="showNewModal = false"
      @created="handleStackCreated"
      @notify="notify"
    />

    <CreateNetworkDialog v-if="creatingNetwork" :networks="overview.networks" :connected="overview.connected"
      @close="creatingNetwork = false" @created="networkCreated" />
    <NetworkConnectionDialog v-if="networkDrop" :target="networkDrop" :overview="overview" :stacks="stacks"
      :dirty-file="stackWorkspaceRef?.isDirty ? selectedStackName + '/' + stackWorkspaceRef.activeFile : undefined"
      :blocked="taskRunning || gitBusy" v-model:busy="containerBusy" @close="networkDrop = undefined"
      @refresh="refresh('docker')" @updated="networkUpdated" @failed="networkFailed" />
    <NewEntryDialog v-if="newEntry" :location="newEntry" @close="newEntry = undefined" @created="handleEntryCreated" />
    <UpdateDialog v-if="updates.visible" :current="updates.current" :offer="updates.offer" :phase="updates.phase"
      :busy="updates.busy" :progress="updates.progress" :error="updates.error"
      @close="updates.close" @check="updates.check()" @install="updates.install" />
    <GitTrackingDialog v-if="tracking" :action="tracking" :stacks="stacks" :busy="gitBusy" @answer="answerTracking" />
    <GitIgnoreDialog v-if="ruleDialog" v-bind="ruleDialog" :busy="gitBusy" :run="runGit" @close="ruleDialog = undefined" />
    <GitRollbackDialog v-if="rollbackPaths && repo" :repo="repo" :initial="rollbackPaths"
      :busy="gitBusy" :run="runGit" @close="rollbackPaths = undefined" />
    <!-- 一键清理弹窗 -->
    <div v-if="showPruneModal" class="modal-backdrop" @click.self="showPruneModal = false">
      <div class="modal-card">
        <div class="modal-header">
          <span>清理 Docker 闲置资源</span>
          <button class="btn-ghost btn-sm" @click="showPruneModal = false">关闭</button>
        </div>
        <div class="modal-body">
          <div>将清理已停止的容器、悬空镜像和未使用的网络。</div>
          <label class="checkbox-row">
            <input v-model="pruneVolumes" type="checkbox" />
            <span>同时清理未使用的数据卷（谨慎勾选）</span>
          </label>
        </div>
        <div class="modal-footer">
          <button @click="showPruneModal = false">取消</button>
          <button class="btn-danger" @click="handlePrune">开始清理</button>
        </div>
      </div>
    </div>

    <ContextMenu
      :open="menuState.open"
      :x="menuState.x"
      :y="menuState.y"
      :items="menuItems"
      @select="handleContextMenuSelect"
      @close="menuState.open = false"
    />

    <!-- 通用危险删除确认弹窗 -->
    <div v-if="confirmDelete" class="modal-backdrop" @click.self="confirmDelete = null">
      <div class="modal-card">
        <div class="modal-header">
          <span>{{ confirmDelete.title }}</span>
          <button class="btn-ghost btn-sm" @click="confirmDelete = null">关闭</button>
        </div>
        <div class="modal-body">
          <div>{{ confirmDelete.description }}</div>
        </div>
        <div class="modal-footer">
          <button @click="confirmDelete = null">取消</button>
          <button class="btn-danger" @click="executeConfirmDelete">{{ confirmDelete.confirmLabel || "确认删除" }}</button>
        </div>
      </div>
    </div>

    <div v-if="dragOverlay.visible" class="drop-overlay">
      <div class="drop-overlay-card">
        <Upload :size="28" style="color: var(--accent)" />
        <span>{{ dragOverlay.label }}</span>
      </div>
    </div>

    <div v-if="toast" class="toast" :class="toast.kind">
      {{ toast.text }}
    </div>
  </div>
</template>
