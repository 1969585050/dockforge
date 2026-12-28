<script setup lang="ts">
import { computed, shallowRef } from "vue";
import type { GitAction, GitLogEntry, GitOverview } from "../types/dockforge";
import GitDialog from "./GitDialog.vue";

const props = defineProps<{
  repo: GitOverview;
  commits: GitLogEntry[];
  busy: boolean;
  run: (action: GitAction) => Promise<boolean>;
}>();
const emit = defineEmits<{ close: [] }>();
const { branch, head } = props.repo;
const message = shallowRef([...props.commits].reverse()
  .map(c => [c.subject, c.body].filter(Boolean).join("\n\n")).join("\n\n"));
const stale = computed(() => props.repo.branch !== branch || props.repo.head !== head ||
  !!props.repo.operation || props.repo.hasConflicts);
const blocked = computed(() => props.busy || stale.value || !message.value.trim());

async function submit() {
  if (blocked.value || !head || !branch) return;
  const ok = await props.run({
    kind: "squash", branch, head, commits: props.commits.map(c => c.hash), message: message.value.trim(),
  });
  if (ok) emit("close");
}
</script>

<template>
  <GitDialog title="压缩提交" :busy="busy" :width="510" @close="emit('close')">
    <div class="squash">
      <strong>{{ branch }} · 将 {{ commits.length }} 条提交合为 1 条</strong>
      <div class="commits">
        <div v-for="c in commits" :key="c.hash" :title="c.subject">
          <code>{{ c.hash.slice(0, 8) }}</code>{{ c.subject }}
        </div>
      </div>
      <label for="squash-message">提交信息</label>
      <textarea id="squash-message" v-model="message" rows="5" :disabled="busy" @keydown.ctrl.enter.prevent="submit" />
      <p v-if="stale" class="error" role="alert">分支状态已变化，请关闭后重新选择。</p>
      <p v-else>将改写所选提交及后续提交的哈希，原签名不会保留。若已推送，本地与远程分支会分叉。此操作仅修改本地历史。</p>
    </div>
    <template #footer>
      <button class="btn-primary" :disabled="blocked" @click="submit">压缩提交</button>
      <button :disabled="busy" @click="emit('close')">取消</button>
    </template>
  </GitDialog>
</template>

<style scoped>
.squash { display: grid; gap: 8px; padding: 8px 15px 12px; overflow: auto; }
.commits { max-height: 20vh; overflow: auto; padding: 5px 8px; border-radius: 5px; background: var(--bg-panel); }
.commits div { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; line-height: 24px; }
code { color: #8eb6ff; margin-right: 10px; }
textarea { width: 100%; resize: vertical; min-height: 76px; }
p { color: #ddb779; font-size: 12px; margin: 0; line-height: 1.65; }
.error { color: var(--danger); }
</style>
