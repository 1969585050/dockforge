<script setup lang="ts">
import { computed, ref } from "vue";
import type { GitAction, GitOverview } from "../types/dockforge";
import { canRollback } from "../utils/git";
import GitDialog from "./GitDialog.vue";
import GitFile from "./GitFile.vue";

const props = defineProps<{
  repo: GitOverview;
  initial: string[];
  busy: boolean;
  run: (action: GitAction) => Promise<boolean>;
}>();
const emit = defineEmits<{ close: [] }>();
const { head, changes } = props.repo;
const files = changes.filter(canRollback);
const checked = ref(new Set(props.initial));
const selected = computed(() => files.filter(file => checked.value.has(file.path)));
const discarded = computed(() => selected.value.filter(f => !f.status.startsWith("A") && !f.untracking).length);
const disabled = computed(() => props.busy || props.repo.hasConflicts || !selected.value.length || props.repo.head !== head);

async function rollback() {
  if (disabled.value) return;
  if (await props.run({ kind: "rollback", head, files: selected.value })) emit("close");
}
</script>

<template>
  <GitDialog title="回滚更改" :busy="busy" :width="470" @close="emit('close')">
    <div class="rollback">
      <label class="checkbox-row">
        <input type="checkbox" :disabled="busy" :checked="selected.length === files.length"
          :indeterminate="!!selected.length && selected.length < files.length"
          @change="checked = new Set(($event.target as HTMLInputElement).checked ? files.map(f => f.path) : [])" />
        更改 · 已选 {{ selected.length }} / {{ files.length }}
      </label>
      <div class="list">
        <label v-for="file in files" :key="file.path" :title="file.path">
          <input v-model="checked" type="checkbox" :value="file.path" :disabled="busy" :aria-label="file.path" />
          <GitFile :file="file" with-path />
        </label>
      </div>
      <p v-if="repo.head !== head" role="alert">分支已变化，请重新选择文件。</p>
      <p v-else-if="discarded" role="alert">将 {{ discarded }} 个文件恢复到最近一次提交，未提交的修改将丢失。</p>
      <p v-if="selected.length > discarded">新增及取消跟踪的文件只撤销暂存，保留本地内容。</p>
    </div>
    <template #footer>
      <button :class="discarded ? 'btn-danger' : 'btn-primary'" :disabled="disabled" @click="rollback">回滚</button>
      <button :disabled="busy" @click="emit('close')">取消</button>
    </template>
  </GitDialog>
</template>

<style scoped>
.rollback { padding: 12px; }
.list { margin-top: 8px; min-height: 84px; max-height: 42vh; overflow: auto; border: 1px solid var(--border); padding: 4px; }
.list label { display: flex; align-items: center; gap: 6px; width: max-content; min-width: 100%; padding: 5px 6px; border-radius: 4px; }
.list label:hover { background: var(--bg-hover); }
p { font-size: 12px; margin: 10px 0 0; }
[role=alert] { color: #edab68; }
</style>
