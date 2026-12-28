<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { Copy, Download, ExternalLink, Trash2 } from "lucide-vue-next";
import ContainerResources from "./ContainerResources.vue";
import type { ContainerInfo, DockerOverview, SelectedItem } from "../types/dockforge";
import {
  extractContainerEndpoints,
  formatBytes,
  formatPortMappings,
  formatTimestamp,
} from "../utils/grouping";
import { api } from "../api/tauri";

const props = defineProps<{
  selected: Exclude<SelectedItem, { kind: "stack" } | null>;
  overview: DockerOverview;
  container?: ContainerInfo;
  inspect: boolean;
  exporting: boolean;
}>();

const emit = defineEmits<{
  (e: "refresh"): void;
  (e: "download", ids: string[], name: string): void;
  (e: "cleared"): void;
  (e: "notify", payload: { kind: "success" | "error"; text: string }): void;
}>();

const containerInspect = ref("");
const containerEndpoints = computed(() => props.container?.state === "running"
  ? extractContainerEndpoints(props.container.ports)
  : []);

watch(
  () => props.inspect ? props.container?.id : undefined,
  async (id, _, onCleanup) => {
    if (!id) return;
    let current = true;
    onCleanup(() => { current = false; });
    containerInspect.value = "读取中…";
    try {
      const json = await api.inspectContainer(id);
      if (current) containerInspect.value = json;
    } catch (err) {
      if (current) containerInspect.value = String(err);
    }
  },
  { immediate: true },
);

async function openEndpoint(url: string) {
  try {
    await api.openUrl(url);
  } catch (err) {
    emit("notify", { kind: "error", text: String(err) });
  }
}

async function copyEndpoint(url: string) {
  try {
    await navigator.clipboard.writeText(url);
    emit("notify", { kind: "success", text: `已复制 ${url}` });
  } catch (err) {
    emit("notify", { kind: "error", text: `复制失败: ${String(err)}` });
  }
}

const image = computed(() => {
  const sel = props.selected;
  return sel.kind === "image"
    ? props.overview.images.find((i) => i.id === sel.id) ?? null
    : null;
});

const volume = computed(() => {
  const sel = props.selected;
  return sel.kind === "volume"
    ? props.overview.volumes.find((v) => v.name === sel.name) ?? null
    : null;
});

const network = computed(() => {
  const sel = props.selected;
  return sel.kind === "network"
    ? props.overview.networks.find((n) => n.id === sel.id) ?? null
    : null;
});

async function deleteImage() {
  if (!image.value) return;
  try {
    await api.removeImage(image.value.id, true);
    emit("notify", { kind: "success", text: "镜像已删除" });
    emit("cleared");
    emit("refresh");
  } catch (err) {
    emit("notify", { kind: "error", text: String(err) });
  }
}

async function deleteVolume() {
  if (!volume.value) return;
  try {
    await api.removeVolume(volume.value.name, true);
    emit("notify", { kind: "success", text: "数据卷已删除" });
    emit("cleared");
    emit("refresh");
  } catch (err) {
    emit("notify", { kind: "error", text: String(err) });
  }
}

async function deleteNetwork() {
  if (!network.value) return;
  try {
    await api.removeNetwork(network.value.id);
    emit("notify", { kind: "success", text: "网络已删除" });
    emit("cleared");
    emit("refresh");
  } catch (err) {
    emit("notify", { kind: "error", text: String(err) });
  }
}
</script>

