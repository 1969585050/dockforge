<script setup lang="ts">
import { Folder, HardDrive, Network } from "lucide-vue-next";
import type { ContainerInfo } from "../types/dockforge";

defineProps<{ container: ContainerInfo; field: "mounts" | "networks" }>();
</script>

<template>
  <span v-if="!container[field]?.length" class="muted">—</span>
  <template v-else-if="field === 'mounts'">
    <div v-for="mount in container.mounts" :key="mount.destination" class="resource-line">
      <Folder v-if="mount.kind === 'bind'" :size="13" aria-label="绑定挂载" />
      <HardDrive v-else :size="13" :aria-label="mount.kind === 'volume' ? '数据卷' : mount.kind" />
      <span class="resource-name" :title="mount.source">{{ mount.source || mount.kind || '—' }}</span>
      <span class="muted">→</span><span class="resource-name" :title="mount.destination">{{ mount.destination }}</span>
      <span v-if="mount.writable != null" class="muted">{{ mount.writable ? "读写" : "只读" }}</span>
    </div>
  </template>
  <template v-else>
    <div v-for="network in container.networks" :key="network.name" class="resource-line">
      <Network :size="13" />
      <span class="resource-name" :title="network.name">{{ network.name }}</span>
      <span v-for="ip in network.addresses" :key="ip" class="muted">{{ ip }}</span>
    </div>
  </template>
</template>

<style scoped>
.resource-line { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; line-height: 18px; }
.resource-line + .resource-line { margin-top: 4px; }
.resource-line svg, .muted { color: var(--text-muted); }
.resource-line svg { flex-shrink: 0; }
.resource-name { overflow-wrap: anywhere; word-break: normal; }
</style>
