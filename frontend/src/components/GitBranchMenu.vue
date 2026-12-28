<script setup lang="ts">
import { computed, nextTick, onMounted, reactive, shallowRef, useTemplateRef, watch } from "vue";
import {
  ArrowDownLeft, ArrowUpRight, Check, ChevronDown, ChevronRight, ChevronsDownUp, ChevronsUpDown,
  Download, Folder, GitBranch, GitMerge, GitPullRequestArrow, History, Link2, Plus, RefreshCw, Search, Settings, Star, Tag,
} from "lucide-vue-next";
import type { GitAction, GitAddPolicy, GitOverview, GitSource } from "../types/dockforge";
import { branchRows, type BranchRow, type LogRef } from "../utils/gitLog";
import type { BranchRefresh } from "../composables/useBranchRefresh";

const props = defineProps<{ repo: GitOverview; run: (action: GitAction) => Promise<boolean>; branchRefresh: BranchRefresh }>();
const emit = defineEmits<{
  close: []; commit: []; history: []; branch: [from?: LogRef]; worktree: []; revision: [tag?: string];
  remotes: []; pull: [name?: string]; push: []; track: [name: string];
  integrate: [method: "merge" | "rebase", source?: GitSource];
}>();
const addPolicy = defineModel<GitAddPolicy>("addPolicy", { required: true });
const search = useTemplateRef<HTMLInputElement>("search");
const list = useTemplateRef<HTMLDivElement>("list");
const flyout = useTemplateRef<HTMLDivElement>("flyout");
const text = shallowRef("");
const settings = shallowRef(false);
const folded = reactive(new Set<string>());
const query = computed(() => text.value.trim().toLowerCase());
const rows = computed(() => branchRows(props.repo, query.value, folded));
const active = shallowRef<LogRef>();
const at = shallowRef({ left: "0px", top: "0px" });
const current = (ref: LogRef) => ref.kind === "local" && ref.name === props.repo.branch;
const upstream = (ref: LogRef) => ref.kind === "remote" && ref.name === props.repo.upstream;

type Command = {
  label: string; icon: typeof Plus; action: () => unknown; shortcut?: string; disabled?: boolean;
  group?: number; tone?: string; extra?: boolean;
};
const actions = computed<Command[]>(() => {
  const { branch, ahead, behind, head, remotes } = props.repo;
  return [
    { label: "更新项目", icon: ArrowDownLeft, shortcut: "Ctrl+T", action: () => emit("pull"), disabled: !branch, tone: behind ? "blue" : "" },
    { label: "提交…", icon: Check, shortcut: "Ctrl+K", action: () => emit("commit") },
    { label: "推送…", icon: ArrowUpRight, shortcut: "Ctrl+Shift+K", action: () => emit("push"), disabled: !branch, tone: ahead ? "green" : "" },
    { label: "新建分支…", icon: Plus, shortcut: "Ctrl+Alt+N", group: 1, action: () => emit("branch") },
    { label: "新建工作树…", icon: GitBranch, group: 1, action: () => emit("worktree"), disabled: !head },
    { label: "签出标记或修订…", icon: Tag, group: 1, action: () => emit("revision"), disabled: !head },
    { label: "显示 Git 日志", icon: History, action: () => emit("history"), extra: true },
    { label: remotes.length ? "管理远程仓库…" : "关联远程仓库…", icon: Link2, action: () => emit("remotes"), extra: true },
    { label: "合并到当前分支…", icon: GitMerge, action: () => emit("integrate", "merge"), disabled: !branch || !head, extra: true },
    { label: "变基当前分支…", icon: GitPullRequestArrow, action: () => emit("integrate", "rebase"), disabled: !branch || !head, extra: true },
    ...remotes.flatMap(({ name }) => [
      { label: "提取 " + name, icon: Download, action: () => props.run({ kind: "fetch", remote: name }), extra: true },
      { label: "从 " + name + " 拉取…", icon: ArrowDownLeft, action: () => emit("pull", name), disabled: !branch, extra: true },
    ]),
  ];
});
const shown = computed(() => actions.value.filter(c => query.value
  ? (c.label + " " + (c.shortcut ?? "")).toLowerCase().includes(query.value)
  : Boolean(c.extra) === settings.value));
