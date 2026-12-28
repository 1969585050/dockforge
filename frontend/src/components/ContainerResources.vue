<script setup lang="ts">
import { Folder, HardDrive, Network } from "lucide-vue-next";
import type { ContainerInfo } from "../types/dockforge";

defineProps<{ container: ContainerInfo; field: "mounts" | "networks"; compact?: boolean }>();
</script>

<template>
  <span v-if="!container[field]?.length" class="muted">—</span>
  <template v-else-if="field === 'mounts'">
    <div v-for="mount in container.mounts" :key="mount.destination" class="resource-line" :class="{ compact }">
      <Folder v-if="mount.kind === 'bind'" :size="13" aria-label="绑定挂载" />
      <HardDrive v-else :size="13" :aria-label="mount.kind === 'volume' ? '数据卷' : mount.kind" />
      <span class="resource-name" :title="mount.source"><bdi>{{ mount.source || mount.kind || '—' }}</bdi></span>
      <span class="muted">→</span><span class="resource-name" :title="mount.destination"><bdi>{{ mount.destination }}</bdi></span>
      <span v-if="mount.writable != null" class="muted">{{ mount.writable ? "读写" : "只读" }}</span>
    </div>
  </template>
  <template v-else>
    <div v-for="network in container.networks" :key="network.name" class="resource-line" :class="{ compact }">
      <Network :size="13" />
      <span class="resource-name" :title="network.name"><bdi>{{ network.name }}</bdi></span>
      <span v-if="network.addresses.length" class="muted addresses" :title="network.addresses.join(', ')">{{ network.addresses.join(" · ") }}</span>
    </div>
  </template>
</template>

<style scoped>
.resource-line { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; line-height: 18px; }
.resource-line + .resource-line { margin-top: 4px; }
.resource-line svg, .muted { color: var(--text-muted); }
.resource-line svg { flex-shrink: 0; }
.resource-name, .addresses { overflow-wrap: anywhere; word-break: normal; }
.resource-line.compact { flex-wrap: nowrap; gap: 5px; }
.compact .resource-name, .compact .addresses { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.compact .resource-name { direction: rtl; text-align: left; }
.compact .addresses { flex-shrink: 0; max-width: 55%; color: #a9bcd5; }
.compact .muted:not(.addresses) { flex: none; }
</style>
