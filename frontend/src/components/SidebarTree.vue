<script setup lang="ts">
import { computed, nextTick, shallowRef, useTemplateRef, watch } from "vue";
import {
  Check, ChevronDown, ChevronRight, ChevronsDownUp, ChevronsUpDown, FilePlus2,
  Folder, FolderClosed, FolderPlus, Search, X,
} from "lucide-vue-next";
import { useProjectTree, type ProjectRow } from "../composables/useProjectTree";
import { useWorkspaceState } from "../composables/useWorkspaceState";
import { useRowWindow } from "../composables/useRowWindow";
import { projectViews, useProjectFiles, type ProjectView } from "../composables/useProjectFiles";
import type { EntryLocation, SidebarSectionsState, StackSummary } from "../types/dockforge";
import { entryParent, type ContextMenuTarget } from "../utils/contextMenu";
import type { FileStatusLookup } from "../utils/git";
import ProjectFileIcon from "./ProjectFileIcon.vue";

const props = defineProps<{
  stacks: StackSummary[];
  selectedStack: string | null;
  activeFile: string;
  dirty: boolean;
  fileStatus: FileStatusLookup;
}>();
const sections = defineModel<SidebarSectionsState>("sections", { required: true });
const emit = defineEmits<{
  "select-stack": [name: string, file?: string];
  "new-entry": [location: EntryLocation];
  "context-menu": [payload: { x: number; y: number; target: ContextMenuTarget }];
}>();
const {
  folders, rows, current, selected, select, toggle, reveal, refresh: refreshTree, expanding, expandAll, collapseAll, restoreFolders,
} = useProjectTree(() => props.stacks);
const { view, flat, files, loading, errors, refreshFiles } = useProjectFiles(() => props.stacks);
const workspace = useWorkspaceState();
let openingProject = workspace.editor.project;
let restored = false;
watch(() => props.stacks.length, async count => {
  if (!count || restored) return;
  restored = true;
  if (!flat.value && sections.value.stacks && workspace.folders.length) {
    await restoreFolders(workspace.folders);
    await revealSelected();
  }
}, { immediate: true });
watch(() => expanding.value ? null : [...folders.keys()], keys => { if (keys) workspace.folders = keys; });
const viewMenu = shallowRef(false);
function chooseView(value: ProjectView) {
  viewMenu.value = false;
  sections.value.stacks = true;
  view.value = value;
  query.value = "";
}
function refresh() {
  return flat.value ? refreshFiles() : refreshTree();
}
const tree = useTemplateRef<HTMLDivElement>("tree");
const search = useTemplateRef<HTMLInputElement>("search");
const searching = shallowRef(false);
const query = shallowRef("");
const activeKey = computed(() => props.selectedStack + "/" + props.activeFile);
const fileKeys = computed(() => files.value.map(row => row.key.toLowerCase()));
const treeKeys = computed(() => rows.value.map(row => row.key.toLowerCase()));
const visible = computed<ProjectRow[]>(() => {
  const q = query.value.trim().toLowerCase();
  if (flat.value) return q ? files.value.filter((_, i) => fileKeys.value[i].includes(q)) : files.value;
  if (!q) return rows.value;
  const keys = new Set<string>();
  for (const [i, row] of rows.value.entries()) {
    if (!treeKeys.value[i].includes(q) && (row.entry ||
        ![row.stack.path, row.stack.workingDir, ...row.stack.composeFiles].some(p => p?.toLowerCase().includes(q)))) continue;
    keys.add(row.key);
    for (let i = row.key.indexOf("/", row.stack.name.length + 1); i >= 0; i = row.key.indexOf("/", i + 1)) {
      keys.add(row.key.slice(0, i));
    }
    keys.add(row.stack.name + "/");
  }
  return rows.value.filter(row => keys.has(row.key));
});
const rowHeight = computed(() => !flat.value && [...folders.values()].some(folder => folder.error) ? 0 : 25);
const { range, reveal: revealRow } = useRowWindow(tree, () => visible.value.length, () => rowHeight.value);
const displayed = computed(() => visible.value.slice(range.value.start, range.value.end));

async function toggleSearch() {
  searching.value = !searching.value;
  query.value = "";
  if (searching.value) {
    await nextTick();
    search.value?.focus();
  }
}

async function locate(stackName: string, path: string, directory = false) {
  sections.value.stacks = true;
  if (flat.value) selected.value = stackName + "/" + path;
  else await reveal(stackName, path, directory);
  await revealSelected();
}

async function revealSelected() {
  await nextTick();
  revealRow(visible.value.findIndex(row => row.key === selected.value));
  await nextTick();
  tree.value?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest", inline: "start" });
}
watch(loading, pending => { if (!pending && flat.value) void revealSelected(); });

