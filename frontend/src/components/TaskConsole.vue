<script setup lang="ts">
import { computed } from "vue";
import { useImageExport } from "../composables/useImageExport";
import {
  ChevronDown, ChevronUp, ExternalLink, FolderOpen, Network, Play, RotateCcw, Square,
} from "lucide-vue-next";
import ContainerIndicator from "./ContainerIndicator.vue";
import ResourceInspector from "./ResourceInspector.vue";
import ProjectDashboard from "./ProjectDashboard.vue";
import ServiceOutput from "./ServiceOutput.vue";
import type {
  ComposeAction, ContainerAction, ContainerInfo, DockerOverview,
  DockerView, ServiceSelection, ServiceTab, TaskLogEvent,
} from "../types/dockforge";
import { extractProjectEndpoints } from "../utils/grouping";

const props = defineProps<{
  logs: TaskLogEvent[];
  activeTitle: string;
  running: boolean;
  widescreen: boolean;
  expanded: boolean;
  activeTab: ServiceTab;
  projectName: string | null;
  containerBusy: boolean;
  overview: DockerOverview;
  serviceSelected: ServiceSelection;
  detached?: boolean;
}>();

const emit = defineEmits<{
  (e: "clear"): void;
  (e: "open-view", view: DockerView, scope?: string): void;
  (e: "refresh-overview"): void;
  (e: "update:widescreen", value: boolean): void;
  (e: "update:expanded", value: boolean): void;
  (e: "update:activeTab", value: ServiceTab): void;
  (e: "container-action", container: ContainerInfo, action: Exclude<ContainerAction, "remove">): void;
  (e: "open-project", project: string): void;
  (e: "select-service", item: ServiceSelection): void;
  (e: "project-action", action: ComposeAction, service?: string): void;
  (e: "select-container", containerId: string): void;
  (e: "open-url", url: string): void;
  (e: "notify", payload: { kind: "success" | "error"; text: string }): void;
}>();

defineSlots<{ tree?(): unknown; tabs?(): unknown }>();

const containerId = computed(() => props.serviceSelected?.kind === "container" ? props.serviceSelected.id : undefined);
const container = computed(() => props.overview.containers.find(c => c.id === containerId.value));
const resource = computed(() => props.serviceSelected?.kind === "compose" ? null : props.serviceSelected);
const service = computed(() => props.serviceSelected?.kind === "compose" ? props.serviceSelected.service : undefined);
const projectContainers = computed(() => props.projectName
  ? props.overview.containers.filter(c => c.composeProject === props.projectName && (!service.value || c.composeService === service.value))
  : []);
const projectRunningCount = computed(() => projectContainers.value.filter(c => c.state === "running").length);
const projectEndpoints = computed(() => extractProjectEndpoints(projectContainers.value));

const { exporting, progress, downloadImages } = useImageExport(message => emit("notify", message));
const topologyScope = computed(() => {
  const item = props.serviceSelected;
  if (item?.kind === "network" || item?.kind === "container") return item.kind + ":" + item.id;
  return props.projectName ? "project:" + props.projectName : "all";
});

function selectTab(tab: ServiceTab) {
  emit("update:activeTab", tab);
  if (!props.expanded) emit("update:expanded", true);
}
</script>