<template>
  <section class="main-pane inspector-embedded">
    <template v-if="container">
      <pre v-if="inspect" class="console-body inspect-json">{{ containerInspect }}</pre>
      <div v-else class="inspector-body">
        <div class="kv-grid">
          <div class="kv-label">状态</div>
          <div class="kv-value">{{ container.status }}</div>
          <div class="kv-label">镜像</div>
          <div class="kv-value pane-actions">
            {{ container.image }}
            <button class="btn-sm" :disabled="exporting || !container.imageId"
              @click="container.imageId && emit('download', [container.imageId], container.image)">
              <Download :size="13" />下载镜像
            </button>
          </div>
          <template v-if="containerEndpoints.length > 0">
            <div class="kv-label">访问地址</div>
            <div class="kv-value endpoint-list">
              <span v-for="ep in containerEndpoints" :key="ep.url" class="endpoint-chip">
                <button
                  type="button"
                  class="endpoint-link"
                  :title="`在浏览器打开 ${ep.url}`"
                  @click="openEndpoint(ep.url)"
                >
                  <ExternalLink :size="11" />
                  <span>{{ ep.url }}</span>
                  <span class="endpoint-port-hint">→{{ ep.privatePort }}</span>
                </button>
                <button
                  type="button"
                  class="endpoint-copy-btn"
                  :title="`复制 ${ep.url}`"
                  @click="copyEndpoint(ep.url)"
                >
                  <Copy :size="11" />
                </button>
              </span>
            </div>
          </template>
          <div class="kv-label">端口映射</div>
          <div class="kv-value">{{ formatPortMappings(container.ports) }}</div>
          <template v-if="container.composeProject">
            <div class="kv-label">Compose 项目</div>
            <div class="kv-value">{{ container.composeProject }}</div>
          </template>
          <template v-if="container.composeConfigFiles?.length">
            <div class="kv-label">配置文件</div>
            <div class="kv-value">
              <div v-for="file in container.composeConfigFiles" :key="file">{{ file }}</div>
            </div>
          </template>
          <template v-if="container.composeWorkingDir">
            <div class="kv-label">运行目录</div>
            <div class="kv-value">{{ container.composeWorkingDir }}</div>
          </template>
          <div class="kv-label">卷与挂载</div>
          <div class="kv-value"><ContainerResources :container="container" field="mounts" /></div>
          <div class="kv-label">网络</div>
          <div class="kv-value"><ContainerResources :container="container" field="networks" /></div>
        </div>
      </div>
    </template>

    <!-- 镜像 -->
    <template v-else-if="image">
      <div class="pane-header">
        <div class="pane-title-wrap">
          <h2 class="pane-title">{{ image.repoTags[0] || image.shortId }}</h2>
          <span class="badge">{{ formatBytes(image.size) }}</span>
        </div>
        <div class="pane-actions">
          <button class="btn-sm" :disabled="exporting" @click="emit('download', [image.id], image.repoTags[0] || image.shortId)">
            <Download :size="13" />下载镜像
          </button>
          <button class="btn-danger btn-sm" :disabled="exporting" @click="deleteImage">
            <Trash2 :size="13" /> 删除镜像
          </button>
        </div>
      </div>
      <div class="inspector-body">
        <div class="kv-grid">
          <div class="kv-label">ID</div>
          <div class="kv-value">{{ image.id }}</div>
          <div class="kv-label">标签</div>
          <div class="kv-value">{{ image.repoTags.join(", ") || "&lt;none&gt;" }}</div>
          <div class="kv-label">大小</div>
          <div class="kv-value">{{ formatBytes(image.size) }}</div>
          <div class="kv-label">创建时间</div>
          <div class="kv-value">{{ formatTimestamp(image.created) }}</div>
        </div>
      </div>
    </template>

    <!-- 数据卷 -->
    <template v-else-if="volume">
      <div class="pane-header">
        <div class="pane-title-wrap">
          <h2 class="pane-title">{{ volume.name }}</h2>
          <span class="badge">{{ volume.driver }}</span>
        </div>
        <div class="pane-actions">
          <button class="btn-danger btn-sm" @click="deleteVolume">
            <Trash2 :size="13" /> 删除数据卷
          </button>
        </div>
      </div>
      <div class="inspector-body">
        <div class="kv-grid">
          <div class="kv-label">名称</div>
          <div class="kv-value">{{ volume.name }}</div>
          <div class="kv-label">驱动</div>
          <div class="kv-value">{{ volume.driver }}</div>
          <div class="kv-label">挂载点</div>
          <div class="kv-value">{{ volume.mountpoint }}</div>
          <div v-if="volume.composeProject" class="kv-label">Compose 项目</div>
          <div v-if="volume.composeProject" class="kv-value">{{ volume.composeProject }}</div>
        </div>
      </div>
    </template>

    <!-- 网络 -->
    <template v-else-if="network">
      <div class="pane-header">
        <div class="pane-title-wrap">
          <h2 class="pane-title">{{ network.name }}</h2>
          <span class="badge">{{ network.driver }}</span>
        </div>
        <div class="pane-actions">
          <button class="btn-danger btn-sm" @click="deleteNetwork">
            <Trash2 :size="13" /> 删除网络
          </button>
        </div>
      </div>
      <div class="inspector-body">
        <div class="kv-grid">
          <div class="kv-label">ID</div>
          <div class="kv-value">{{ network.shortId }}</div>
          <div class="kv-label">驱动</div>
          <div class="kv-value">{{ network.driver }}</div>
          <div class="kv-label">作用域</div>
          <div class="kv-value">{{ network.scope }}</div>
          <div class="kv-label">子网</div>
          <div class="kv-value">{{ network.subnets?.join(", ") || "—" }}</div>
          <div class="kv-label">网关</div>
          <div class="kv-value">{{ network.gateways?.join(", ") || "—" }}</div>
          <div class="kv-label">内部网络</div>
          <div class="kv-value">{{ network.internal ? "是" : "否" }}</div>
        </div>
      </div>
    </template>

    <div v-else class="empty-state">
      <div>该资源已不存在</div>
    </div>
  </section>
</template>
