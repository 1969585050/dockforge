<script setup lang="ts">
import { computed, nextTick, ref, shallowRef, useTemplateRef, watch } from "vue";
import { ChevronDown, ChevronRight, ChevronsDownUp, ChevronsUpDown, Eye, FileX2, GitBranch, Plus, RefreshCw, Sparkles, Square, Undo2 } from "lucide-vue-next";
import { useCommitAi } from "../composables/useCommitAi";
import type { GitAction, GitOverview } from "../types/dockforge";
import { canCommit, canRollback, commitGroups, commitSelection, retainSelection } from "../utils/git";
import GitFile from "./GitFile.vue";

const props = defineProps<{
  repo: GitOverview | null;
  visible: boolean;
  dirty: boolean;
  busy: boolean;
  error: string;
  run: (action: GitAction) => Promise<boolean>;
}>();
const emit = defineEmits<{ refresh: []; push: []; operation: [path?: string]; rollback: [paths: string[]]; contextMenu: [event: MouseEvent, path: string] }>();
const preview = defineModel<string>("preview", { required: true });
const selected = ref<string[]>([]);
const message = shallowRef("");
const editor = useTemplateRef<HTMLTextAreaElement>("editor");
const amend = shallowRef<{ head: string; draft: string }>();
const collapsed = ref(new Set(["未进行版本管理的文件"]));
const showIgnored = shallowRef(false);
const groups = computed(() => {
  const groups = commitGroups(props.repo?.changes ?? []);
  const ignored = props.repo?.ignored ?? [];
  if (showIgnored.value && ignored.length) {
    groups.push({ title: "已忽略的文件", paths: [], files: ignored.map(path => ({ path, status: "!", sensitive: false })) });
  }
  return groups;
});
const checked = computed(() => new Set(selected.value));
const selection = computed(() => commitSelection(props.repo?.changes ?? [], checked.value));
const {
  automatic, available, excluded, generating, error: aiError, canRestore, generate, stop, edited, restore,
} = useCommitAi(props, message, () => selection.value.files, () => !!amend.value);
const aiHint = computed(() => {
  if (props.dirty) return "请先保存编辑器中的更改";
  if (!available.value) return "请勾选可供 AI 分析的非敏感文件";
  return "将所选文件的变更发送给 AI 助手中设置的模型，跳过敏感文件。发送前请检查凭据。";
});
const counts = computed(() => selection.value.counts);
const protectedPaths = computed(() => selection.value.files.filter(f => f.sensitive).map(f => f.path));
const confirmed = shallowRef(false);
watch(protectedPaths, () => { confirmed.value = false; });
const previewable = computed(() => selection.value.files.find(f => !f.sensitive)?.path);
const rollbackable = computed(() => props.repo?.changes.filter(canRollback) ?? []);
const toTrack = computed(() => {
  if (selection.value.untracked.length) return selection.value.untracked;
  const active = props.repo?.changes.find(f => f.path === preview.value);
  return active?.status === "?" && canCommit(active) ? [active.path] : [];
});
const ready = computed(() => !generating.value && !props.busy && !props.error && !props.repo?.operation && !props.repo?.hasConflicts &&
  !!message.value.trim() && (!!selection.value.files.length || !!amend.value) &&
  (!protectedPaths.value.length || confirmed.value));

function focusCommit(path?: string) {
  if (props.repo?.operation) return emit("operation", path);
  const files = props.repo?.changes ?? [];
  if (path) {
    const group = groups.value.find(g => g.files.some(f => f.path === path && canCommit(f)));
    selected.value = group ? [path] : [];
    if (group) collapsed.value.delete(group.title);
    preview.value = "";
  } else if (!selected.value.length) {
    selected.value = files.filter(f => f.status !== "?" && !f.sensitive && canCommit(f)).map(f => f.path);
  }
  editor.value?.focus();
  editor.value?.select();
}

function toggleAmend() {
  if (amend.value) {
    message.value = amend.value.draft;
    amend.value = undefined;
  } else if (props.repo?.head && props.repo.lastMessage != null) {
    amend.value = { head: props.repo.head, draft: message.value };
    message.value = props.repo.lastMessage;
    void nextTick(() => editor.value?.select());
  }
}

watch([() => props.repo?.head, () => props.repo?.branch], () => {
  if (amend.value) toggleAmend();
  selected.value = [];
  preview.value = "";
});

function openRollback() {
  const paths = rollbackable.value.filter(f => checked.value.has(f.path)).map(f => f.path);
  if (!paths.length && rollbackable.value.some(f => f.path === preview.value)) paths.push(preview.value);
  emit("rollback", paths);
}

function trackSelection() {
  if (toTrack.value.length) void props.run({ kind: "track", paths: toTrack.value });
}
function commitAndPush() {
  if (ready.value && props.repo?.branch) void commit(true);
  else editor.value?.focus();
}
defineExpose({ focusCommit, openRollback, trackSelection, commitAndPush });

watch(() => props.repo?.changes, (next = [], previous = []) => {
  selected.value = retainSelection(selected.value, previous, next);
  if (preview.value && !next.some(file => file.path === preview.value && !file.sensitive)) preview.value = "";
});

