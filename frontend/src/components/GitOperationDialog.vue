<script setup lang="ts">
import { computed, ref, shallowRef, watch } from "vue";
import { CheckCircle2, FileWarning, GitBranch, LockKeyhole, RefreshCw, TriangleAlert } from "lucide-vue-next";
import { api } from "../api/tauri";
import type { GitAction, GitConflictFile, GitOperation, GitOperationStep, GitOverview, GitResolution } from "../types/dockforge";
import { containsMarkers } from "../utils/gitMerge";
import GitDialog from "./GitDialog.vue";
import GitMergeEditor from "./GitMergeEditor.vue";

const props = defineProps<{
  repo: GitOverview;
  operation: GitOperation;
  initialPath?: string;
  busy: boolean;
  run: (action: GitAction) => Promise<boolean>;
}>();
const emit = defineEmits<{ close: []; refresh: [] }>();
const conflicts = computed(() => props.repo.changes.filter(c => c.status === "U"));
const name = computed(() => props.operation.kind === "rebase" ? "变基" : props.operation.kind === "merge" ? "合并" : "");
const title = computed(() => name.value ? name.value + (conflicts.value.length ? " · 解决冲突" : " · 继续") : "解决冲突");
const path = ref(props.initialPath ?? "");
const file = shallowRef<GitConflictFile>();
const loading = ref(false);
const error = ref("");
const editing = ref(false);
const result = ref("");
const refresh = ref(0);
type Warning = "abort" | "skip" | "mine" | "theirs" | "discard";
const pending = ref<Warning>();
const reload = () => { refresh.value++; emit("refresh"); };
const original = computed(() => file.value?.result?.replace(/\r\n/g, "\n") ?? "");
const dirty = computed(() => editing.value && result.value !== original.value);
const markers = computed(() => containsMarkers(result.value));
const deleting = computed(() => pending.value === "mine" ? file.value?.mineDeleted : pending.value === "theirs" && file.value?.theirsDeleted);
const stale = computed(() => editing.value && !conflicts.value.some(c => c.path === path.value));

watch(conflicts, list => {
  if (!editing.value && !list.some(c => c.path === path.value)) path.value = list[0]?.path ?? "";
}, { immediate: true });

watch([path, refresh, () => props.operation.token], async ([selected], old, onCleanup) => {
  pending.value = undefined;
  if (editing.value && old[0] === selected) return;
  file.value = undefined;
  error.value = "";
  loading.value = !!selected;
  if (!selected) return;
  let cancelled = false;
  onCleanup(() => { cancelled = true; });
  try {
    const snapshot = await api.gitConflictFile(selected);
    if (!cancelled) file.value = snapshot;
  } catch (err) {
    if (!cancelled) error.value = String(err);
  } finally {
    if (!cancelled) loading.value = false;
  }
}, { immediate: true });

function edit() {
  result.value = original.value;
  editing.value = true;
}
function back() {
  editing.value = false;
  pending.value = undefined;
  if (!conflicts.value.some(c => c.path === path.value)) path.value = conflicts.value[0]?.path ?? "";
  else refresh.value++;
}
function close() {
  if (pending.value) pending.value = undefined;
  else if (dirty.value) pending.value = "discard";
  else if (editing.value) back();
  else emit("close");
}
async function resolve(choice: GitResolution) {
  if (!file.value || props.busy || stale.value || (choice === "edited" && markers.value)) return;
  const { version, path: current } = file.value;
  if (await props.run({ kind: "resolve", choice, path: current, version,
    content: choice === "edited" ? result.value : undefined, confirmed: pending.value === choice })) {
    back();
  }
}
async function advance(step: GitOperationStep) {
  if (props.busy) return;
  await props.run({ kind: "sequence", token: props.operation.token, step });
  pending.value = undefined;
}
function confirm() {
  const action = pending.value;
  if (action === "discard") back();
  else if (action === "abort" || action === "skip") void advance(action);
  else if (action) void resolve(action);
}
</script>

