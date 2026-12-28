<script setup lang="ts">
import { computed, onMounted, ref, useTemplateRef } from "vue";
import { Container, Copy, Search, X } from "lucide-vue-next";
import type { ComposeLocation } from "../utils/compose";

const props = defineProps<{ locations: ComposeLocation[]; initial: string }>();
const emit = defineEmits<{ close: []; select: [row: ComposeLocation]; copy: [path: string] }>();
const query = ref(props.initial);
const input = useTemplateRef<HTMLInputElement>("input");
onMounted(() => input.value?.select());
const matches = computed(() => {
  const terms = query.value.toLowerCase().trim().replaceAll("\\", "/").split(/\s+/);
  return props.locations.filter(row => terms.every(term => row.search.includes(term)));
});
function canSelect(row: ComposeLocation) {
  return row.managedFile || /^(?:[a-z]:[\\/]|\/(?!\/)).+\.ya?ml$/i.test(row.path);
}
function openSingle() {
  if (matches.value.length === 1 && canSelect(matches.value[0])) emit("select", matches.value[0]);
}
</script>

<template>
  <div class="modal-backdrop" @click.self="emit('close')" @keydown.esc.stop="emit('close')">
    <section class="modal-card" role="dialog" aria-modal="true" aria-label="查找 Compose">
      <header class="modal-header">
        <Search :size="16" />
        <input ref="input" v-model="query" placeholder="查找项目、容器、端口或配置路径" aria-label="查找项目、容器、端口或配置路径"
          @keydown.enter.prevent="openSingle" />
        <span>{{ matches.length }} 个配置</span>
        <button class="btn-icon btn-ghost" title="关闭" @click="emit('close')"><X :size="15" /></button>
      </header>
      <div class="matches">
        <div v-for="row in matches" :key="row.path + row.name" class="result">
          <button class="entry btn-ghost" :disabled="!canSelect(row)" :title="row.path" @click="emit('select', row)">
            <Container :size="16" />
            <span class="info">
              <span class="name">{{ row.name }} <small v-if="row.total">{{ row.running }}/{{ row.total }} 运行中</small></span>
              <span class="path">{{ row.path }}</span>
              <span v-if="row.workingDir" class="work">运行目录　{{ row.workingDir }}</span>
            </span>
            <span class="action">{{ row.managedFile ? "打开" : "加入项目…" }}</span>
          </button>
          <button class="btn-ghost btn-icon" title="复制 Compose 文件路径" @click="emit('copy', row.path)"><Copy :size="14" /></button>
        </div>
        <div v-if="!matches.length" class="empty">项目库和 Docker 容器中没有匹配的配置</div>
      </div>
    </section>
  </div>
</template>

<style scoped>
.modal-card { width: min(710px, 90vw); background: var(--bg-root); }
.modal-header { gap: 10px; padding: 9px 12px; color: var(--text-muted); font-size: 12px; }
input { flex: 1; border: 0; background: transparent; color: #e2e4e9; font-size: 14px; outline: none; }
.modal-header:focus-within { border-color: var(--accent); }
.matches { padding: 6px; max-height: 60vh; overflow: auto; }
.result, .entry { display: flex; gap: 8px; align-items: center; }
.entry { flex: 1; min-width: 0; padding: 7px 10px; text-align: left; }
.entry svg, .action { color: #89b6ff; }
.info { flex: 1; min-width: 0; display: grid; gap: 2px; }
.name { color: #e7e9ec; font-weight: 600; }
small, .work, .empty { color: var(--text-muted); font-weight: normal; }
small { margin-left: 8px; }
.path, .work { white-space: normal; overflow-wrap: anywhere; font-size: 12px; }
.empty { padding: 28px; text-align: center; }
</style>
