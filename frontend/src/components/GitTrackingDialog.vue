<script setup lang="ts">
import { computed, ref } from "vue";
import { CircleHelp } from "lucide-vue-next";
import type { GitAction, StackSummary } from "../types/dockforge";
import GitDialog from "./GitDialog.vue";

const props = defineProps<{
  action: Extract<GitAction, { kind: "track" | "untrack" }>;
  stacks: StackSummary[];
  busy: boolean;
}>();
const emit = defineEmits<{ answer: [accept: boolean, remember?: boolean] }>();
const remember = ref(false);
const adding = computed(() => props.action.kind === "track");
const files = computed(() => {
  const paths = props.action.kind === "track" ? props.action.paths : [props.action.path];
  return paths.map(path => {
    const [project, ...rest] = path.split("/");
    const root = props.stacks.find(stack => stack.name === project)?.path;
    return root ? [root, ...rest].join(root.includes("\\") ? "\\" : "/") : path;
  });
});
</script>

<template>
  <GitDialog :title="adding ? '将文件添加到 Git' : '取消跟踪'" :width="430" :busy="busy" @close="emit('answer', false)">
    <div class="prompt">
      <CircleHelp :size="24" />
      <div>
        {{ adding ? "是否将以下文件添加到 Git？" : "确定取消跟踪这个文件吗？" }}
        <div class="paths"><div v-for="file in files" :key="file">{{ file }}</div></div>
        <p v-if="adding">选择“取消”后，仍可在文件右键菜单中手动跟踪。</p>
        <p v-else>保留磁盘上的文件，移除暂存版本。已提交的文件会产生一条待提交的删除记录。</p>
      </div>
    </div>
    <template #footer>
      <label v-if="adding" class="checkbox-row">
        <input v-model="remember" type="checkbox" :disabled="busy" />不再询问
      </label>
      <button class="btn-primary" :disabled="busy" @click="emit('answer', true, remember)">
        {{ adding ? "添加" : "取消跟踪" }}
      </button>
      <button :disabled="busy" @click="emit('answer', false, remember)">取消</button>
    </template>
  </GitDialog>
</template>

<style scoped>
.prompt { display: grid; grid-template-columns: 24px 1fr; gap: 14px; padding: 14px 18px; }
.prompt svg { color: white; fill: #497de2; }
.paths { overflow-wrap: anywhere; max-height: 28vh; overflow: auto; margin-top: 4px; }
p { margin: 15px 0 0; color: var(--text); }
.checkbox-row { margin-right: auto; }
</style>
