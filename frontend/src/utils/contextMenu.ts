import type {
  ContainerInfo,
  EntryLocation,
  GitChange,
  ImageInfo,
  NetworkInfo,
  StackSummary,
  VolumeInfo,
} from "../types/dockforge";
import { extractContainerEndpoints } from "./grouping";
import { canCommit, canRollback, type TrackingAction } from "./git";

type EntryParent = Omit<EntryLocation, "isDirectory">;

export type ContextMenuTarget =
  | { kind: "compose"; project: string }
  | { kind: "git_change"; path: string }
  | { kind: "stack_root"; parent?: EntryParent }
  | { kind: "stack"; stack: StackSummary }
  | { kind: "stack_dir"; stack: StackSummary; folder: string }
  | {
      kind: "stack_file";
      stackName: string;
      stackPath: string;
      fileName: string;
      dirty: boolean;
    }
  | { kind: "stack_files_bar"; stackName: string }
  | {
      kind: "editor";
      stackName: string;
      fileName: string;
      isCompose: boolean;
      isDockerfile: boolean;
      serviceName: string | null;
      hasSelection: boolean;
      isDirty: boolean;
    }
  | { kind: "container"; container: ContainerInfo }
  | { kind: "image"; image: ImageInfo }
  | { kind: "volume"; volume: VolumeInfo }
  | { kind: "network"; network: NetworkInfo };

export function entryParent(target: ContextMenuTarget): EntryParent | undefined {
  switch (target.kind) {
    case "stack_root": return target.parent;
    case "stack": return { stackName: target.stack.name, folder: "" };
    case "stack_dir": return { stackName: target.stack.name, folder: target.folder };
    case "stack_files_bar": return { stackName: target.stackName, folder: "" };
    case "stack_file":
      return { stackName: target.stackName, folder: target.fileName.split("/").slice(0, -1).join("/") };
  }
}

export interface ContextMenuItem {
  id: string;
  label: string;
  danger?: boolean;
  disabled?: boolean;
  separator?: boolean;
  children?: ContextMenuItem[];
  shortcut?: string;
}

const newEntry: ContextMenuItem = {
  id: "entry:new", label: "新建",
  children: [
    { id: "entry:new_file", label: "文件" },
    { id: "entry:new_folder", label: "文件夹" },
  ],
};

export function gitFilePath(target: ContextMenuTarget) {
  if (target.kind === "git_change") return target.path;
  if (target.kind === "stack_dir") return target.stack.name + "/" + target.folder + "/";
  if (target.kind === "stack_file" || target.kind === "editor") return target.stackName + "/" + target.fileName;
  return "";
}