function toggleGroup(title: string) {
  if (!collapsed.value.delete(title)) collapsed.value.add(title);
}

function selectGroup(paths: string[], add: boolean) {
  const next = new Set(selected.value);
  for (const path of paths) {
    if (add) next.add(path);
    else next.delete(path);
  }
  selected.value = [...next];
}

async function commit(push = false) {
  if (!ready.value) return;
  const files = selection.value.files.map(f => f.sensitive ? { ...f, confirmed: confirmed.value } : f);
  const text = message.value.trim();
  if (await props.run({ kind: "commit", files, message: text, amend: amend.value?.head })) {
    amend.value = undefined;
    message.value = automatic.value ? "" : text;
    selected.value = [];
    preview.value = "";
    if (push) emit("push");
  }
}
</script>

<template>
  <aside class="sidebar" aria-label="提交">
    <div class="sidebar-head">
      <strong>提交</strong>
      <span v-if="selected.length">{{ selected.length }} 个已选</span>
    </div>
    <button v-if="repo?.operation" class="btn-sm operation" :disabled="busy" @click="emit('operation')">
      {{ repo.hasConflicts ? "解决冲突…" : repo.operation.kind === "rebase" ? "继续变基…" : "继续合并…" }}
    </button>
    <div v-else class="actions">
      <button class="btn-ghost btn-icon" :disabled="busy" title="刷新更改" @click="emit('refresh')"><RefreshCw :size="14" /></button>
      <button class="btn-ghost btn-icon" :disabled="busy || !rollbackable.length || repo?.hasConflicts"
        title="回滚更改… (Ctrl+Alt+Z)" @click="openRollback"><Undo2 :size="15" /></button>
      <button class="btn-ghost btn-icon" :disabled="busy || !toTrack.length"
        title="添加到 Git (Ctrl+Alt+A)" @click="trackSelection"><Plus :size="15" /></button>
      <button class="btn-ghost btn-icon" :disabled="!previewable && !preview" title="查看所选文件差异"
        @click="preview = preview ? '' : previewable ?? ''"><Eye :size="15" /></button>
      <button class="btn-ghost btn-icon" :aria-pressed="showIgnored" title="显示已忽略的文件"
        @click="showIgnored = !showIgnored"><FileX2 :size="15" /></button>
      <button class="btn-ghost btn-icon" title="全部展开" @click="collapsed.clear()"><ChevronsUpDown :size="14" /></button>
      <button class="btn-ghost btn-icon" title="全部折叠" @click="collapsed = new Set(groups.map(g => g.title))"><ChevronsDownUp :size="14" /></button>
    </div>
    <div v-if="error" class="empty-state">{{ error }}</div>
    <div v-else-if="!repo?.initialized" class="empty-state">
      <GitBranch :size="24" />
      <span>所有项目共用一个仓库</span>
      <button class="btn-primary btn-sm" :disabled="busy || !repo" @click="run({ kind: 'init' })">创建 Git 仓库</button>
    </div>
    <template v-else>
      <div class="changes">
        <section v-for="group in groups" :key="group.title">
          <div class="group">
            <button class="btn-ghost" :aria-expanded="!collapsed.has(group.title)" :aria-label="group.title" @click="toggleGroup(group.title)">
              <component :is="collapsed.has(group.title) ? ChevronRight : ChevronDown" :size="14" />
            </button>
            <input v-if="group.files[0].status !== '!' && !repo.operation" type="checkbox" :aria-label="'选择' + group.title" :disabled="busy || !group.paths.length"
              :checked="!!group.paths.length && group.paths.every(path => checked.has(path))"
              :indeterminate="group.paths.some(path => checked.has(path)) && group.paths.some(path => !checked.has(path))"
              @change="selectGroup(group.paths, ($event.target as HTMLInputElement).checked)" />
            <button class="btn-ghost" @click="toggleGroup(group.title)">
              {{ group.title }} <span>{{ group.files.length }} 个文件</span>
            </button>
          </div>
          <div v-if="!collapsed.has(group.title)">
            <div v-for="file in group.files" :key="file.path" class="change" :class="{ current: preview === file.path }"
              @contextmenu.prevent.stop="emit('contextMenu', $event, file.path)">
              <input v-if="file.status !== '!' && !repo.operation" v-model="selected" type="checkbox" :aria-label="file.path" :value="file.path"
                :disabled="busy || !canCommit(file)" />
              <button class="btn-ghost" :title="file.path"
                @click="file.status === 'U' ? emit('operation', file.path) : file.status === '!' || file.sensitive || file.path.endsWith('/') ? emit('contextMenu', $event, file.path) : preview = file.path">
                <GitFile :file="file" with-path />
              </button>
            </div>
          </div>
        </section>
        <div v-if="!groups.length" class="empty-state">工作区干净</div>
      </div>
      <form v-if="!repo.operation" @submit.prevent="commit()">
        <div class="summary">
          <label class="checkbox-row" :title="repo.lastMessage || '当前分支尚无提交'">
            <input type="checkbox" :checked="!!amend" :disabled="busy || !repo.head || repo.lastMessage == null"
              @change="toggleAmend" /> 修正
          </label>
          <label class="checkbox-row auto-fill" title="仅本次打开面板有效。勾选变更后自动发送给已配置的 AI 模型，保留手写内容。">
            <input v-model="automatic" type="checkbox" :disabled="busy || repo.hasConflicts" /> AI 自动填写
          </label>
          <span v-if="counts.added > selection.untracked.length" data-git-status="A">{{ counts.added - selection.untracked.length }} 已添加</span>
          <span v-if="counts.modified" data-git-status="M">{{ counts.modified }} 已修改</span>
          <span v-if="counts.deleted">{{ counts.deleted }} 已删除</span>
        </div>
        <div v-if="selection.untracked.length" class="amend-note">
          提交时将添加 {{ selection.untracked.length }} 个已勾选的未跟踪文件
        </div>
        <div v-if="amend" class="amend-note">
          将替换上次提交 {{ amend.head.slice(0, 8) }}。若已推送，远程历史会分叉。
        </div>
        <span v-if="repo.hasConflicts" class="conflict">存在尚未解决的冲突</span>
        <label v-if="protectedPaths.length" class="checkbox-row amend-note" :title="protectedPaths.join('\n')">
          <input type="checkbox" v-model="confirmed" :disabled="busy" />
          确认将 {{ protectedPaths.length }} 个敏感文件的更改写入 Git 历史
        </label>
        <div v-if="excluded" class="ai-note">AI 已跳过 {{ excluded }} 个敏感文件或环境文件</div>
        <div v-if="aiError" class="ai-error" role="alert">{{ aiError }}</div>
        <textarea ref="editor" v-model="message" :placeholder="generating ? '正在生成提交信息…' : '提交信息'" aria-label="提交信息"
          :disabled="busy" rows="3" @input="edited" @keydown.ctrl.enter.prevent.exact="commit()" />
        <div class="buttons">
          <button class="btn-primary btn-sm" :disabled="!ready" title="Ctrl+Enter">{{ amend ? "修正提交" : "提交" }}</button>
          <button type="button" class="btn-sm" :disabled="!ready || !repo.branch" title="Ctrl+Alt+K" @click="commitAndPush">
            {{ amend ? "修正提交并推送…" : "提交并推送…" }}
          </button>
          <div class="ai-actions">
            <button v-if="canRestore && !generating" type="button" class="btn-ghost btn-icon" :disabled="busy"
              title="撤销 AI 填写" aria-label="撤销 AI 填写" @click="restore"><Undo2 :size="14" /></button>
            <button v-if="generating" type="button" class="btn-sm ai-stop" title="停止生成" @click="stop">
              <Square :size="11" fill="currentColor" /> 停止
            </button>
            <button v-else type="button" class="btn-sm ai-generate" :disabled="!available" :title="aiHint" @click="generate">
              <Sparkles :size="14" /> {{ canRestore ? "重新生成" : amend ? "AI 补充" : message.trim() ? "AI 重写" : "AI 生成" }}
            </button>
          </div>
        </div>
      </form>
    </template>
  </aside>
