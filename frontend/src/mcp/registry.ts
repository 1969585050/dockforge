import spec from "./actions.json";
import { Channel, invoke } from "@tauri-apps/api/core";
import { api } from "../api/tauri";
import type {
  DockerfileBuildRequest, DockerfileRunRequest, GitAction, GitAddPolicy, GitChange,
  GitIntegrationMethod, GitOperationStep, GitRange, GitResetMode, GitResolution, GitSource,
  ImportStackRequest, ServiceSelection, ServiceTab, TaskStartedResponse,
  UiLayoutConfig, UninstallStackOptions, UploadFilesRequest,
} from "../types/dockforge";
import { aiTarget, readAiSettings } from "../utils/ai";
import { defaultLayoutConfig, DEFAULT_AI_WIDTH } from "../utils/layout";
import { isEnvFile } from "../utils/editorSyntax";
import { validMcpPort } from "../utils/mcp";

export type Action = keyof typeof spec;
export type Params = Record<string, unknown>;
type Layout = UiLayoutConfig & { aiOpen: boolean; aiWidth: number };
export type Desktop = {
  state: () => object;
  mcpSettings: () => unknown;
  configureMcp: (autoStart: boolean) => void;
  stopMcp: (restart: boolean, port?: number) => void;
  setPolling: (seconds: number) => void;
  refresh: () => Promise<void>;
  filesChanged: () => Promise<void>;
  assertIdle: () => void;
  layout: () => Layout;
  applyLayout: (options: Partial<Layout>) => Promise<unknown>;
  openPanel: (panel: string, query?: string) => unknown;
  selectProject: (name: string, file?: string) => Promise<void>;
  selectService: (selection: ServiceSelection, tab?: ServiceTab) => void;
  search: (query: string) => unknown;
  console: (count: number) => string[];
  clearConsole: () => void;
  editor: (operation: string, text?: string) => unknown;
  trackTask: (started: TaskStartedResponse) => void;
  runGit: (action: GitAction) => Promise<boolean>;
  setAddPolicy: (policy: GitAddPolicy) => void;
};

export function isAction(name: string): name is Action {
  return Object.hasOwn(spec, name);
}

// Validate the shared catalog before displaying a prompt or dispatching a handler.
export function validateAction(action: Action, args: Params) {
  const fields: Record<string, string> = spec[action].params;
  for (const key of Object.keys(args)) {
    if (!Object.hasOwn(fields, key)) throw new Error("未知参数 " + key);
  }
  for (const [key, rule] of Object.entries(fields)) {
    const value = args[key];
    if (rule.endsWith("?") && value === undefined) continue;
    const type = rule.replace(/\?$/, "");
    const valid = type.includes("|") ? typeof value === "string" && type.split("|").includes(value)
      : type === "array" ? Array.isArray(value) : type === "object" ? !!value && typeof value === "object" && !Array.isArray(value)
      : typeof value === type;
    if (!valid) throw new Error("参数 " + key + " 应为 " + type);
  }
  if (action === "editor.action" && args.operation === "replaceSelection" && typeof args.text !== "string") {
    throw new Error("请输入替换文本");
  }
  if (action === "git.switch" && args.tracking !== undefined && !args.create) {
    throw new Error("仅新建分支时可指定跟踪目标");
  }
  if (action === "git.resolve" || action === "git.conflictFile") safePath(args.path as string);
  if (action === "git.resolve" && (args.choice === "edited") !== (args.content !== undefined)) {
    throw new Error("仅手工合并需要提供完整的文件内容");
  }
  if (action === "git.commit" || action === "git.rollback") {
    for (const file of args.files as GitChange[]) {
      if (!file || typeof file.path !== "string" || typeof file.status !== "string" || Object.hasOwn(file, "confirmed")) {
        throw new Error("请使用 git.status 返回的变更条目，不得传入确认标记");
      }
      safePath(file.path);
    }
  }
}

