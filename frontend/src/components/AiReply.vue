<script setup lang="ts">
import { computed, nextTick, shallowRef, useTemplateRef } from "vue";
import { Copy, Maximize2, Table2, X } from "lucide-vue-next";
import { createReplyParser } from "../utils/aiStream";
import AiReplyTable from "./AiReplyTable.vue";

const props = defineProps<{ answer: string }>();
const emit = defineEmits<{ copy: [text: string] }>();

const parse = createReplyParser();
const blocks = computed(() => parse(props.answer));
const panel = useTemplateRef<HTMLDialogElement>("panel");
const selected = shallowRef<number>();
const expanded = computed(() => selected.value === undefined ? undefined : blocks.value[selected.value]);
async function expand(index: number) {
  selected.value = index;
  await nextTick();
  panel.value?.showModal();
}
</script>

<template>
  <div class="ai-reply">
    <div v-for="(block, i) in blocks" :key="i" v-memo="[block]" :class="block.language ? 'snippet' : block.table ? 'data-table' : 'prose'">
      <template v-if="block.language">
        <div class="language">
          {{ block.language }}
          <button class="btn-ghost btn-icon" title="复制代码" aria-label="复制代码" @click="emit('copy', block.text)">
            <Copy :size="13" />
          </button>
        </div>
        <pre>{{ block.text }}</pre>
      </template>
      <template v-else-if="block.table">
        <div class="table-tools">
          <Table2 :size="14" /><strong>{{ block.table.headers[0] || '表格' }}</strong>
          <span>{{ block.table.rows.length }} 条</span>
          <button class="btn-ghost btn-sm" title="放大查看表格" @click="expand(i)"><Maximize2 :size="13" />放大</button>
          <button class="btn-ghost btn-icon" title="复制 Markdown 表格" aria-label="复制表格" @click="emit('copy', block.text)"><Copy :size="13" /></button>
        </div>
        <AiReplyTable :table="block.table" />
      </template>
      <template v-else><component
        :is="part.tag" v-for="(part, j) in block.parts" :key="j"
      >{{ part.text }}</component></template>
    </div>
    <dialog v-if="expanded?.table" ref="panel" class="modal-card" aria-label="查看完整表格" @close="selected = undefined">
      <div class="table-tools">
        <Table2 :size="15" /><strong>完整表格</strong>
        <span>{{ expanded.table.rows.length }} 行 · {{ expanded.table.headers.length }} 列</span>
        <button class="btn-ghost btn-sm" title="复制 Markdown 表格" @click="emit('copy', expanded.text)"><Copy :size="13" />复制表格</button>
        <button class="btn-ghost btn-icon" title="关闭" aria-label="关闭" @click="panel?.close()"><X :size="16" /></button>
      </div>
      <AiReplyTable :table="expanded.table" expanded />
    </dialog>
  </div>
</template>

<style scoped>
.ai-reply { container: reply / inline-size; color: #d4d7df; line-height: 1.75; overflow-wrap: anywhere; }
.prose { white-space: pre-wrap; }
strong { color: #f0f2f5; font-weight: 600; }
code { padding: 1px 4px; border-radius: 4px; background: #30343d; color: #b4d4ff; font: 12px var(--font-mono); }
.snippet { background: #141517; border: 1px solid var(--border); border-radius: 7px; margin: 9px 0; overflow: hidden; }
.language { display: flex; align-items: center; justify-content: space-between; background: var(--bg-panel); color: #adb3bd; font-size: 12px; padding: 2px 6px 2px 11px; }
pre { font: 12px/1.7 var(--font-mono); margin: 0; overflow: auto; padding: 10px 11px; user-select: text; }
.data-table { border: 1px solid var(--border); background: #202226; border-radius: 7px; overflow: hidden; margin: 10px 0; }
.table-tools { display: flex; align-items: center; gap: 7px; padding: 4px 6px 4px 10px; background: #282b31; color: #a8b1c0; font-size: 12px; }
.table-tools > svg { color: #91baff; flex: none; }
.table-tools strong { min-width: 0; color: #dde5f3; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.table-tools span { flex: none; margin-right: auto; }
.table-tools button { flex: none; padding-inline: 5px; color: #b6cefa; }
dialog.modal-card { padding: 0; width: min(1120px, 94vw); max-width: 94vw; max-height: 85vh; color: #d4d7df; background: var(--bg-root); }
dialog[open] { display: flex; flex-direction: column; }
dialog::backdrop { background: rgb(0 0 0 / 60%); }
dialog .table-tools { padding: 7px 10px 7px 14px; }
</style>
