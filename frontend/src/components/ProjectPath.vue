<script setup lang="ts">
import { computed, nextTick, shallowRef, useTemplateRef, watch } from "vue";
import { ChevronLeft, ChevronRight, Folder, Square } from "lucide-vue-next";
import { api } from "../api/tauri";
import type { StackFileEntry } from "../types/dockforge";
import type { FileStatusLookup } from "../utils/git";
import { pathSegments } from "../utils/projectPath";
import ProjectFileIcon from "./ProjectFileIcon.vue";

const props = defineProps<{
  resource?: string;
  project: string | null;
  path: string;
  meta: string;
  preview: string;
  fileStatus: FileStatusLookup;
}>();
const emit = defineEmits<{ open: [project: string, path: string] }>();
const segments = computed(() => pathSegments(props.project, props.path));
const trail = useTemplateRef<HTMLElement>("trail");
const popup = useTemplateRef<HTMLElement>("popup");
const anchor = shallowRef<HTMLButtonElement>();
const folder = shallowRef("");
const items = shallowRef<StackFileEntry[]>([]);
const hint = shallowRef("");
const left = shallowRef(0);
let request = 0;
const relative = (name: string) => folder.value ? folder.value + "/" + name : name;

function close(restoreFocus = false) {
  request++;
  if (restoreFocus) anchor.value?.focus();
  anchor.value = undefined;
}

watch([segments, () => props.preview, () => props.resource], () => {
  close();
  if (trail.value) trail.value.scrollLeft = trail.value.scrollWidth;
}, { flush: "post", immediate: true });

async function browse(path: string, button = anchor.value) {
  if (!button || !props.project) return;
  // 切换目录会移除旧列表，先把焦点交给菜单，避免父级误判为点击外部。
  popup.value?.focus({ preventScroll: true });
  const id = ++request;
  anchor.value = button;
  left.value = button.getBoundingClientRect().left;
  folder.value = path;
  items.value = [];
  hint.value = "正在加载…";
  await nextTick();
  if (request !== id) return;
  popup.value?.focus({ preventScroll: true });
  try {
    const entries = await api.listStackEntries(props.project, path);
    if (request !== id) return;
    items.value = entries;
    hint.value = entries.length ? "" : "空文件夹";
    await nextTick();
    if (request === id) {
      const menu = popup.value;
      const selected = menu?.querySelector<HTMLButtonElement>('[aria-current="true"]');
      (selected ?? menu?.querySelector<HTMLButtonElement>(".entry"))?.focus();
    }
  } catch (error) {
    if (request === id) hint.value = String(error);
  }
}

function toggle(event: MouseEvent, path: string) {
  const button = event.currentTarget as HTMLButtonElement;
  if (button === anchor.value) close();
  else void browse(path, button);
}

function select(entry: StackFileEntry) {
  const path = relative(entry.name);
  if (entry.isDirectory) return browse(path);
  close(true);
  if (props.project) emit("open", props.project, path);
}

function up() {
  if (folder.value) void browse(folder.value.split("/").slice(0, -1).join("/"));
  else close(true);
}

function move(delta: number) {
  const buttons = Array.from(popup.value?.querySelectorAll("button") ?? []);
  const current = buttons.findIndex(button => button === document.activeElement);
  buttons[(current + delta + buttons.length) % buttons.length]?.focus();
}

function blur(event: FocusEvent) {
  if (!(event.currentTarget as HTMLElement).contains(event.relatedTarget as Node | null)) close();
}
</script>

