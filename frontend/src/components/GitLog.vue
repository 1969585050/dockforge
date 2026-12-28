<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, shallowRef, toRefs, useTemplateRef, watch } from "vue";
import { useWorkspaceState } from "../composables/useWorkspaceState";
import { Copy, Minus, PanelLeft, PanelRight, Plus, Trash2 } from "lucide-vue-next";
import type { GitAction, GitActivity, GitLogEntry, GitOverview, GitSource } from "../types/dockforge";
import { repositoryName } from "../utils/git";
import { refGroups, type LogRef } from "../utils/gitLog";
import GitHistory from "./GitHistory.vue";
import GitLogBranches from "./GitLogBranches.vue";
import GitRevisionFiles from "./GitRevisionFiles.vue";

const props = defineProps<{
  repo: GitOverview | null; error: string; busy: boolean; activity: GitActivity[];
  run: (action: GitAction) => Promise<boolean>;
}>();
const emit = defineEmits<{
  close: []; refresh: []; commit: []; branch: [from?: LogRef]; remotes: []; clear: []; copy: [hash: string];
  checkout: [name: string]; integrate: [method: "merge" | "rebase", source: GitSource];
}>();
const { gitConsole: isConsole, gitLeft: left, gitRight: right, gitSizes: sizes } = toRefs(useWorkspaceState());
const reference = shallowRef("");
const selected = shallowRef<GitLogEntry>();
const hash = computed(() => selected.value?.hash);
const range = computed(() => hash.value ? { head: hash.value } : undefined);
const groups = computed(() => props.repo ? refGroups(props.repo) : []);
const name = computed(() => {
  const remote = props.repo?.remotes.find(r => r.name === props.repo?.defaultRemote);
  return repositoryName(remote?.url ?? "") || "项目";
});
const panel = useTemplateRef<HTMLElement>("panel");
const width = shallowRef(1024);
const observer = new ResizeObserver(([entry]) => { width.value = entry.contentRect.width; });
onMounted(() => { if (panel.value) observer.observe(panel.value); });
onBeforeUnmount(() => observer.disconnect());
const branches = computed(() => left.value ?? width.value >= 790);
const details = computed(() => right.value ?? width.value >= 600);
const columns = computed(() => [
  branches.value ? sizes.value.left + "% 1px" : "",
  "minmax(0, 1fr)",
  details.value ? "1px " + sizes.value.right + "%" : "",
].join(" "));

function drag(event: PointerEvent, side: keyof typeof sizes.value) {
  const divider = event.currentTarget as HTMLElement;
  const box = divider.parentElement!.getBoundingClientRect();
  divider.setPointerCapture(event.pointerId);
  divider.onpointermove = e => {
    const ratio = side === "files" ? (e.clientY - box.top) / box.height :
      side === "left" ? (e.clientX - box.left) / box.width : (box.right - e.clientX) / box.width;
    const [min, max] = side === "files" ? [34, 82] : [15, 35];
    sizes.value[side] = Math.max(min, Math.min(max, 100 * ratio));
  };
  divider.onlostpointercapture = () => { divider.onpointermove = null; };
}

watch(groups, next => {
  if (reference.value && reference.value !== "HEAD" && !next.some(g => g.items.some(i => i.value === reference.value))) {
    reference.value = "";
  }
});

function checkout(item: LogRef) {
  if (item.kind === "remote") emit("checkout", item.name);
  else if (item.kind === "local") void props.run({ kind: "switch", create: false, branch: item.name });
}
</script>

