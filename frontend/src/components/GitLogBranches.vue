<script setup lang="ts">
import { computed, ref, shallowRef } from "vue";
import {
  ChevronDown, ChevronLeft, ChevronRight, ChevronsDownUp, ChevronsUpDown, CornerDownLeft,
  Folder, GitBranch, GitMerge, GitPullRequestArrow, Plus, Search, Settings, Star, Tag,
} from "lucide-vue-next";
import type { GitOverview, GitSource } from "../types/dockforge";
import type { LogRef, RefGroup } from "../utils/gitLog";
import ContextMenu from "./ContextMenu.vue";

const props = defineProps<{ groups: RefGroup[]; repo: GitOverview; disabled: boolean }>();
const reference = defineModel<string>({ required: true });
const emit = defineEmits<{
  hide: []; branch: [from?: LogRef]; remotes: []; checkout: [item: LogRef];
  integrate: [method: "merge" | "rebase", source: GitSource];
}>();
const search = shallowRef("");
const closed = ref(new Set<string>());
const menu = shallowRef<{ x: number; y: number; item: LogRef }>();
const term = computed(() => search.value.trim().toLowerCase());
const filtered = computed(() => props.groups.map(group => ({
  ...group, items: group.items.filter(i => i.name.toLowerCase().includes(term.value)),
})).filter(group => group.items.length));
const selected = computed(() => menu.value?.item ?? props.groups.flatMap(g => g.items).find(i => i.value === reference.value));
const locked = computed(() => props.disabled || !!props.repo.operation);
const other = computed(() => !locked.value && !!selected.value && selected.value.kind !== "tag" &&
  (selected.value.kind === "remote" || selected.value.name !== props.repo.branch));
const canIntegrate = computed(() => other.value && !!props.repo.branch && !!props.repo.head);
const actions = computed(() => [
  { id: "git:branch", label: "从 '" + selected.value?.name + "' 新建分支…", disabled: locked.value },
  { id: "git:checkout", label: selected.value?.kind === "remote" ? "检出远程分支…" : "切换到此分支", disabled: !other.value },
  { id: "git:merge", label: "合并到当前分支…", disabled: !canIntegrate.value },
  { id: "git:rebase", label: "将当前分支变基到此处…", disabled: !canIntegrate.value },
]);

function act(id: string) {
  const item = selected.value;
  if (!item || item.kind === "tag" || locked.value) return;
  if (id === "git:branch") return emit("branch", item);
  if (!other.value) return;
  if (id === "git:checkout") emit("checkout", item);
  else if (canIntegrate.value) emit("integrate", id === "git:merge" ? "merge" : "rebase", { kind: item.kind, name: item.name });
}

function context(event: MouseEvent, item: LogRef) {
  if (item.kind !== "tag") menu.value = { x: event.clientX, y: event.clientY, item };
}

function toggle(key: string) {
  if (!closed.value.delete(key)) closed.value.add(key);
}

function groupKey(group: RefGroup) {
  return (group.remote ? "remote/" : "") + group.title;
}
</script>

