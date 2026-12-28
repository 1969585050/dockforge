<script setup lang="ts">
import { computed, shallowRef, triggerRef, useTemplateRef, watch } from "vue";
import { X } from "lucide-vue-next";
import { api } from "../api/tauri";
import { useRowWindow } from "../composables/useRowWindow";
import type { GitOverview, GitRange } from "../types/dockforge";

const props = defineProps<{ path: string; range?: GitRange; refresh?: GitOverview | null }>();
defineEmits<{ close: [] }>();
const lines = shallowRef<string[]>([]);
const diff = useTemplateRef<HTMLElement>("diff");
const { range: windowRows } = useRowWindow(diff, () => lines.value.length, () => 22);
const visibleLines = computed(() => lines.value.slice(windowRows.value.start, windowRows.value.end));

watch([() => props.path, () => props.range, () => props.refresh], async ([path, range], _, onCleanup) => {
  const controller = new AbortController();
  const { signal } = controller;
  onCleanup(() => controller.abort());
  lines.value = ["加载差异…"];
  const rows: string[] = [];
  try {
    await api.gitDiffStream(path, range, signal, chunk => {
      // 后端按整行分块。保留末尾的空行，与完整文本 split 的结果一致。
      if (rows.length && rows.at(-1) === "") rows.pop();
      for (const line of chunk.split("\n")) rows.push(line);
      if (lines.value === rows) triggerRef(lines);
      else lines.value = rows;
    });
    if (!signal.aborted && !rows.length) lines.value = ["与 HEAD 相同"];
  } catch (err) {
    if (!signal.aborted) lines.value = [String(err)];
  }
}, { immediate: true });
</script>

<template>
  <section class="main-pane">
    <div class="file-tabs">
      <span class="path" :title="path">{{ path }} · {{ range ? "提交差异" : "工作区差异" }}</span>
      <button class="btn-ghost btn-icon" title="关闭差异" @click="$emit('close')"><X :size="14" /></button>
    </div>
    <div ref="diff" :key="path" class="diff">
      <div v-if="windowRows.before" aria-hidden="true" :style="{ height: windowRows.before + 'px' }" />
      <div v-for="(line, index) in visibleLines" :key="windowRows.start + index"
        :data-row-index="windowRows.start + index"
        :class="{ add: line.startsWith('+'), remove: line.startsWith('-'), hunk: line.startsWith('@@') }">{{ line }}</div>
      <div v-if="windowRows.after" aria-hidden="true" :style="{ height: windowRows.after + 'px' }" />
    </div>
  </section>
</template>

<style scoped>
.path { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.diff { overflow: auto; overflow-anchor: none; font: 12.5px/22px var(--font-mono); white-space: pre; padding-block: 8px; }
.diff > div { min-width: 100%; width: max-content; min-height: 22px; padding: 0 12px; }
.add { background: var(--success-bg); color: #94ca9a; }
.remove { background: var(--danger-bg); color: #f4a2a5; }
.hunk { color: #7aa5fa; }
</style>