<template>
  <footer ref="panel" class="console-panel git-log" aria-label="Git 日志">
    <div class="console-header">
      <strong>Git</strong>
      <div class="console-tabs">
        <button class="console-tab" :class="{ active: !isConsole }" :aria-pressed="!isConsole" @click="isConsole = false">日志</button>
        <button class="console-tab" :class="{ active: isConsole }" :aria-pressed="isConsole" @click="isConsole = true">控制台</button>
        <button v-if="repo?.initialized && !isConsole" class="btn-ghost btn-icon" title="新建分支…" :disabled="busy || !!repo.operation" @click="emit('branch')"><Plus :size="16" /></button>
      </div>
      <div class="console-header-right">
        <button v-if="isConsole" class="btn-ghost btn-icon" title="清空 Git 控制台" :disabled="!activity.length" @click="emit('clear')"><Trash2 :size="14" /></button>
        <template v-else-if="repo?.initialized">
          <button class="btn-ghost btn-icon" title="显示分支列表" :aria-pressed="branches" @click="left = !branches"><PanelLeft :size="15" /></button>
          <button class="btn-ghost btn-icon" title="显示提交详情" :aria-pressed="details" @click="right = !details"><PanelRight :size="15" /></button>
        </template>
        <button class="btn-ghost btn-icon" title="收起 Git 日志" @click="emit('close')"><Minus :size="16" /></button>
      </div>
    </div>
    <div v-if="isConsole" class="activity" aria-label="本次会话的 Git 操作">
      <div v-if="!activity.length" class="hint">本次会话暂无 Git 操作</div>
      <div v-for="(line, index) in [...activity].reverse()" :key="index" :class="line.status"><time>{{ line.time }}</time>{{ line.message }}</div>
    </div>
    <div v-if="error && !isConsole" class="empty-state">{{ error }}<button @click="emit('refresh')">重试</button></div>
    <div v-else-if="!repo?.initialized && !isConsole" class="empty-state">
      <button class="btn-sm" @click="emit('commit')">启用 Git 版本控制…</button>
    </div>
    <div v-else-if="repo?.initialized" v-show="!isConsole" class="log-layout" :style="{ gridTemplateColumns: columns }">
      <GitLogBranches v-if="branches" v-model="reference" :groups="groups" :repo="repo" :disabled="busy"
        @hide="left = false" @checkout="checkout" @branch="emit('branch', $event)" @remotes="emit('remotes')"
        @integrate="(method, source) => emit('integrate', method, source)" />
      <div v-if="branches" class="divider" title="调整分支列表宽度" @pointerdown.left.prevent="drag($event, 'left')" @dblclick="sizes.left = 26" />
      <GitHistory v-model:reference="reference" v-model:selected="selected" :repo="repo" :groups="groups" :busy="busy"
        :run="run" @refresh="emit('refresh')" @copy="emit('copy', $event)" />
      <div v-if="details" class="divider" title="调整提交详情宽度" @pointerdown.left.prevent="drag($event, 'right')" @dblclick="sizes.right = 24" />
      <section v-if="details" class="details" :style="{ gridTemplateRows: sizes.files + '% 1px minmax(0, 1fr)' }" aria-label="提交变更和详情">
        <GitRevisionFiles log :range="range" :name="name" />
        <div class="divider horizontal" title="调整文件列表高度" @pointerdown.left.prevent="drag($event, 'files')" @dblclick="sizes.files = 68" />
        <div v-if="selected" :key="selected.hash" class="metadata">
          <div class="subject"><strong>{{ selected.subject }}</strong></div>
          <p v-if="selected.body">{{ selected.body }}</p>
          <div class="by"><span :title="selected.email">{{ selected.author }}</span> · {{ new Date(selected.date).toLocaleString('zh-CN') }}</div>
          <button class="hash btn-ghost" :title="selected.hash" @click="emit('copy', selected.hash)">{{ selected.hash.slice(0, 10) }}<Copy :size="12" /></button>
          <span v-if="selected.parents.length" :title="selected.parents.join(' · ')">父提交 {{ selected.parents.map(p => p.slice(0, 8)).join(' · ') }}</span>
          <div v-if="selected.parents.length > 1">文件变更与第一父提交对比</div>
        </div>
        <div v-else class="hint">提交详细信息</div>
      </section>
    </div>
  </footer>
</template>

<style scoped>
.git-log { color: #d2d4d9; }
.console-header { padding-left: 12px; gap: 16px; }
.console-header-right [aria-pressed=true] { color: #a2b6d9; }
.log-layout, .details { display: grid; min-height: 0; min-width: 0; overflow: hidden; }
.log-layout { flex: 1; grid-template-rows: minmax(0, 1fr); }
.details { grid-template-columns: minmax(0, 1fr); }
.divider { background: var(--bg-panel); cursor: col-resize; position: relative; touch-action: none; z-index: 1; }
.divider.horizontal { cursor: row-resize; }
.divider::after { content: ""; position: absolute; inset: 0 -3px; }
.horizontal::after { inset: -3px 0; }
.divider:hover, .divider:active { background: var(--accent); }
.log-layout:has(.divider:active) { user-select: none; }
.git-log :deep(.log-search) { display: flex; align-items: center; gap: 3px; color: var(--text); height: 29px; border: 1px solid var(--border); border-radius: 4px; padding: 0 2px 0 7px; }
.git-log :deep(.log-search:focus-within) { border-color: var(--accent); }
.git-log :deep(.log-search input) { min-width: 0; flex: 1; padding: 0 4px; background: transparent; border: none; }
.git-log :deep(.log-search button) { width: 22px; height: 22px; }
.git-log :deep(.log-search svg) { flex: none; }
.metadata { overflow: auto; overflow-wrap: anywhere; padding: 9px 12px; color: var(--text-muted); line-height: 1.65; font-size: 12px; }
.subject, .metadata p { white-space: pre-wrap; color: #dfe1e5; margin: 0 0 3px; font-size: 13px; }
.by span { color: #c3c7cd; }
.hash { padding: 0; font-family: var(--font-mono); color: #8eb6ff; margin-right: 8px; }
.hint { display: grid; place-items: center; color: var(--text-muted); }
.activity { padding: 8px 14px; overflow: auto; font: 12px/24px var(--font-mono); }
.activity time { color: var(--text-muted); margin-right: 12px; }
.activity .error { color: #f4a2a5; }
.activity .pending { color: #e7b755; }
</style>
