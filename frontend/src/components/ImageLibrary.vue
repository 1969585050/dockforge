<script setup lang="ts">
import { computed, ref, shallowRef, watch } from "vue";
import { Download, Layers, RefreshCw, Search } from "lucide-vue-next";
import { useImageExport } from "../composables/useImageExport";
import type { ContainerInfo, DockerOverview } from "../types/dockforge";
import { formatBytes, formatTimestamp } from "../utils/grouping";
import ContainerIndicator from "./ContainerIndicator.vue";

const props = defineProps<{ overview: DockerOverview; refreshing: boolean }>();
const emit = defineEmits<{
  refresh: [];
  inspect: [kind: "container" | "image", id: string];
  notify: [message: { kind: "success" | "error"; text: string }];
}>();
const { exporting, progress, downloadImages } = useImageExport(message => emit("notify", message));
const query = shallowRef("");
const mode = shallowRef("all");
const checked = ref(new Set<string>());
const rows = computed(() => {
  const usage = new Map<string, ContainerInfo[]>();
  for (const c of props.overview.containers) {
    if (!c.imageId) continue;
    if (!usage.has(c.imageId)) usage.set(c.imageId, []);
    usage.get(c.imageId)!.push(c);
  }
  return props.overview.images.map(image => ({
    image, tags: image.repoTags.filter(t => t && !t.startsWith("<none>")), containers: usage.get(image.id) ?? [],
  }));
});
const filtered = computed(() => {
  const q = query.value.trim().toLowerCase();
  return rows.value.filter(({ image, tags, containers }) => {
    if (mode.value === "used" && !containers.length || mode.value === "unused" && containers.length ||
        mode.value === "untagged" && tags.length) return false;
    return !q || [image.id, ...tags, ...containers.map(c => c.name)].some(s => s.toLowerCase().includes(q));
  });
});
const selected = computed(() => rows.value.filter(r => checked.value.has(r.image.id)).map(r => r.image.id));
const visibleCount = computed(() => filtered.value.filter(r => checked.value.has(r.image.id)).length);
const all = computed(() => !!filtered.value.length && visibleCount.value === filtered.value.length);

watch(rows, () => {
  if (selected.value.length !== checked.value.size) checked.value = new Set(selected.value);
});
function toggleVisible() {
  const remove = all.value;
  for (const { image } of filtered.value) {
    if (remove) checked.value.delete(image.id);
    else checked.value.add(image.id);
  }
}
</script>

<template>
  <section class="main-pane images" aria-label="全部镜像">
    <div class="resource-tools">
      <label class="resource-search"><Search :size="14" />
        <input v-model="query" type="search" aria-label="搜索镜像" placeholder="镜像、标签、ID 或容器" />
      </label>
      <select v-model="mode" aria-label="镜像筛选">
        <option value="all">全部镜像 ({{ rows.length }})</option>
        <option value="used">已关联容器</option>
        <option value="unused">未关联容器</option>
        <option value="untagged">无标签</option>
      </select>
      <div class="spacer" />
      <button v-if="selected.length" class="btn-sm btn-ghost" @click="checked.clear()">清空选择</button>
      <button class="btn-sm btn-primary" :disabled="exporting || !selected.length"
        title="将选中的本地镜像和标签保存成一个 .tar 文件"
        @click="downloadImages(selected, 'docker')">
        <Download :size="14" />打包下载{{ selected.length ? " (" + selected.length + ")" : "" }}
      </button>
      <button class="btn-ghost btn-icon" title="刷新镜像" :disabled="refreshing" @click="emit('refresh')"><RefreshCw :size="14" /></button>
    </div>
    <div v-if="exporting" class="archive-progress" role="status">{{ progress }}</div>
    <div v-if="!overview.connected || !filtered.length" class="empty-state">
      {{ !overview.connected ? "Docker 未连接" : rows.length ? "未找到匹配的镜像" : "暂无本地镜像" }}
    </div>
    <div v-else class="image-scroll">
      <table>
        <thead><tr>
          <th><input type="checkbox" aria-label="全选当前结果" :checked="all"
            :indeterminate="!all && visibleCount > 0" @change="toggleVisible" /></th>
          <th>镜像与标签</th><th>镜像 ID</th><th>大小</th><th>创建时间</th><th>关联容器</th><th>操作</th>
        </tr></thead>
        <tbody>
          <tr v-for="{ image, tags, containers } in filtered" :key="image.id" :class="{ selected: checked.has(image.id) }">
            <td><input v-model="checked" type="checkbox" :value="image.id" :aria-label="'选择 ' + (tags[0] || image.shortId)" /></td>
            <td>
              <button class="cell-link" :title="'查看镜像详情 · ' + (tags.join(', ') || image.id)" @click="emit('inspect', 'image', image.id)">
                <Layers :size="15" />
                <span><span v-for="tag in tags" :key="tag" class="tag">{{ tag }}</span><span v-if="!tags.length">无标签</span></span>
              </button>
            </td>
            <td :title="image.id"><code>{{ image.shortId }}</code></td>
            <td>{{ formatBytes(image.size) }}</td>
            <td>{{ formatTimestamp(image.created) }}</td>
            <td>
              <button v-for="c in containers" :key="c.id" class="cell-link" :title="c.name" @click="emit('inspect', 'container', c.id)">
                <ContainerIndicator :container="c" />{{ c.name }}
              </button>
              <span v-if="!containers.length" class="muted">未关联</span>
            </td>
            <td><button class="btn-ghost btn-icon" :title="'下载镜像 ' + (tags[0] || image.shortId)" :disabled="exporting"
              @click="downloadImages([image.id], tags[0] || image.shortId)"><Download :size="15" /></button></td>
          </tr>
        </tbody>
      </table>
    </div>
    <div v-if="overview.connected" class="summary">{{ filtered.length }} / {{ rows.length }} 个镜像
      <span v-if="selected.length > visibleCount"> · 另有 {{ selected.length - visibleCount }} 个已选镜像不在当前筛选中</span>
    </div>
  </section>
</template>

<style scoped>
.image-scroll { flex: 1; overflow: auto; }
table { width: 100%; border-spacing: 0; text-align: left; font-size: 12px; white-space: nowrap; }
td, th { padding: 7px 10px; border-bottom: 1px solid var(--bg-panel); }
th { position: sticky; top: 0; background: var(--bg-root); color: var(--text-muted); font-weight: 500; }
th:first-child, th:last-child { width: 40px; }
tr:hover { background: var(--bg-hover); }
tr.selected { background: var(--accent-bg); }
.cell-link { display: flex; background: none; border: 0; padding: 2px 0; gap: 7px; text-align: left; color: var(--text); font-size: inherit; }
.cell-link:hover { color: #86b2ff; }
.cell-link svg { color: #79a2ee; flex-shrink: 0; }
.tag { display: block; max-width: clamp(230px, 30vw, 560px); white-space: normal; overflow-wrap: anywhere; line-height: 18px; }
code { font-family: var(--font-mono); }
.muted, .summary { color: var(--text-muted); }
.summary { font-size: 12px; border-top: 1px solid var(--bg-panel); padding: 8px 12px; }
</style>
