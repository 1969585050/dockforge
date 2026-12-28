import { computed, shallowReactive, shallowRef } from "vue";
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

  function toggle(row: ProjectRow) {
    if (!row.expanded) return reveal(row.stack.name, row.path, true);
    selected.value = row.key;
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
    for (const [key, listing] of folders) {
      if (listing.stack !== stack || !ancestors.has(listing.path)) folders.delete(key);
    }
    await Promise.all([...ancestors].map(folder => {
      if (!folders.has(stack + "/" + folder)) return load(stack, folder);
    }));
  }

  async function refresh() {
    const names = new Set(stacks().map(s => s.name));
    await Promise.all([...folders].map(([key, { stack, path }]) => {
      if (names.has(stack)) return load(stack, path);
      folders.delete(key);
    }));
  }

  return { folders, selected, current, rows, toggle, reveal, refresh };
}
