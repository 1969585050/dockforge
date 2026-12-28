import type { ContainerInfo, DockerOverview, ServiceSelection, StackSummary } from "../types/dockforge";
import type { ContextMenuItem } from "./contextMenu";

export function composeMenu(project: string, stacks: StackSummary[], overview: DockerOverview, busy: boolean): ContextMenuItem[] {
  const stack = stacks.find(s => s.name === project && s.composeFiles.length);
  const containers = overview.containers.filter(c => c.composeProject === project);
  const running = containers.filter(c => c.state === "running");
  const blocked = busy || !overview.connected || !stack;
  const command = (action: string, label: string, unavailable = false, shortcut?: string): ContextMenuItem => {
    const id = "compose:" + action;
    const files = stack?.composeFiles ?? [];
    return {
      id, label, shortcut, disabled: blocked || unavailable,
      children: files.length > 1 ? files.map(file => ({ id: id + ":" + file, label: file })) : undefined,
    };
  };
  return [
    command("up", "部署"),
    command("restart", "重启", !containers.length),
    command("stop", "停止", !running.length, "Ctrl+F2"),
    command("down", "下线", !containers.length),
    stack ? {
      id: "compose:open", label: "打开项目", children: [
        ...stack.composeFiles.map(file => ({ id: "compose:file:" + file, label: file })),
        { id: "sep-folders", label: "", separator: true },
        { id: "compose:open_folder", label: "打开项目目录" },
        ...(stack.workingDir ? [{ id: "compose:open_working", label: "打开运行目录" }] : []),
      ],
    } : { id: "compose:import", label: "加入项目…" },
    { id: "compose:terminal", label: "创建终端", disabled: busy || !overview.connected || !running.length,
      children: running.map(c => ({ id: "compose:terminal:" + c.id, label: c.name })) },
    { id: "sep-tabs", label: "", separator: true },
    { id: "compose:project", label: "在新标签页中打开" },
    { id: "compose:items", label: "在新标签页中打开每个项", disabled: !containers.length },
    { id: "compose:types", label: "在新标签页中打开每个类型", disabled: !containers.length },
    { id: "compose:window", label: "在单独的工具窗口中打开" },
    { id: "sep-source", label: "", separator: true },
    { id: "compose:source", label: "跳转到源", shortcut: "F4" },
  ];
}

export type TabMode = "project" | "items" | "types";
type TabTarget = Extract<ServiceSelection, { kind: "compose" | "container" }>;
export interface ServiceView {
  key: string;
  label: string;
  selection: TabTarget;
}

export function viewKey(selection: ServiceSelection) {
  if (selection?.kind === "container") return "container:" + selection.id;
  if (selection?.kind === "compose") return "compose:" + selection.project + "/" + (selection.service ?? "");
}

function view(label: string, selection: TabTarget): ServiceView {
  return { label, selection, key: viewKey(selection)! };
}

export function composeTabs(project: string, containers: ContainerInfo[], mode: TabMode): ServiceView[] {
  if (mode === "project") return [view(project, { kind: "compose", project })];
  const tabs = containers.filter(c => c.composeProject === project).map(c =>
    mode === "types" && c.composeService
      ? view(project + " / " + c.composeService, { kind: "compose", project, service: c.composeService })
      : view(c.name, { kind: "container", id: c.id }));
  return mergeTabs([], tabs);
}

export function mergeTabs(current: ServiceView[], added: ServiceView[]) {
  return [...new Map([...current, ...added].map(tab => [tab.key, tab])).values()];
}
