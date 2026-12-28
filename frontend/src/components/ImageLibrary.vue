<script setup lang="ts">
import { computed, ref, shallowRef, toRef, watch } from "vue";
import { Clock3, Download, HardDrive, Layers, LayoutGrid, List, RefreshCw, Search, Trash2, Upload, X } from "lucide-vue-next";
import { api } from "../api/tauri";
import { useImageExport } from "../composables/useImageExport";
import { useWorkspaceState } from "../composables/useWorkspaceState";
import type { DockerOverview } from "../types/dockforge";
import { formatBytes, formatTimestamp } from "../utils/grouping";
import { archiveBatch, imageRows, removalBatch, type ImageBatch } from "../utils/imageLibrary";
import ContainerIndicator from "./ContainerIndicator.vue";
import ImageBatchDialog from "./ImageBatchDialog.vue";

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
const grid = toRef(useWorkspaceState(), "imageGrid");
const batch = shallowRef<ImageBatch>();
const rows = computed(() => imageRows(props.overview));
const filtered = computed(() => {
  const q = query.value.trim().toLowerCase();
  return rows.value.filter(({ image, tags, containers }) => {
    if (mode.value === "used" && !containers.length || mode.value === "unused" && containers.length ||
        mode.value === "untagged" && tags.length) return false;
    return !q || [image.id, ...tags, ...containers.map(c => c.name)].some(s => s.toLowerCase().includes(q));
  });
});
const selected = computed(() => rows.value.filter(r => checked.value.has(r.image.id)));
const selectedIds = computed(() => selected.value.map(r => r.image.id));
const visibleCount = computed(() => filtered.value.filter(r => checked.value.has(r.image.id)).length);
const all = computed(() => !!filtered.value.length && visibleCount.value === filtered.value.length);

watch(rows, () => {
  if (selected.value.length !== checked.value.size) checked.value = new Set(selectedIds.value);
});
function toggleVisible() {
  const remove = all.value;
  for (const { image } of filtered.value) {
    if (remove) checked.value.delete(image.id);
    else checked.value.add(image.id);
  }
}

function requestLoad(paths: string[]) {
  if (!paths.length || batch.value) return;
  if (!props.overview.connected || exporting.value) {
    emit("notify", { kind: "error", text: exporting.value ? "请等待镜像打包完成" : "Docker 未连接" });
    return;
  }
  batch.value = archiveBatch(paths);
}
async function pickArchives() {
  try {
    const paths = await api.pickImageArchives();
    if (paths) requestLoad(paths);
  } catch (e) {
    emit("notify", { kind: "error", text: String(e) });
  }
}
function finished(completed: string[]) {
  if (batch.value?.kind === "remove") {
    for (const id of completed) checked.value.delete(id);
  }
  if (completed.length === batch.value?.items.length) {
    const text = batch.value.kind === "remove" ? "已删除 " + completed.length + " 个镜像" : "已加载 " + completed.length + " 个镜像归档";
    emit("notify", { kind: "success", text });
  }
  emit("refresh");
}
defineExpose({ requestLoad });
</script>

