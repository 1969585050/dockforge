<script setup lang="ts">
import { computed, nextTick, shallowRef, useTemplateRef, watch } from "vue";
import { CornerDownLeft, PencilLine } from "lucide-vue-next";
import type { Turn } from "../utils/ai";
import { promptSuggestions } from "../utils/promptSuggestions";

const props = defineProps<{ turns: Turn[]; project: string | null; file: string; choices?: string[] }>();
const emit = defineEmits<{ submit: [] }>();
const prompt = defineModel<string>({ required: true });
const input = useTemplateRef<HTMLTextAreaElement>("input");
const composing = shallowRef(false);
const atEnd = shallowRef(false);
const hidden = shallowRef(false);
const selected = shallowRef(0);
const custom = shallowRef(false);
watch(() => props.choices, () => { custom.value = false; });
const suggestions = computed(() => atEnd.value && !composing.value && !hidden.value
  ? promptSuggestions(prompt.value, props.turns, props.project, props.file) : []);

function trackCaret() {
  const el = input.value;
  atEnd.value = !!el && el === document.activeElement && el.selectionStart === el.selectionEnd && el.selectionEnd === el.value.length;
}
watch(prompt, () => { hidden.value = false; selected.value = 0; }, { flush: "sync" });
function accept(text: string) {
  prompt.value = text;
  void nextTick(() => {
    hidden.value = true;
    input.value?.focus();
    input.value?.setSelectionRange(text.length, text.length);
  });
}
function onKey(event: KeyboardEvent) {
  if (composing.value || event.isComposing || event.keyCode === 229 || event.shiftKey) return;
  if (event.key === "Enter") {
    event.preventDefault();
    emit("submit");
    return;
  }
  trackCaret();
  const list = suggestions.value;
  if (!list.length || event.metaKey || event.altKey || event.ctrlKey) return;
  if (event.key === "Tab") accept(list[selected.value] ?? list[0]);
  else if (event.key === "Escape") hidden.value = true;
  else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    selected.value = (selected.value + list.length + (event.key === "ArrowDown" ? 1 : -1)) % list.length;
  } else return;
  event.preventDefault();
  event.stopPropagation();
}
defineExpose({ focus: () => input.value?.focus() });
</script>

<template>
  <div class="entry">
    <div v-if="choices?.length && !prompt && !custom && !composing" class="reply-choices" role="group" aria-label="可选回复">
      <button v-for="choice in choices" :key="choice" type="button" title="填入输入框，修改后可按 Enter 发送"
        @click="accept(choice)">{{ choice }}</button>
      <button type="button" class="custom" @click="custom = true; input?.focus()"><PencilLine :size="12" />自己填写</button>
    </div>
    <div v-if="suggestions.length" id="prompt-options" role="listbox" aria-label="输入预测" @mousedown.prevent>
      <button v-for="(text, i) in suggestions" :id="'prompt-option-' + i" :key="text" type="button" role="option"
        :title="text" :aria-selected="i === selected" tabindex="-1" @click="accept(text)">
        <CornerDownLeft :size="13" /><span>{{ prompt }}<b>{{ text.slice(prompt.length) }}</b></span>
        <kbd v-if="i === selected">Tab</kbd>
      </button>
      <small>↑↓ 选择　Tab 补全　Esc 隐藏</small>
    </div>
    <textarea ref="input" v-model="prompt" aria-label="提问" :placeholder="choices?.length ? '输入答复，按 Enter 发送' : '输入问题，Shift + Enter 换行'"
      maxlength="16000" rows="3" aria-autocomplete="list" :aria-controls="suggestions.length ? 'prompt-options' : undefined"
      :aria-activedescendant="suggestions.length ? 'prompt-option-' + selected : undefined"
      @compositionstart="composing = true" @compositionend="composing = false; trackCaret()"
      @focus="trackCaret" @input="trackCaret" @selectionchange="trackCaret" @blur="atEnd = false" @keydown="onKey" />
  </div>
</template>

<style scoped>
.entry { position: relative; }
.reply-choices { display: flex; gap: 5px; flex-wrap: wrap; max-height: 22vh; overflow-y: auto; padding: 3px 1px 6px; }
.reply-choices button { max-width: 100%; min-height: 26px; padding: 4px 9px; white-space: normal; overflow-wrap: anywhere; text-align: left; font-size: 12px; background: #273958; border-color: #3d5b84; color: #c9ddff; }
.reply-choices .custom { background: transparent; color: var(--text); border-color: var(--border-strong); }
.reply-choices button:hover { background: var(--bg-active); }
.reply-choices ~ textarea:placeholder-shown { min-height: 34px; height: 34px; }
textarea { display: block; width: 100%; min-height: 63px; max-height: 25vh; field-sizing: content; resize: none; padding: 4px 5px 8px; line-height: 1.6; background: transparent; border: 0; color: #e1e4eb; }
textarea::placeholder { color: #9399a4; }
[role=listbox] { position: absolute; bottom: calc(100% + 10px); left: -6px; right: -6px; z-index: 4; padding: 5px; border: 1px solid #494f59; border-radius: 9px; background: #27292e; box-shadow: 0 6px 22px #0006; }
[role=option] { display: flex; justify-content: flex-start; width: 100%; padding: 7px; text-align: left; font-size: 12px; background: transparent; border: 0; color: #a2adbd; }
[role=option][aria-selected=true] { background: #30405a; }
[role=option]:hover { background: #394455; }
span { min-width: 0; flex: 1; white-space: pre-wrap; overflow-wrap: anywhere; max-height: 4.2em; overflow: hidden; line-height: 1.4; }
b { font-weight: 500; color: #e2ecfd; }
kbd { border: 1px solid #627086; padding: 1px 4px; border-radius: 4px; font-size: 11px; }
small { display: block; color: var(--text-muted); padding: 5px 7px 2px; }
</style>
