<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, shallowRef, useTemplateRef, watch, type Component } from "vue";
import {
  ArrowDownToLine, ChevronRight, Clipboard, Copy, Download, FilePlus2, FileText, Folder, FolderOpen, FolderPlus,
  FileMinus2, GitBranch, GitCommitHorizontal, GitMerge, GitPullRequestArrow, History, Play, Redo2, RefreshCw, RotateCcw, Save,
  Pencil, Scissors, Search, Square, SquareTerminal, Trash2, Undo2, Upload,
} from "lucide-vue-next";
import { clampMenuPosition, type ContextMenuItem } from "../utils/contextMenu";

const props = defineProps<{ open: boolean; x: number; y: number; items: ContextMenuItem[] }>();
const emit = defineEmits<{ select: [id: string]; close: [] }>();
const host = useTemplateRef<HTMLDivElement>("host");
const submenu = shallowRef<ContextMenuItem>();
const panes = computed(() => submenu.value?.children ? [props.items, submenu.value.children] : [props.items]);
const icons: Record<string, Component> = {
  new_file: FileText, new_folder: Folder, new_compose: FilePlus2, new_dockerfile: FilePlus2,
  open_folder: FolderOpen, open_library: FolderOpen, open: FileText, import: FolderPlus,
  dirs: Folder, open_working: FolderOpen, working_dir: Folder, reset_dir: RotateCcw,
  git: GitBranch, commit: GitCommitHorizontal, history: History, copy: Copy, copy_path: Copy,
  cut: Scissors, paste: Clipboard, save: Save, undo: Undo2, redo: Redo2, find: Search,
  up: Play, start: Play, restart: RotateCcw, stop: Square, delete: Trash2, remove: Trash2,
  pull: Download, upload_files: Upload, refresh: RefreshCw,
  reset: RotateCcw, track: FilePlus2, untrack: FileMinus2,
  branch: GitBranch, checkout: GitBranch, merge: GitMerge, squash: GitMerge, rebase: GitPullRequestArrow,
  down: ArrowDownToLine, source: Pencil, terminal: SquareTerminal, file: FileText,
};

function place(menu: HTMLElement, x: number, y: number, parent?: DOMRect) {
  if (parent && x + menu.offsetWidth > window.innerWidth - 8) x = parent.left - menu.offsetWidth + 2;
  const pos = clampMenuPosition(x, y, menu.offsetWidth, menu.offsetHeight, window.innerWidth, window.innerHeight);
  menu.style.left = pos.left + "px";
  menu.style.top = pos.top + "px";
}

// 轮询会替换菜单数据，保留正在浏览的子菜单和键盘焦点。
watch(() => props.items, items => {
  const id = submenu.value?.id;
  if (id) submenu.value = items.find(item => item.id === id && !item.disabled && item.children?.length);
});

watch(() => [props.open, props.x, props.y], async () => {
  submenu.value = undefined;
  if (!props.open) return;
  await nextTick();
  const menu = host.value?.querySelector<HTMLElement>(".context-menu");
  if (menu) {
    place(menu, props.x, props.y);
    menu.focus({ preventScroll: true });
  }
}, { immediate: true });

async function expand(item: ContextMenuItem, anchor: HTMLElement, focus = false) {
  submenu.value = !item.disabled && item.children?.length ? item : undefined;
  if (!submenu.value) return;
  await nextTick();
  const menu = host.value?.querySelector<HTMLElement>(".sub-menu");
  if (!menu || submenu.value?.id !== item.id || !anchor.isConnected) return;
  const parent = anchor.parentElement!.getBoundingClientRect();
  place(menu, parent.right - 2, anchor.getBoundingClientRect().top - 6, parent);
  if (focus) menu.querySelector<HTMLElement>("button:enabled")?.focus({ preventScroll: true });
}

function choose(item: ContextMenuItem, event: MouseEvent) {
  if (item.children) return expand(item, event.currentTarget as HTMLElement, true);
  emit("select", item.id);
  emit("close");
}

