<script setup lang="ts">
import { onMounted, useTemplateRef } from "vue";
import { GitBranch, X } from "lucide-vue-next";

defineProps<{ title: string; busy: boolean; width?: number }>();
defineEmits<{ close: [] }>();
const panel = useTemplateRef<HTMLElement>("panel");
onMounted(() => {
  const first = panel.value?.querySelector<HTMLElement>("input[type=text]");
  (first ?? panel.value)?.focus();
});
</script>

<template>
  <Teleport to="body">
    <div class="modal-backdrop" @click.self="!busy && $emit('close')">
      <section ref="panel" tabindex="-1" class="modal-card git-dialog" :aria-label="title" :style="{ width: (width ?? 424) + 'px' }"
        role="dialog" aria-modal="true" @keydown.esc.stop="!busy && $emit('close')">
        <header class="modal-header">
          <GitBranch :size="16" /><span>{{ title }}</span>
          <button class="btn-ghost btn-icon" title="关闭" :disabled="busy" @click="$emit('close')"><X :size="15" /></button>
        </header>
        <slot />
        <footer class="modal-footer"><slot name="footer" /></footer>
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.git-dialog { display: flex; flex-direction: column; background: var(--bg-root); outline: none; color: #dfe1e5; }
.modal-header { border: 0; padding: 7px 4px 7px 12px; font-weight: 400; gap: 10px; }
.modal-header > svg { color: #77a3f9; }
.modal-header span { flex: 1; white-space: nowrap; text-overflow: ellipsis; overflow: hidden; }
.modal-footer { padding: 12px 14px; align-items: center; gap: 12px; border-color: var(--bg-panel); }
.modal-footer > :slotted(button) { height: 29px; min-width: 72px; padding: 0 14px; border-radius: 5px; }
.modal-footer > :slotted(.btn-primary) { background: var(--accent); border-color: transparent; }
</style>