const branchActions = computed<Command[]>(() => {
  const item = active.value;
  if (!item) return [];
  const { branch, head } = props.repo;
  const { kind, name } = item;
  if (kind === "tag") return [{ label: "签出标记…", icon: Tag, action: () => emit("revision", name) }];
  const create: Command = { label: "从 '" + name + "' 新建分支…", icon: Plus, action: () => emit("branch", item) };
  if (current(item)) return [create, ...actions.value.filter(c => !c.extra && !c.group)];
  const changes: Command[] = [
    create,
    kind === "remote"
      ? { label: "签出为本地分支…", icon: GitBranch, action: () => emit("track", name) }
      : { label: "签出", icon: GitBranch, action: () => props.run({ kind: "switch", branch: name, create: false }) },
  ];
  if (branch && head) changes.push(
    { label: "合并到 " + branch + "…", icon: GitMerge, action: () => emit("integrate", "merge", { kind, name }) },
    { label: "将 " + branch + " 变基到此处…", icon: GitPullRequestArrow, action: () => emit("integrate", "rebase", { kind, name }) },
  );
  return changes;
});

function run(command: Command) {
  if (command.disabled) return;
  emit("close");
  command.action();
}

function collapseAll() {
  if (folded.size) folded.clear();
  else for (const id of ["local", "remote", "tag"]) folded.add(id);
  active.value = undefined;
}

function resetView() {
  active.value = undefined;
  if (list.value) list.value.scrollTop = 0;
}

async function choose(row: BranchRow, target: HTMLElement) {
  if (!row.ref) {
    active.value = undefined;
    if (folded.has(row.id)) folded.delete(row.id);
    else folded.add(row.id);
    return;
  }
  if (active.value?.value === row.id) return back();
  const box = target.getBoundingClientRect();
  at.value = { left: Math.min(box.right + 3, window.innerWidth - 260) + "px", top: Math.min(box.top - 5, window.innerHeight - 178) + "px" };
  active.value = row.ref;
  await nextTick();
  flyout.value?.querySelector<HTMLButtonElement>("button:enabled")?.focus();
}

function back() {
  if (active.value) {
    active.value = undefined;
    list.value?.querySelector<HTMLElement>('[aria-expanded="true"][aria-haspopup]')?.focus();
  } else if (settings.value) {
    settings.value = false;
    search.value?.focus();
  } else emit("close");
}

function keys(e: KeyboardEvent) {
  if (e.isComposing || e.target instanceof HTMLSelectElement) return;
  const container = active.value ? flyout.value : list.value;
  const entries = Array.from(container?.querySelectorAll<HTMLButtonElement>("button:enabled") ?? []);
  const index = entries.findIndex(b => b === document.activeElement);
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    const delta = e.key === "ArrowDown" ? 1 : -1;
    const i = index < 0 ? (delta > 0 ? 0 : entries.length - 1) : (index + delta + entries.length) % entries.length;
    entries[i]?.focus();
  } else if (e.key === "Enter" && e.target === search.value) entries[0]?.click();
  else if (e.key === "ArrowRight" && entries[index]?.hasAttribute("aria-haspopup")) entries[index].click();
  else if (e.key === "Escape" || (e.key === "ArrowLeft" && active.value)) back();
  else return;
  e.stopPropagation();
  e.preventDefault();
}

watch(text, value => { if (value) settings.value = false; resetView(); });
onMounted(() => search.value?.focus());
</script>