<template>
  <GitDialog :title="editing ? '合并 · ' + path : title" :width="editing ? 1520 : 720" :busy="busy || loading" @close="close">
    <div v-if="editing && file" class="editor-body">
      <GitMergeEditor v-model="result" :file="file" :busy="busy || !!pending" />
    </div>
    <section v-else class="review" :inert="!!pending">
      <div class="status">
        <GitBranch :size="15" /><strong>{{ operation.branch ?? 'HEAD' }}</strong>
        <code v-if="operation.commit" :title="operation.commit">{{ operation.commit.slice(0, 8) }}</code>
        <span v-if="operation.current && operation.total">第 {{ operation.current }} / {{ operation.total }} 个提交</span>
        <span class="spacer" />
        <span v-if="conflicts.length" class="warning">{{ conflicts.length }} 个文件有冲突</span>
        <button class="btn-ghost btn-icon" title="刷新冲突" :disabled="busy || loading" @click="reload"><RefreshCw :size="14" /></button>
      </div>
      <template v-if="conflicts.length">
        <div class="files" role="listbox" aria-label="冲突文件">
          <button v-for="item in conflicts" :key="item.path" class="btn-ghost" role="option" :disabled="busy"
            :aria-selected="path === item.path" @click="path = item.path"
            @dblclick="file?.path === item.path && file.result !== null && edit()">
            <component :is="item.sensitive ? LockKeyhole : FileWarning" :size="15" />
            <span :title="item.path">{{ item.path }}</span>
            <small v-if="item.sensitive">敏感文件</small>
          </button>
        </div>
        <p v-if="error" class="warning" role="alert">{{ error }}</p>
        <p v-else-if="loading">正在读取冲突版本…</p>
        <template v-else-if="file">
          <p v-if="file.sensitive" class="warning">敏感文件不显示内容。选择版本后需要确认，文件可能被写入提交历史。</p>
          <p v-else-if="file.result === null">二进制、超过 1 MiB 或工作区已删除的文件可选择整份版本。</p>
          <p v-else-if="file.reversed">你的版本是当前重放的本地提交，对方版本是已更新的变基目标。</p>
          <p v-else>选择整份文件版本，或打开三栏编辑器逐段合并。应用后只暂存该文件。</p>
          <div class="row">
            <button :disabled="busy" @click="pending = 'mine'">采用你的版本{{ file.mineDeleted ? '（删除）' : '' }}</button>
            <button :disabled="busy" @click="pending = 'theirs'">采用对方版本{{ file.theirsDeleted ? '（删除）' : '' }}</button>
            <span class="spacer" />
            <button class="btn-primary" :disabled="busy || file.result === null" @click="edit">合并…</button>
          </div>
        </template>
      </template>
      <div v-else class="ready">
        <CheckCircle2 :size="24" />
        <strong>所有冲突均已解决</strong>
        <span>{{ operation.kind === "merge" ? "继续后，Git 将用已暂存的结果完成合并提交。" : "继续后，Git 将重放剩余提交。如再有冲突，会在此暂停。" }}</span>
      </div>
    </section>
    <div v-if="pending" class="confirm" role="alert">
      <TriangleAlert :size="16" />
      <span v-if="pending === 'discard'">放弃尚未应用的编辑并返回文件列表？</span>
      <span v-else-if="pending === 'skip'">跳过当前提交？该提交的改动和本次冲突处理结果将被丢弃。</span>
      <span v-else-if="pending === 'abort'">中止{{ name }}并恢复操作前的分支？进行中的解决结果和操作期间的修改可能丢失。</span>
      <span v-else>{{ deleting ? '确认删除并暂存' : pending === 'mine' ? '用你的版本覆盖并暂存' : '用对方版本覆盖并暂存' }} {{ path }}？</span>
    </div>
    <template #footer>
      <template v-if="pending">
        <button :class="deleting || ['abort', 'skip', 'discard'].includes(pending) ? 'btn-danger' : 'btn-primary'"
          :disabled="busy" @click="confirm">确认</button>
        <button :disabled="busy" @click="pending = undefined">取消</button>
      </template>
      <template v-else-if="editing">
        <span v-if="stale || markers" class="warning">{{ stale ? '文件状态已变化，请返回列表刷新' : '请处理剩余冲突标记' }}</span>
        <span class="spacer" />
        <button class="btn-primary" :disabled="busy || markers || stale" @click="resolve('edited')">应用并暂存</button>
        <button :disabled="busy" @click="close">返回</button>
      </template>
      <template v-else>
        <button v-if="name" class="btn-ghost danger" :disabled="busy || loading" @click="pending = 'abort'">中止{{ name }}</button>
        <button v-if="operation.kind === 'rebase'" :disabled="busy || loading" @click="pending = 'skip'">跳过提交…</button>
        <span class="spacer" />
        <button v-if="name" class="btn-primary" :disabled="busy || !!conflicts.length || loading" @click="advance('continue')">继续{{ name }}</button>
        <button :disabled="busy" @click="close">稍后处理</button>
      </template>
    </template>
  </GitDialog>
</template>

<style scoped>
.editor-body { display: flex; flex-direction: column; height: min(71vh, 940px); min-height: 0; }
.review { padding: 4px 14px 14px; max-height: 63vh; overflow: auto; }
.row, .status, .confirm { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.spacer { flex: 1; }
.status { padding-bottom: 7px; color: var(--text-muted); font-size: 12px; }
.status strong { color: #a3c8ff; }
.files { border: 1px solid var(--border); border-radius: 5px; min-height: 120px; max-height: 30vh; overflow: auto; padding: 4px; }
.files button { display: flex; justify-content: flex-start; text-align: left; width: 100%; height: 27px; padding: 3px 6px; }
.files button[aria-selected=true] { background: var(--bg-active); color: #eef5ff; }
.files button span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.files svg, .danger { color: #ff8581; }
.files small, .warning, .confirm { color: #edab68; font-size: 12px; }
.confirm { padding: 9px 14px; background: #a374281c; overflow-wrap: anywhere; }
.confirm span { flex: 1; }
.ready { display: grid; justify-items: center; gap: 8px; padding: 25px 8px; }
.ready svg { color: #87c892; }
p, .ready span { margin: 10px 0; color: var(--text-muted); font-size: 12px; }
</style>
