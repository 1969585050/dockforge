<script setup lang="ts">
import { computed, onMounted, useTemplateRef } from "vue";
import { ArrowRight, CircleCheck, Download, LoaderCircle, X } from "lucide-vue-next";
import type { UpdateOffer } from "../composables/useAppUpdate";

const props = defineProps<{
  current: string;
  offer?: UpdateOffer;
  phase: string;
  error: string;
  progress: number;
  busy: boolean;
}>();
defineEmits<{ close: []; check: []; install: [] }>();
const dialog = useTemplateRef<HTMLDialogElement>("dialog");
const title = computed(() => {
  if (props.phase === "checking") return "正在检查更新…";
  if (props.phase === "installing") return "正在安装，即将重启…";
  if (props.phase === "downloading") return props.progress >= 100 ? "正在校验签名…" : "正在下载更新…";
  if (props.offer) return "发现新版本";
  return props.error ? "检查更新失败" : "已是最新版本";
});
onMounted(() => dialog.value?.showModal());
</script>

<template>
  <dialog ref="dialog" aria-labelledby="update-title" @cancel.prevent="!busy && $emit('close')">
    <header>
      <span>DockForge 更新</span>
      <button class="btn-ghost btn-icon" aria-label="关闭" :disabled="busy" @click="$emit('close')"><X :size="15" /></button>
    </header>
    <section aria-live="polite">
      <h3 id="update-title">
        <LoaderCircle v-if="busy || phase === 'checking'" class="spin" :size="19" />
        <Download v-else-if="offer" :size="18" />
        <CircleCheck v-else-if="!error" :size="18" />
        {{ title }}
      </h3>
      <div v-if="current" class="version">
        v{{ current }}
        <template v-if="offer"><ArrowRight :size="14" /><strong>v{{ offer.version }}</strong></template>
      </div>
      <template v-if="offer">
        <div class="notes">{{ offer.notes || '该版本未提供更新说明。' }}</div>
        <progress v-if="busy" :value="progress || undefined" max="100" :aria-label="'更新进度 ' + progress + '%'" />
        <p v-else>下载并验证签名后将重启 DockForge。项目、应用设置和运行中的容器都会保留。</p>
      </template>
      <p v-if="error" class="error" role="alert">{{ error }}</p>
    </section>
    <footer>
      <button v-if="offer" class="btn-primary" :disabled="busy" @click="$emit('install')">下载并重启</button>
      <button v-else-if="error" class="btn-primary" @click="$emit('check')">重试</button>
      <button :disabled="busy" @click="$emit('close')">{{ offer ? '稍后提醒' : '关闭' }}</button>
    </footer>
  </dialog>
</template>

<style scoped>
dialog { width: min(450px, 90vw); background: var(--bg-root); border: 1px solid var(--border); border-radius: 10px; color: var(--text); padding: 0; margin: auto; box-shadow: 0 12px 40px #0006; }
dialog::backdrop { background: #0006; }
header, footer, .version, h3 { display: flex; align-items: center; gap: 10px; }
header { justify-content: space-between; padding: 6px 8px 6px 16px; border-bottom: 1px solid var(--bg-panel); }
section { padding: 16px 18px 4px; }
h3 { font-size: 16px; margin: 0; }
h3 svg, strong { color: #79adff; }
.version, p { color: var(--text-muted); margin: 8px 0 0; font-size: 13px; line-height: 1.55; }
.notes { white-space: pre-wrap; overflow-wrap: anywhere; background: var(--bg-panel); border-radius: 6px; padding: 12px; margin: 14px 0; max-height: 32vh; overflow: auto; line-height: 1.65; }
.error { color: var(--danger); overflow-wrap: anywhere; }
progress { width: 100%; accent-color: var(--accent); }
footer { padding: 14px 18px 16px; justify-content: flex-end; }
.spin { animation: rotate 1.2s linear infinite; }
@keyframes rotate { to { transform: rotate(1turn); } }
</style>
