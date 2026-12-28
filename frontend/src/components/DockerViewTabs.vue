<script setup lang="ts">
import { Layers, Network, X } from "lucide-vue-next";
import { dockerViews, type DockerView } from "../types/dockforge";

const tabs = defineModel<DockerView[]>("tabs", { required: true });
const active = defineModel<DockerView | null>("active", { required: true });

function close(tab: DockerView) {
  tabs.value = tabs.value.filter(t => t !== tab);
  if (active.value === tab) active.value = null;
}
</script>

<template>
  <div v-for="tab in tabs" :key="tab" class="file-tab resource-tab" :class="{ active: active === tab }"
    @contextmenu.stop.prevent @auxclick.middle.prevent="close(tab)">
    <button class="btn-ghost" :aria-pressed="active === tab" @click="active = tab">
      <component :is="tab === 'networks' ? Network : Layers" :size="14" />{{ dockerViews[tab] }}
    </button>
    <button class="btn-ghost" :title="'关闭' + dockerViews[tab]" @click="close(tab)"><X :size="12" /></button>
  </div>
</template>

<style scoped>
.resource-tab { display: flex; flex: none; align-items: center; padding: 0 2px 0 4px; }
.resource-tab button { padding: 3px; height: auto; font-size: 12px; gap: 6px; color: inherit; }
.resource-tab button:first-child svg { color: #76a3f5; }
.resource-tab button:last-child { color: var(--text-muted); }
</style>
