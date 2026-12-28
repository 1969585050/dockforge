<script setup lang="ts">
import { computed, nextTick, shallowRef, toRef, useTemplateRef, watch } from "vue";
import { useWorkspaceState } from "../composables/useWorkspaceState";
import { ArrowDown, ArrowUp, Columns2, FileText, GitCommitHorizontal, Square, X } from "lucide-vue-next";
import type { CodeView, CodeViewOptions } from "@pierre/diffs";
import { api } from "../api/tauri";
import type { GitOverview, GitRange } from "../types/dockforge";
import type { prepareDiff } from "../utils/gitDiff";

const props = defineProps<{ path: string; range?: GitRange; refresh?: GitOverview | null }>();
defineEmits<{ close: [] }>();
const host = useTemplateRef<HTMLElement>("diff");
const view = shallowRef<ReturnType<typeof prepareDiff>>();
const message = shallowRef("");
const split = toRef(useWorkspaceState(), "splitDiff");
const selected = shallowRef(-1);
const count = computed(() => view.value?.targets.length ?? 0);
const before = computed(() => props.range
  ? props.range.base?.slice(0, 8) || "父版本"
  : ["HEAD", props.refresh?.head?.slice(0, 8)].filter(Boolean).join(" · "));
const after = computed(() => props.range ? "提交 " + props.range.head.slice(0, 8) : "当前版本");
let viewer: CodeView | undefined;
const options = computed<CodeViewOptions<undefined, undefined>>(() => ({
  diffStyle: split.value ? "split" : "unified",
  theme: "github-dark-dimmed", themeType: "dark", preferredHighlighter: "shiki-js",
  disableFileHeader: true, diffIndicators: "bars", hunkSeparators: "line-info-basic",
  overflow: "scroll", lineDiffType: "word-alt",
  itemMetrics: { lineHeight: 22 },
  layout: { paddingTop: 0, paddingBottom: 0, gap: 0 },
  // 对齐编辑器配色，将左栏行号排在中央分隔线旁。
  unsafeCSS: `
    pre[data-diff] { --diffs-bg: var(--bg-root); --diffs-fg: var(--text); }
    [data-diff-type=single] :is([data-additions], [data-deletions]) { width: 50%; }
    [data-diff-type=single] [data-additions] { margin-left: auto; }
    [data-deletions] {
      grid-template-columns: 1fr var(--diffs-grid-number-column-width);
      border-right: 1px solid var(--border);
    }
    [data-deletions] > [data-gutter] { grid-column: 2; order: 1; left: auto; right: 0; }
    [data-deletions] > [data-content] { grid-column: 1; }
    [data-deletions] [data-gutter] [data-separator-wrapper] { inset-inline: auto 0; width: max-content; }
  `,
}));

function navigate(direction: number) {
  if (!view.value || !count.value) return;
  const initial = direction > 0 ? 0 : count.value - 1;
  selected.value = selected.value < 0 ? initial : (selected.value + direction + count.value) % count.value;
  const target = view.value.targets[selected.value];
  viewer?.setSelectedLines({ id: target.id, range: { start: target.lineNumber, end: target.lineNumber, side: target.side } });
  viewer?.scrollTo(target);
}

watch(options, value => viewer?.setOptions(value));

watch([() => props.path, () => props.range, () => props.refresh], async ([path, range], _, onCleanup) => {
  const controller = new AbortController();
  const { signal } = controller;
  onCleanup(() => {
    controller.abort();
    viewer?.cleanUp();
    viewer = undefined;
  });
  view.value = undefined;
  message.value = "加载差异…";
  selected.value = -1;
  const chunks: string[] = [];
  try {
    const [diffs] = await Promise.all([
      import("../utils/gitDiff"),
      api.gitDiffStream(path, range, signal, chunk => chunks.push(chunk)),
    ]);
    if (signal.aborted) return;
    const patch = chunks.join("");
    const result = patch && diffs.prepareDiff(path, patch);
    if (!result) {
      message.value = patch || (range ? "没有差异" : "与 HEAD 相同");
      return;
    }
    view.value = result;
    await nextTick();
    if (signal.aborted || !host.value) return;
    viewer = new diffs.CodeView(options.value);
    viewer.setup(host.value);
    viewer.setItems([{ id: result.file.name, type: "diff", fileDiff: result.file }]);
  } catch (err) {
    if (signal.aborted) return;
    view.value = undefined;
    message.value = String(err);
  }
}, { immediate: true });
</script>