export function safePath(path: string) {
  const parts = path.replaceAll("\\", "/").split("/");
  if (parts.some(part => /^(?:\.{1,2}|\.git|\.ssh|\.aws|\.codex|\.idea)$/i.test(part)
    || /[:\0]/.test(part) || /[. ]$/.test(part) || isEnvFile(part) || /\.(?:pem|pfx|key|p12)$/i.test(part))) {
    throw new Error("敏感文件请在桌面端手动处理");
  }
  return path;
}

function tail(n = 60) {
  return Math.min(200, Math.max(1, Math.trunc(n)));
}

function service(kind: string, target: string): ServiceSelection {
  if (kind === "compose") return { kind, project: target };
  if (kind === "volume") return { kind, name: target };
  if (kind === "container" || kind === "network" || kind === "image") return { kind, id: target };
  throw new Error("未知资源类型");
}

function inspect(text: string) {
  return JSON.parse(text, (key, value) =>
    /^(?:env|args|cmd|entrypoint|labels|healthcheck|authconfig)$/i.test(key) ? "[已隐藏]" : value);
}

type Read = <T = string>(field?: string) => T;
type Handler = (ui: Desktop, get: Read) => unknown;

async function change(ui: Desktop, work: () => Promise<unknown>) {
  ui.assertIdle();
  const result = await work();
  await ui.filesChanged();
  return result;
}

async function task(ui: Desktop, start: () => Promise<TaskStartedResponse>) {
  ui.assertIdle();
  const started = await start();
  ui.trackTask(started);
  return { taskId: started.taskId, title: started.title, status: "started" };
}

async function git(ui: Desktop, action: GitAction) {
  if (!await ui.runGit(action)) throw new Error("Git 操作失败或工作区正忙，请查看桌面通知");
}