</template>

<style scoped>
.sidebar { overflow-y: auto; }
.operation { margin: 5px 8px 8px; color: #efb373; background: #b0802d20; }
.actions { display: flex; padding: 4px 6px; gap: 2px; }
.actions button[aria-pressed=true] { color: #7aa5fa; background: var(--accent-bg); }
.changes { flex: 1; min-height: 72px; overflow: auto; padding: 0 6px; }
.changes section { width: max-content; min-width: 100%; }
.group, .change { display: flex; align-items: center; height: 25px; gap: 4px; border-radius: 4px; }
.group span, .sidebar-head span { color: var(--text-muted); font-size: 12px; }
.change { padding-left: 42px; }
.changes button { padding: 2px; justify-content: flex-start; font-size: 12.5px; border: none; }
.changes button:last-child { flex: 1; }
.group:hover, .change:hover { background: var(--bg-hover); }
.current, .group:focus-within { background: var(--bg-active); }
.conflict { color: var(--danger); }
form { flex: none; padding: 8px; border-top: 1px solid var(--border); }
.summary, .buttons { display: flex; flex-wrap: wrap; align-items: center; gap: 5px; }
.summary { color: var(--text-muted); font-size: 12px; margin-bottom: 7px; }
.summary .checkbox-row { gap: 5px; }
.auto-fill { margin-right: auto; margin-left: 6px; }
.auto-fill:has(:checked) { color: #a6c8ff; }
.buttons button { padding-inline: 7px; }
.ai-actions { display: flex; align-items: center; gap: 2px; margin-left: auto; }
.buttons .btn-icon { padding: 0; }
.ai-generate, .ai-stop { gap: 4px; color: #a6c8ff; background: var(--accent-bg); border-color: #36547a; }
.ai-note, .ai-error { margin-bottom: 6px; font-size: 12px; color: var(--text-muted); overflow-wrap: anywhere; }
.ai-error { color: #f4a2a5; }
.amend-note { margin-bottom: 6px; color: #edab68; font-size: 12px; }
textarea { width: 100%; resize: none; margin-bottom: 4px; }
</style>
