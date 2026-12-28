<script setup lang="ts">
import { computed, toRef, useTemplateRef, watch } from "vue";
import { useWorkspaceState } from "../composables/useWorkspaceState";
import { Box, LayoutGrid, X } from "lucide-vue-next";
import type { DockerOverview, ServiceSelection } from "../types/dockforge";
import { composeTabs, mergeTabs, viewKey, type ServiceView, type TabMode } from "../utils/serviceMenu";

const props = defineProps<{ overview: DockerOverview; selected: ServiceSelection }>();
const emit = defineEmits<{ select: [target: ServiceSelection] }>();
const tabs = toRef(useWorkspaceState(), "serviceTabs");
const active = computed(() => viewKey(props.selected));
const strip = useTemplateRef<HTMLElement>("strip");

function open(project: string, mode: TabMode) {
  const added = composeTabs(project, props.overview.containers, mode);
  if (!added.length) return;
  tabs.value = mergeTabs(tabs.value, added);
  emit("select", added[0].selection);
}

function close(tab: ServiceView) {
  const index = tabs.value.indexOf(tab);
  tabs.value = tabs.value.filter(t => t.key !== tab.key);
  if (tab.key === active.value && tabs.value.length) {
    emit("select", tabs.value[Math.min(index, tabs.value.length - 1)].selection);
  }
}

watch(() => props.overview, overview => {
  if (!overview.connected || !tabs.value.length) return;
  const ids = new Set(overview.containers.map(c => c.id));
  const remaining = tabs.value.filter(t => t.selection.kind !== "container" || ids.has(t.selection.id));
  if (remaining.length === tabs.value.length) return;
  const index = tabs.value.findIndex(t => t.key === active.value);
  tabs.value = remaining;
  if (index >= 0 && !remaining.some(t => t.key === active.value)) {
    emit("select", remaining[Math.min(index, remaining.length - 1)]?.selection ?? null);
  }
}, { immediate: true });
watch([active, tabs], () => {
  strip.value?.querySelector(".active")?.scrollIntoView({ block: "nearest", inline: "nearest" });
}, { flush: "post" });
defineExpose({ open });
</script>

<template>
  <nav v-if="tabs.length" ref="strip" aria-label="已打开的服务">
    <div v-for="tab in tabs" :key="tab.key" :class="{ active: tab.key === active }"
      @mousedown.middle.prevent @auxclick.middle="close(tab)">
      <button :title="tab.label" :aria-pressed="tab.key === active" @click="emit('select', tab.selection)">
        <component :is="tab.selection.kind === 'compose' ? LayoutGrid : Box" :size="13" />
        <span>{{ tab.label }}</span>
      </button>
      <button class="close" :title="'关闭 ' + tab.label" @click="close(tab)"><X :size="12" /></button>
    </div>
  </nav>
</template>

<style scoped>
nav { flex: none; display: flex; gap: 3px; padding: 3px 8px; border-bottom: 1px solid var(--bg-panel); overflow-x: auto; }
div { display: flex; align-items: center; border-radius: 4px; }
div:hover, .close:hover { background: var(--bg-hover); }
div.active { background: var(--bg-active); color: #edf2ff; }
button { height: 23px; padding: 0 5px; font-size: 12px; border: 0; color: inherit; background: transparent; }
span { max-width: 200px; text-overflow: ellipsis; overflow: hidden; }
.close { height: 19px; width: 19px; margin-right: 2px; padding: 0; }
</style>
