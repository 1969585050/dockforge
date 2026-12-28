<script setup lang="ts">
import { computed, onDeactivated, shallowRef, useTemplateRef, watch } from "vue";
import { Check, ChevronDown, ShieldAlert, ShieldCheck } from "lucide-vue-next";
import type { ApprovalMode } from "../utils/ai";

const model = defineModel<ApprovalMode>({ required: true });
const props = defineProps<{ disabled: boolean }>();
const menu = useTemplateRef<HTMLDivElement>("menu");
const trigger = useTemplateRef<HTMLButtonElement>("trigger");
const open = shallowRef(false);
const warning = shallowRef(false);
const modes = [
  { id: "ask", name: "请求批准", hint: "修改、读取文件正文或日志前询问" },
  { id: "assist", name: "帮我批准", hint: "自动批准拉取镜像、界面导航等操作，删除和敏感读取仍询问" },
  { id: "full", name: "完全访问权限", hint: "已授权的 MCP 操作直接执行，包括删除和推送" },
] as const;
const current = computed(() => modes.find(item => item.id === model.value)!);

function close() {
  open.value = warning.value = false;
}
function choose(id: ApprovalMode) {
  if (props.disabled) return;
  if (id === "full" && model.value !== id && !warning.value) {
    warning.value = true;
    return;
  }
  model.value = id;
  close();
  trigger.value?.focus();
}
function outside(event: PointerEvent) {
  if (!menu.value?.contains(event.target as Node)) close();
}
watch(open, (visible, _, cleanup) => {
  if (!visible) return;
  document.addEventListener("pointerdown", outside, true);
  cleanup(() => document.removeEventListener("pointerdown", outside, true));
});
watch(() => props.disabled, close);
onDeactivated(close);
</script>

<template>
  <div ref="menu" class="approval" @keydown.esc.stop="close(); trigger?.focus()"
    @focusout="$event.relatedTarget && !menu?.contains($event.relatedTarget as Node) && close()">
    <button ref="trigger" type="button" class="btn-ghost btn-sm" :class="{ full: model === 'full' }"
      :title="current.hint" :aria-expanded="open" :disabled="disabled" @click="open ? close() : open = true">
      <ShieldAlert v-if="model === 'full'" :size="14" /><ShieldCheck v-else :size="14" />
      {{ current.name }}<ChevronDown :size="12" />
    </button>
    <section v-if="open" class="options" aria-label="AI 操作审批">
      <template v-if="!warning">
        <div class="heading">如何批准 AI 操作？</div>
        <button v-for="item in modes" :key="item.id" type="button" :class="{ full: item.id === 'full' }"
          :aria-pressed="model === item.id" @click="choose(item.id)">
          <strong>{{ item.name }}</strong><small>{{ item.hint }}</small>
          <Check v-if="model === item.id" :size="15" />
        </button>
        <div class="scope">刷新后沿用当前对话的选择，不改变 MCP 服务权限。</div>
      </template>
      <template v-else>
        <strong class="full">为当前对话开启完全访问权限？</strong>
        <p>助手可直接执行已授权的操作，包括删除数据、推送代码，以及把文件或日志交给当前模型。当前窗口刷新后仍生效，新对话会恢复「请求批准」。</p>
        <div class="actions">
          <button type="button" class="btn-sm" @click="warning = false">返回</button>
          <button type="button" class="btn-sm btn-danger" @click="choose('full')">确认开启</button>
        </div>
      </template>
    </section>
  </div>
</template>

<style scoped>
.approval { position: relative; flex: none; }
.approval > button { gap: 4px; padding: 0 5px; color: #b8c9dc; }
.options { position: absolute; bottom: calc(100% + 5px); right: 0; z-index: 5; width: 277px; max-height: 50vh; overflow-y: auto; padding: 7px; color: var(--text); background: #2b2d31; border: 1px solid #474b52; border-radius: 12px; box-shadow: 0 8px 28px #0007; }
.heading, .scope, p { color: #a9afb9; font-size: 12px; line-height: 1.55; margin: 5px 8px; }
.scope { padding-top: 7px; border-top: 1px solid #41454c; }
.options > button { display: grid; grid-template-columns: 1fr 16px; gap: 3px 6px; width: 100%; padding: 8px; text-align: left; background: transparent; border: none; white-space: normal; }
.options > button:hover, .options > button[aria-pressed=true] { background: #3a3d43; }
.options svg { grid-column: 2; grid-row: 1 / span 2; }
.options strong, .options small { grid-column: 1; }
.options strong { font-size: 13px; font-weight: 600; }
.options small { color: #b4bbc6; font-size: 12px; line-height: 1.45; }
.approval .full, .approval .full small { color: #ffad6d; }
.options > strong { display: block; margin: 8px; }
.actions { display: flex; justify-content: flex-end; gap: 6px; margin: 10px 6px 5px; }
</style>
