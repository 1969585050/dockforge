import { inject, provide, reactive, watch, type InjectionKey } from "vue";
import { dockerViews, type DockerView, type ServiceSelection, type ServiceTab } from "../types/dockforge";
import { viewKey, type ServiceView } from "../utils/serviceMenu";
import type { Sidebar } from "../utils/layout";

const key = "dockforge.workspace.v1";

function defaults() {
  return {
    sidebar: "project" as Sidebar | null,
    aiOpen: false,
    showHistory: false,
    consoleActiveTab: "logs" as ServiceTab,
    service: null as ServiceSelection,
    serviceTabs: [] as ServiceView[],
    dockerExpanded: true,
    expandedProjects: [] as string[],
    folders: [] as string[],
    editor: { project: "", file: "", nested: [] as string[] },
    viewTabs: [] as DockerView[],
    activeView: null as DockerView | null,
    imageGrid: false,
    wrapLines: false,
    splitDiff: true,
    gitPreview: null as { path: string; head: string; branch: string | null } | null,
    gitConsole: false,
    gitLeft: undefined as boolean | undefined,
    gitRight: undefined as boolean | undefined,
    gitSizes: { left: 26, right: 24, files: 68 },
  };
}

type Workspace = ReturnType<typeof defaults>;
const workspaceKey: InjectionKey<Workspace> = Symbol("workspace");
const text = (v: unknown): v is string => typeof v === "string" && v.length > 0 && v.length < 4096;
const strings = (list: unknown): string[] => Array.isArray(list) ? [...new Set(list.filter(text))] : [];
const relative = (path: string) => path.split("/").every(p => p && p !== "." && p !== ".." && !/[\\:\0]/.test(p));

function selection(item?: ServiceSelection): ServiceSelection {
  if (item?.kind === "compose" && text(item.project)) {
    return { kind: item.kind, project: item.project, service: text(item.service) ? item.service : undefined };
  }
  if (item?.kind === "volume" && text(item.name)) return { kind: item.kind, name: item.name };
  if ((item?.kind === "network" || item?.kind === "image" || item?.kind === "container") && text(item.id)) {
    return { kind: item.kind, id: item.id };
  }
  return null;
}

export function restoreWorkspace(raw: Partial<Workspace> | null) {
  const state = defaults();
  if (!raw) return state;
  for (const name of ["aiOpen", "showHistory", "dockerExpanded", "imageGrid", "wrapLines", "splitDiff", "gitConsole", "gitLeft", "gitRight"] as const) {
    if (typeof raw[name] === "boolean") state[name] = raw[name];
  }
  if (raw.sidebar === null || raw.sidebar === "commit") state.sidebar = raw.sidebar;
  if (raw.consoleActiveTab && ["logs", "dashboard", "console", "inspect"].includes(raw.consoleActiveTab)) {
    state.consoleActiveTab = raw.consoleActiveTab;
  }
  state.service = selection(raw.service);
  if (Array.isArray(raw.serviceTabs)) {
    for (const tab of raw.serviceTabs) {
      const item = selection(tab?.selection);
      if ((item?.kind === "container" || item?.kind === "compose") && text(tab.label)) {
        state.serviceTabs.push({ selection: item, label: tab.label, key: viewKey(item)! });
      }
    }
  }
  state.expandedProjects = strings(raw.expandedProjects);
  state.folders = strings(raw.folders).filter(path => relative(path.replace(/\/$/, "")));
  state.viewTabs = strings(raw.viewTabs).filter((v): v is DockerView => Object.hasOwn(dockerViews, v));
  if (raw.activeView && state.viewTabs.includes(raw.activeView)) state.activeView = raw.activeView;
  const preview = raw.gitPreview;
  if (preview && text(preview.path) && relative(preview.path) && text(preview.head) &&
      (preview.branch === null || text(preview.branch))) {
    state.gitPreview = { path: preview.path, head: preview.head, branch: preview.branch };
  }
  if (raw.editor && text(raw.editor.project)) {
    state.editor = {
      project: raw.editor.project,
      file: text(raw.editor.file) && relative(raw.editor.file) ? raw.editor.file : "",
      nested: strings(raw.editor.nested).filter(p => p.includes("/") && relative(p)),
    };
  }
  for (const side of ["left", "right", "files"] as const) {
    const size = raw.gitSizes?.[side];
    const [min, max] = side === "files" ? [34, 82] : [15, 35];
    if (typeof size === "number" && size >= min && size <= max) state.gitSizes[side] = size;
  }
  return state;
}

// 工作区位置只属于本机，不加入可导出的布局文件，也不保存文件正文或待执行操作。
export function provideWorkspaceState() {
  let initial = defaults();
  try { initial = restoreWorkspace(JSON.parse(localStorage.getItem(key) ?? "null")); } catch { /* 兼容损坏的缓存 */ }
  const workspace = reactive(initial);
  provide(workspaceKey, workspace);
  watch(workspace, () => {
    try { localStorage.setItem(key, JSON.stringify(workspace)); } catch { /* 存储受限时保留内存中的布局 */ }
  });
  function resetWorkspace() {
    // 恢复布局时保留当前文件，避免切换编辑器时丢失草稿。
    Object.assign(workspace, defaults(), { editor: workspace.editor });
  }
  return { workspace, resetWorkspace };
}

export function useWorkspaceState() {
  return inject(workspaceKey, () => reactive(defaults()), true);
}