// No tool can supply an IPC name. Type checking requires a handler for every catalog entry.
export const handlers: Record<Action, Handler> = {
  "app.state": ui => ui.state(),
  "app.config": async () => {
    const { libraryDir, autoRefreshSeconds } = await api.getAppConfig();
    return { libraryDir, autoRefreshSeconds };
  },
  "ai.ask": async (_, p) => {
    const output = new Channel<string>();
    let text = "";
    output.onmessage = part => { text += part; };
    const input = { requestId: crypto.randomUUID(), ...aiTarget(readAiSettings()), mcp: null,
      messages: [{ role: "user", content: p("question") }] };
    await invoke("ai_chat", { input, output });
    return text;
  },
  "mcp.autoStart": (ui, p) => ui.configureMcp(p("enabled")),
  "mcp.stop": ui => ui.stopMcp(false),
  "mcp.restart": (ui, p) => {
    const port = p<number | undefined>("port");
    if (port !== undefined && !validMcpPort(port)) throw new Error("无效的 MCP 端口");
    return ui.stopMcp(true, port);
  },
  "app.environment": () => api.checkEnvironment(),
  "app.refresh": ui => ui.refresh(),
  "app.configure": (ui, p) => change(ui, async () => {
    const cfg = await api.updateAppConfig(p("libraryDir"), p("autoRefreshSeconds"));
    ui.setPolling(cfg.autoRefreshSeconds);
    return { libraryDir: cfg.libraryDir, autoRefreshSeconds: cfg.autoRefreshSeconds };
  }),
  "app.restart": ui => {
    ui.assertIdle();
    window.setTimeout(() => void api.restartApp(), 600);
    return { status: "restarting" };
  },
  "app.openUrl": (_, p) => api.openUrl(p("url")),
  "layout.get": ui => ui.layout(),
  "layout.set": (ui, p) => ui.applyLayout(p()),
  "layout.reset": ui => ui.applyLayout({ ...defaultLayoutConfig(), aiWidth: DEFAULT_AI_WIDTH }),
  "layout.export": async (ui, p) => {
    await api.saveLayoutConfig(ui.layout());
    return api.exportLayoutToFile(p("filePath"));
  },
  "layout.import": async (ui, p) => ui.applyLayout({ ...defaultLayoutConfig(), ...await api.importLayoutFromFile(p("filePath")) }),
  "ui.panel": (ui, p) => ui.openPanel(p("panel"), p("query")),
  "ui.service": (ui, p) => ui.selectService(service(p("kind"), p("target")), p("tab")),
  "ui.project": (ui, p) => ui.selectProject(p("project"), p("file")),
  "ui.search": (ui, p) => ui.search(p("query")),
  "ui.console": (ui, p) => ui.console(tail(p("tail"))),
  "ui.clearConsole": ui => ui.clearConsole(),
  "ui.openLibrary": () => api.openLibraryFolder(),
  "ui.openProject": (_, p) => api.openStackFolder(p("project"), p("working")),
  "ui.aiSettings": () => aiTarget(readAiSettings()),
  "ui.mcpSettings": ui => ui.mcpSettings(),

  "project.entries": (_, p) => api.listStackEntries(p("project"), safePath(p("folder") ?? "")),
  "project.createEntry": (ui, p) => change(ui, () => api.createStackEntry(p("project"), safePath(p("path")), p("directory"))),
  "project.read": (_, p) => api.readStackFile(p("project"), safePath(p("file"))),
  "project.save": (ui, p) => change(ui, () => api.saveStackFile(p("project"), safePath(p("file")), p("content"))),
  "project.deleteEntry": (ui, p) => change(ui, () => api.deleteStackFile(p("project"), safePath(p("file")))),
  "project.import": (ui, p) => change(ui, () => api.importStack({ overwrite: false, ...p<Partial<ImportStackRequest>>(), sourceDir: p("sourceDir") })),
  "project.upload": (ui, p) => change(ui, () => api.uploadStackFiles({ createIfMissing: false, overwrite: false, ...p<Omit<UploadFilesRequest,"createIfMissing" | "overwrite">>() })),
  "project.classify": (_, p) => api.classifyDroppedPaths(p("paths")),
  "project.workingDir": (ui, p) => change(ui, () => api.setStackWorkingDir(p("project"), p("workingDir"))),
  "project.envExample": (ui, p) => change(ui, () => api.generateEnvExample(p("project"))),
  "editor.action": (ui, p) => ui.editor(p("operation"), p("text")),

  "docker.overview": () => api.getDockerOverview(),
  "docker.inspect": async (_, p) => inspect(await api.inspectContainer(p("id"))),
  "docker.logs": (_, p) => api.getComposeProjectLogs(p("project"), tail(p("tail"))),
  "docker.container": (_, p) => api.containerAction(p("id"), p("action"), p("force"), p("removeVolumes")),
  "docker.compose": (ui, p) => task(ui, () => api.runComposeAction(p("stackName"), p("composeFile"), p("action"), p("service"))),
  "docker.build": (ui, p) => task(ui, () => api.buildDockerfile({ noCache: false, ...p<Omit<DockerfileBuildRequest,"noCache">>() })),
  "docker.run": (ui, p) => task(ui, () => api.runDockerfileContainer({
    ports: [], envVars: [], detach: true, removeOnExit: false, ...p<Pick<DockerfileRunRequest, "image">>(),
  })),
  "docker.removeImage": (_, p) => api.removeImage(p("id"), p("force")),
  "docker.removeVolume": (_, p) => api.removeVolume(p("name"), p("force")),
  "docker.removeNetwork": (_, p) => api.removeNetwork(p("id")),
  "docker.prune": (_, p) => api.pruneDocker(p("pruneVolumes")),
  "docker.uninstall": (ui, p) => task(ui, () => api.uninstallStack({
    stackName: p("stackName"), composeFile: p("composeFile"), removeVolumes: p<boolean>("removeVolumes") ?? false,
    removeLocalImages: p<boolean>("removeImages") ?? false, deleteTemplateDir: p<boolean>("deleteTemplateDir") ?? false,
  } satisfies UninstallStackOptions)),

  "git.status": () => api.gitOverview(),
  "git.history": () => api.gitHistory(),
  "git.diff": (_, p) => api.gitDiff(safePath(p("path")), p("range")),
  "git.pushPreview": (_, p) => api.gitPushPreview(p("remote")),
  "git.pushFiles": (_, p) => api.gitPushFiles(p<GitRange>()),
  "git.init": ui => git(ui, { kind: "init" }),
  "git.ignorePlan": (_, p) => api.gitIgnorePlan(p("path"), p("mode")),
  "git.ignore": (ui, p) => git(ui, { kind: "ignore", plan: p("plan") }),
  "git.forceAdd": (ui, p) => git(ui, { kind: "forceAdd", path: safePath(p("path")), ignored: p("ignored"), confirmed: true }),
  "git.track": (ui, p) => git(ui, { kind: "track", paths: p<string[]>("paths").map(safePath) }),
  "git.untrack": (ui, p) => git(ui, { kind: "untrack", path: safePath(p("path")) }),
  "git.rollback": (ui, p) => git(ui, { kind: "rollback", files: p("files"), head: p<string>("head") ?? null }),
  "git.squash": (ui, p) => git(ui, { kind: "squash", branch: p("branch"), head: p("head"), commits: p("commits"), message: p("message") }),
  "git.reset": (ui, p) => git(ui, { kind: "reset", branch: p("branch"), head: p("head"), commit: p("commit"), mode: p<GitResetMode>("mode") }),
  "git.fetch": (ui, p) => git(ui, { kind: "fetch", remote: p("remote") }),
  "git.pull": (ui, p) => git(ui, { kind: "pull", remote: p("remote") }),
  "git.integrate": (ui, p) => git(ui, { kind: "integrate", branch: p("branch"), head: p("head"),
    method: p<GitIntegrationMethod>("method"), source: { kind: p<GitSource["kind"]>("sourceKind"), name: p("name") } }),
  "git.conflictFile": (_, p) => api.gitConflictFile(safePath(p("path"))),
  "git.resolve": (ui, p) => git(ui, { kind: "resolve", path: safePath(p("path")), version: p("version"),
    choice: p<GitResolution>("choice"), content: p("content") }),
  "git.sequence": (ui, p) => git(ui, { kind: "sequence", step: p<GitOperationStep>("step"), token: p("token") }),
  "git.push": (ui, p) => git(ui, { kind: "push", target: p("target"), tags: p<"none"|"all"|"follow">("tags") ?? "none" }),
  "git.remote": (ui, p) => git(ui, { kind: "remote", name: p("name"), url: p("url"), previous: p("previous") }),
  "git.removeRemote": (ui, p) => git(ui, { kind: "removeRemote", name: p("name") }),
  "git.checkout": (ui, p) => git(ui, { kind: "checkout", revision: p("revision") }),
  "git.worktree": async (ui, p) => {
    const directory = await api.pickDirectory("请选择项目库之外的空目录作为工作树");
    if (!directory) throw new Error("已取消新建工作树");
    return git(ui, { kind: "worktree", branch: p("branch"), head: p("head"), directory });
  },
  "git.switch": (ui, p) => git(ui, {
    kind: "switch", create: p<boolean>("create") ?? false, branch: p("branch"), tracking: p("tracking"),
  }),
  "git.commit": (ui, p) => git(ui, { kind: "commit", files: p("files"), message: p("message"), amend: p("amend") }),
  "git.addPolicy": (ui, p) => ui.setAddPolicy(p("policy")),
};

export async function dispatch(ui: Desktop, name: string, args: Params) {
  if (!isAction(name)) throw new Error("未注册的桌面操作");
  validateAction(name, args);
  const get: Read = <T>(field?: string) => (field ? args[field] : args) as T;
  const result = await handlers[name](ui, get);
  if (name.startsWith("docker.") && spec[name].confirm) await ui.refresh();
  return result;
}
