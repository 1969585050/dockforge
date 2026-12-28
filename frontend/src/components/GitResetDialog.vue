<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { AlertTriangle, ArrowRight } from "lucide-vue-next";
import type { GitAction, GitCommit, GitOverview, GitResetMode } from "../types/dockforge";
import GitDialog from "./GitDialog.vue";

const props = defineProps<{
  repo: GitOverview;
  commit: GitCommit;
  busy: boolean;
  run: (action: GitAction) => Promise<boolean>;
}>();
const emit = defineEmits<{ close: [] }>();
const { branch, head } = props.repo;
const stale = computed(() => branch !== props.repo.branch || head !== props.repo.head);
const modes = [
  { value: "soft", name: "软重置", label: "Soft", hint: "保留暂存区和本地文件，撤回的提交保留为已暂存更改。" },
  { value: "mixed", name: "混合重置", label: "Mixed", hint: "保留本地文件，重置暂存区。新文件会变回未跟踪。" },
  { value: "hard", name: "硬重置", label: "Hard", hint: "暂存区和已跟踪文件恢复到目标版本，可能覆盖同名本地文件。" },
  { value: "keep", name: "保留", label: "Keep", hint: "保留本地修改。如果重置会覆盖这些修改，Git 将中止操作。" },
] as const;
const mode = ref<GitResetMode>("mixed");
const confirmed = ref(false);
watch(mode, () => { confirmed.value = false; });
const blocked = computed(() => props.busy || stale.value || (mode.value === "hard" && !confirmed.value));

async function reset() {
  if (!branch || !head || blocked.value) return;
  if (await props.run({ kind: "reset", branch, head, commit: props.commit.hash, mode: mode.value })) {
    emit("close");
  }
}
</script>

<template>
  <GitDialog title="将当前分支重置到此提交" :busy="busy" :width="514" @close="emit('close')">
    <div class="reset-body">
      <div class="destination">
        <strong>{{ branch }}</strong> <code>{{ head?.slice(0, 8) }}</code>
        <ArrowRight :size="14" /><code :title="commit.hash">{{ commit.hash.slice(0, 8) }}</code>
        <span :title="commit.subject">{{ commit.subject }}</span>
      </div>
      <p>作用于所有项目共用的本地仓库，远程分支不变。</p>
      <fieldset :disabled="busy">
        <label v-for="row in modes" :key="row.value" :class="{ chosen: mode === row.value }">
          <input v-model="mode" type="radio" name="reset-mode" :value="row.value" />
          <span>{{ row.name }} <small>{{ row.label }}</small></span>
          <span class="hint">{{ row.hint }}</span>
        </label>
      </fieldset>
      <div v-if="stale" class="warning" role="alert">分支已变化，请关闭后重新选择提交。</div>
      <label v-else-if="mode === 'hard'" class="warning">
        <input v-model="confirmed" type="checkbox" :disabled="busy" />
        <AlertTriangle :size="14" /> 我确认丢弃本地更改，未提交的内容可能无法恢复。
      </label>
    </div>
    <template #footer>
      <button :class="mode === 'hard' ? 'btn-danger' : 'btn-primary'" :disabled="blocked" @click="reset">重置</button>
      <button :disabled="busy" @click="emit('close')">取消</button>
    </template>
  </GitDialog>
</template>

<style scoped>
.reset-body { padding: 8px 16px 14px; max-height: 68vh; overflow: auto; }
.destination, .warning { display: flex; gap: 8px; align-items: center; }
.destination strong, .destination span { white-space: nowrap; text-overflow: ellipsis; overflow: hidden; }
.destination strong { max-width: 35%; flex: none; }
.destination code { color: #89b3f7; font-family: var(--font-mono); }
.destination svg { flex: none; }
p, .hint, small { color: var(--text-muted); font-size: 12px; }
p { margin: 6px 0 12px; }
fieldset { border: none; padding: 0; margin: 0; min-width: 0; }
fieldset label { display: grid; grid-template-columns: 16px 1fr; gap: 3px 6px; border-radius: 5px; padding: 7px; cursor: pointer; }
fieldset label:hover { background: var(--bg-panel); }
fieldset .chosen { background: var(--accent-bg); }
input { margin: 2px 0; accent-color: var(--accent); }
.hint { grid-column: 2; color: var(--text); }
.warning { margin-top: 10px; color: #ff9a92; }
</style>
