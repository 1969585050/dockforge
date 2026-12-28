<script setup lang="ts">
import { shallowRef, watch } from "vue";
import { X } from "lucide-vue-next";
import { api } from "../api/tauri";
import type { GitOverview, GitRange } from "../types/dockforge";

const props = defineProps<{ path: string; range?: GitRange; refresh?: GitOverview | null }>();
defineEmits<{ close: [] }>();
const lines = shallowRef<string[]>([]);

watch([() => props.path, () => props.range, () => props.refresh], async ([path, range], _, onCleanup) => {
  let stale = false;
  onCleanup(() => { stale = true; });
  lines.value = ["加载差异…"];
  try {
    const text = await api.gitDiff(path, range);
    if (!stale) lines.value = (text || "与 HEAD 相同").split("\n");
  } catch (err) {
    if (!stale) lines.value = [String(err)];
  }
}, { immediate: true });
</script>

<template>
  <section class="main-pane">
    <div class="file-tabs">
      <span class="path" :title="path">{{ path }} · {{ range ? "提交差异" : "工作区差异" }}</span>
      <button class="btn-ghost btn-icon" title="关闭差异" @click="$emit('close')"><X :size="14" /></button>
    </div>
    <div :key="path" class="diff">
      <div v-for="(line, index) in lines" :key="index"
        :class="{ add: line.startsWith('+'), remove: line.startsWith('-'), hunk: line.startsWith('@@') }">{{ line }}</div>
    </div>
  </section>
</template>

<style scoped>
.path { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.diff { overflow: auto; font: 12.5px/22px var(--font-mono); white-space: pre; padding-block: 8px; }
.diff > div { min-width: 100%; width: max-content; min-height: 22px; padding: 0 12px; }
.add { background: var(--success-bg); color: #94ca9a; }
.remove { background: var(--danger-bg); color: #f4a2a5; }
.hunk { color: #7aa5fa; }
</style>
