import { computed, onScopeDispose, shallowRef, watch } from "vue";
import { api } from "../api/tauri";
import type { StackSummary } from "../types/dockforge";
import { isComposeFile } from "../utils/editorSyntax";
import type { ProjectRow } from "./useProjectTree";

export const projectViews = { project: "项目", files: "项目文件", compose: "Compose 文件" } as const;
export type ProjectView = keyof typeof projectViews;
type FileRow = ProjectRow & { compose: boolean };
const preference = "dockforge.projectView";

export async function projectFiles(stacks: StackSummary[], cancelled: () => boolean) {
  const rows: FileRow[] = [];
  const errors: string[] = [];
  for (const stack of stacks) {
    const folders = [""];
    for (const folder of folders) {
      if (cancelled()) return { rows: [], errors: [] };
      try {
        for (const entry of await api.listStackEntries(stack.name, folder)) {
          const path = folder ? folder + "/" + entry.name : entry.name;
          if (entry.isDirectory) folders.push(path);
          else rows.push({
            entry, stack, path, key: stack.name + "/" + path, depth: 0,
            compose: isComposeFile(entry.name) || stack.composeFiles.includes(path),
          });
        }
      } catch (err) {
        errors.push([stack.name, folder].filter(Boolean).join("/") + " · " + String(err));
      }
    }
  }
  return { rows, errors };
}

export function useProjectFiles(stacks: () => StackSummary[]) {
  const stored = localStorage.getItem(preference);
  const view = shallowRef<ProjectView>(stored === "files" || stored === "compose" ? stored : "project");
  const flat = computed(() => view.value !== "project");
  const listing = shallowRef<Awaited<ReturnType<typeof projectFiles>>>({ rows: [], errors: [] });
  const loading = shallowRef(false);
  const files = computed(() => view.value === "compose" ? listing.value.rows.filter(r => r.compose) : listing.value.rows);
  let generation = 0;
  async function refreshFiles() {
    const id = ++generation;
    loading.value = flat.value;
    if (!flat.value) {
      listing.value = { rows: [], errors: [] };
      return;
    }
    const next = await projectFiles(stacks(), () => id !== generation);
    if (id === generation) {
      listing.value = next;
      loading.value = false;
    }
  }
  // Docker 轮询会重建项目数组，仅在项目增删、手动刷新或切换到文件视图时扫描。
  watch([flat, () => JSON.stringify(stacks().map(s => [s.name, s.path]))], refreshFiles, { immediate: true });
  watch(view, value => localStorage.setItem(preference, value));
  onScopeDispose(() => { generation++; });
  return { view, flat, files, loading, errors: computed(() => listing.value.errors), refreshFiles };
}