function onKey(event: KeyboardEvent) {
  if (event.defaultPrevented || event.isComposing) return;
  const menu = event.currentTarget as HTMLElement;
  const buttons = [...menu.querySelectorAll<HTMLButtonElement>("button:enabled")];
  const current = buttons.indexOf(document.activeElement as HTMLButtonElement);
  const shortcut = [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", event.key.toUpperCase()]
    .filter(Boolean).join("+");
  const match = !event.metaKey && buttons.find(button => button.dataset.shortcut === shortcut);
  if (match) {
    if (!event.repeat) match.click();
  } else if (event.key === "Escape" || (event.key === "ArrowLeft" && submenu.value)) {
    if (!submenu.value) return emit("close");
    host.value?.querySelector<HTMLButtonElement>('[aria-expanded="true"]')?.focus();
    submenu.value = undefined;
  } else if (event.key === "ArrowRight" && buttons[current]?.hasAttribute("aria-haspopup")) {
    buttons[current].click();
  } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    const next = event.key === "ArrowDown" ? current + 1 : current < 0 ? -1 : current - 1;
    if (!menu.classList.contains("sub-menu")) submenu.value = undefined;
    buttons[(next + buttons.length) % buttons.length]?.focus();
  } else return;
  event.preventDefault();
}

function closeOutside(event: Event) {
  if (props.open && (!(event.target instanceof Node) || !host.value?.contains(event.target))) emit("close");
}
onMounted(() => {
  window.addEventListener("mousedown", closeOutside, true);
  window.addEventListener("resize", closeOutside);
  window.addEventListener("scroll", closeOutside, true);
});
onBeforeUnmount(() => {
  window.removeEventListener("mousedown", closeOutside, true);
  window.removeEventListener("resize", closeOutside);
  window.removeEventListener("scroll", closeOutside, true);
});
</script>

<template>
  <Teleport to="body">
    <div v-if="open" ref="host" @contextmenu.prevent>
      <div v-for="(pane, level) in panes" :key="level" class="context-menu" :class="{ 'sub-menu': level }"
        role="menu" tabindex="-1" @keydown="onKey" @scroll="!level && (submenu = undefined)">
        <template v-for="item in pane" :key="item.id">
          <div v-if="item.separator" class="context-menu-sep" role="separator" />
          <button v-else class="context-menu-item" :class="{ danger: item.danger }" :disabled="item.disabled"
            :data-action="item.id" :data-shortcut="item.shortcut"
            :aria-haspopup="item.children ? 'menu' : undefined" :aria-expanded="item.children ? submenu === item : undefined"
            role="menuitem" @mouseenter="!level && expand(item, $event.currentTarget as HTMLElement)"
            @click="choose(item, $event)">
            <span class="menu-icon"><component :is="icons[item.id.split(':')[1]]" :size="14" /></span>
            <span class="menu-label">{{ item.label }}</span>
            <span v-if="item.shortcut" class="shortcut">{{ item.shortcut }}</span>
            <ChevronRight v-if="item.children" :size="13" />
          </button>
        </template>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.context-menu { position: fixed; z-index: 100; min-width: 234px; max-width: min(460px, 92vw); max-height: calc(100vh - 16px); overflow: auto; padding: 6px; background: var(--bg-panel); border: 1px solid var(--border); border-radius: 8px; box-shadow: 0 8px 22px #0005; outline: none; }
.sub-menu { min-width: 190px; }
.context-menu-item { display: flex; padding: 0 8px; gap: 7px; height: 26px; border-radius: 4px; font-size: 13px; }
.context-menu-item:not(.danger):enabled { color: #dfe1e5; }
.context-menu-item[data-action="compose:up"]:enabled .menu-icon { color: #79c47f; }
.context-menu-item:is([data-action="compose:stop"], [data-action="compose:down"]):enabled .menu-icon { color: #e56a6e; }
.context-menu-item[data-action="compose:stop"]:enabled .menu-icon svg { fill: #e56a6e44; }
.context-menu-item[aria-expanded=true], .context-menu-item:focus-visible { background: var(--bg-active); outline: none; }
.context-menu-sep { margin: 5px 4px; }
.menu-label { flex: 1; text-align: left; overflow: hidden; text-overflow: ellipsis; }
.menu-icon { width: 14px; display: inline-flex; opacity: 0.85; }
.shortcut { color: var(--text-muted); padding-left: 16px; }
</style>