watch([() => props.selectedStack, () => props.activeFile, view], ([stack, file], old) => {
  if (flat.value && folders.size) collapseAll();
  // 恢复文件只定位已展开的行，保留用户手动折叠的父目录。
  if (stack && openingProject) {
    const restoring = props.stacks.some(item => item.name === stack && item.path === openingProject);
    if (file || !restoring) openingProject = "";
    if (restoring) {
      selected.value = stack + "/" + file;
      void revealSelected();
      return;
    }
  }
  if (stack && (sections.value.stacks || old[0])) void locate(stack, file);
}, { immediate: true });

function activate(row: ProjectRow) {
  if (row.expanded !== undefined) return select(row);
  if (row.key === activeKey.value) select(row);
  emit("select-stack", row.stack.name, row.path);
}

function targetFor(row: ProjectRow): ContextMenuTarget {
  const { stack, path, entry } = row;
  if (!entry) return { kind: "stack", stack };
  if (entry.isDirectory) return { kind: "stack_dir", stack, folder: path };
  return {
    kind: "stack_file", stackName: stack.name, stackPath: stack.path,
    fileName: path, dirty: row.key === activeKey.value && props.dirty,
  };
}

const parent = computed(() => {
  const row = flat.value ? files.value.find(r => r.key === selected.value) : current.value;
  if (row) return entryParent(targetFor(row));
  if (props.selectedStack) return { stackName: props.selectedStack, folder: "" };
});

function create(isDirectory: boolean) {
  if (parent.value) emit("new-entry", { ...parent.value, isDirectory });
}

function openMenu(event: MouseEvent, row?: ProjectRow) {
  if (row) select(row);
  const target: ContextMenuTarget = row ? targetFor(row) : { kind: "stack_root", parent: parent.value };
  emit("context-menu", { x: event.clientX, y: event.clientY, target });
}

function toggleFolder(row: ProjectRow) {
  if (row.expanded === undefined) return;
  sections.value.stacks = true;
  void toggle(row);
}

defineExpose({ refresh, locate, collapseAll });
</script>

<template>
  <aside class="sidebar" aria-label="项目" @contextmenu.prevent="openMenu($event)">
    <div class="sidebar-head">
      <template v-if="searching">
        <input ref="search" v-model="query" type="text" :placeholder="flat ? '筛选文件名或路径' : '筛选项目和已展开的文件'" @keydown.esc="toggleSearch" />
        <button class="btn-ghost btn-icon" title="关闭筛选" @click="toggleSearch"><X :size="14" /></button>
      </template>
      <template v-else>
        <div class="view-picker" @focusout="!($event.currentTarget as HTMLElement).contains($event.relatedTarget as Node | null) && (viewMenu = false)" @keydown.esc="viewMenu = false">
          <button class="title btn-ghost" title="切换项目视图" aria-haspopup="menu" :aria-expanded="viewMenu"
            @click="viewMenu = !viewMenu"><span>{{ projectViews[view] }}</span><ChevronDown :size="12" /></button>
          <div v-if="viewMenu" class="views" role="menu" aria-label="项目视图" @mousedown.prevent>
            <button v-for="(label, key) in projectViews" :key="key" role="menuitemradio" :aria-checked="view === key"
              @click="chooseView(key)"><Check :style="{ visibility: view === key ? 'visible' : 'hidden' }" :size="14" />{{ label }}</button>
            <div class="context-menu-sep" />
            <button role="menuitem" @click="viewMenu = false; openMenu($event)">项目操作…</button>
          </div>
        </div>
        <button class="btn-ghost btn-icon" title="新建文件" :disabled="!parent" @click="create(false)"><FilePlus2 :size="15" /></button>
        <button class="btn-ghost btn-icon" title="新建文件夹" :disabled="!parent" @click="create(true)"><FolderPlus :size="15" /></button>
        <button class="btn-ghost btn-icon" title="筛选项目" @click="toggleSearch"><Search :size="15" /></button>
        <template v-if="!flat">
          <button class="btn-ghost btn-icon" title="全部展开" :disabled="expanding || !stacks.length"
            @click="sections.stacks = true; expandAll()"><ChevronsUpDown :size="15" /></button>
          <button class="btn-ghost btn-icon" title="全部折叠" :disabled="!folders.size && !expanding"
            @click="sections.stacks = false; collapseAll()"><ChevronsDownUp :size="15" /></button>
        </template>
      </template>
    </div>
    <div ref="tree" role="tree" aria-label="项目文件" class="project-scroll">
      <div class="project-list" :class="{ flat }"
        :style="{ paddingTop: range.before + 'px', paddingBottom: range.after + 'px' }">
        <template v-for="(row, i) in displayed" :key="row.key">
          <button class="project-node" role="treeitem" :aria-level="row.depth + 1"
            :aria-posinset="flat ? range.start + i + 1 : undefined" :aria-setsize="flat ? visible.length : undefined"
            :aria-expanded="row.expanded" :aria-selected="row.key === selected"
            :title="row.entry ? row.key : row.stack.path + (row.stack.workingDir ? '\n运行目录　' + row.stack.workingDir : '')"
            :style="{ paddingLeft: 4 + 19 * row.depth + 'px' }"
            @click="activate(row)" @dblclick="toggleFolder(row)"
            @keydown.right.prevent="row.expanded === false && toggleFolder(row)"
            @keydown.left.prevent="row.expanded && toggleFolder(row)"
            @contextmenu.stop.prevent="openMenu($event, row)">
            <span v-if="row.expanded !== undefined" class="caret" :title="row.expanded ? '折叠' : '展开'"
              @click.stop="$event.detail < 2 && toggleFolder(row)" @dblclick.stop>
              <component :is="row.expanded ? ChevronDown : ChevronRight" :size="13" />
            </span>
            <template v-if="!row.entry">
              <span class="project-icon"><FolderClosed :size="16" /></span>
              <strong>{{ row.stack.name }}</strong><span class="root-path">{{ row.stack.workingDir || row.stack.path }}</span>
            </template>
            <template v-else>
              <Folder v-if="row.entry.isDirectory" class="folder" :size="15" />
              <span v-else class="file-icon" aria-hidden="true">
                <ProjectFileIcon :name="row.entry.name" />
              </span>
              <span :data-git-status="fileStatus(row.key, dirty && row.key === activeKey)">{{ row.entry.name }}</span>
              <span v-if="flat" class="file-origin">{{ row.key.slice(0, row.key.lastIndexOf('/')) }}</span>
            </template>
          </button>
          <span v-if="folders.get(row.key)?.error" class="error">{{ folders.get(row.key)?.error }}</span>
        </template>
      </div>
      <div v-if="flat && errors.length" class="error" :title="errors.join('\n')">{{ errors.length }} 个目录无法读取</div>
      <span v-if="!visible.length" class="hint">{{ loading ? '正在读取文件…' : query ? '未找到匹配项' : flat ? '暂无文件' : '暂无项目' }}</span>
    </div>
  </aside>
