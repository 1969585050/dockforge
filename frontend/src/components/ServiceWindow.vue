<script setup lang="ts">
import { onBeforeUnmount, onMounted, shallowRef } from "vue";
import { api } from "../api/tauri";
import { refreshQueue } from "../utils/refresh";
import type { DockerOverview, ServiceSelection, ServiceTab } from "../types/dockforge";
import TaskConsole from "./TaskConsole.vue";

const props = defineProps<{ project: string }>();
const overview = shallowRef<DockerOverview>({ connected: false, containers: [], images: [], networks: [], volumes: [] });
const selected = shallowRef<ServiceSelection>(null);
const tab = shallowRef<ServiceTab>("logs");
const error = shallowRef("");
let timer: number;

function select(id?: string) {
  selected.value = id ? { kind: "container", id } : null;
  tab.value = "logs";
}

const refresh = refreshQueue(async mode => {
  try {
    overview.value = await api.getDockerOverview(mode === "poll");
    const item = selected.value;
    if (item?.kind === "container" && !overview.value.containers.some(c => c.id === item.id)) select();
    error.value = overview.value.connected ? "" : "Docker 未连接";
  } catch (err) {
    error.value = String(err);
  }
});

onMounted(() => {
  void refresh("poll");
  timer = window.setInterval(() => void refresh("poll"), 10000);
});
onBeforeUnmount(() => window.clearInterval(timer));
</script>

<template>
  <TaskConsole detached expanded widescreen :project-name="selected ? null : props.project" :service-selected="selected"
    :overview="overview" :logs="[]" active-title="" :running="false" :container-busy="false" v-model:active-tab="tab"
    @select-container="select" @select-service="select()" @refresh-overview="refresh('docker')"
    @open-url="url => api.openUrl(url).catch(err => error = String(err))" @notify="error = $event.text" />
  <div v-if="error" class="toast">{{ error }}</div>
</template>

<style scoped>
.console-panel { height: 100%; border-radius: 0; }
</style>
