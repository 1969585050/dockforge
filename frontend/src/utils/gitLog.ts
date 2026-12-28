import type { GitLogEntry, GitOverview } from "../types/dockforge";

export function selectCommits(
  hashes: string[], selection: string[], anchor: string, hash: string, mode: "range" | "toggle" | "single",
) {
  if (mode === "range" && hashes.includes(anchor)) {
    const from = hashes.indexOf(anchor), to = hashes.indexOf(hash);
    return hashes.slice(Math.min(from, to), Math.max(from, to) + 1);
  }
  if (mode === "toggle") {
    const included = new Set(selection);
    if (included.has(hash)) included.delete(hash);
    else included.add(hash);
    return hashes.filter(key => included.has(key));
  }
  return [hash];
}

export function squashProblem(commits: Pick<GitLogEntry, "hash" | "parents">[]) {
  if (commits.length < 2) return "按住 Shift 或 Ctrl 选择至少两条连续提交";
  if (commits.some(c => c.parents.length > 1)) return "不能压缩合并提交";
  if (commits.some((c, i) => i > 0 && commits[i - 1].parents[0] !== c.hash)) return "请选择连续的提交";
  return "";
}

export type LogRef = { value: string; label: string; name: string; kind: "local" | "remote" | "tag" };
export type RefGroup = { title: string; items: LogRef[]; remote?: boolean };

export type BranchRow = {
  id: string; label: string; depth: number; expanded?: boolean; remote?: string; ref?: LogRef;
};

export function branchRows(
  repo: Pick<GitOverview, "branch" | "branches" | "remoteBranches" | "remotes" | "tags">,
  filter: string, closed: ReadonlySet<string>,
): BranchRow[] {
  const q = filter.trim().toLowerCase();
  const matches = (name: string) => name.toLowerCase().includes(q);
  const rows: BranchRow[] = [];
  const [local, ...others] = refGroups(repo);
  const group = (id: string, label: string, remote?: string) => {
    const expanded = !!q || !closed.has(id);
    rows.push({ id, label, depth: remote ? 1 : 0, expanded, remote });
    return expanded;
  };
  const append = (items: LogRef[], depth = 1) => {
    for (const ref of items) rows.push({ id: ref.value, label: ref.label, depth, ref });
  };
  const branches = local.items.filter(item => matches(item.name) || matches("本地"));
  if (branches.length && group("local", "本地")) {
    append(branches.sort((a, b) => Number(b.name === repo.branch) - Number(a.name === repo.branch)));
  }
  const remotes = new Map(repo.remotes.map(r => [r.name, [] as LogRef[]]));
  for (const g of others) {
    if (g.remote) remotes.set(g.title, g.items.filter(item => matches(item.name) || matches("远程")));
  }
  const shown = [...remotes].filter(([name, items]) => items.length || matches(name) || matches("远程"));
  if (shown.length && group("remote", "远程")) {
    for (const [name, items] of shown) if (group("remote/" + name, name, name)) append(items, 2);
  }
  const tags = others.find(g => !g.remote)?.items.filter(item => matches(item.name) || matches("标签"));
  if (tags?.length && group("tag", "标签")) append(tags);
  return rows;
}

export function refGroups(repo: Pick<GitOverview, "branches" | "remoteBranches" | "remotes" | "tags">) {
  const groups: RefGroup[] = [
    { title: "本地", items: repo.branches.map(name => ({ name, label: name, kind: "local", value: "refs/heads/" + name })) },
  ];
  const remotes = repo.remotes.map(r => r.name).sort((a, b) => b.length - a.length);
  const folders = new Map<string, LogRef[]>();
  for (const name of repo.remoteBranches ?? []) {
    const remote = remotes.find(r => name.startsWith(r + "/")) ?? name.split("/")[0];
    if (!folders.has(remote)) folders.set(remote, []);
    folders.get(remote)!.push({ name, label: name.slice(remote.length + 1), kind: "remote", value: "refs/remotes/" + name });
  }
  for (const [title, items] of folders) groups.push({ title, items, remote: true });
  if (repo.tags?.length) groups.push({
    title: "标签", items: repo.tags.map(name => ({ name, label: name, kind: "tag", value: "refs/tags/" + name })),
  });
  return groups;
}

export function refLabels(refs: string | undefined, remoteBranches: string[] = []) {
  return (refs || "").split(", ").filter(r => r && !r.endsWith("/HEAD")).map(ref => {
    const name = ref.replace(/^(HEAD -> |tag: )/, "");
    return { name, kind: ref.startsWith("tag: ") ? "tag" : remoteBranches.includes(name) ? "remote" : "local" };
  });
}

const colors = ["#bc9148", "#64ab87", "#829de5", "#c98bdb", "#4dadc9", "#da8375"];
const position = (lane: number) => 12 + lane * 14;
type Lane = { hash: string; color: string };

// Git 按拓扑顺序输出。每条线等待自己的父提交，遇到合并就分叉，共同祖先只保留一条线。
export function graphRows(rows: Pick<GitLogEntry, "hash" | "parents">[], head: string | null) {
  const visible = new Set(rows.map(row => row.hash));
  const ancestors = new Set(head ? [head] : []);
  let lanes: Lane[] = [];
  let color = 0;
  const lane = (hash: string) => ({ hash, color: colors[color++ % colors.length] });
  return rows.map(({ hash, parents }) => {
    const current = ancestors.has(hash);
    if (current) for (const parent of parents) ancestors.add(parent);
    const before = lanes;
    const index = before.findIndex(l => l.hash === hash);
    const node = before[index] ?? lane(hash);
    const col = index < 0 ? before.length : index;
    const x = position(col);
    const edges: { path: string; color: string }[] = [];
    lanes = before.filter(l => l !== node);
    let insert = col;
    const targets = parents.filter(p => visible.has(p)).map((parent, i) => {
      const existing = lanes.find(l => l.hash === parent);
      if (existing) return existing;
      const next = i === 0 ? { hash: parent, color: node.color } : lane(parent);
      lanes.splice(insert++, 0, next);
      return next;
    });
    function connect(start: number, to: Lane) {
      const end = position(lanes.indexOf(to));
      const path = start === end ? "V26" : "C" + start + " 21 " + end + " 19 " + end + " 26";
      edges.push({ path: "M" + start + " 13" + path, color: to.color });
    }
    before.forEach((line, i) => {
      edges.push({ path: "M" + position(i) + " 0V13", color: line.color });
      if (line !== node) connect(position(i), line);
    });
    for (const next of targets) connect(x, next);
    const width = position(Math.max(col + 1, before.length, lanes.length)) - 2;
    return { x, width, color: node.color, edges, current };
  });
}

export function logDate(date: string, now = new Date()) {
  const time = new Date(date);
  if (Number.isNaN(time.valueOf())) return date;
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  const day = time.toDateString();
  const pad = (n: number) => String(n).padStart(2, "0");
  const title = day === now.toDateString() ? "今天" : day === yesterday.toDateString() ? "昨天"
    : (time.getFullYear() === now.getFullYear() ? "" : time.getFullYear() + "-") + pad(time.getMonth() + 1) + "-" + pad(time.getDate());
  return title + " " + pad(time.getHours()) + ":" + pad(time.getMinutes());
}