<template>
  <section class="main-pane images" :class="{ grid }" aria-label="全部镜像">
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
      <div class="modes" role="group" aria-label="镜像视图">
        <button title="列表视图" :aria-pressed="!grid" @click="grid = false"><List :size="15" /></button>
        <button title="网格视图" :aria-pressed="grid" @click="grid = true"><LayoutGrid :size="14" /></button>
      </div>
      <button class="btn-ghost btn-icon" title="刷新镜像" :disabled="refreshing" @click="emit('refresh')"><RefreshCw :size="14" /></button>
      <button class="btn-sm load" title="选择镜像归档，也可直接拖入此页面" :disabled="!overview.connected || exporting" @click="pickArchives">
        <Upload :size="14" />加载镜像
      </button>
    </div>
    <div v-if="exporting" class="archive-progress" role="status">{{ progress }}</div>
    <div v-if="!overview.connected || !filtered.length" class="empty-state">
      <Layers :size="30" />
      {{ !overview.connected ? "Docker 未连接" : rows.length ? "未找到匹配的镜像" : "暂无本地镜像" }}
      <span v-if="overview.connected && !rows.length">将 .tar 镜像包拖到这里，或点击「加载镜像」</span>
      <button v-if="overview.connected && rows.length" class="btn-sm" @click="mode = 'all'; query = ''">清除筛选</button>
    </div>
    <div v-else class="image-scroll">
      <table aria-label="本地镜像">
        <thead><tr>
          <th class="pick">
            <label><input type="checkbox" aria-label="全选当前结果" :checked="all"
              :indeterminate="!all && visibleCount > 0" @change="toggleVisible" />
              <span v-if="grid">全选当前结果</span>
            </label>
          </th>
          <th class="identity">镜像与标签</th><th class="id">镜像 ID</th><th class="size">大小</th>
          <th class="created">创建时间</th><th class="usage">关联容器</th><th class="action">操作</th>
        </tr></thead>
        <tbody>
          <tr v-for="{ image, tags, names, containers } in filtered" :key="image.id" :class="{ selected: checked.has(image.id) }">
            <td class="pick"><input v-model="checked" type="checkbox" :value="image.id" :aria-label="'选择 ' + (tags[0] || image.shortId)" /></td>
            <td class="identity">
              <button class="cell-link image-name" :title="'查看镜像详情 · ' + (tags.join(', ') || image.id)" @click="emit('inspect', 'image', image.id)">
                <span class="glyph" :class="{ muted: !tags.length }"><Layers :size="16" /></span>
                <span class="names">
                  <span v-for="repo in names" :key="repo.name" class="reference">
                    <span class="repo"><bdi dir="ltr">{{ repo.name }}</bdi></span>
                    <span v-if="repo.versions.length" class="version">{{ repo.versions.join(' · ') }}</span>
                  </span>
                  <span v-if="!tags.length" class="muted">无标签</span>
                </span>
              </button>
              <div class="compact-meta" :title="image.id"><code>{{ image.shortId }}</code><span>{{ formatTimestamp(image.created) }}</span></div>
            </td>
            <td class="id" :title="image.id"><code>{{ image.shortId }}</code></td>
            <td class="size"><HardDrive v-if="grid" :size="13" />{{ formatBytes(image.size) }}</td>
            <td class="created"><Clock3 v-if="grid" :size="13" />{{ formatTimestamp(image.created) }}</td>
            <td class="usage">
              <button v-for="c in containers" :key="c.id" class="cell-link" :title="c.name" @click="emit('inspect', 'container', c.id)">
                <ContainerIndicator :container="c" /><span>{{ c.name }}</span>
              </button>
              <span v-if="!containers.length" class="muted">未关联</span>
            </td>
            <td class="action">
              <button class="btn-ghost btn-icon" :title="'下载镜像 ' + (tags[0] || image.shortId)" :disabled="exporting"
                @click="downloadImages([image.id], tags[0] || image.shortId)"><Download :size="15" /></button>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
    <footer v-if="overview.connected" class="summary">
      <div class="counts" role="status">
        <span>{{ filtered.length }} / {{ rows.length }} 个镜像</span>
        <template v-if="selected.length">
          <b>已选 {{ selected.length }}</b>
          <span v-if="selected.length > visibleCount" class="outside">筛选外 {{ selected.length - visibleCount }}</span>
          <button class="btn-ghost btn-icon" title="清空选择" @click="checked.clear()"><X :size="13" /></button>
        </template>
        <span v-else class="hint">拖入镜像包即可加载</span>
      </div>
      <div class="actions">
        <button class="btn-sm btn-ghost remove" :disabled="!selected.length || exporting"
          @click="batch = removalBatch(selected, filtered)"><Trash2 :size="14" />批量删除</button>
        <button class="btn-sm btn-primary" :disabled="exporting || !selected.length"
          title="将选中的本地镜像和标签保存成一个 .tar 文件" @click="downloadImages(selectedIds, 'docker')">
          <Download :size="14" />打包下载
        </button>
      </div>
    </footer>
    <ImageBatchDialog v-if="batch" :batch="batch" :connected="overview.connected" @close="batch = undefined" @finished="finished" />
  </section>
</template>

