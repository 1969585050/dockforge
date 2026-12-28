<script setup lang="ts">
import { useTemplateRef, watch } from "vue";
import { CircleHelp, Copy, X } from "lucide-vue-next";
import type { ReplyQuestion } from "../utils/promptSuggestions";
import AiReply from "./AiReply.vue";

const props = defineProps<{ question: ReplyQuestion; draft: string }>();
defineEmits<{ choose: [text: string]; close: []; copy: [text: string] }>();
const choices = useTemplateRef<HTMLElement>("choices");
watch(() => props.question.options.indexOf(props.draft), index => {
  if (index >= 0) choices.value?.children[index]?.scrollIntoView({ block: "nearest" });
}, { flush: "post" });
</script>

<template>
  <div class="heading">
    <CircleHelp :size="15" /><span>问题</span>
    <button v-if="!question.body" class="btn-ghost btn-icon" type="button" title="复制回复" aria-label="复制回复"
      @click="$emit('copy', question.title)"><Copy :size="13" /></button>
    <button class="btn-ghost btn-icon" type="button" title="收起问题 (Esc)" aria-label="收起问题"
      @click="$emit('close')"><X :size="15" /></button>
  </div>
  <div class="details">
    <AiReply id="reply-question" :answer="question.title" @copy="$emit('copy', $event)" />
    <div ref="choices" class="reply-choices" role="group" aria-label="可选回复" aria-describedby="reply-question">
      <button v-for="(choice, index) in question.options" :key="index" type="button" :aria-pressed="draft === choice"
        :title="'填入回答 (Alt+' + (index + 1) + ')'" :aria-keyshortcuts="'Alt+' + (index + 1)"
        @click="$emit('choose', choice)">
        <span class="number" aria-hidden="true">{{ index + 1 }}</span>
        <span class="label">{{ choice }}</span>
      </button>
    </div>
  </div>
</template>

<style scoped>
.heading { display: flex; align-items: center; gap: 6px; padding: 0 2px 4px 8px; color: #b1b5be; font-size: 12px; }
.heading span { margin-right: auto; font-weight: 500; }
.heading button { color: #a7aab2; }
.details { min-height: 0; max-height: 35vh; overflow-y: auto; overscroll-behavior: contain; }
#reply-question { margin: 4px 9px 9px; color: #f0f1f4; font-size: 13px; font-weight: 600; line-height: 1.55; user-select: text; }
.reply-choices { display: grid; gap: 2px; }
.reply-choices button { display: flex; align-items: flex-start; justify-content: flex-start; gap: 8px;
  min-width: 0; padding: 6px 8px; border: 1px solid transparent; background: transparent; border-radius: 8px;
  color: #e0e2e6; text-align: left; white-space: normal; font-size: 12.5px; line-height: 1.6; }
.reply-choices button:hover { background: #ffffff0d; }
.reply-choices button:focus-visible { outline: 1px solid #8bb5ff; outline-offset: -2px; }
.number { display: grid; place-items: center; flex: none; width: 20px; height: 20px;
  border: 1px solid #51545b; border-radius: 5px; background: #3a3d42; color: #d2d5da; font-size: 12px; }
.label { flex: 1; min-width: 0; overflow-wrap: anywhere; }
.reply-choices [aria-pressed=true] { background: #2a3b55; border-color: #405b85; color: #dbeaff; }
[aria-pressed=true] .number { background: #3564a3; border-color: #5786c3; color: white; }
</style>