</template>

<style scoped>
.sidebar-head { justify-content: flex-start; gap: 0; padding: 0 5px; }
.sidebar-head input { flex: 1; min-width: 0; height: 26px; }
.view-picker { position: relative; min-width: 0; margin-right: auto; }
.title { max-width: 100%; padding: 3px 6px; color: #e0e1e5; }
.title span { white-space: nowrap; text-overflow: ellipsis; overflow: hidden; }
.views { position: absolute; top: calc(100% + 4px); z-index: 5; width: 164px; background: var(--bg-panel); border: 1px solid var(--border); padding: 5px; border-radius: 8px; box-shadow: 0 8px 20px #0005; }
.views button { width: 100%; border: 0; height: 27px; border-radius: 4px; justify-content: flex-start; gap: 8px; background: transparent; }
.views button[aria-checked=true] { background: var(--bg-active); color: white; }
.views button:hover { background: var(--bg-hover); }
.views button:last-child { padding-left: 30px; }
.project-list.flat { width: 100%; }
.flat .project-node .file-icon + span { flex-shrink: 0; max-width: 65%; overflow: hidden; text-overflow: ellipsis; }
.file-origin, .root-path { min-width: 0; color: var(--text-muted); font-size: 12px; margin-left: 1px; text-align: left; overflow: hidden; text-overflow: ellipsis; }
.project-node:has(.file-origin) .file-icon { margin-left: 1px; }
.btn-icon { flex-shrink: 0; }
.project-scroll { flex: 1; overflow: auto; overflow-anchor: none; padding: 6px 8px 10px; }
.project-list { width: max-content; min-width: 100%; }
.project-node { display: flex; justify-content: flex-start; width: 100%; height: 25px; padding: 0 6px; gap: 5px; border: 0; border-radius: 4px; background: transparent; color: #dfe1e5; }
.project-node:hover { background: var(--bg-hover); }
.project-node[aria-selected=true] { background: var(--bg-active); color: #fff; }
.project-node:focus-visible { outline: 1px solid var(--accent); outline-offset: -1px; }
.caret { display: inline-flex; align-items: center; height: 100%; padding: 0 3px; margin: 0 -3px; }
.caret, .folder, .project-icon { color: #b6b9c1; }
.folder { fill: #45474c; }
.project-icon { position: relative; display: inline-flex; }
.project-icon::after { content: ""; position: absolute; bottom: 0; right: -1px; width: 6px; height: 5px; background: var(--bg-root); border: 1px solid #6697f5; border-radius: 2px; }
.file-icon { display: inline-flex; width: 16px; margin-left: 18px; color: #8ea6c0; }
.root-path { flex: 1 1 0; width: 0; }
.hint, .error { font-size: 12px; padding: 4px 8px; color: var(--text-muted); }
.error { color: var(--danger); }
</style>
