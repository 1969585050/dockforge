<script setup lang="ts">
import { computed, shallowRef, useTemplateRef, watch } from "vue";
import { Box, Minus, Network, Plus, RefreshCw, Search, X } from "lucide-vue-next";
import type { DockerOverview } from "../types/dockforge";
import { topologyGraph } from "../utils/networkTopology";
import { formatPortMappings } from "../utils/grouping";
import ContainerIndicator from "./ContainerIndicator.vue";

const props = defineProps<{ overview: DockerOverview; refreshing: boolean }>();
const scope = shallowRef("all");
const emit = defineEmits<{ refresh: []; inspect: [kind: "container" | "network", id: string] }>();
const search = shallowRef("");
const zoom = shallowRef(100);
const pinned = shallowRef("");
const hover = shallowRef("");
const scroller = useTemplateRef<HTMLDivElement>("scroller");
const graph = computed(() => topologyGraph(props.overview, scope.value, search.value));
const projects = computed(() => [...new Set([...props.overview.containers, ...props.overview.networks]
  .map(i => i.composeProject).filter((p): p is string => !!p))].sort());
const selectedNet = computed(() => graph.value.networks.find(n => n.network.id === pinned.value)?.network);
const selectedContainer = computed(() => graph.value.containers.find(n => n.container.id === pinned.value)?.container);
const focus = computed(() => hover.value || pinned.value);
const lit = computed(() => {
  const id = focus.value;
  const ids = new Set([id]);
  for (const line of graph.value.links) {
    if (id === line.container.id || id === line.network.id) {
      ids.add(line.container.id);
      ids.add(line.network.id);
    }
  }
  return ids;
});
function pin(id: string) {
  pinned.value = id === pinned.value ? "" : id;
}

function clearFocus() {
  pinned.value = hover.value = "";
  scroller.value?.scrollTo(0, 0);
}
function showAll() {
  scope.value = "all";
  search.value = "";
  clearFocus();
}
defineExpose({ showAll });

watch([scope, search], clearFocus, { flush: "post" });
watch(graph, () => {
  if (!selectedNet.value && !selectedContainer.value) pinned.value = "";
  if (!graph.value.networks.some(n => n.network.id === hover.value) &&
      !graph.value.containers.some(n => n.container.id === hover.value)) hover.value = "";
});
</script>

<template>
  <section class="main-pane topology" aria-label="网络拓扑" @keydown.esc="pinned = ''">
    <div class="resource-tools">
      <select v-model="scope" aria-label="网络范围">
        <option value="all">全部容器</option>
        <optgroup v-if="projects.length" label="项目">
          <option v-for="p in projects" :key="p" :value="'project:' + p">项目 · {{ p }}</option>
        </optgroup>
        <optgroup v-if="overview.containers.length" label="容器">
          <option v-for="c in overview.containers" :key="c.id" :value="'container:' + c.id">容器 · {{ c.name }}</option>
        </optgroup>
        <optgroup label="网络">
          <option v-for="n in overview.networks" :key="n.id" :value="'network:' + n.id">{{ n.name }}</option>
        </optgroup>
      </select>
      <label class="resource-search"><Search :size="14" />
        <input v-model="search" type="search" aria-label="搜索网络或容器" placeholder="网络、容器或 IP" />
      </label>
      <div class="spacer" />
      <button class="btn-ghost btn-icon" title="缩小" :disabled="zoom <= 50" @click="zoom -= 10"><Minus :size="14" /></button>
      <button class="btn-ghost btn-sm" title="重置缩放" @click="zoom = 100">{{ zoom }}%</button>
      <button class="btn-ghost btn-icon" title="放大" :disabled="zoom >= 160" @click="zoom += 10"><Plus :size="14" /></button>
      <button class="btn-ghost btn-icon" title="刷新网络" :disabled="refreshing" @click="emit('refresh')"><RefreshCw :size="14" /></button>
    </div>
    <div v-if="!overview.connected" class="empty-state">Docker 未连接</div>
    <div v-else-if="!graph.networks.length && !graph.containers.length" class="empty-state">
      {{ search ? "未找到匹配的网络或容器" : "当前范围没有网络或容器" }}
      <button v-if="scope !== 'all' || search" class="btn-sm" @click="showAll">查看全部容器</button>
    </div>
    <div v-else ref="scroller" class="scroller" @click.self="pinned = ''">
      <div class="canvas" :style="{ zoom: zoom / 100 }" @click.self="pinned = ''">
        <div class="headings"><span>网络　{{ graph.networks.length }}</span><span>容器　{{ graph.containers.length }}</span></div>
        <div class="plot" :style="{ height: graph.height + 'px' }" @click.self="pinned = ''">
          <svg preserveAspectRatio="none" :viewBox="'0 0 300 ' + graph.height" aria-hidden="true">
            <path v-for="l in graph.links" :key="l.network.id + '/' + l.container.id"
              :d="'M 0 ' + l.from + ' C 125 ' + l.from + ' 175 ' + l.to + ' 300 ' + l.to"
              :stroke="l.color" vector-effect="non-scaling-stroke" :stroke-dasharray="l.container.state !== 'running' ? '5 4' : undefined"
              :class="{ highlight: focus === l.network.id || focus === l.container.id,
                dim: focus && focus !== l.network.id && focus !== l.container.id }" />
          </svg>
          <button v-for="{ network: n, y, height, color, count } in graph.networks" :key="n.id"
            class="node net" :style="{ top: y + 'px', height: height + 'px', '--hue': color }"
            :aria-pressed="pinned === n.id" :title="[n.name, n.shortId, ...n.subnets ?? [], ...n.gateways ?? []].join(' · ')"
            :class="{ dim: focus && !lit.has(n.id) }" @mouseenter="hover = n.id" @mouseleave="hover = ''" @click="pin(n.id)">
            <span class="title"><Network :size="15" /><strong>{{ n.name }}</strong><small>{{ count }} 个容器</small></span>
            <span class="line">{{ n.driver }} · {{ n.scope }}{{ n.internal ? ' · 内部网络' : '' }}</span>
            <span class="line address">{{ n.subnets?.join(' · ') || n.shortId }}</span>
          </button>
          <button v-for="{ container: c, y, height, links } in graph.containers" :key="c.id"
            class="node peer" :style="{ top: y + 'px', height: height + 'px' }" :aria-pressed="pinned === c.id"
            :title="c.name + ' · ' + c.image + ' · ' + c.status" :class="{ dim: focus && !lit.has(c.id) }"
            @mouseenter="hover = c.id" @mouseleave="hover = ''" @click="pin(c.id)">
            <span class="title"><Box :size="15" /><strong>{{ c.name }}</strong><ContainerIndicator :container="c" /></span>
            <span v-if="!links.length" class="line">{{ c.networks?.length ? "未匹配网络" : "未关联网络" }}</span>
            <span v-for="l in links" :key="l.network.id" class="endpoint" :style="{ '--hue': graph.colors.get(l.network.id) }"
              :title="l.network.name + ' · ' + l.addresses.join(' · ')">
              <span class="line address">{{ l.addresses.join(' · ') || (c.state === "exited" ? "已停止" : "未分配 IP") }}{{ l.byName ? " · 按名称匹配" : "" }}</span>
            </span>
          </button>
        </div>
      </div>
    </div>
    <div class="details">
      <template v-if="selectedNet">
        <strong>{{ selectedNet.name }}</strong><span>网关　{{ selectedNet.gateways?.join(", ") || '—' }}</span>
        <button class="btn-ghost btn-sm" @click="emit('inspect', 'network', selectedNet.id)">查看网络详情</button>
      </template>
      <template v-else-if="selectedContainer">
        <strong>{{ selectedContainer.name }}</strong><span>{{ selectedContainer.image }}</span>
        <span v-if="selectedContainer.ports.length">端口　{{ formatPortMappings(selectedContainer.ports) }}</span>
        <button class="btn-ghost btn-sm" @click="emit('inspect', 'container', selectedContainer.id)">查看容器详情</button>
      </template>
      <template v-else><i />运行中<i class="stopped" />未运行<span>连线表示网络挂载关系</span></template>
      <button v-if="pinned" class="btn-ghost btn-icon" title="取消选中" @click="pinned = ''"><X :size="14" /></button>
    </div>
  </section>
