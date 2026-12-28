import type { ContainerInfo, DockerOverview } from "../types/dockforge";

export function imageNames(tags: string[]) {
  const names = new Map<string, string[]>();
  for (const tag of tags) {
    // 注册表端口中的冒号不是版本分隔符。
    const colon = tag.lastIndexOf(":");
    const versioned = colon > tag.lastIndexOf("/");
    const name = versioned ? tag.slice(0, colon) : tag;
    if (!names.has(name)) names.set(name, []);
    if (versioned) names.get(name)!.push(tag.slice(colon + 1));
  }
  return [...names].map(([name, versions]) => ({ name, versions }));
}

export function imageRows(overview: DockerOverview) {
  const usage = new Map<string, ContainerInfo[]>();
  for (const c of overview.containers) {
    if (!c.imageId) continue;
    if (!usage.has(c.imageId)) usage.set(c.imageId, []);
    usage.get(c.imageId)!.push(c);
  }
  return overview.images.map(image => {
    const tags = image.repoTags.filter(t => t && !t.startsWith("<none>"));
    return { image, tags, names: imageNames(tags), containers: usage.get(image.id) ?? [] };
  });
}

export type ImageRow = ReturnType<typeof imageRows>[number];

export interface BatchItem {
  key: string;
  name: string;
  detail: string;
  hidden?: boolean;
  blocked?: string;
  tags?: string[];
}
export interface ImageBatch {
  kind: "load" | "remove";
  items: BatchItem[];
}

export function archiveBatch(paths: string[]): ImageBatch {
  const items = [...new Set(paths)].map(path => ({
    key: path, name: path.split(/[\\/]/).pop() || path, detail: path,
    blocked: /\.(tar(\.(gz|bz2|xz|zst|zstd))?|tgz)$/i.test(path) ? undefined : "请使用 .tar 或压缩的 tar 镜像归档",
  }));
  return { kind: "load", items };
}

function inUse(row: ImageRow) {
  const count = Math.max(row.containers.length, row.image.containers);
  return count > 0 ? "已关联 " + count + " 个容器，跳过删除" : undefined;
}

export function removalBatch(selected: ImageRow[], visible: ImageRow[]): ImageBatch {
  const shown = new Set(visible.map(r => r.image.id));
  const items = selected.map(row => ({
    key: row.image.id, name: row.tags.join("、") || "无标签", detail: row.image.shortId,
    hidden: !shown.has(row.image.id), blocked: inUse(row), tags: row.tags,
  }));
  return { kind: "remove", items };
}

// 确认期间标签可能被移动。仅按确认时的完整 ID 删除，禁止改用同名的新镜像。
export function removalIssues(items: BatchItem[], overview: DockerOverview) {
  const live = new Map(imageRows(overview).map(row => [row.image.id, row]));
  const issues = new Map<string, string>();
  for (const item of items) {
    const row = live.get(item.key);
    const before = item.tags ?? [];
    const blocked = row && inUse(row);
    if (!row) issues.set(item.key, "镜像已不存在");
    else if (blocked) issues.set(item.key, blocked);
    else if (before.length !== row.tags.length || before.some(tag => !row.tags.includes(tag))) {
      issues.set(item.key, "镜像标签已变化，请重新核对");
    }
  }
  return issues;
}
