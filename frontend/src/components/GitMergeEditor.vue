<script setup lang="ts">
import { computed, ref, useTemplateRef } from "vue";
import { ArrowDown, ArrowUp, ArrowLeft, ArrowRight, Columns3, Undo2 } from "lucide-vue-next";
import type { GitConflictFile } from "../types/dockforge";
import { applyBlock, conflictBlocks, locateBlock, type BlockChoice } from "../utils/gitMerge";
import GitMergePane from "./GitMergePane.vue";

const props = defineProps<{ file: GitConflictFile; busy: boolean }>();
const result = defineModel<string>({ required: true });
const center = useTemplateRef<InstanceType<typeof GitMergePane>>("center");
const position = ref(0);
const showBase = ref(false);
const blocks = computed(() => conflictBlocks(result.value, props.file.reversed));
const index = computed(() => Math.min(position.value, blocks.value.length - 1));
const active = computed(() => blocks.value[index.value]);
const mine = computed(() => (props.file.mine ?? "").replace(/\r\n/g, "\n"));
const theirs = computed(() => (props.file.theirs ?? "").replace(/\r\n/g, "\n"));
const left = computed(() => locateBlock(mine.value, active.value?.mine, active.value?.from ?? 0));
const right = computed(() => locateBlock(theirs.value, active.value?.theirs, active.value?.from ?? 0));

function accept(choice: BlockChoice) {
  if (!active.value || props.busy) return;
  result.value = applyBlock(result.value, active.value, choice);
  position.value = Math.max(0, index.value);
}
</script>

<template>
  <section class="merge-editor">
    <div class="controls">
      <button class="btn-icon btn-ghost" title="上一个冲突" :disabled="index <= 0" @click="position = index - 1"><ArrowUp :size="15" /></button>
      <button class="btn-icon btn-ghost" title="下一个冲突" :disabled="index + 1 >= blocks.length" @click="position = index + 1"><ArrowDown :size="15" /></button>
      <span>{{ active ? '冲突 ' + (index + 1) + ' / ' + blocks.length : '请检查合并结果' }}</span>
      <button class="btn-sm btn-ghost" :aria-pressed="showBase" @click="showBase = !showBase"><Columns3 :size="14" />共同祖先</button>
      <button class="btn-icon btn-ghost" title="撤销结果编辑" :disabled="busy" @click="center?.undo()"><Undo2 :size="15" /></button>
    </div>
    <div class="panes" :inert="busy">
      <header class="mine">
        <strong>你的版本{{ file.mineDeleted ? ' · 已删除' : '' }}</strong>
        <button class="btn-sm btn-ghost" :disabled="!active" @click="accept('mine')">采用左侧<ArrowRight :size="14" /></button>
      </header>
      <header class="result">
        <strong>合并结果 · 可编辑</strong>
        <button class="btn-sm btn-ghost" :disabled="!active" @click="accept('both')">保留双方</button>
      </header>
      <header class="theirs">
        <button class="btn-sm btn-ghost" :disabled="!active" @click="accept('theirs')"><ArrowLeft :size="14" />采用右侧</button>
        <strong>{{ file.reversed ? '变基目标' : '对方版本' }}{{ file.theirsDeleted ? ' · 已删除' : '' }}</strong>
      </header>
      <GitMergePane class="mine" :path="file.path" label="你的版本" :text="mine" :active="left" />
      <GitMergePane ref="center" class="result" :path="file.path" label="合并结果" :text="result" editable
        :active="active" @edit="result = $event" />
      <GitMergePane class="theirs" :path="file.path" label="对方版本" :text="theirs" :active="right" />
    </div>
    <div v-if="showBase" class="base">
      <strong>共同祖先</strong>
      <GitMergePane :path="file.path" label="共同祖先" :text="file.base ?? ''" />
    </div>
  </section>
</template>

<style scoped>
.merge-editor { flex: 1; min-height: 0; display: flex; flex-direction: column; }
.controls, header { display: flex; align-items: center; padding: 3px 8px; gap: 4px; font-size: 12px; }
.controls { border-block: 1px solid var(--border); }
.controls span { margin-right: auto; font-variant-numeric: tabular-nums; }
.controls [aria-pressed=true] { background: var(--bg-active); }
.panes { flex: 1; min-height: 0; display: grid; grid-template-columns: 1fr 1.16fr 1fr; grid-template-rows: auto 1fr; background: var(--border); gap: 1px; }
.panes > * { min-width: 0; }
.mine { --block-color: #294234aa; color: #94cc9a; }
.theirs { --block-color: #26416c99; color: #9cbfff; }
.result { --block-color: #673d2e77; }
header { justify-content: space-between; background: var(--bg-panel); flex-wrap: wrap; }
header button { color: inherit; }
.base { height: 25%; display: flex; flex-direction: column; border-top: 1px solid var(--border); }
.base strong { padding: 4px 10px; font-size: 12px; color: var(--text-muted); }
.base .pane { flex: 1; }
</style>
