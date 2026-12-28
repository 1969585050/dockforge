<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, shallowRef, useTemplateRef, watch } from "vue";
import {
  ArrowDownLeft, ArrowUpRight, ChevronDown, Folder, GitBranch, GitMerge, History, Link2, Plus, TriangleAlert,
} from "lucide-vue-next";
import type { GitAction, GitAddPolicy, GitIntegrationMethod, GitOverview, GitSource } from "../types/dockforge";
import { api } from "../api/tauri";
import type { BranchRefresh } from "../composables/useBranchRefresh";
import type { LogRef } from "../utils/gitLog";
import GitBranchMenu from "./GitBranchMenu.vue";
import GitIntegrateDialog from "./GitIntegrateDialog.vue";
import GitOperationDialog from "./GitOperationDialog.vue";
import GitDialog from "./GitDialog.vue";
import GitRemotes from "./GitRemotes.vue";
import GitPushDialog from "./GitPushDialog.vue";

const props = defineProps<{
  repo: GitOverview | null;
  branchRefresh: BranchRefresh;
  busy: boolean;
  error: string;
  run: (action: GitAction) => Promise<boolean>;
}>();
const emit = defineEmits<{ refresh: []; commit: []; history: [] }>();
const addPolicy = defineModel<GitAddPolicy>("addPolicy", { required: true });
const anchor = useTemplateRef<HTMLElement>("anchor");
const menu = shallowRef(false);
const dialog = shallowRef<"remote" | "branch" | "worktree" | "revision" | "push" | "integrate" | "operation" | null>(null);
const input = shallowRef("");
const tracking = shallowRef<string>();
const start = shallowRef<LogRef>();
const directory = shallowRef("");
const baseHead = shallowRef("");
const duplicate = computed(() => props.repo?.branches.includes(input.value));
const source = shallowRef<GitSource>();
const conflictPath = shallowRef<string>();
const method = shallowRef<GitIntegrationMethod>("merge");
const operation = computed(() => props.repo?.operation);
const branchName = computed(() => props.repo?.initialized ? operation.value?.branch || props.repo.branch || "HEAD · " + (props.repo.head?.slice(0, 8) ?? "") : "Git");
const remote = computed(() => props.repo?.defaultRemote);
const conflictCount = computed(() => props.repo?.changes.filter(c => c.status === "U").length ?? 0);
function openOperation(path?: string) {
  conflictPath.value = path;
  if (operation.value) showDialog("operation");
}

watch(operation, (next, old) => {
  if (next && !old) openOperation();
  if (!next && dialog.value === "operation") dialog.value = null;
}, { immediate: true });

function integrate(mode: GitIntegrationMethod, from?: GitSource) {
  if (props.busy || !props.repo?.branch || operation.value) return;
  method.value = mode;
  source.value = from;
  showDialog("integrate");
}

function showDialog(kind: NonNullable<typeof dialog.value>) {
  menu.value = false;
  dialog.value = kind;
  input.value = "";
  tracking.value = undefined;
  start.value = undefined;
  directory.value = "";
  baseHead.value = props.repo?.head ?? "";
}

function revision(tag = "") {
  showDialog("revision");
  input.value = tag;
}

function newBranch(from?: LogRef) {
  if (!props.repo?.initialized || props.busy || operation.value || from?.kind === "tag") return;
  showDialog("branch");
  start.value = from;
}

function openPull(name = remote.value) {
  if (operation.value) return openOperation();
  if (props.busy || !props.repo?.branch) return;
  if (!name) showDialog("remote");
  else integrate("fastForward", { kind: "pull", name });
}

function openPush() {
  if (operation.value) return openOperation();
  if (props.busy || !props.repo?.branch) return;
  showDialog(remote.value ? "push" : "remote");
}
defineExpose({
  openPush, openPull, openOperation, checkout, integrate,
  newBranch, openRemotes: () => showDialog("remote"),
});

