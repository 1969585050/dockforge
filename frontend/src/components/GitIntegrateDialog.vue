<script setup lang="ts">
import { computed, ref } from "vue";
import { GitBranch, Info, TriangleAlert } from "lucide-vue-next";
import type { GitAction, GitIntegrationMethod, GitOverview, GitSource } from "../types/dockforge";
import GitDialog from "./GitDialog.vue";

const props = defineProps<{
  repo: GitOverview;
  busy: boolean;
  initial: GitIntegrationMethod;
  source?: GitSource;
  run: (action: GitAction) => Promise<boolean>;
}>();
const emit = defineEmits<{ close: [] }>();
const { branch, head } = props.repo;
const pull = props.source?.kind === "pull";
const method = ref(props.initial);
const noFf = ref(false);
const sources = computed<GitSource[]>(() => pull
  ? props.repo.remotes.map(({ name }) => ({ kind: "pull", name }))
  : [
      ...props.repo.branches.filter(n => n !== branch).map(name => ({ kind: "local" as const, name })),
      ...(props.repo.remoteBranches ?? []).map(name => ({ kind: "remote" as const, name })),
    ]);
const source = ref(props.source ?? sources.value.find(s => s.kind === "remote" && s.name === props.repo.upstream) ?? sources.value[0]);
const name = computed(() => source.value?.name || "");
const target = computed(() => {
  if (!pull) return name.value;
  return props.repo.upstream?.startsWith(name.value + "/") ? props.repo.upstream : name.value + "/" + branch;
});
const currentRemote = computed(() => pull && name.value === props.repo.defaultRemote);
const diverged = computed(() => currentRemote.value && props.repo.ahead > 0 && props.repo.behind > 0);
const stale = computed(() => branch !== props.repo.branch || head !== props.repo.head ||
  !sources.value.some(s => s.kind === source.value?.kind && s.name === name.value));
const dirty = computed(() => method.value !== "fastForward" && props.repo.changes.some(c => c.status !== "?"));
const blocked = computed(() => props.busy || !branch || stale.value || dirty.value || props.repo.hasConflicts || !!props.repo.operation);
const rebase = computed(() => method.value === "rebase");
const title = computed(() => pull ? "拉取当前分支" : rebase.value ? "变基当前分支" : "合并到当前分支");
async function submit() {
  if (blocked.value || !branch || !source.value) return;
  const mode = method.value === "merge" && noFf.value ? "mergeCommit" : method.value;
  if (await props.run({ kind: "integrate", branch, head, source: source.value, method: mode })) emit("close");
}
</script>

<template>
  <GitDialog :title="title" :width="490" :busy="busy" @close="emit('close')">
    <div class="modal-body">
      <div class="target">
        <GitBranch :size="15" />
        <strong :title="target">{{ rebase ? branch : target }} → {{ rebase ? target : branch }}</strong>
        <span v-if="currentRemote && repo.behind">{{ repo.behind }} 个待拉取</span>
      </div>
      <label class="source">
        {{ pull ? '拉取来源' : rebase ? '变基到' : '合并来源' }}
        <select v-model="source" :disabled="busy" :aria-label="pull ? '拉取来源' : '选择分支'">
          <option v-for="item in sources" :key="item.kind + item.name" :value="item">
            {{ item.name }}{{ item.kind === 'local' ? '（本地）' : item.kind === 'remote' ? '（远程）' : '' }}
          </option>
        </select>
      </label>
      <fieldset v-if="head" :disabled="busy">
        <label v-if="pull"><input v-model="method" type="radio" value="fastForward" />仅快进</label>
        <label><input v-model="method" type="radio" value="merge" />合并</label>
        <label><input v-model="method" type="radio" value="rebase" />变基</label>
      </fieldset>
      <div v-if="method === 'merge'">
        <p>将 {{ target }} 合入 {{ branch }}，保留双方提交历史。</p>
        <label class="checkbox-row"><input v-model="noFf" type="checkbox" :disabled="busy" />即使可以快进，也创建合并提交（--no-ff）</label>
      </div>
      <p v-else-if="rebase" class="warning"><TriangleAlert :size="15" />将 {{ branch }} 的独有提交逐个重放到 {{ target }} 上。提交编号会改变，请避免变基已共享的提交。</p>
      <p v-else-if="!head"><Info :size="15" />当前分支尚无提交，首次拉取只允许快进更新。</p>
      <p v-else-if="diverged" class="warning" role="status"><TriangleAlert :size="15" />分支已分叉，本地有 {{ repo.ahead }} 个独有提交，远程有 {{ repo.behind }} 个。要整合双方更改，请选择合并或变基。</p>
      <p v-else><Info :size="15" />仅快进更新。若分支已分叉，拉取会停止。</p>
      <p v-if="!sources.length" class="warning">请先新建本地分支或提取远程分支。</p>
      <p v-else-if="stale" class="warning">分支已变化，请重新选择。</p>
      <p v-else-if="dirty" class="warning">工作区有未提交的更改。请先提交或回滚已跟踪文件的更改。</p>
    </div>
    <template #footer>
      <button class="btn-primary" :disabled="blocked" @click="submit">
        {{ busy ? '正在处理…' : pull ? '拉取' : rebase ? '变基' : '合并' }}
      </button>
      <button :disabled="busy" @click="emit('close')">取消</button>
    </template>
  </GitDialog>
</template>

<style scoped>
.target, .source, fieldset, label, p { display: flex; align-items: center; gap: 8px; margin: 0; }
.target { background: var(--bg-panel); border-radius: 5px; padding: 9px 10px; color: #93bbff; }
.target strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.target span { margin-left: auto; flex: none; font-size: 12px; }
select { flex: 1; min-width: 0; }
fieldset { gap: 20px; border: 0; padding: 0; }
p { color: var(--text-muted); font-size: 12px; line-height: 1.7; align-items: flex-start; overflow-wrap: anywhere; }
.checkbox-row { margin-top: 6px; font-size: 12px; }
.warning { color: #edab68; }
svg { flex: none; }
p svg { margin-top: 3px; }
</style>
