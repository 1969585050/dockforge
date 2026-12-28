<script setup lang="ts">
import { computed } from "vue";
import { Download, HardDrive, Layers, Network } from "lucide-vue-next";
import type { ContainerInfo } from "../types/dockforge";
import { formatPortMappings } from "../utils/grouping";
import ContainerIndicator from "./ContainerIndicator.vue";
import ContainerResources from "./ContainerResources.vue";

const props = defineProps<{ containers: ContainerInfo[]; project: string; exporting: boolean }>();
const emit = defineEmits<{
  select: [id: string];
  download: [ids: string[], name: string];
}>();

const imageIds = computed(() => [...new Set(props.containers.map(c => c.imageId).filter((id): id is string => !!id))]);
const complete = computed(() => props.containers.length > 0 && props.containers.every(c => c.imageId));
const volumes = computed(() => new Set(props.containers.flatMap(c =>
  c.mounts?.filter(m => m.kind === "volume").map(m => m.source) ?? [])));
const networks = computed(() => new Set(props.containers.flatMap(c => c.networks?.map(n => n.name) ?? [])));
</script>

<template>
  <section class="project-dashboard" aria-label="项目仪表盘">
    <div class="summary">
      <span><Layers :size="14" />{{ imageIds.length }} 个镜像</span>
      <span :title="[...volumes].join('\n')"><HardDrive :size="14" />{{ volumes.size }} 个卷</span>
      <span :title="[...networks].join('\n')"><Network :size="14" />{{ networks.size }} 个网络</span>
      <button class="btn-sm" :disabled="exporting || !complete"
        :title="complete ? '打包当前列表中的镜像和标签为 .tar，不含挂载数据' : '缺少镜像 ID，请刷新后重试'"
        @click="emit('download', imageIds, project)"><Download :size="13" />打包下载镜像</button>
    </div>
    <div class="scroll">
      <table>
        <thead><tr><th>容器</th><th>状态</th><th>镜像</th><th>端口映射</th><th>卷与挂载</th><th>网络</th></tr></thead>
        <tbody>
          <tr v-for="c in containers" :key="c.id">
            <td>
              <button class="log-container-link" :title="'查看日志 · ' + c.name" @click="emit('select', c.id)">
                <ContainerIndicator :container="c" /><span>{{ c.name }}</span>
              </button>
            </td>
            <td>{{ c.status }}</td>
            <td>
              <div class="image">
                <span :title="c.image">{{ c.image }}</span>
                <button class="btn-ghost btn-icon" :disabled="exporting || !c.imageId" :title="'下载镜像 ' + c.image"
                  @click="c.imageId && emit('download', [c.imageId], c.image)"><Download :size="13" /></button>
              </div>
            </td>
            <td>{{ formatPortMappings(c.ports) }}</td>
            <td><ContainerResources :container="c" field="mounts" /></td>
            <td><ContainerResources :container="c" field="networks" /></td>
          </tr>
        </tbody>
      </table>
    </div>
  </section>
</template>

<style scoped>
.project-dashboard { display: flex; flex-direction: column; min-height: 0; font-size: 12px; }
.summary, .summary span, .image, .log-container-link { display: flex; align-items: center; gap: 6px; }
.summary { gap: 7px 18px; flex-wrap: wrap; padding: 6px 12px; border-bottom: 1px solid var(--border); }
.summary span { color: var(--text-muted); }
.summary button { margin-left: auto; }
.scroll { overflow: auto; }
table { width: 100%; text-align: left; border-spacing: 0; font-size: inherit; }
th, td { padding: 7px 10px; border-bottom: 1px solid var(--bg-panel); vertical-align: middle; line-height: 18px; }
th { color: var(--text-muted); font-weight: 500; background: var(--bg-root); position: sticky; top: 0; z-index: 1; white-space: nowrap; }
td:nth-child(2), td:nth-child(6) { min-width: 115px; }
td:nth-child(4) { max-width: 215px; min-width: 115px; overflow-wrap: anywhere; }
td:nth-child(5) { min-width: 180px; }
tbody tr:hover { background: var(--bg-hover); }
.log-container-link { text-decoration: none; }
.image span, .log-container-link span { max-width: clamp(122px, 17cqw, 340px); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.image button { flex-shrink: 0; width: 22px; height: 22px; }
@container (max-width: 970px) {
  table { min-width: 780px; }
  th, td { padding: 5px 7px; }
  td:nth-child(2), td:nth-child(6) { min-width: 92px; }
  td:nth-child(5) { min-width: 152px; }
  .image span, .log-container-link span { max-width: 110px; }
  .summary { gap: 6px 12px; }
}
</style>
