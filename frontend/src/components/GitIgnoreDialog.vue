<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import { api } from "../api/tauri";
import type { GitAction, GitIgnoreMode, GitIgnorePlan } from "../types/dockforge";
import GitDialog from "./GitDialog.vue";

const props = defineProps<{
  path: string;
  ignored: boolean;
  force: boolean;
  busy: boolean;
  run: (action: GitAction) => Promise<boolean>;
}>();
const emit = defineEmits<{ close: [] }>();
const mode = shallowRef<GitIgnoreMode>(props.ignored ? "unignore" : "shared");
const plan = shallowRef<GitIgnorePlan>();
const confirmed = shallowRef(false);
const error = shallowRef("");
const title = computed(() => props.force
  ? (props.ignored ? "强制添加到 Git" : "添加到 Git")
  : (props.ignored ? "取消忽略" : "添加到忽略列表"));
const disabled = computed(() => props.busy || (props.force ? !confirmed.value : !plan.value));

watch(mode, async (scope, _, onCleanup) => {
  if (props.force) return;
  let stale = false;
  onCleanup(() => { stale = true; });
  plan.value = undefined;
  error.value = "";
  try {
    const result = await api.gitIgnorePlan(props.path, scope);
    if (!stale) plan.value = result;
  } catch (err) {
    if (!stale) error.value = String(err);
  }
}, { immediate: true });

async function apply() {
  if (disabled.value) return;
  const action: GitAction = props.force
    ? { kind: "forceAdd", path: props.path, ignored: props.ignored, confirmed: confirmed.value }
    : { kind: "ignore", plan: plan.value! };
  if (await props.run(action)) emit("close");
}
</script>

<template>
  <GitDialog :title="title" :width="478" :busy="busy" @close="emit('close')">
    <section>
      <strong>{{ path }}</strong>
      <template v-if="force">
        <p>仅暂存这个文件，保留现有忽略规则。提交后，文件内容会进入 Git 历史。</p>
        <p class="warning">请检查密码、令牌和密钥。分享配置时建议生成脱敏的 .env.example。</p>
        <label class="checkbox-row"><input v-model="confirmed" type="checkbox" :disabled="busy" />已检查文件内容，确认添加到 Git</label>
      </template>
      <template v-else>
        <div v-if="!ignored" class="choices">
          <label><input type="radio" v-model="mode" value="shared" :disabled="busy" />项目共享</label>
          <label><input type="radio" v-model="mode" value="local" :disabled="busy" />仅本地</label>
        </div>
        <p v-if="error" class="warning" role="alert">{{ error }}</p>
        <template v-else-if="plan">
          <p v-if="plan.source">命中规则 <code>{{ plan.source }}</code></p>
          <p>规则文件 <code>{{ plan.file }}</code></p>
          <pre>{{ plan.rules.join("\n") }}</pre>
          <p v-if="ignored">只解除所选路径的忽略，不自动跟踪、提交或推送。</p>
          <p v-else>保留本地文件。规则对尚未跟踪的{{ path.endsWith("/") ? "目录内容" : "文件" }}生效。</p>
          <p v-if="plan.sensitive && ignored" class="warning">此文件可能含有密钥。取消忽略后，其他 Git 工具也会看到它。</p>
        </template>
        <p v-else>正在检查忽略规则…</p>
      </template>
    </section>
    <template #footer>
      <button class="btn-primary" :disabled="disabled" @click="apply">{{ force ? "添加" : ignored ? "取消忽略" : "忽略" }}</button>
      <button :disabled="busy" @click="emit('close')">取消</button>
    </template>
  </GitDialog>
</template>

<style scoped>
section { padding: 8px 16px 0; overflow-wrap: anywhere; }
p { color: var(--text); margin: 9px 0; }
.choices, .choices label { display: flex; align-items: center; gap: 6px; }
.choices { gap: 22px; margin: 12px 0; }
code, pre { font-family: var(--font-mono); font-size: 12px; }
pre { color: #a8c7ff; padding: 9px; max-height: 22vh; overflow: auto; border: 1px solid var(--border); border-radius: 4px; }
.warning { color: #edab68; }
</style>
