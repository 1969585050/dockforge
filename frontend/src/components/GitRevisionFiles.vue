<script setup lang="ts">
import { computed, ref, shallowRef, watch } from "vue";
import { ChevronDown, ChevronRight, ChevronsDownUp, ChevronsUpDown, Eye, Folder, FolderGit2, RefreshCw } from "lucide-vue-next";
import { api } from "../api/tauri";
import type { GitChange, GitRange } from "../types/dockforge";
import { fileTree } from "../utils/git";
import GitDiff from "./GitDiff.vue";
import GitFile from "./GitFile.vue";

const props = defineProps<{ range?: GitRange; name: string; url?: string; log?: boolean; busy?: boolean }>();
const emit = defineEmits<{ refresh: []; blocked: [value: boolean] }>();
const readingFiles = shallowRef(false);
const changes = shallowRef<GitChange[]>([]);
const file = shallowRef<GitChange>();
const showDiff = shallowRef(false);
const collapsed = ref(new Set<string>());
const error = shallowRef("");
const rows = computed(() => fileTree(changes.value, props.name));
const visible = computed(() => {
  let hidden = Infinity;
  return rows.value.filter((row) => {
    if (row.depth > hidden) return false;
    hidden = collapsed.value.has(row.path) ? row.depth : Infinity;
    return true;
  });
});

watch(() => props.range, async (revision, _, onCleanup) => {
  let stale = false;
  onCleanup(() => { stale = true; });
  changes.value = [];
  file.value = undefined;
  collapsed.value.clear();
  showDiff.value = false;
  readingFiles.value = !!revision;
  error.value = "";
  emit("blocked", !!revision);
  if (!revision) return;
  try {
    const files = await api.gitPushFiles(revision);
    if (!stale) changes.value = files;
  } catch (err) {
    if (!stale) error.value = String(err);
  } finally {
    if (!stale) {
      readingFiles.value = false;
      emit("blocked", !!error.value);
    }
  }
}, { immediate: true });

function toggleFolder(path: string) {
  if (!collapsed.value.delete(path)) collapsed.value.add(path);
}
</script>

<template>
  <div class="files">
    <div class="actions">
      <button v-if="!log" class="btn-ghost btn-icon" title="刷新推送预览" :disabled="readingFiles || busy" @click="emit('refresh')"><RefreshCw :size="15" /></button>
      <button class="btn-ghost btn-icon" title="查看差异" :disabled="!file || file.sensitive"
        :aria-pressed="showDiff" @click="showDiff = !showDiff"><Eye :size="16" /></button>
      <button class="btn-ghost btn-icon expand" title="全部展开" :disabled="showDiff" @click="collapsed.clear()"><ChevronsUpDown :size="15" /></button>
      <button class="btn-ghost btn-icon" title="全部折叠" :disabled="showDiff"
        @click="collapsed = new Set(rows.filter(row => !row.file).map(row => row.path))"><ChevronsDownUp :size="15" /></button>
    </div>
    <GitDiff v-if="showDiff && file" :path="file.path" :range="range" @close="showDiff = false" />
    <div v-else class="tree">
      <p v-if="readingFiles">正在读取变更…</p>
      <p v-else-if="error" class="error" role="alert">{{ error }}</p>
      <p v-else-if="!range && log" class="hint">选择要查看更改的提交</p>
      <p v-else-if="!rows.length && range">没有文件变更</p>
      <button v-for="row in visible" :key="row.path" class="line"
        :style="{ paddingLeft: (10 + 18 * row.depth + (row.file ? 18 : 0)) + 'px' }"
        :class="{ active: file?.path === row.path }" :title="row.path || url"
        :aria-expanded="row.file ? undefined : !collapsed.has(row.path)"
        @click="row.file ? file = row.file : toggleFolder(row.path)"
        @dblclick="row.file && !row.file.sensitive && (showDiff = true)"
        @keydown.enter.prevent="row.file ? (file = row.file, showDiff = !row.file.sensitive) : toggleFolder(row.path)">
        <GitFile v-if="row.file" :file="row.file" />
        <template v-else>
          <component :is="collapsed.has(row.path) ? ChevronRight : ChevronDown" :size="13" />
          <component :is="row.depth ? Folder : FolderGit2" :size="15" />
          {{ row.name }} <span class="count">{{ row.count }} 个文件</span>
        </template>
      </button>
    </div>
  </div>
</template>

<style scoped>
.files { min-width: 0; min-height: 0; display: flex; flex-direction: column; }
.actions { display: flex; align-items: center; height: 36px; flex: none; border-bottom: 1px solid var(--bg-panel); gap: 4px; padding: 4px 6px; }
.actions .expand { margin-left: auto; }
.actions [aria-pressed=true], .line.active, .line.active:hover { background: var(--bg-active); }
.tree { flex: 1; overflow: auto; padding: 5px 0; }
.line { min-width: 100%; width: max-content; display: flex; min-height: 24px; border: 0; border-radius: 0; padding: 0 6px; background: transparent; justify-content: flex-start; gap: 5px; }
.line:hover { background: var(--bg-hover); }
.count, p { color: var(--text-muted); }
p { margin: 12px; }
.hint { display: grid; place-items: center; height: 100%; margin: 0; }
.error { color: #f4a2a5; overflow-wrap: anywhere; white-space: pre-wrap; }
</style>
