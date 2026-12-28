<script setup lang="ts">
import { computed } from "vue";
import { Box } from "lucide-vue-next";
import type { ContainerInfo } from "../types/dockforge";
import { containerIndicator } from "../utils/grouping";

const props = defineProps<{ container: ContainerInfo; icon?: boolean }>();
const status = computed(() => containerIndicator(props.container));
</script>

<template>
  <span class="container-indicator" :class="[status.tone, { dot: !icon }]"
    role="img" :aria-label="status.label" :title="status.label">
    <Box v-if="icon" :size="14" />
  </span>
</template>

<style scoped>
.container-indicator { display: inline-flex; flex: none; color: var(--text-muted); }
.container-indicator.dot { background: currentColor; }
.running { color: var(--success); }
.failed { color: var(--danger); }
</style>
