<script setup lang="ts">
import { computed } from "vue";
import { Copy } from "lucide-vue-next";

const props = defineProps<{ answer: string }>();
const emit = defineEmits<{ copy: [text: string] }>();

// Render model output as text nodes, including while a fenced block is still streaming.
const blocks = computed(() => {
  const result: { language?: string; text: string }[] = [];
  let language: string | undefined;
  let lines: string[] = [];
  function flush() {
    if (lines.length) result.push({ language, text: lines.join("\n") });
    lines = [];
  }
  for (const line of props.answer.split(/\r?\n/)) {
    const fence = line.match(/^\s*\x60{3}([^\s\x60]*)\s*$/);
    if (fence) {
      flush();
      language = language === undefined ? fence[1] || "code" : undefined;
    } else {
      lines.push(line);
    }
  }
  flush();
  return result;
});

function inline(text: string) {
  return text.split(/(\x60[^\x60\n]+\x60|\*\*[^*\n]+\*\*|^#{1,5}\s+.+$)/gm).map((part) => {
    if (/^\x60.+\x60$/.test(part)) return { tag: "code", text: part.slice(1, -1) };
    if (/^\*\*.+\*\*$/.test(part)) return { tag: "strong", text: part.slice(2, -2) };
    if (/^#{1,5}\s+/.test(part)) return { tag: "strong", text: part.replace(/^#+\s+/, "") };
    return { tag: "span", text: part };
  });
}
</script>

<template>
  <div class="ai-reply">
    <template v-for="(block, i) in blocks" :key="i">
      <div v-if="block.language" class="snippet">
        <div class="language">
          {{ block.language }}
          <button class="btn-ghost btn-icon" title="复制代码" aria-label="复制代码" @click="emit('copy', block.text)">
            <Copy :size="13" />
          </button>
        </div>
        <pre>{{ block.text }}</pre>
      </div>
      <div v-else class="prose"><component
        :is="part.tag" v-for="(part, j) in inline(block.text)" :key="j"
      >{{ part.text }}</component></div>
    </template>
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
