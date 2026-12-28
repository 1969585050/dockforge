import type { GitChange, GitIntegrationMethod, GitOverview } from "../types/dockforge";

export function integrationMessage(method: GitIntegrationMethod, before: string | null, after?: string | null) {
  if (after && before === after) return "当前分支已是最新";
  if (method === "fastForward") return "已拉取当前分支";
  return method === "rebase" ? "已完成变基" : "已完成合并";
}

export function fileStatusLookup(repo: Pick<GitOverview, "changes" | "ignored"> | null) {
  const changes = new Map(repo?.changes.map(file => [file.path, file]));
  const ignored = new Set(repo?.ignored);
  return (path: string, dirty = false) => {
    const file = changes.get(path);
    if (file && !file.untracking) return file.status === "AM" ? "A" : file.status;
    if (ignored.has(path) || ignored.has(path + "/")) return "!";
    // 整个目录被忽略时，Git 只返回带结尾斜杠的目录名。
    for (let i = path.indexOf("/"); i >= 0; i = path.indexOf("/", i + 1)) {
      if (ignored.has(path.slice(0, i + 1))) return "!";
    }
    if (file?.untracking) return "?";
    return dirty ? "M" : undefined;
  };
}

export type FileStatusLookup = ReturnType<typeof fileStatusLookup>;

export type TrackingAction = "track" | "untrack" | "ignored" | "ignoreDir" | "protected";

export function trackingAction(repo: GitOverview | null, path: string, status: FileStatusLookup): TrackingAction | undefined {
  if (!repo?.initialized || !path) return;
  const state = status(path.replace(/\/$/, ""));
  if (state === "!") return "ignored";
  if (path.endsWith("/")) return "ignoreDir";
  const change = repo.changes.find(file => file.path === path);
  if (state === "U" || state?.includes("D")) return;
  if (state === "?") return change?.sensitive ? "protected" : "track";
  return "untrack";
}

export function repositoryName(url: string): string {
  return url.replace(/[\\/]+$/, "").split(/[\\/:]/).pop()?.replace(/\.git$/, "") || url;
}

interface FileNode {
  name: string;
  path: string;
  depth: number;
  count: number;
  file?: GitChange;
}

export function fileTree(files: GitChange[], root: string): FileNode[] {
  interface Folder { folders: Map<string, Folder>; files: GitChange[]; count: number }
  const folder = (): Folder => ({ folders: new Map(), files: [], count: 0 });
  const tree = folder();
  for (const file of files) {
    let parent = tree;
    parent.count++;
    for (const segment of file.path.split("/").slice(0, -1)) {
      if (!parent.folders.has(segment)) parent.folders.set(segment, folder());
      parent = parent.folders.get(segment)!;
      parent.count++;
    }
    parent.files.push(file);
  }
  const rows: FileNode[] = [];
  function visit(dir: Folder, name: string, path: string, depth: number) {
    rows.push({ name, path, depth, count: dir.count });
    for (const [segment, child] of dir.folders) visit(child, segment, path + segment + "/", depth + 1);
    for (const file of dir.files) {
      rows.push({ file, name: file.path.slice(path.length), path: file.path, depth: depth + 1, count: 0 });
    }
  }
  if (tree.count) visit(tree, root, "", 0);
  return rows;
}

export function canCommit(file: GitChange) {
  return !["!", "U", "AD"].includes(file.status) && !(file.sensitive && file.status === "?") && !file.path.endsWith("/");
}

export function canRollback(file: GitChange) {
  return !["!", "U", "?"].includes(file.status) && !file.path.endsWith("/") &&
    (!file.sensitive || !!file.untracking || file.status.startsWith("A"));
}

export function commitSelection(changes: GitChange[], selected: Set<string>) {
  const files = changes.filter(file => selected.has(file.path) && canCommit(file));
  const untracked: string[] = [];
  const counts = { added: 0, modified: 0, deleted: 0 };
  for (const file of files) {
    if (file.status === "?") untracked.push(file.path);
    if (file.status === "?" || file.status.startsWith("A")) counts.added++;
    else if (file.status.includes("D")) counts.deleted++;
    else counts.modified++;
  }
  return { files, untracked, counts };
}

export function retainSelection(selected: string[], before: GitChange[], after: GitChange[]) {
  if (!selected.length) return [];
  const previous = new Map(before.map(file => [file.path, file]));
  const available = new Set<string>();
  for (const file of after) {
    const old = previous.get(file.path);
    if (!old || !canCommit(file) || !!old.untracking !== !!file.untracking) continue;
    if (old.status.includes("D") !== file.status.includes("D")) continue;
    if (old.status[0] === file.status[0] || (old.status === "?" && file.status.startsWith("A"))) {
      available.add(file.path);
    }
  }
  return selected.filter(path => available.has(path));
}

export function commitGroups(files: GitChange[]) {
  return [
    { title: "更改", files: files.filter((file) => file.status !== "?") },
    { title: "未进行版本管理的文件", files: files.filter((file) => file.status === "?") },
  ].filter((group) => group.files.length).map((group) => ({
    ...group,
    paths: group.files.filter(file => !file.sensitive && canCommit(file)).map(file => file.path),
  }));
}