<template>
  <footer class="status-line" @focusout="blur" @keydown.esc.stop="close(true)">
    <span v-if="preview" class="preview">{{ preview }}</span>
    <template v-else-if="resource">Docker <ChevronRight :size="13" />{{ resource }}</template>
    <nav v-else ref="trail" aria-label="当前文件路径" class="trail" @wheel.prevent="trail && (trail.scrollLeft += $event.deltaY || $event.deltaX)">
      <template v-for="(part, index) in segments" :key="index">
        <ChevronRight v-if="index" :size="13" class="separator" />
        <button class="crumb" :title="segments.slice(0, index + 1).map(p => p.name).join('/')"
          aria-haspopup="menu" :aria-expanded="anchor?.dataset.position === String(index)"
          :data-position="index" @click="toggle($event, part.folder)" @keydown.up.prevent="browse(part.folder, $event.currentTarget as HTMLButtonElement)">
          <ProjectFileIcon v-if="part.file" :name="part.name" />
          <Square v-else-if="!index" :size="10" color="#6b9bff" />
          <span>{{ part.name }}</span>
        </button>
      </template>
    </nav>
    <span class="meta">{{ preview ? "Git 差异" : !resource && path ? meta : "" }}</span>
    <div v-if="anchor" ref="popup" role="menu" tabindex="-1" aria-label="目录内容" class="entries"
      :style="{ '--anchor-x': left + 'px' }" @keydown.up.prevent="move(-1)" @keydown.down.prevent="move(1)"
      @keydown.left.prevent="up" @mousedown.prevent>
      <button v-if="folder" role="menuitem" aria-label="上一级" title="上一级" @click="up">
        <ChevronLeft :size="15" /><span>{{ folder.split('/').at(-1) }}</span>
      </button>
      <button v-for="item in items" :key="item.name" class="entry" role="menuitem" :title="item.name"
        :aria-current="path === relative(item.name) || path.startsWith(relative(item.name) + '/')"
        @click="select(item)" @keydown.right.prevent="item.isDirectory && select(item)">
        <Folder v-if="item.isDirectory" :size="15" />
        <ProjectFileIcon v-else :name="item.name" />
        <span :data-git-status="fileStatus(project + '/' + relative(item.name))">{{ item.name }}</span>
        <ChevronRight v-if="item.isDirectory" :size="13" class="next" />
      </button>
      <div v-if="hint" class="hint">{{ hint }}</div>
    </div>
  </footer>
</template>

<style scoped>
.status-line, .trail { display: flex; align-items: center; gap: 3px; min-width: 0; }
.status-line { grid-area: 3 / 1 / 4 / -1; padding: 0 12px 3px 9px; color: var(--text); font-size: 12px; }
.trail { overflow-x: auto; scrollbar-width: none; }
.trail > *, .entries :deep(svg) { flex-shrink: 0; }
.status-line button { background: transparent; color: inherit; border: none; height: 22px; border-radius: 4px; padding: 0 5px; gap: 5px; }
.status-line button:hover, .crumb[aria-expanded=true] { background: var(--bg-hover); color: #fff; }
.status-line button:focus-visible { outline: 1px solid var(--accent); outline-offset: -1px; }
.crumb span, .entries span, .preview { white-space: nowrap; text-overflow: ellipsis; overflow: hidden; }
.crumb span { max-width: 36vw; }
.separator { color: var(--text-muted); }
.meta { flex-shrink: 0; margin-left: auto; padding-left: 12px; font-variant-numeric: tabular-nums; }
.entries { position: fixed; z-index: 10; left: var(--anchor-x); bottom: var(--status-height); width: max-content; max-width: 340px; min-width: 150px;
  max-height: min(420px, 68vh); overflow-y: auto; padding: 5px; background: var(--bg-panel); border-radius: 8px;
  border: 1px solid var(--border); box-shadow: 0 6px 24px #0006; outline: none; font-size: 13px; translate: min(0px, calc(100vw - 100% - var(--anchor-x) - 6px)) 0; }
.entries button { display: flex; width: 100%; justify-content: flex-start; height: 26px; padding-inline: 8px; }
.entries button:focus, .entries button:hover { background: var(--bg-active); color: #fff; }
.entries button:not(.entry) { color: var(--text-muted); border-bottom: 1px solid var(--border); }
.next { margin-left: auto; }
.hint { padding: 5px 10px; overflow-wrap: anywhere; color: var(--text-muted); }
</style>