function checkout(upstream: string) {
  showDialog("branch");
  tracking.value = upstream;
  const prefix = props.repo?.remotes.map(r => r.name + "/")
    .filter(name => upstream.startsWith(name)).sort((a, b) => b.length - a.length)[0];
  input.value = upstream.slice(prefix?.length ?? 0);
}

async function submit() {
  const name = input.value.trim();
  if (!name || props.busy) return;
  let action: GitAction;
  if (dialog.value === "revision") action = { kind: "checkout", revision: name };
  else if (dialog.value === "worktree") {
    if (!directory.value || !baseHead.value || duplicate.value) return;
    action = { kind: "worktree", branch: name, head: baseHead.value, directory: directory.value };
  } else {
    if (duplicate.value) return;
    action = { kind: "switch", branch: name, create: true, tracking: tracking.value, start: start.value?.value };
  }
  if (await props.run(action)) dialog.value = null;
}

async function chooseDirectory() {
  const path = await api.pickDirectory("请选择项目库之外的空目录作为工作树");
  if (path) directory.value = path;
}

function closeOutside(e: MouseEvent) {
  if (!anchor.value?.contains(e.target as Node)) menu.value = false;
}

function escape(e: KeyboardEvent) {
  if (e.key === "Escape") {
    menu.value = false;
    if (!props.busy && dialog.value !== "operation") dialog.value = null;
  }
}

onMounted(() => {
  window.addEventListener("mousedown", closeOutside);
  window.addEventListener("keydown", escape);
});
onBeforeUnmount(() => {
  window.removeEventListener("mousedown", closeOutside);
  window.removeEventListener("keydown", escape);
});
</script>

