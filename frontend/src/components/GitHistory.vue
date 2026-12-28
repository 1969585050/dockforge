<script setup lang="ts">
import { computed, nextTick, reactive, shallowRef, useTemplateRef, watch } from "vue";
import { CaseSensitive, ChevronDown, Copy, GitMerge, ListFilter, RefreshCw, Regex, RotateCcw, Search, Tag, X } from "lucide-vue-next";
import { api } from "../api/tauri";
import type { GitAction, GitLogEntry, GitLogQuery, GitOverview } from "../types/dockforge";
import { graphRows, logDate, refLabels, selectCommits, squashProblem, type RefGroup } from "../utils/gitLog";
import ContextMenu from "./ContextMenu.vue";
import GitResetDialog from "./GitResetDialog.vue";
import GitSquashDialog from "./GitSquashDialog.vue";

const props = defineProps<{
  repo: GitOverview; groups: RefGroup[]; busy: boolean;
  run: (action: GitAction) => Promise<boolean>;
}>();
const emit = defineEmits<{ refresh: []; copy: [hash: string] }>();
const reference = defineModel<string>("reference", { required: true });
const selected = defineModel<GitLogEntry>("selected");
const filters = reactive({ text: "", regex: false, matchCase: false, author: "", days: 0, path: "" });
const extra = shallowRef<"author" | "path">();
const filterInput = useTemplateRef<HTMLInputElement>("filterInput");
const history = useTemplateRef<HTMLElement>("history");
const list = shallowRef<GitLogEntry[]>([]);
const loading = shallowRef(false);
const error = shallowRef("");
const next = shallowRef<number | null>(null);
const target = shallowRef<GitLogEntry>();
const squash = shallowRef<GitLogEntry[]>();
const selection = shallowRef<string[]>([]);
const selectedHashes = computed(() => new Set(selection.value));
let anchor = "";
const menu = shallowRef<{ x: number; y: number }>();
const filtered = computed(() => !!(reference.value || filters.text || filters.author || filters.days || filters.path));
const query = computed<GitLogQuery>(() => ({
  ...filters, reference: reference.value, author: filters.author.trim(), path: filters.path.trim().replaceAll("\\", "/"),
}));
const rows = computed(() => {
  const graph = graphRows(list.value, props.repo.head);
  return list.value.map((entry, i) => ({
    entry, graph: graph[i], refs: refLabels(entry.refs, props.repo.remoteBranches), date: logDate(entry.date),
  }));
});
const onBranch = computed(() => {
  if (props.busy || loading.value || !props.repo.branch || !props.repo.head || props.repo.operation || !selected.value) return false;
  return reference.value === "HEAD" || reference.value === "refs/heads/" + props.repo.branch ||
    rows.value.some(row => row.entry.hash === selected.value?.hash && row.graph.current);
});
const canReset = computed(() => onBranch.value && selection.value.length === 1);
const chosen = computed(() => list.value.filter(c => selectedHashes.value.has(c.hash)));
const squashHint = computed(() => squashProblem(chosen.value) ||
  (!onBranch.value || props.repo.hasConflicts ? "请在当前分支的日志中选择提交" : ""));

function select(row: GitLogEntry, event: MouseEvent | KeyboardEvent) {
  const mode = event.shiftKey ? "range" : event.ctrlKey || event.metaKey ? "toggle" : "single";
  selection.value = selectCommits(list.value.map(c => c.hash), selection.value, anchor, row.hash, mode);
  selected.value = selectedHashes.value.has(row.hash) ? row : chosen.value.at(-1);
  if (mode !== "range" || !anchor) anchor = selected.value?.hash ?? "";
}

let request = 0;
let pending: AbortController | undefined;
async function read(offset = 0) {
  pending?.abort();
  pending = new AbortController();
  const id = ++request;
  loading.value = true;
  error.value = "";
  try {
    const result = await api.gitLog(query.value, offset, pending.signal);
    if (id !== request) return;
    list.value = offset ? [...list.value, ...result.rows] : result.rows;
    next.value = result.next;
    if (!offset) {
      selection.value = chosen.value.map(c => c.hash);
      selected.value = chosen.value.find(row => row.hash === selected.value?.hash) ?? chosen.value[0];
    }
  } catch (err) {
    if (id !== request) return;
    error.value = String(err);
    if (!offset) list.value = [];
  } finally {
    if (id === request) loading.value = false;
  }
}

watch([query, () => props.repo], ([current], old, cleanup) => {
  const changed = current !== old?.[0];
  if (changed) {
    selection.value = [];
    anchor = "";
    selected.value = undefined;
    list.value = [];
    next.value = null;
    history.value?.scrollTo(0, 0);
  }
  loading.value = true;
  const delay = changed && (current.text || current.path || current.author) ? 220 : 0;
  const timer = window.setTimeout(() => read(), delay);
  cleanup(() => { ++request; pending?.abort(); window.clearTimeout(timer); });
}, { immediate: true });

