import { computed, onScopeDispose, shallowReactive, shallowRef } from "vue";
import { api } from "../api/tauri";
import type { StackFileEntry, StackSummary } from "../types/dockforge";

export interface ProjectRow {
  stack: StackSummary;
  key: string;
  path: string;
  depth: number;
  entry?: StackFileEntry;
  expanded?: boolean;
}

interface Listing {
  stack: string;
  path: string;
  entries?: StackFileEntry[];
  error?: string;
}

export function useProjectTree(stacks: () => StackSummary[]) {
  const folders = shallowReactive(new Map<string, Listing>());
  const selected = shallowRef("");
  const rows = computed(() => {
    const visible: ProjectRow[] = [];
    function visit(stack: StackSummary, path = "", depth = 0, entry?: StackFileEntry) {
      const key = stack.name + "/" + path;
      const listing = folders.get(key);
      const expanded = !entry || entry.isDirectory ? Boolean(listing) : undefined;
      visible.push({ stack, key, path, depth, entry, expanded });
      for (const child of listing?.entries ?? []) {
        visit(stack, path ? path + "/" + child.name : child.name, depth + 1, child);
      }
    }
    for (const stack of stacks()) visit(stack);
    return visible;
  });
  const current = computed(() => rows.value.find(row => row.key === selected.value));

  async function load(stack: string, path: string) {
    const key = stack + "/" + path;
    const pending: Listing = { stack, path, entries: folders.get(key)?.entries };
    folders.set(key, pending);
    try {
      const entries = await api.listStackEntries(stack, path);
      if (folders.get(key) === pending) folders.set(key, { stack, path, entries });
    } catch (err) {
      if (folders.get(key) === pending) folders.set(key, { stack, path, error: String(err) });
    }
  }

  const expanding = shallowRef(false);
  let generation = 0;
  function cancelExpansion() {
    generation++;
    expanding.value = false;
  }
  onScopeDispose(cancelExpansion, true);

  function select(row: ProjectRow) {
    selected.value = row.key;
  }

  function toggle(row: ProjectRow) {
    if (row.expanded === undefined) return;
    select(row);
    if (!row.expanded) return load(row.stack.name, row.path);
    for (const key of folders.keys()) {
      if (key === row.key || key.startsWith(row.path ? row.key + "/" : row.key)) folders.delete(key);
    }
  }

  async function reveal(stack: string, path: string, directory = false) {
    selected.value = stack + "/" + path;
    const parts = path.split("/");
    if (!directory) parts.pop();
    const ancestors = new Set([""]);
    let parent = "";
    for (const part of parts) {
      if (!part) continue;
      parent = parent ? parent + "/" + part : part;
      ancestors.add(parent);
    }
    await Promise.all([...ancestors].map(folder => {
      if (!folders.has(stack + "/" + folder)) return load(stack, folder);
    }));
  }

  function collapseAll() {
    cancelExpansion();
    const stack = current.value?.stack;
    folders.clear();
    selected.value = stack ? stack.name + "/" : "";
  }

  async function readBatches<T>(queue: T[], read: (item: T) => Promise<void>) {
    const id = generation;
    // 边读边加入下一级目录，全部折叠后不再启动余下的请求。
    for (let i = 0; i < queue.length && id === generation;) {
      const batch = queue.slice(i, i + 8);
      await Promise.all(batch.map(read));
      i += batch.length;
    }
  }

  async function expandFolders(only?: Set<string>) {
    if (expanding.value) return;
    expanding.value = true;
    const id = ++generation;
    const queue = stacks().map(stack => ({ stack: stack.name, path: "", parent: "" }));
    try {
      await readBatches(queue, async ({ stack, path, parent }) => {
        if (parent && !folders.has(parent)) return;
        const key = stack + "/" + path;
        if (only && !only.has(key)) return;
        if (!folders.get(key)?.entries) await load(stack, path);
        if (id !== generation) return;
        for (const entry of folders.get(key)?.entries ?? []) {
          if (entry.isDirectory) queue.push({ stack, path: path ? path + "/" + entry.name : entry.name, parent: key });
        }
      });
    } finally {
      if (id === generation) expanding.value = false;
    }
  }

  async function refresh() {
    const names = new Set(stacks().map(s => s.name));
    await readBatches([...folders], async ([key, listing]) => {
      if (folders.get(key) !== listing) return;
      if (names.has(listing.stack)) await load(listing.stack, listing.path);
      else folders.delete(key);
    });
  }

  return {
    folders, selected, current, rows, select, toggle, reveal, refresh, expanding, collapseAll,
    expandAll: () => expandFolders(),
    restoreFolders: (keys: string[]) => expandFolders(new Set(keys)),
  };
}