<template>
  <div class="popover-menu branches" aria-label="Git 分支与操作" @keydown="keys">
    <div class="tools">
      <label><Search :size="14" /><input ref="search" v-model="text" placeholder="搜索分支和操作"
        aria-label="搜索分支和操作" @focus="active = undefined" /></label>
      <button v-if="repo.remotes.length" class="btn-ghost btn-icon" title="刷新远程分支"
        :disabled="branchRefresh.pending" :aria-busy="branchRefresh.pending" @click="active = undefined; branchRefresh.refresh()">
        <RefreshCw :size="14" :class="{ spinning: branchRefresh.pending }" />
      </button>
      <button v-if="!settings" class="btn-ghost btn-icon" :title="folded.size ? '全部展开' : '全部折叠'"
        :disabled="!!query" @click="collapseAll"><component :is="folded.size ? ChevronsUpDown : ChevronsDownUp" :size="14" /></button>
      <button class="btn-ghost btn-icon" :aria-pressed="settings" title="更多 Git 操作与设置"
        @click="text = ''; settings = !settings; resetView()"><Settings :size="15" /></button>
    </div>
    <div v-if="branchRefresh.warning" class="note warning" role="status" :title="branchRefresh.warning">{{ branchRefresh.warning }}</div>
    <div ref="list" class="choices" role="menu" @scroll="active = undefined">
      <template v-for="(cmd, i) in shown" :key="cmd.label">
        <div v-if="!query && i && cmd.group !== shown[i-1].group" class="context-menu-sep" />
        <button class="context-menu-item" role="menuitem" :disabled="cmd.disabled" @click="run(cmd)">
          <component :is="cmd.icon" :size="14" :class="cmd.tone" /><span>{{ cmd.label }}</span>
          <small v-if="cmd.shortcut">{{ cmd.shortcut }}</small>
        </button>
      </template>
      <label v-if="settings" class="policy">新文件加入 Git
        <select v-model="addPolicy" aria-label="新文件加入 Git">
          <option value="ask">每次询问</option><option value="auto">自动添加</option><option value="manual">手动添加</option>
        </select>
      </label>
      <template v-else>
        <div v-if="shown.length && rows.length" class="context-menu-sep" />
        <button v-for="row in rows" :key="row.id" role="menuitem" class="context-menu-item"
          :title="row.ref?.name" :style="{ paddingLeft: 9 + row.depth * 19 + 'px' }"
          :aria-haspopup="row.ref ? 'menu' : undefined" :aria-expanded="row.ref ? active?.value === row.id : row.expanded"
          @click="choose(row, $event.currentTarget as HTMLElement)">
          <template v-if="row.ref">
            <Tag v-if="current(row.ref) || row.ref.kind === 'tag'" class="gold" :size="14" />
            <Star v-else-if="upstream(row.ref)" class="gold" :size="14" />
            <GitBranch v-else :size="14" />
            <span>{{ row.label }}</span>
            <small v-if="current(row.ref)">{{ repo.upstream }}</small>
            <ChevronRight class="more" :size="13" />
          </template>
          <template v-else>
            <component :is="row.expanded ? ChevronDown : ChevronRight" :size="13" />
            <Folder v-if="row.remote" :size="14" /><span>{{ row.label }}</span>
          </template>
        </button>
        <div class="note" v-if="query && !rows.length && !shown.length">没有匹配的分支或操作</div>
        <div class="note" v-if="!query && !repo.head">{{ repo.branch }} · 尚无提交</div>
      </template>
    </div>
    <div v-if="active" ref="flyout" class="popover-menu flyout" role="menu" :style="at">
      <div class="note" :title="active.name">{{ active.name }}</div>
      <button v-for="cmd in branchActions" :key="cmd.label" class="context-menu-item" role="menuitem"
        :disabled="cmd.disabled" :title="cmd.label" @click="run(cmd)"><component :is="cmd.icon" :size="14" /><span>{{ cmd.label }}</span></button>
    </div>
  </div>
</template>

<style scoped>
.branches { left: 0; right: auto; width: min(384px, 54vw); max-height: min(72vh, 620px); padding: 9px; background: var(--bg-panel); border-color: var(--border); }
.tools, .tools label, .policy { display: flex; align-items: center; gap: 6px; }
.tools { padding: 2px 2px 5px; }
.spinning { animation: rotate 1s linear infinite; }
@keyframes rotate { to { transform: rotate(360deg); } }
.note.warning { color: #e2a96c; flex-shrink: 0; }
.tools label { flex: 1; min-width: 0; padding: 0 8px; border-radius: 5px; border: 1px solid var(--border-strong); color: var(--text-muted); }
.tools input { width: 100%; min-width: 0; border: 0; background: none; outline: none; padding: 6px 2px; font-size: 12px; color: var(--text); }
.tools button[aria-pressed=true] { background: var(--bg-active); }
.choices { overflow-y: auto; min-height: 0; }
.context-menu-item { height: 25px; gap: 7px; color: #dfe1e5; padding: 0 9px; }
.context-menu-item:is(:focus, [aria-haspopup][aria-expanded=true]),
.branches:has(input:focus):not(:has(.choices button:hover)) .choices button:first-of-type:enabled { background: var(--bg-active); color: #fff; outline: none; }
.context-menu-item svg { flex-shrink: 0; }
.context-menu-item span, .note, small { text-overflow: ellipsis; overflow: hidden; white-space: nowrap; }
.context-menu-sep { margin: 9px 0; }
.gold { color: #f5c451; fill: #f5c451; }
.blue { color: #7aa5fa; }
.green { color: #73b97a; }
.more, small { margin-left: auto; color: var(--text-muted); font-size: 12px; }
small + .more { margin-left: 0; }
.policy, .note { padding: 5px 9px; font-size: 12px; color: var(--text-muted); }
.policy { justify-content: space-between; }
.policy select { padding: 2px 5px; }
.flyout { position: fixed; width: 248px; right: auto; background: var(--bg-panel); border-color: var(--border); }
</style>
