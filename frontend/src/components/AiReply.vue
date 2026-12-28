<script setup lang="ts">
import { computed } from "vue";
import { Copy } from "lucide-vue-next";
import { createReplyParser } from "../utils/aiStream";

const props = defineProps<{ answer: string }>();
const emit = defineEmits<{ copy: [text: string] }>();

const parse = createReplyParser();
const blocks = computed(() => parse(props.answer));
</script>

<template>
  <div class="ai-reply">
    <div v-for="(block, i) in blocks" :key="i" v-memo="[block]" :class="block.language ? 'snippet' : 'prose'">
      <template v-if="block.language">
        <div class="language">
          {{ block.language }}
          <button class="btn-ghost btn-icon" title="复制代码" aria-label="复制代码" @click="emit('copy', block.text)">
            <Copy :size="13" />
          </button>
        </div>
        <pre>{{ block.text }}</pre>
      </template>
      <template v-else><component
        :is="part.tag" v-for="(part, j) in block.parts" :key="j"
      >{{ part.text }}</component></template>
    </div>
  </div>
</template>

<style scoped>
.ai-reply { color: #d4d7df; line-height: 1.75; overflow-wrap: anywhere; }
.prose { white-space: pre-wrap; }
strong { color: #f0f2f5; font-weight: 600; }
code { padding: 1px 4px; border-radius: 4px; background: #30343d; color: #b4d4ff; font: 12px var(--font-mono); }
.snippet { background: #141517; border: 1px solid var(--border); border-radius: 7px; margin: 9px 0; overflow: hidden; }
.language { display: flex; align-items: center; justify-content: space-between; background: var(--bg-panel); color: #adb3bd; font-size: 12px; padding: 2px 6px 2px 11px; }
pre { font: 12px/1.7 var(--font-mono); margin: 0; overflow: auto; padding: 10px 11px; user-select: text; }
</style>