<style scoped>
.images { container-type: inline-size; font-size: 12px; }
.resource-tools, .summary { flex: none; gap: 8px; padding: 9px 12px; }
.resource-tools select { min-width: 0; max-width: 140px; }
.resource-search { flex: 1 1 135px; min-width: 110px; max-width: 370px; background: var(--bg-panel); }
.resource-search input { flex: 1; width: 0; min-width: 0; }
.modes, .summary, .counts, .actions, .pick label, .reference { display: flex; align-items: center; }
.modes { margin-left: auto; border: 1px solid var(--border); border-radius: 6px; padding: 2px; gap: 2px; }
.modes button { padding: 0; border: 0; border-radius: 4px; width: 29px; height: 22px; background: transparent; }
.modes button:hover { background: var(--bg-hover); }
.modes [aria-pressed=true] { background: var(--bg-active); color: #d4e2ff; }
.load { background: var(--accent-bg); border-color: #375589; color: #b7d2ff; height: 28px; }
.image-scroll { flex: 1; overflow: auto; }
table { width: 100%; border-spacing: 0; table-layout: fixed; text-align: left; white-space: nowrap; }
th, td { padding: 7px 6px; border-bottom: 1px solid var(--bg-panel); }
th { position: sticky; top: 0; z-index: 1; background: #202124; color: #a9adb6; font-weight: 500; }
.pick { width: 32px; padding-left: 12px; }
.pick label { gap: 8px; cursor: pointer; }
.id { width: 108px; }
.size { width: 75px; text-align: right; font-variant-numeric: tabular-nums; }
.created { width: 153px; padding-left: 16px; color: #9ca1ab; }
.usage { width: 21%; }
.action { width: 43px; text-align: center; }
tbody tr:hover { background: #222429; }
tbody tr.selected { background: var(--accent-bg); }
.cell-link { display: flex; background: none; border: 0; padding: 2px 0; gap: 7px; text-align: left; color: var(--text); font-size: inherit; max-width: 100%; }
.cell-link:hover:not(:disabled) { background: none; color: #9ac3ff; }
.image-name { width: 100%; color: #dee1e8; font-size: 13px; }
.glyph { display: grid; place-items: center; flex: none; color: #80c9c1; }
.names { flex: 1; min-width: 0; }
.reference { gap: 6px; }
.reference + .reference { margin-top: 3px; }
.repo, .version, .usage button span:last-child { overflow: hidden; text-overflow: ellipsis; }
.repo { direction: rtl; text-align: left; font-weight: 500; }
.version { flex: none; max-width: 45%; background: var(--accent-bg); color: #a6c6ff; border-radius: 4px; padding: 1px 5px; font: 11px/16px var(--font-mono); }
code { font: 12px var(--font-mono); color: #a5adbd; }
.compact-meta { display: none; }
.muted { color: var(--text-muted); }
.summary { flex-wrap: wrap; color: #a9adb6; border-top: 1px solid var(--border); padding-block: 6px; }
.counts { flex-wrap: wrap; gap: 8px; }
.counts b { color: #9ac3ff; font-weight: 500; }
.outside { color: #e6b66a; }
.hint { padding-left: 10px; border-left: 1px solid var(--border); color: var(--text-muted); }
.actions { gap: 6px; margin-left: auto; }
.remove:not(:disabled) { color: #f69497; }
.remove:hover:not(:disabled) { background: var(--danger-bg); }

.grid table, .grid thead, .grid thead tr { display: block; }
.grid thead { position: sticky; top: 0; z-index: 1; }
.grid th:first-child { display: block; width: 100%; padding: 7px 13px; }
.grid th:not(:first-child) { position: absolute; width: 1px; height: 1px; clip-path: inset(50%); padding: 0; }
.grid tbody { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 235px), 1fr)); gap: 10px; padding: 10px; }
.grid tbody tr {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto 26px;
  grid-template-areas: "name name check" "id size size" "time time time" "usage usage action";
  grid-template-rows: auto auto auto 1fr;
  align-items: center;
  padding: 11px 12px 6px;
  border: 1px solid var(--border);
  border-radius: 9px;
  background: #212327;
}
.grid tbody tr:hover { border-color: #566274; }
.grid tbody tr.selected { border-color: #5685de; background: #202f49; }
.grid td { min-width: 0; width: auto; padding: 0; border: 0; }
.grid .pick { grid-area: check; align-self: start; justify-self: end; padding-top: 3px; }
.grid .identity { grid-area: name; align-self: start; padding-bottom: 9px; }
.grid .image-name { min-height: 40px; padding: 0; gap: 9px; }
.grid .glyph { width: 32px; height: 32px; border-radius: 8px; background: #2a4144; }
.grid .glyph.muted { background: var(--bg-panel-alt); }
.grid .reference { flex-direction: column; align-items: flex-start; gap: 3px; }
.grid .repo, .grid .version { max-width: 100%; }
.grid .repo { font-weight: 600; }
.grid .id { grid-area: id; }
.grid .size, .grid .created { display: flex; align-items: center; gap: 6px; }
.grid .size { grid-area: size; justify-content: flex-end; }
.grid .created { grid-area: time; padding: 5px 0 9px; }
.grid .usage, .grid .action { padding-top: 5px; border-top: 1px solid var(--border); height: 100%; display: flex; }
.grid .usage { grid-area: usage; flex-direction: column; justify-content: center; align-items: flex-start; }
.grid .action { grid-area: action; align-items: center; }

@container (max-width: 820px) {
  .images:not(.grid) :is(.id, .created) { display: none; }
  .images:not(.grid) .compact-meta { display: flex; flex-wrap: wrap; gap: 1px 12px; padding-left: 23px; margin-top: 2px; color: #999faa; font-size: 11px; }
  .compact-meta code { font-size: 11px; }
  .usage { width: 23%; padding-left: 13px; }
}
@container (max-width: 600px) {
  .resource-tools, .summary { padding-inline: 8px; gap: 5px; }
  .resource-search { max-width: none; }
  .hint { display: none; }
  .size { width: 63px; }
  .action { width: 38px; }
}
@container (max-width: 480px) {
  .resource-tools { display: grid; grid-template-columns: auto minmax(0, 1fr) 120px; }
  .resource-search { grid-column: 1 / 3; }
  .resource-tools select { width: 100%; }
  .modes { margin-left: 0; }
  .load { margin-left: auto; }
  .images:not(.grid) .reference { flex-wrap: wrap; gap: 2px; }
  .images:not(.grid) .version { max-width: 100%; }
}
</style>