<template>
  <aside aria-label="分支和标签">
    <div class="rail">
      <button class="btn-ghost btn-icon" title="隐藏分支列表" @click="emit('hide')"><ChevronLeft :size="15" /></button>
      <button class="btn-ghost btn-icon" title="新建分支" :disabled="locked" @click="emit('branch', selected?.kind === 'tag' ? undefined : selected)"><Plus :size="17" /></button>
      <button class="btn-ghost btn-icon" title="检出所选分支" :disabled="!other" @click="act('git:checkout')"><CornerDownLeft :size="15" /></button>
      <button class="btn-ghost btn-icon" title="合并到当前分支" :disabled="!canIntegrate" @click="act('git:merge')"><GitMerge :size="15" /></button>
      <button class="btn-ghost btn-icon" title="将当前分支变基到所选分支" :disabled="!canIntegrate" @click="act('git:rebase')"><GitPullRequestArrow :size="15" /></button>
      <button class="btn-ghost btn-icon" title="管理远程仓库" :disabled="locked" @click="emit('remotes')"><Settings :size="15" /></button>
      <button class="btn-ghost btn-icon" title="展开分支树" @click="closed.clear()"><ChevronsUpDown :size="15" /></button>
      <button class="btn-ghost btn-icon" title="折叠分支树" @click="closed = new Set(['远程', ...groups.map(groupKey)])"><ChevronsDownUp :size="15" /></button>
    </div>
    <div class="browser">
      <label class="log-search"><Search :size="14" /><input v-model="search" type="search" aria-label="分支或标签" placeholder="分支或标签" /></label>
      <div class="tree">
        <button v-if="!term || 'head'.includes(term)" class="ref head" :aria-pressed="reference === 'HEAD'"
          :title="repo.head || 'HEAD'" @click="reference = reference === 'HEAD' ? '' : 'HEAD'">HEAD（当前分支）</button>
        <template v-for="(group, index) in filtered" :key="groupKey(group)">
          <button v-if="group.remote && !filtered[index - 1]?.remote" class="ref" :aria-expanded="!closed.has('远程')" @click="toggle('远程')">
            <component :is="closed.has('远程') ? ChevronRight : ChevronDown" :size="13" />远程
          </button>
          <div v-if="!group.remote || !closed.has('远程') || term" :class="{ nested: group.remote }">
            <button class="ref" :aria-expanded="!closed.has(groupKey(group)) || !!term" @click="toggle(groupKey(group))">
              <component :is="closed.has(groupKey(group)) && !term ? ChevronRight : ChevronDown" :size="13" />
              <Folder v-if="group.remote" :size="14" />{{ group.title }}
            </button>
            <template v-if="!closed.has(groupKey(group)) || term">
              <button v-for="item in group.items" :key="item.value" class="ref name" :title="item.name"
                :aria-pressed="reference === item.value" :class="{ context: menu?.item.value === item.value }"
                @click="reference = reference === item.value ? '' : item.value"
                @contextmenu.prevent.stop="context($event, item)">
                <Tag v-if="item.kind === 'local' && item.name === repo.branch" :size="14" class="current" />
                <Star v-else-if="item.kind === 'remote' && item.name === repo.upstream" :size="14" class="current" />
                <Tag v-else-if="item.kind === 'tag'" :size="13" class="tag" />
                <GitBranch v-else :size="13" />
                {{ item.label }}
              </button>
            </template>
          </div>
        </template>
        <p v-if="!filtered.length && term && !'head'.includes(term)">没有匹配的引用</p>
      </div>
    </div>
    <ContextMenu v-if="menu" open :x="menu.x" :y="menu.y" :items="actions" @select="act" @close="menu = undefined" />
  </aside>
</template>

<style scoped>
aside { display: flex; min-width: 0; min-height: 0; }
.rail, .browser { display: flex; flex-direction: column; min-width: 0; }
.rail { align-items: center; width: 36px; flex: none; padding-top: 5px; gap: 2px; border-right: 1px solid var(--bg-panel); overflow-y: auto; }
.rail button { flex: none; }
.rail button:first-child { margin-bottom: 6px; }
.browser { flex: 1; }
.log-search { flex: none; margin: 3px 5px; }
.tree { padding: 5px; overflow: auto; }
.ref { width: max-content; min-width: 100%; height: 24px; padding: 0 9px; gap: 5px; justify-content: start; background: transparent; border: none; border-radius: 4px; }
.nested { padding-left: 18px; }
.head { padding-left: 27px; }
.name { padding-left: 46px; }
.ref.context { background: var(--bg-hover); }
.ref[aria-pressed=true] { background: var(--bg-active); color: #edf2ff; }
.ref svg { color: var(--text); }
.ref .current { color: #f0bd57; fill: #f0bd57; }
.ref .tag { color: #be93e9; }
p { color: var(--text-muted); text-align: center; }
</style>