<template>
  <footer class="console-panel" aria-label="服务">
    <div class="console-header" :class="{ 'services-collapsed-bar': !expanded }">
      <span v-if="expanded && !detached" class="services-title">服务</span>
      <button v-if="detached && containerId" class="btn-ghost btn-sm" @click="emit('select-service', null)">返回项目</button>
      <div class="console-tabs">
        <button v-if="!resource || containerId" class="console-tab" :class="{ active: activeTab === 'logs' }"
          @click="selectTab('logs')">日志</button>
        <button class="console-tab" :class="{ active: activeTab === 'dashboard' }"
          @click="selectTab('dashboard')">仪表盘</button>
        <button v-if="containerId" class="console-tab" :class="{ active: activeTab === 'inspect' }"
          @click="selectTab('inspect')">Inspect</button>
        <button v-if="!detached" class="console-tab" :class="{ active: activeTab === 'console' }"
          @click="selectTab('console')">控制台</button>
        <button v-if="!detached && resource?.kind === 'image'" class="console-tab" @click="emit('open-view', 'images')">全部镜像</button>
        <button v-else-if="!detached && resource?.kind !== 'volume'" class="console-tab" title="在编辑区查看网络拓扑"
          @click="emit('open-view', 'networks', topologyScope)"><Network :size="13" />网络拓扑</button>
        <template v-if="projectName">
          <span class="header-sep" />
          <span class="dashboard-inline-meta">
            <span class="dashboard-project-name" :title="projectName">{{ projectName }}{{ service ? " / " + service : "" }}</span>
            <span class="dashboard-inline-count">{{ projectRunningCount }}/{{ projectContainers.length }}</span>
            <span v-if="running" class="console-inline-title" :title="activeTitle">· 执行中</span>
          </span>
        </template>
        <div v-if="projectEndpoints.length > 0" class="console-endpoints">
          <button
            v-for="ep in projectEndpoints.slice(0, 4)"
            :key="ep.url"
            type="button"
            class="endpoint-pill"
            :title="`打开 ${ep.url} (${ep.containerName} → ${ep.privatePort})`"
            @click="emit('open-url', ep.url)"
          >
            <ExternalLink :size="11" />
            <span>:{{ ep.publicPort }}</span>
          </button>
        </div>
      </div>
      <div v-if="!detached" class="console-header-right">
        <template v-if="expanded && projectName">
          <button
            class="btn-ghost btn-icon idea-act-start"
            :disabled="running || containerBusy || !overview.connected"
            :title="service ? '部署 ' + service : '全部启动 (up -d)'"
            @click="emit('project-action', 'up', service)"
          >
            <Play :size="12" />
          </button>
          <button
            class="btn-ghost btn-icon"
            :disabled="running || containerBusy || !overview.connected || !projectContainers.length"
            title="重启"
            @click="emit('project-action', 'restart', service)"
          >
            <RotateCcw :size="12" />
          </button>
          <button
            class="btn-ghost btn-icon idea-act-stop"
            :disabled="running || containerBusy || !overview.connected || !projectRunningCount"
            title="停止"
            @click="emit('project-action', 'stop', service)"
          >
            <Square :size="11" />
          </button>
          <button
            v-if="!service"
            class="btn-ghost btn-sm idea-act-down"
            :disabled="running || containerBusy || !overview.connected || !projectContainers.length"
            title="下线 (down)"
            @click="emit('project-action', 'down')"
          >
            下线
          </button>
          <span class="header-sep" />
        </template>
        <label class="checkbox-row console-wide-toggle">
          <input
            type="checkbox"
            :checked="widescreen"
            @change="emit('update:widescreen', ($event.target as HTMLInputElement).checked)"
          />
          <span>宽屏</span>
        </label>
        <button
          class="btn-ghost btn-icon"
          :title="expanded ? '收起服务面板' : '展开服务面板'"
          :aria-expanded="expanded"
          @click="emit('update:expanded', !expanded)"
        >
          <ChevronDown v-if="expanded" :size="14" />
          <ChevronUp v-else :size="14" />
        </button>
      </div>
    </div>

    <div v-show="expanded" class="service-views"><slot name="tabs" /></div>
    <div v-show="expanded" class="services-split">
      <slot name="tree" />
      <div class="services-detail">
        <div v-if="exporting" class="archive-progress" role="status">
          {{ progress }}
        </div>
        <div v-if="container && activeTab !== 'console'" class="container-toolbar">
          <ContainerIndicator :container="container" icon />
          <strong :title="container.name">{{ container.name }}</strong>
          <span class="container-id">{{ container.shortId }}</span>
          <span class="container-image" :title="container.image">{{ container.image }}</span>
          <template v-if="!detached">
            <button v-if="container.composeProject" class="btn-sm" title="打开项目"
              @click="emit('open-project', container.composeProject)">
              <FolderOpen :size="13" /><span>打开项目</span>
            </button>
            <button class="btn-sm" :disabled="containerBusy || running" title="重启容器"
              @click="emit('container-action', container, 'restart')">
              <RotateCcw :size="13" /><span>重启</span>
            </button>
            <button v-if="container.state === 'running'" class="btn-sm" :disabled="containerBusy || running"
              title="停止容器" @click="emit('container-action', container, 'stop')">
              <Square :size="12" class="idea-act-stop" /><span>停止</span>
            </button>
            <button v-else class="btn-sm" :disabled="containerBusy || running"
              title="启动容器" @click="emit('container-action', container, 'start')">
              <Play :size="13" class="idea-act-start" /><span>启动</span>
            </button>
          </template>
        </div>

        <ServiceOutput
          v-if="activeTab === 'logs' || activeTab === 'console'"
          :logs="logs"
          :console-mode="activeTab === 'console'"
          :visible="expanded"
          :busy="containerBusy || running"
          :overview="overview"
          :project-name="projectName"
          :service-name="service"
          :container-id="containerId"
          @clear="emit('clear')"
          @select-container="emit('select-container', $event)"
          @open-url="emit('open-url', $event)"
        />
        <ResourceInspector
          v-else-if="resource"
          :selected="resource"
          :container="container"
          :overview="overview"
          :inspect="activeTab === 'inspect'" :exporting="exporting"
          @download="downloadImages"
          @refresh="emit('refresh-overview')"
          @cleared="emit('select-service', null)"
          @notify="emit('notify', $event)"
        />
        <ProjectDashboard v-else-if="projectContainers.length && projectName"
          :containers="projectContainers" :project="service ? projectName + '-' + service : projectName" :exporting="exporting"
          @select="emit('select-container', $event)" @download="downloadImages" />
        <div v-else class="empty-state">{{ projectName ? "该项目暂无容器" : "请选择项目或 Docker 资源" }}</div>
      </div>
    </div>
  </footer>
</template>