function clear() {
  reference.value = "";
  Object.assign(filters, { text: "", path: "", author: "", days: 0, regex: false, matchCase: false });
  extra.value = undefined;
}

async function field(key: "author" | "path") {
  extra.value = extra.value === key ? undefined : key;
  await nextTick();
  filterInput.value?.focus();
}

function openMenu(event: MouseEvent, row: GitLogEntry) {
  if (!selectedHashes.value.has(row.hash)) select(row, event);
  menu.value = { x: event.clientX, y: event.clientY };
}

function choose(action: string) {
  if (action === "git:copy" && selected.value) emit("copy", selected.value.hash);
  if (action === "git:reset" && canReset.value) target.value = selected.value;
  if (action === "git:squash" && !squashHint.value) squash.value = chosen.value;
}

function navigate(event: KeyboardEvent, index: number) {
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  if (!step || !list.value[index + step]) return;
  event.preventDefault();
  select(list.value[index + step], event);
  const button = event.currentTarget as HTMLElement;
  const sibling = step === 1 ? button.nextElementSibling : button.previousElementSibling;
  if (sibling instanceof HTMLElement) sibling.focus();
}
</script>

<template>
  <section class="history" aria-label="提交历史">
    <div class="filters">
      <label class="log-search">
        <Search :size="14" />
        <input v-model="filters.text" type="search" placeholder="文本或哈希" aria-label="文本或哈希" />
        <button class="btn-ghost btn-icon" title="正则表达式" :aria-pressed="filters.regex" @click.prevent="filters.regex = !filters.regex"><Regex :size="14" /></button>
        <button class="btn-ghost btn-icon" title="区分大小写" :aria-pressed="filters.matchCase" @click.prevent="filters.matchCase = !filters.matchCase"><CaseSensitive :size="16" /></button>
      </label>
      <label class="filter" :class="{ on: reference }" :title="reference || '分支'">
        <span>{{ reference.split('/').slice(2).join('/') || reference || '分支' }}</span><ChevronDown :size="12" />
        <select v-model="reference" aria-label="筛选分支">
          <option value="">所有分支</option><option value="HEAD">HEAD（当前分支）</option>
          <optgroup v-for="group in groups" :key="group.title + group.remote" :label="group.title">
            <option v-for="item in group.items" :key="item.value" :value="item.value">{{ item.name }}</option>
          </optgroup>
        </select>
      </label>
      <button class="filter" :class="{ on: filters.author }" :title="filters.author || '用户'" @click="field('author')">
        <span>{{ filters.author || '用户' }}</span><ChevronDown :size="12" />
      </button>
      <label class="filter" :class="{ on: filters.days }">
        {{ filters.days ? filters.days + ' 天' : '日期' }}<ChevronDown :size="12" />
        <select v-model.number="filters.days" aria-label="筛选日期">
          <option :value="0">所有日期</option>
          <option v-for="d in [1, 7, 30, 90, 365]" :key="d" :value="d">最近 {{ d }} 天</option>
        </select>
      </label>
      <button class="filter" :class="{ on: filters.path }" :title="filters.path || '路径'" @click="field('path')">
        <span>{{ filters.path || '路径' }}</span><ChevronDown :size="12" />
      </button>
      <button class="btn-ghost btn-icon" title="清除筛选" :disabled="!filtered" @click="clear"><ListFilter :size="15" /></button>
      <button class="btn-ghost btn-icon" title="刷新 Git 日志" :disabled="busy || loading" @click="emit('refresh')"><RefreshCw :size="14" /></button>
      <button class="btn-ghost btn-icon" aria-label="压缩提交" :title="squashHint || '压缩提交…'" :disabled="!!squashHint" @click="choose('git:squash')"><GitMerge :size="15" /></button>
      <button class="btn-ghost btn-icon" title="将当前分支重置到所选提交" :disabled="!canReset" @click="choose('git:reset')"><RotateCcw :size="15" /></button>
      <button class="btn-ghost btn-icon" title="复制提交哈希" :disabled="!selected" @click="choose('git:copy')"><Copy :size="14" /></button>
    </div>
    <div v-if="extra" class="extra">
      {{ extra === 'path' ? '路径' : '用户' }}
      <input ref="filterInput" v-model="filters[extra]" type="search"
        :placeholder="extra === 'path' ? '仓库内的文件或目录路径' : '作者姓名或邮箱'"
        @keydown.enter="extra = undefined" @keydown.esc="extra = undefined" />
      <button title="关闭筛选输入" class="btn-ghost btn-icon" @click="extra = undefined"><X :size="14" /></button>
    </div>
    <div v-if="error" class="message error" role="alert">{{ error }}</div>
    <div v-else-if="!rows.length" class="message">
      {{ loading ? '正在读取提交…' : filtered ? '没有匹配的提交' : '暂无提交' }}
      <button v-if="filtered && !loading" class="btn-ghost btn-sm" @click="clear">清除筛选</button>
    </div>
    <div v-show="rows.length" ref="history" class="list" :aria-busy="loading">
      <button v-for="({ entry, graph, refs, date }, index) in rows" :key="entry.hash" class="commit"
        :class="{ current: graph.current }" :aria-pressed="selectedHashes.has(entry.hash)"
        :title="[entry.subject, entry.hash, entry.author, entry.date].join(' · ')"
        @click="select(entry, $event)" @contextmenu.prevent.stop="openMenu($event, entry)" @keydown="navigate($event, index)">
        <svg :width="graph.width" height="26" aria-hidden="true" stroke-linecap="round">
          <path v-for="(edge, k) in graph.edges" :key="k" :d="edge.path" :stroke="edge.color" stroke-width="1.5" fill="none" />
          <circle v-if="entry.hash === repo.head" :cx="graph.x" cy="13" r="6" :stroke="graph.color" stroke-width="1.5" fill="var(--bg-root)" />
          <circle :cx="graph.x" cy="13" r="3.8" :fill="graph.color" />
        </svg>
        <span class="subject">{{ entry.subject || '(无提交说明)' }}</span>
        <span v-if="refs.length" class="refs" :title="entry.refs">
          <Tag v-for="(label, i) in refs.slice(0, 3)" :key="i" :size="14" :class="label.kind" />
          <span>{{ refs.map(r => r.name).join(' & ') }}</span>
        </span>
        <span class="author" :title="entry.email">{{ entry.author }}</span>
        <time :datetime="entry.date">{{ date }}</time>
      </button>
      <button v-if="next !== null" class="btn-ghost more" :disabled="loading" @click="read(next)">{{ loading ? '加载中…' : '加载更多提交' }}</button>
    </div>
    <ContextMenu v-if="menu" open :x="menu.x" :y="menu.y"
      :items="[{ id:'git:copy', label:'复制提交哈希' }, { id:'git:squash', label:'压缩提交…', disabled: !!squashHint }, { id:'git:reset', label:'将当前分支重置到此提交…', disabled: !canReset }]"
      @select="choose" @close="menu = undefined" />
    <GitResetDialog v-if="target" :repo="repo" :commit="target" :busy="busy" :run="run" @close="target = undefined" />
    <GitSquashDialog v-if="squash" :repo="repo" :commits="squash" :busy="busy" :run="run" @close="squash = undefined" />
  </section>
