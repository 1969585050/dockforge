<script setup lang="ts">
import { computed } from "vue";
import { Download, HardDrive, Layers, Network } from "lucide-vue-next";
import type { ContainerInfo } from "../types/dockforge";
import { portMappings } from "../utils/grouping";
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
        <thead><tr>
          <th>容器</th><th>状态</th><th>镜像</th><th>端口映射</th>
          <th class="extra">卷与挂载</th><th class="extra">网络</th>
        </tr></thead>
        <tbody>
          <tr v-for="c in containers" :key="c.id">
            <td>
              <button class="log-container-link" :title="'查看日志 · ' + c.name" @click="emit('select', c.id)">
                <ContainerIndicator :container="c" /><span class="tail"><bdi>{{ c.name }}</bdi></span>
              </button>
            </td>
            <td class="status" :title="c.status">{{ c.status }}</td>
            <td>
              <div class="image">
                <span class="image-name" :title="c.image">
                  <span class="tail"><bdi>{{ c.image.slice(0, c.image.lastIndexOf("/") + 1) }}</bdi></span>
                  <span class="image-tag">{{ c.image.slice(c.image.lastIndexOf("/") + 1) }}</span>
                </span>
                <button class="btn-ghost btn-icon" :disabled="exporting || !c.imageId" :title="'下载镜像 ' + c.image"
                  @click="c.imageId && emit('download', [c.imageId], c.image)"><Download :size="13" /></button>
              </div>
            </td>
            <td class="ports">
              <span v-for="mapping in portMappings(c.ports)" :key="mapping" :title="mapping">{{ mapping }}</span>
              <span v-if="!c.ports.length">—</span>
            </td>
            <td class="extra" :class="{ empty: !c.mounts?.length }" aria-label="卷与挂载">
              <ContainerResources :container="c" field="mounts" compact />
            </td>
            <td class="extra" :class="{ empty: !c.networks?.length }" aria-label="网络">
              <ContainerResources :container="c" field="networks" compact />
            </td>
          </tr>
        </tbody>
      </table>
    </div>
  </section>
</template>

<style scoped>
.project-dashboard { display: flex; flex-direction: column; min-height: 0; font-size: 12px; }
.summary, .summary span, .image, .log-container-link { display: flex; align-items: center; gap: 6px; }
.summary { gap: 6px 16px; flex-wrap: wrap; padding: 5px 12px; border-bottom: 1px solid var(--border); }
.summary span { color: var(--text-muted); }
.summary button { margin-left: auto; }
.scroll { overflow: auto; }
table, thead, tbody { display: block; }
table { text-align: left; border-spacing: 0; font-size: inherit; }
thead { position: sticky; top: 0; z-index: 1; color: var(--text-muted); background: var(--bg-root); }
tr {
  display: grid;
  grid-template-columns: minmax(0, 1.35fr) minmax(0, 1fr) minmax(0, 1.2fr) minmax(200px, 1.15fr) minmax(0, 1.85fr) minmax(0, 1.55fr);
  align-items: center;
  border-bottom: 1px solid var(--bg-panel);
  padding: 6px 2px;
  row-gap: 3px;
}
th, td { min-width: 0; padding: 0 10px; font-weight: 400; line-height: 18px; }
tbody tr:hover { background: var(--bg-hover); }
.log-container-link { max-width: 100%; color: #84afff; text-decoration: none; font-family: inherit; }
.log-container-link:hover { text-decoration: underline; }
.tail, .image-tag, .status, .ports span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
/* 先省略项目或仓库前缀，保留服务名、实例序号和镜像名。 */
.tail { direction: rtl; text-align: left; }
.status, .extra { color: var(--text-muted); }
.ports { display: flex; flex-wrap: wrap; gap: 2px 10px; font-variant-numeric: tabular-nums; }
.image-name { display: flex; min-width: 0; }
.image-tag { flex: none; max-width: 100%; }
.image button { flex: none; width: 22px; height: 22px; color: var(--text-muted); }
.image button:hover { color: var(--text); }

@container (max-width: 1280px) {
  tr { grid-template-columns: minmax(0, 1.55fr) minmax(0, 1fr) minmax(0, 1.15fr) minmax(194px, 1.15fr); }
  th, td { padding: 0 8px; }
  th.extra, td.empty { display: none; }
  td.extra { grid-column: span 2; }
  td.extra:has(+ .empty), td.empty + td.extra { grid-column: 1 / -1; }
}
@container (max-width: 710px) {
  thead { display: none; }
  tr { grid-template-columns: minmax(0, 1.2fr) minmax(192px, 1fr); }
  .summary { gap: 4px 10px; padding-inline: 10px; }
  td.extra { grid-column: 1 / -1; }
}
@container (max-width: 420px) {
  tr { grid-template-columns: minmax(0, 1fr); }
}
</style>
