<script setup lang="ts">
import { computed } from "vue";
import { FileCode2, FileText, FileSliders, LockKeyhole } from "lucide-vue-next";
import type { GitChange } from "../types/dockforge";

const props = defineProps<{ file: GitChange; withPath?: boolean }>();
const split = computed(() => props.file.path.lastIndexOf("/", props.file.path.length - 2) + 1);
const icon = computed(() => {
  if (props.file.sensitive) return LockKeyhole;
  if (/\.env|\.ya?ml$|\.toml$/.test(props.file.path)) return FileSliders;
  return /Dockerfile|\.(json|ts|vue|sh|js)$/.test(props.file.path) ? FileCode2 : FileText;
});
</script>

<template>
  <component :is="icon" :size="14" class="icon" />
  <span :data-git-status="file.status">{{ file.path.slice(split) || file.path }}</span>
  <span v-if="file.untracking" class="directory" title="仅从 Git 移除，保留本地文件">取消跟踪</span>
  <span v-if="file.sensitive" class="directory">敏感文件</span>
  <span v-else-if="withPath && split" class="directory">{{ file.path.slice(0, split - 1) }}</span>
</template>

<style scoped>
.icon { flex: none; color: #94a9c5; }
.directory { color: var(--text-muted); }
</style>