</template>

<style scoped>
.history { display: flex; flex-direction: column; min-height: 0; min-width: 0; container-type: inline-size; }
.filters, .extra { display: flex; align-items: center; gap: 2px; padding: 3px 5px; min-height: 36px; flex: none; overflow-x: auto; border-bottom: 1px solid var(--bg-panel); }
.filters > * { flex: none; }
.filters .log-search { flex: 1; min-width: 126px; margin-right: 5px; }
.filters button[aria-pressed=true], .filter.on { background: var(--bg-active); color: #bad5ff; }
.filter { position: relative; display: flex; align-items: center; gap: 3px; white-space: nowrap; padding: 3px 4px; max-width: 100px; height: 26px; border: 0; background: transparent; border-radius: 4px; color: var(--text); }
.filter span, .commit span, time { overflow: hidden; text-overflow: ellipsis; }
.filter:hover { background: var(--bg-hover); }
.filter select { position: absolute; inset: 0; opacity: 0; width: 100%; cursor: pointer; }
.filter:focus-within { outline: 1px solid var(--accent); }
.extra { padding-left: 10px; gap: 8px; }
.extra input { flex: 1; min-width: 0; height: 27px; }
.list { flex: 1; overflow: auto; }
.commit { display: flex; width: 100%; height: 26px; padding: 0 8px 0 3px; gap: 0; border: 0; border-radius: 0; justify-content: start; background: transparent; color: #dadce0; text-align: left; }
.commit.current { background: #1d2334; }
.commit:hover { background: var(--bg-hover); }
button.commit[aria-pressed=true] { background: var(--bg-active); color: #fff; }
.commit > svg { flex: none; }
.subject { flex: 1; margin-right: 8px; }
.refs { display: flex; align-items: center; max-width: 30%; font-size: 12px; color: #9fa9bb; }
.refs svg { flex: none; color: #e7b755; transform: rotate(-90deg); }
.refs .remote { color: #ac91eb; }
.refs .tag { color: #77c88a; }
.refs svg + svg { margin-left: -6px; }
.refs span { margin-left: 4px; }
.author, time { margin-left: 10px; white-space: nowrap; }
.author { width: 14%; }
time { width: 104px; font-size: 12px; color: #b7becb; text-align: right; font-variant-numeric: tabular-nums; }
.message { margin: auto; padding: 12px; color: var(--text-muted); text-align: center; overflow: auto; overflow-wrap: anywhere; }
.error { color: #f4a2a5; }
.more { width: 100%; color: #91bcff; }
@container (max-width: 560px) {
  .filters { flex-wrap: wrap; }
  .filters .log-search { min-width: calc(100% - 6px); }
  .refs { max-width: 24%; }
  .author { width: 13%; }
  time { width: 78px; }
}
@container (max-width: 360px) {
  .author, .refs span { display: none; }
}
</style>
