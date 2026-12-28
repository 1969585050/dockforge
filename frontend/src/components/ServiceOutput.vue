<script setup lang="ts">
import { computed, onMounted, ref, shallowRef, toRef, watch } from "vue";
import { useWorkspaceState } from "../composables/useWorkspaceState";
import { ArrowDownToLine, RefreshCw, Trash2, WrapText } from "lucide-vue-next";
import { api } from "../api/tauri";
import { useRowWindow } from "../composables/useRowWindow";
import type { DockerOverview, ProjectLogLine, TaskLogEvent } from "../types/dockforge";
import { formatConsoleLineHtml } from "../utils/consoleFormat";
import { containerLogLines, parseLogLineSegments } from "../utils/grouping";

const props = defineProps<{
  logs: TaskLogEvent[];
  consoleMode: boolean;
  visible: boolean;
  busy: boolean;
  overview: DockerOverview;
  projectName: string | null;
  serviceName?: string;
  containerId?: string;
}>();
const emit = defineEmits<{
  clear: [];
  "select-container": [id: string];
  "open-url": [url: string];
}>();

const bodyEl = ref<HTMLElement | null>(null);
const wrapLines = toRef(useWorkspaceState(), "wrapLines");
const lines = shallowRef<ProjectLogLine[]>([]);
const loading = ref(false);
const error = ref("");
const containerPortsMap = computed(() => new Map(props.overview.containers.map(c => [c.id, c.ports])));
const visibleLines = computed(() => {
  if (!props.serviceName) return lines.value;
  const ids = new Set(props.overview.containers.filter(c =>
    c.composeProject === props.projectName && c.composeService === props.serviceName).map(c => c.id));
  return lines.value.filter(line => ids.has(line.containerId));
});

const count = computed(() => !props.visible ? 0 : props.consoleMode ? props.logs.length : visibleLines.value.length);
const { range, sync } = useRowWindow(bodyEl, () => count.value, () => wrapLines.value ? 0 : 21);
let nextKey = 0;
const formatted = new WeakMap<TaskLogEvent, { key: number; html: string }>();
const taskRows = computed(() => props.logs.slice(range.value.start, range.value.end).map(item => {
  let row = formatted.get(item);
  if (!row) {
    row = { key: ++nextKey, html: formatConsoleLineHtml(item) };
    formatted.set(item, row);
  }
  return row;
}));
const projectRows = computed(() => visibleLines.value.slice(range.value.start, range.value.end).map(item => ({
  ...item, segments: parseLogLineSegments(item.line, containerPortsMap.value.get(item.containerId)),
})));

let request = 0;
function clearLines() {
  ++request;
  loading.value = false;
  lines.value = [];
  error.value = "";
}

async function refresh() {
  const { projectName, containerId } = props;
  if (!props.overview.connected || (!containerId && !projectName)) return;
  const token = ++request;
  loading.value = true;
  error.value = "";
  try {
    const result = containerId
      ? containerLogLines(containerId, await api.getContainerLogs(containerId, 300))
      : await api.getComposeProjectLogs(projectName!, 80, props.serviceName || undefined);
    if (token === request) lines.value = result;
  } catch (err) {
    if (token === request) error.value = String(err);
  } finally {
    if (token === request) loading.value = false;
  }
}

watch(
  () => [props.projectName, props.serviceName, props.containerId, props.overview.connected, props.consoleMode, props.visible, props.busy],
  () => {
    clearLines();
    if (props.visible && !props.consoleMode && !props.busy) void refresh();
  },
  { immediate: true },
);

watch(
  () => [props.visible && props.consoleMode ? props.logs : null, lines.value, props.visible, props.consoleMode],
  scrollToBottom,
  { flush: "post" },
);

onMounted(scrollToBottom);
function scrollToBottom() {
  if (props.visible && bodyEl.value) {
    bodyEl.value.scrollTop = bodyEl.value.scrollHeight;
    sync();
  }
}

function handleClear() {
  if (props.consoleMode) emit("clear");
  else clearLines();
}
</script>

<template>
  <div class="console-content-row">
    <div
      ref="bodyEl"
      class="console-body"
      :class="{ 'wrap-lines': wrapLines, 'fixed-lines': !wrapLines && count > 120 }"
    >
      <div v-if="range.before" aria-hidden="true" :style="{ height: range.before + 'px' }" />
      <template v-if="consoleMode">
        <div
          v-for="(item, idx) in taskRows"
          :key="item.key"
          :data-row-index="range.start + idx"
          v-memo="[item, range.start + idx]"
          class="console-line"
          v-html="item.html"
        />
        <div v-if="logs.length === 0" style="color: var(--text-dim)">
          无输出
        </div>
      </template>

      <template v-else>
        <div
          v-for="(item, idx) in projectRows"
          :key="`${item.containerId}-${range.start + idx}`"
          :data-row-index="range.start + idx"
          class="console-line"
        >
          <template v-if="item.containerName"><button
            type="button"
            class="log-container-link"
            @click="emit('select-container', item.containerId)"
          >{{ item.containerName }}</button>: </template><template
            v-for="(seg, si) in item.segments"
            :key="si"
          >
            <button
              v-if="seg.url"
              type="button"
              class="log-url-link"
              :title="`在浏览器打开 ${seg.url}`"
              @click="emit('open-url', seg.url)"
            >{{ seg.text }}</button>
            <template v-else>{{ seg.text }}</template>
          </template>
        </div>
        <div v-if="!error && visibleLines.length === 0" style="color: var(--text-dim)">
          {{ loading ? "加载中…" : "无日志" }}
        </div>
      </template>
      <div v-if="range.after" aria-hidden="true" :style="{ height: range.after + 'px' }" />
      <div v-if="!consoleMode && error" class="console-line stderr">{{ error }}</div>
    </div>

    <div class="console-side-rail">
      <button class="rail-btn" title="滚到底部" @click="scrollToBottom">
        <ArrowDownToLine :size="13" />
      </button>
      <button
        class="rail-btn"
        :class="{ active: wrapLines }"
        title="自动换行"
        @click="wrapLines = !wrapLines"
      >
        <WrapText :size="13" />
      </button>
      <button
        v-if="!consoleMode"
        class="rail-btn"
        :disabled="(!projectName && !containerId) || loading"
        title="刷新日志"
        @click="refresh"
      >
        <RefreshCw :size="13" />
      </button>
      <button class="rail-btn" title="清空" @click="handleClear">
        <Trash2 :size="13" />
      </button>
    </div>
  </div>
</template>
