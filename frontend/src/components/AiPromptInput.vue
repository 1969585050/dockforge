<script setup lang="ts">
import { computed, nextTick, shallowRef, useTemplateRef, watch } from "vue";
import { CornerDownLeft, PencilLine } from "lucide-vue-next";
import type { Turn } from "../utils/ai";
import { promptSuggestions, type ReplyQuestion } from "../utils/promptSuggestions";
import AiQuestionOptions from "./AiQuestionOptions.vue";

const props = defineProps<{ turns: Turn[]; project: string | null; file: string; question?: ReplyQuestion; loading: boolean }>();
const emit = defineEmits<{ submit: []; dismiss: [skip: boolean]; copy: [text: string] }>();
const prompt = defineModel<string>({ required: true });
const input = useTemplateRef<HTMLTextAreaElement>("input");
const composing = shallowRef(false);
const atEnd = shallowRef(false);
const hidden = shallowRef(false);
const selected = shallowRef(0);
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
function onQuestionKey(event: KeyboardEvent) {
  if (!props.question || event.defaultPrevented || composing.value || event.isComposing || event.keyCode === 229 ||
    event.shiftKey || event.ctrlKey || event.metaKey) return;
  if (event.key === "Escape") emit("dismiss", false);
  else if (event.altKey && /^[1-4]$/.test(event.key)) {
    const choice = props.question.options[Number(event.key) - 1];
    if (!choice) return;
    accept(choice);
  } else return;
  event.preventDefault();
  event.stopPropagation();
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
  <div :class="{ 'reply-card': question }" @keydown="onQuestionKey">
    <AiQuestionOptions v-if="question" :question="question" :draft="prompt"
      @choose="accept" @close="emit('dismiss', false)" @copy="emit('copy', $event)" />
    <div class="entry">
      <div v-if="suggestions.length" id="prompt-options" role="listbox" aria-label="输入预测" @mousedown.prevent>
        <button v-for="(text, i) in suggestions" :id="'prompt-option-' + i" :key="text" type="button" role="option"
          :title="text" :aria-selected="i === selected" tabindex="-1" @click="accept(text)">
          <CornerDownLeft :size="13" /><span>{{ prompt }}<b>{{ text.slice(prompt.length) }}</b></span>
          <kbd v-if="i === selected">Tab</kbd>
        </button>
        <small>↑↓ 选择　Tab 补全　Esc 隐藏</small>
      </div>
      <PencilLine v-if="question" class="pencil" :size="14" aria-hidden="true" @click="input?.focus()" />
      <textarea ref="input" v-model="prompt" :aria-label="question ? '回答问题' : '提问'"
        :aria-describedby="question ? 'reply-question' : undefined" :placeholder="question ? '选择或填写回答' : '输入问题，Shift + Enter 换行'"
        maxlength="16000" :rows="question ? 1 : 3" aria-autocomplete="list" :aria-controls="suggestions.length ? 'prompt-options' : undefined"
        :aria-activedescendant="suggestions.length ? 'prompt-option-' + selected : undefined"
        @compositionstart="composing = true" @compositionend="composing = false; trackCaret()"
        @focus="trackCaret" @input="trackCaret" @selectionchange="trackCaret" @blur="atEnd = false" @keydown="onKey" />
      <template v-if="question">
        <button type="button" class="skip" title="跳过本题，不发送消息" @click="emit('dismiss', true)">跳过</button>
        <button type="button" class="submit" title="发送 (Enter)" :disabled="!prompt.trim() || loading" @click="emit('submit')">发送</button>
      </template>
    </div>
  </div>
</template>

<style scoped>
.entry { position: relative; }
.reply-card { display: flex; flex-direction: column; min-height: 0; gap: 4px; padding: 9px 7px 7px;
  background: #2a2c30; border: 1px solid #42454b; border-radius: 17px; }
.reply-card .entry { display: flex; flex: none; align-items: center; gap: 5px; margin-top: 3px; padding: 5px 6px 5px 10px;
  border: 1px solid #53565d; border-radius: 14px; background: #25272b; }
.reply-card .entry:focus-within { border-color: #508fea; box-shadow: 0 0 0 1px #3574f030; }
.reply-card textarea { flex: 1; min-width: 0; min-height: 28px; max-height: 15vh; padding: 4px; line-height: 1.55; }
.pencil { flex: none; color: #a8adb6; cursor: text; }
.skip, .submit { flex: none; border-radius: 18px; font-size: 12px; font-weight: 600; padding: 0 10px; height: 28px; }
.skip { border-color: #53565d; background: #34373d; color: #d2d5da; }
.skip:hover:not(:disabled) { background: #40434b; }
.submit { background: #f6f7fa; border-color: transparent; color: #232529; }
.submit:hover:not(:disabled) { background: #dbe8ff; }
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