<template>
  <div ref="anchor" class="popover-anchor git-toolbar">
    <button
      class="btn-ghost btn-sm branch-picker" title="Git 分支与远程仓库" :disabled="busy"
      :aria-expanded="menu" @click="menu = !menu; if (menu) branchRefresh.refresh()"
    >
      <GitBranch :size="15" />
      <span>{{ branchName }}</span>
      <ArrowUpRight v-if="remote && repo?.ahead" class="outgoing" :size="13" :stroke-width="3" aria-label="有提交可推送" />
      <ChevronDown :size="12" />
    </button>
    <button v-if="operation" class="btn-ghost btn-sm ongoing" :disabled="busy" @click="openOperation()">
      <TriangleAlert :size="14" />
      {{ operation.kind === 'rebase' ? '变基中' : operation.kind === 'merge' ? '合并中' : '解决冲突' }}
      <span v-if="conflictCount">· {{ conflictCount }} 个冲突</span>
      <span v-else>· 继续</span>
    </button>
    <template v-else-if="repo?.initialized">
      <button class="btn-ghost btn-icon" :class="{ incoming: repo.behind }" title="拉取当前分支" :disabled="busy || !repo.branch"
        aria-keyshortcuts="Control+T" @click="openPull()">
        <ArrowDownLeft :size="17" /><small v-if="repo.behind">{{ repo.behind }}</small>
      </button>
      <button class="btn-ghost btn-icon" title="推送当前分支" aria-keyshortcuts="Control+Shift+K" :disabled="busy || !repo.branch"
        @click="openPush">
        <ArrowUpRight :size="17" />
      </button>
    </template>
    <GitBranchMenu v-if="menu && repo?.initialized && !error && !operation" v-model:add-policy="addPolicy"
      :repo="repo" :run="run" :branch-refresh="branchRefresh" @close="menu = false" @pull="openPull" @push="openPush"
      @commit="emit('commit')" @history="emit('history')" @remotes="showDialog('remote')"
      @branch="newBranch" @worktree="showDialog('worktree')" @revision="revision"
      @track="checkout" @integrate="integrate" />
    <div v-else-if="menu" class="popover-menu git-menu" @click="menu = false">
      <div v-if="error" class="git-note">{{ error }}</div>
      <template v-else-if="operation">
        <button class="context-menu-item" @click="openOperation()"><GitMerge :size="14" /> 解决冲突、继续或中止…</button>
        <button class="context-menu-item" @click="emit('history')"><History :size="14" /> 显示 Git 日志</button>
      </template>
      <template v-else>
        <button class="context-menu-item" @click="emit('commit')"><Plus :size="14" /> 启用 Git 版本控制…</button>
        <button class="context-menu-item" @click="showDialog('remote')"><Link2 :size="14" /> 关联远程仓库…</button>
      </template>
    </div>
  </div>
  <GitRemotes v-if="dialog === 'remote'" :remotes="repo?.remotes ?? []" :busy="busy" :run="run" @close="dialog = null" />
  <GitPushDialog v-if="dialog === 'push' && repo" :repo="repo" :run="run" :busy="busy"
    @close="dialog = null" @history="emit('history')" />
  <GitIntegrateDialog v-if="dialog === 'integrate' && repo && !operation" :repo="repo"
    :initial="method" :source="source" :busy="busy" :run="run" @close="operation ? openOperation() : dialog = null" />
  <GitOperationDialog v-if="dialog === 'operation' && repo && operation" :repo="repo" :operation="operation"
    :initial-path="conflictPath" :busy="busy" :run="run" @refresh="emit('refresh')" @close="dialog = null" />
  <GitDialog v-if="dialog === 'branch' || dialog === 'worktree' || dialog === 'revision'"
    :title="dialog === 'revision' ? '签出标记或修订' : dialog === 'worktree' ? '新建工作树' : tracking ? '签出远程分支' : '新建分支'"
    :busy="busy" @close="dialog = null">
    <form id="git-target" class="modal-body" @submit.prevent="submit">
      <template v-if="dialog === 'revision'">
        <label for="git-input">标记或提交哈希</label>
        <input id="git-input" v-model.trim="input" type="text" list="git-tags" placeholder="选择标记或输入至少 7 位提交哈希" required />
        <datalist id="git-tags"><option v-for="tag in repo?.tags" :key="tag" :value="tag" /></datalist>
        <span>签出后会进入分离 HEAD 状态。要在此版本上继续工作，请新建分支。</span>
      </template>
      <template v-else>
        <label for="git-input">从 {{ tracking || start?.name || branchName }} {{ dialog === 'worktree' ? '创建独立工作树和新分支' : '创建并切换到' }}</label>
        <input id="git-input" v-model.trim="input" type="text" placeholder="分支名称" required />
        <span v-if="duplicate">本地分支已存在，请更换名称或直接切换到该分支。</span>
        <button v-if="dialog === 'worktree'" type="button" :title="directory" @click="chooseDirectory">
          <Folder :size="14" /><span class="folder-name">{{ directory || "选择项目库之外的空目录…" }}</span>
        </button>
      </template>
    </form>
    <template #footer>
      <button class="btn-primary" form="git-target"
        :disabled="busy || !input || (dialog !== 'revision' && duplicate) || (dialog === 'worktree' && !directory)">
        {{ dialog === 'revision' ? '签出' : dialog === 'worktree' ? '创建工作树' : '创建并切换' }}
      </button>
      <button :disabled="busy" @click="dialog = null">取消</button>
    </template>
  </GitDialog>
</template>

<style scoped>
.branch-picker[aria-expanded=true] { background: var(--bg-hover); color: #fff; }
.folder-name { min-width: 0; text-overflow: ellipsis; overflow: hidden; }
.git-toolbar { align-items: center; gap: 3px; min-width: 0; }
.branch-picker { min-width: 0; }
.branch-picker svg { flex: none; }
.branch-picker span { max-width: 22vw; overflow: hidden; text-overflow: ellipsis; }
.git-menu { left: 0; right: auto; min-width: 208px; max-width: 380px; max-height: 70vh; overflow: auto; }
.git-note { padding: 5px 10px; color: var(--text-muted); font-size: 12px; }
.incoming { color: #7aa5fa; }
button.incoming { width: auto; gap: 2px; padding-inline: 3px; }
.outgoing { color: #73b97a; }
.ongoing { color: #efb373; background: #b0802d20; }
</style>