</template>

<style scoped>
.scroller { flex: 1; min-height: 0; overflow: auto; background: radial-gradient(#34373d 0.8px, transparent 1px) 0 0 / 18px 18px; }
.canvas { min-width: 620px; max-width: 1120px; margin: 0 auto; padding: 18px 4% 0; }
.headings { display: grid; grid-template-columns: 64% 36%; color: var(--text-muted); font-size: 12px; }
.plot { position: relative; }
.plot > svg { position: absolute; left: 34%; width: 30%; height: 100%; fill: none; pointer-events: none; }
path { stroke-width: 1.6; opacity: .75; }
path.highlight { stroke-width: 2.4; opacity: 1; }
.node { position: absolute; display: block; text-align: left; white-space: normal; padding: 8px 12px; border-radius: 8px; background: #232529; border: 1px solid #41454d; color: #dfe1e5; font-size: 13px; }
.net { left: 0; width: 34%; border-left: 3px solid var(--hue); }
.net svg { color: var(--hue); }
.peer { right: 0; width: 36%; padding-block: 6px 10px; }
.peer svg { color: #8aadf4; }
.node:hover, .node[aria-pressed=true] { background: #26344b; border-color: #5884ca; }
.node.dim { opacity: .48; }
path.dim { opacity: .13; }
.title { display: flex; gap: 8px; align-items: center; height: 24px; }
.title > :not(strong) { flex: none; }
strong { font-weight: 600; }
.title strong { flex: 1; }
.title strong, .line, .details span, .details strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.line, .endpoint { display: block; height: 20px; line-height: 20px; font-size: 12px; }
.line, small { color: #a2a7b0; }
.address { font-family: var(--font-mono); color: #bac8dd; }
.endpoint { position: relative; }
.net::after, .endpoint::before { content: ""; position: absolute; top: 50%; width: 8px; height: 8px; border-radius: 50%; background: var(--hue); border: 1px solid #1c2027; transform: translateY(-50%); }
.net::after { right: -5px; }
.endpoint::before { left: -17px; }
.details { display: flex; align-items: center; gap: 10px; padding: 4px 12px; min-height: 34px; background: var(--bg-root); color: var(--text-muted); border-top: 1px solid var(--bg-panel); font-size: 12px; }
.details i { width: 16px; border-top: 2px solid #79a6ea; }
.details i.stopped { border-top: 2px dashed var(--text-muted); margin-left: 6px; }
.details button:first-of-type, .details i + span { margin-left: auto; }
.details button { flex: none; }
.details strong { color: var(--text); }
</style>