<template>
  <section class="main-pane git-diff">
    <div class="file-tabs">
      <span class="path" :title="path">{{ path }}<span class="source"> · {{ range ? "提交差异" : "工作区差异" }}</span></span>
      <button class="btn-ghost btn-icon" title="关闭差异" @click="$emit('close')"><X :size="14" /></button>
      <div class="tools">
        <button class="btn-ghost btn-icon" title="上一处差异" :disabled="!count" @click="navigate(-1)"><ArrowUp :size="15" /></button>
        <button class="btn-ghost btn-icon" title="下一处差异" :disabled="!count" @click="navigate(1)"><ArrowDown :size="15" /></button>
        <span class="count" aria-live="polite">{{ selected < 0 ? count + " 处差异" : selected + 1 + " / " + count }}</span>
        <div class="modes" role="group" aria-label="差异视图">
          <button title="左右视图" :aria-pressed="split" @click="split = true"><Columns2 :size="15" /></button>
          <button title="单栏视图" :aria-pressed="!split" @click="split = false"><Square :size="14" /></button>
        </div>
      </div>
    </div>
    <div v-if="view && split" class="versions">
      <div><GitCommitHorizontal :size="15" /><span>{{ before }}</span><b v-if="view.removed" title="删除行数">−{{ view.removed }}</b></div>
      <div><FileText :size="13" /><span>{{ after }}</span><b v-if="view.added" title="新增行数">+{{ view.added }}</b></div>
    </div>
    <div v-if="view" ref="diff" class="diff" role="region" aria-label="文件差异" tabindex="0" />
    <div v-else class="message" role="status">{{ message }}</div>
  </section>
</template>

<style scoped>
.git-diff { flex: 1; container-type: inline-size; }
.path { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.source, .count { color: var(--text-muted); }
.file-tabs button { flex: none; }
.tools, .modes { display: flex; align-items: center; }
.tools { margin-left: auto; }
.count { min-width: 65px; text-align: center; font-size: 12px; white-space: nowrap; font-variant-numeric: tabular-nums; }
.modes { border: 1px solid var(--border); border-radius: 5px; overflow: hidden; margin-left: 6px; }
.modes button { width: 32px; height: 24px; padding: 0; border: 0; border-radius: 0; background: transparent; }
.modes button:hover { background: var(--bg-hover); }
.modes [aria-pressed=true] { background: var(--bg-active); color: #d4e2ff; }
.versions { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); background: #202124; border-bottom: 1px solid var(--border); }
.versions > div { display: flex; align-items: center; gap: 6px; height: 29px; padding: 0 10px; font-size: 12px; }
.versions > div + div { border-left: 1px solid var(--border); }
.versions svg { flex: none; color: var(--text-muted); }
.versions span { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.versions b { margin-left: auto; font: 12px var(--font-mono); color: #f4a2a5; }
.versions div + div b { color: #94ca9a; }
.diff {
  flex: 1; min-height: 0; overflow: auto; outline-offset: -1px;
  --diffs-font-family: var(--font-mono);
  --diffs-font-size: 12.5px;
  --diffs-line-height: 22px;
  --diffs-bg-separator-override: #23262b;
  --diffs-fg-number-override: #808793;
  --diffs-addition-color-override: #68b88b;
  --diffs-deletion-color-override: #e2797d;
}
.message { padding: 12px; color: var(--text-muted); overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere; }
@container (max-width: 420px) {
  .source, .count, .versions svg { display: none; }
  .versions > div { padding-inline: 5px; }
  .modes button { width: 25px; }
}
</style>