export function buildContextMenuItems(
  target: Exclude<ContextMenuTarget, { kind: "compose" }>, action?: TrackingAction, change?: GitChange,
): ContextMenuItem[] {
  const children: ContextMenuItem[] = [];
  if (change && canCommit(change)) {
    children.push({ id: "git:commit", label: "提交文件…" });
    if (!change.sensitive) children.push({ id: "git:diff", label: "显示差异" });
  } else if (!gitFilePath(target)) {
    children.push({ id: "stack_root:commit", label: "提交更改…", shortcut: "Ctrl+K" });
  }
  if (change && canRollback(change)) children.push({ id: "git:rollback", label: "回滚…", shortcut: "Ctrl+Alt+Z" });
  if (action === "track") children.push({ id: "git:track", label: "跟踪（添加到 Git）", shortcut: "Ctrl+Alt+A" });
  if (action === "untrack") children.push({ id: "git:untrack", label: "取消跟踪…" });
  const path = gitFilePath(target);
  const canChangeRule = !/(^|\/)\.gitignore$/i.test(path);
  if (action === "ignored") {
    if (canChangeRule) children.push({ id: "git:unignore", label: "取消忽略…" });
    if (!path.endsWith("/")) children.push({ id: "git:forceAdd", label: "强制添加到 Git…", shortcut: "Ctrl+Alt+A" });
  } else if (action === "track" || action === "protected" || action === "ignoreDir") {
    if (action === "protected") children.push({ id: "git:forceAdd", label: "添加到 Git…", shortcut: "Ctrl+Alt+A" });
    if (canChangeRule) children.push({ id: "git:ignore", label: "添加到忽略列表…" });
  }
  children.push({ id: "stack_root:history", label: "Git 日志" });
  if (target.kind === "git_change") return children;
  const gitMenu = { id: "project:git", label: "Git", children };
  if (target.kind === "stack_root") {
    return [
      ...(target.parent ? [newEntry, { id: "sep-entry", label: "", separator: true }] : []),
      { id: "stack_root:new_compose", label: "新建 Compose 项目" },
      { id: "stack_root:new_dockerfile", label: "新建 Dockerfile 项目" },
      { id: "stack_root:upload_files", label: "上传文件创建项目..." },
      { id: "stack_root:import", label: "导入已有目录..." },
      { id: "sep-root-1", label: "", separator: true },
      { id: "stack_root:commit", label: "提交更改..." },
      { id: "stack_root:history", label: "Git 日志" },
      { id: "sep-root-2", label: "", separator: true },
      { id: "stack_root:open_library", label: "打开项目根目录" },
      { id: "stack_root:refresh", label: "刷新项目列表" },
    ];
  }

  if (target.kind === "stack_dir") {
    return [
      newEntry,
      { id: "stack_dir:copy_path", label: "复制目录路径" },
      { id: "sep-dir", label: "", separator: true },
      gitMenu,
      { id: "stack_root:refresh", label: "从磁盘重新加载" },
    ];
  }

  if (target.kind === "stack_file") {
    const items: ContextMenuItem[] = [
      newEntry,
      { id: "stack_file:open", label: "打开文件" },
      { id: "stack_file:upload_files", label: "上传文件到项目根目录…" },
      { id: "stack_file:save", label: "保存当前文件", shortcut: "Ctrl+S", disabled: !target.dirty },
      { id: "stack_file:copy_path", label: "复制文件路径" },
      gitMenu,
    ];
    if (target.fileName === ".env") {
      items.push({ id: "stack_file:gen_env_example", label: "生成 .env.example" });
    }
    items.push(
      { id: "sep-file-1", label: "", separator: true },
      { id: "stack_file:delete", label: "删除文件", danger: true, disabled: target.dirty },
    );
    return items;
  }

  if (target.kind === "editor") {
    const items: ContextMenuItem[] = [];
    if (target.isCompose) {
      if (target.serviceName) {
        items.push(
          { id: "editor:start_service", label: `启动服务 '${target.serviceName}'` },
          { id: "editor:restart_service", label: `重启服务 '${target.serviceName}'` },
          { id: "editor:stop_service", label: `停止服务 '${target.serviceName}'` },
          { id: "sep-ed-svc", label: "", separator: true },
        );
      }
      items.push(
        { id: "editor:up_all", label: "启动全部服务 (up -d)" },
        { id: "editor:up_build", label: "构建并启动" },
        { id: "editor:pull", label: "拉取镜像" },
        { id: "editor:stop_all", label: "停止全部" },
        { id: "editor:down", label: "下线 (down)", danger: true },
        { id: "editor:uninstall", label: "清理卸载...", danger: true },
        { id: "sep-ed-run", label: "", separator: true },
      );
    } else if (target.isDockerfile) {
      items.push(
        { id: "editor:build_dockerfile", label: "构建镜像" },
        { id: "sep-ed-df", label: "", separator: true },
      );
    }
    items.push(
      { id: "editor:undo", label: "撤销", shortcut: "Ctrl+Z" },
      { id: "editor:redo", label: "重做", shortcut: "Ctrl+Y" },
      { id: "sep-ed-clip", label: "", separator: true },
      { id: "editor:cut", label: "剪切", shortcut: "Ctrl+X", disabled: !target.hasSelection },
      { id: "editor:copy", label: "复制", shortcut: "Ctrl+C", disabled: !target.hasSelection },
      { id: "editor:paste", label: "粘贴", shortcut: "Ctrl+V" },
      { id: "editor:select_all", label: "全选", shortcut: "Ctrl+A" },
      { id: "sep-ed-file", label: "", separator: true },
      { id: "editor:save", label: "保存", shortcut: "Ctrl+S", disabled: !target.isDirty },
      { id: "editor:find", label: "查找 / 替换", shortcut: "Ctrl+F" },
      gitMenu,
    );
    return items;
  }

  if (target.kind === "stack_files_bar") {
    return [
      newEntry,
      { id: "stack_files_bar:upload_files", label: "上传文件..." },
      { id: "stack_files_bar:open_folder", label: "打开所在目录" },
      { id: "stack_files_bar:refresh", label: "刷新文件列表" },
    ];
  }

  if (target.kind === "stack") {
    const { stack } = target;
    const hasCompose = stack.composeFiles.length > 0;
    const items: ContextMenuItem[] = [
      newEntry,
      { id: "stack:upload_files", label: "上传文件…" },
      { id: "stack:open_folder", label: "打开所在目录" },
      { id: "stack:dirs", label: "运行目录", children: [
        { id: "stack:open_working", label: "打开运行目录" },
        { id: "stack:working_dir", label: "选择运行目录…" },
        { id: "stack:reset_dir", label: "使用项目库目录", disabled: !stack.workingDir },
      ] },
      { id: "sep-stack", label: "", separator: true },
    ];

    if (hasCompose) {
      items.push(
        { id: "stack:up", label: "启动 (up -d)" },
        { id: "stack:up_build", label: "构建并启动" },
        { id: "stack:pull", label: "拉取镜像" },
        { id: "stack:restart", label: "重启" },
        { id: "stack:stop", label: "停止" },
        { id: "sep-1", label: "", separator: true },
        { id: "stack:uninstall", label: "清理卸载...", danger: true },
        { id: "sep-2", label: "", separator: true },
      );
    }

    items.push(gitMenu, { id: "stack_root:refresh", label: "从磁盘重新加载" });
    if (stack.hasEnv) {
      items.push({ id: "stack:gen_env_example", label: "生成 .env.example" });
    }
    items.push(
      { id: "sep-3", label: "", separator: true },
      { id: "stack:delete", label: "删除项目目录", danger: true },
    );
    return items;
  }

  if (target.kind === "container") {
    const running = target.container.state === "running";
    const endpoints = running ? extractContainerEndpoints(target.container.ports) : [];
    const items: ContextMenuItem[] = [
      { id: "container:start", label: "启动", disabled: running },
      { id: "container:stop", label: "停止", disabled: !running },
      { id: "container:restart", label: "重启" },
      { id: "sep-1", label: "", separator: true },
    ];
    if (endpoints.length > 0) {
      for (const ep of endpoints.slice(0, 4)) {
        items.push({ id: `container:open_url:${ep.url}`, label: `浏览器打开 ${ep.url}` });
      }
      items.push(
        {
          id: "container:copy_urls",
          label: endpoints.length === 1 ? "复制访问地址" : "复制全部访问地址",
        },
        { id: "sep-url", label: "", separator: true },
      );
    }
    items.push(
      { id: "container:logs", label: "查看日志" },
      { id: "container:dashboard", label: "查看仪表盘" },
      { id: "container:inspect", label: "查看 Inspect" },
      { id: "container:copy_id", label: "复制容器 ID" },
      { id: "sep-2", label: "", separator: true },
      { id: "container:remove", label: "删除容器", danger: true },
    );
    return items;
  }

  if (target.kind === "image") {
    return [
      { id: "image:copy_name", label: "复制镜像名" },
      { id: "sep-1", label: "", separator: true },
      { id: "image:remove", label: "删除镜像", danger: true },
    ];
  }

  if (target.kind === "volume") {
    return [
      { id: "volume:copy_name", label: "复制数据卷名" },
      { id: "sep-1", label: "", separator: true },
      { id: "volume:remove", label: "删除数据卷", danger: true },
    ];
  }

  return [
    { id: "network:copy_name", label: "复制网络名" },
    { id: "sep-1", label: "", separator: true },
    { id: "network:remove", label: "删除网络", danger: true },
  ];
}

export function clampMenuPosition(
  x: number,
  y: number,
  menuW: number,
  menuH: number,
  viewW: number,
  viewH: number,
): { left: number; top: number } {
  const margin = 8;
  const maxLeft = Math.max(margin, viewW - menuW - margin);
  const maxTop = Math.max(margin, viewH - menuH - margin);
  return {
    left: Math.min(Math.max(margin, x), maxLeft),
    top: Math.min(Math.max(margin, y), maxTop),
  };
}
