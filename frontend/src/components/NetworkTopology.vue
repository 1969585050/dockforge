<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import { Background, ConnectionMode, Handle, Position, VueFlow } from "@xyflow/vue";
import "@xyflow/vue/base.css";
import { Box, LayoutGrid, Link2, Minus, Network, Plus, RefreshCw, Scan, Search, Trash2, Unlink2, X } from "lucide-vue-next";
import type { DockerOverview, NetworkInfo } from "../types/dockforge";
import { connectionProblem, connectionTargets, networkRemovalProblem, topologyName, type NetworkDrop, type TopologyLink } from "../utils/networkTopology";
import { useNetworkFlow } from "../composables/useNetworkFlow";
import { formatPortMappings } from "../utils/grouping";
import ContainerIndicator from "./ContainerIndicator.vue";
import NetworkEdge from "./NetworkEdge.vue";

const props = defineProps<{ overview: DockerOverview; refreshing: boolean; busy?: boolean }>();
const scope = shallowRef("all");
const emit = defineEmits<{
  refresh: [];
  inspect: [kind: "container" | "network", id: string];
  connection: [target: NetworkDrop];
  create: [];
  remove: [network: NetworkInfo];
  notify: [message: { kind: "error"; text: string }];
}>();
const search = shallowRef("");
const pinned = shallowRef("");
const hover = shallowRef("");
function disconnectLabel(link: TopologyLink) {
  const { container, network } = link;
  const sync = container.composeProject ? "，同步 Compose" : "";
  const last = container.networks?.length === 1 ? "（最后一个连接，断开后容器将离线）" : "";
  return "断开 " + container.name + " 与 " + network.name + " 的连接" + last + sync;
}
function disconnect(link: TopologyLink, event: MouseEvent) {
  if (props.busy || source.value || event.detail > 1) return;
  hotLink.value = undefined;
  emit("connection", { containerId: link.container.id, networkId: link.network.id, disconnect: true });
}
const { graph, nodes, edges, zoom, autoPan, reset, fit, autoLayout, zoomBy, reveal, hotLink, moving, moveStart, moveEnd,
  source, over, targetId, connectStart, trackTarget, connectEnd, cancel } =
  useNetworkFlow(() => props.overview, () => scope.value, () => search.value, target => {
  hover.value = "";
  const reason = invalidDrop(target);
  if (reason) emit("notify", { kind: "error", text: reason });
  else emit("connection", target);
});
const problem = computed(() => over.value ? invalidDrop(over.value) : "");
function invalidDrop(target: NetworkDrop) {
  const source = props.overview.containers.find(c => c.id === target.containerId);
  if (!source || props.busy || !props.overview.connected) return "容器不可用或正在执行其他任务";
  const network = props.overview.networks.find(n => n.id === target.networkId);
  return connectionProblem(source, network) || (connectionTargets(props.overview, target).length ? "" : "没有可加入的网络");
}
function dropClass(id: string) {
  return {
    dim: !source.value && !moving.value && focus.value && !lit.value.has(id),
    origin: source.value === id || moving.value === id,
    accepting: over.value && targetId.value === id && !problem.value,
    rejected: over.value && targetId.value === id && !!problem.value,
  };
}
const projects = computed(() => [...new Set([...props.overview.containers, ...props.overview.networks]
  .map(i => i.composeProject).filter((p): p is string => !!p))].sort());
const selectedNet = computed(() => graph.value.networks.find(n => n.network.id === pinned.value)?.network);
const removalProblem = computed(() => selectedNet.value ? networkRemovalProblem(selectedNet.value, props.overview.containers) : "");
const selectedContainer = computed(() => graph.value.containers.find(n => n.container.id === pinned.value)?.container);
const focus = computed(() => source.value || moving.value || hover.value || pinned.value);
function activeEdge(id: string, from: string, to: string) {
  return hotLink.value ? id === hotLink.value.network.id + "/" + hotLink.value.container.id
    : focus.value === from || focus.value === to;
}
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
  cancel();
  hotLink.value = undefined;
  pinned.value = hover.value = "";
  reset();
}
function showAll() {
  scope.value = "all";
  search.value = "";
  clearFocus();
}
async function revealNetwork(id: string) {
  showAll();
  await reveal(id);
  pinned.value = id;
}
defineExpose({ showAll, revealNetwork });

watch([scope, search], clearFocus, { flush: "post" });
watch(graph, () => {
  if (source.value && !graph.value.containers.some(n => n.container.id === source.value) &&
      !graph.value.networks.some(n => n.network.id === source.value)) cancel();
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
        <input v-model="search" type="search" aria-label="搜索网络或容器" placeholder="网络、容器、IP" />
      </label>
      <div class="actions">
        <button class="btn-ghost btn-sm create" :disabled="busy || !overview.connected" @click="emit('create')">
          <Plus :size="14" />新建网络
        </button>
        <div class="zoom" role="group" aria-label="画布缩放">
          <button class="btn-ghost btn-icon" title="缩小" :disabled="zoom <= 5" @click="zoomBy(-10)"><Minus :size="14" /></button>
          <button class="btn-ghost btn-sm percent" title="重置缩放" @click="reset()">{{ zoom }}%</button>
          <button class="btn-ghost btn-icon" title="放大" :disabled="zoom >= 160" @click="zoomBy(10)"><Plus :size="14" /></button>
          <button class="btn-ghost btn-icon" title="适应画布" @click="fit"><Scan :size="15" /></button>
        </div>
        <button class="btn-ghost btn-icon" title="刷新网络" :disabled="refreshing" @click="emit('refresh')"><RefreshCw :size="14" /></button>
      </div>
    </div>
    <div v-if="!overview.connected" class="empty-state">Docker 未连接</div>
    <div v-else-if="!graph.networks.length && !graph.containers.length" class="empty-state">
      {{ search ? "未找到匹配的网络或容器" : "当前范围没有网络或容器" }}
      <button v-if="scope !== 'all' || search" class="btn-sm" @click="showAll">查看全部容器</button>
    </div>
    <template v-else>
      <div class="headings">
        <span>网络 <b>{{ graph.networks.length }}</b></span><span>容器 <b>{{ graph.containers.length }}</b></span>
        <button class="btn-ghost btn-sm" title="恢复自动布局" @click="autoLayout"><LayoutGrid :size="13" />自动布局</button>
      </div>
      <div class="scroller" :class="{ dragging: source || moving }" @mousemove.capture="trackTarget"
        @touchmove.capture="trackTarget" @mouseleave="hotLink = undefined">
        <VueFlow v-model:nodes="nodes" v-model:edges="edges" force-color-mode="dark"
          :min-zoom=".05" :max-zoom="1.6" :zoom-on-double-click="false" :pan-activation-key-code="null"
          :nodes-connectable="!busy" :connection-mode="ConnectionMode.Loose" :connect-on-click="false"
          :auto-pan-on-connect="autoPan" :auto-pan-speed="5"
          :connection-radius="12" :connection-drag-threshold="2" :node-drag-threshold="2"
          :connection-line-style="{ stroke: problem ? '#ef9994' : over ? '#69d5b1' : '#83afff', strokeWidth: 2.5, strokeDasharray: '6 4' }"
          :elements-selectable="false" :edges-reconnectable="false" :nodes-focusable="false" :edges-focusable="false"
          :delete-key-code="null" :selection-key-code="null" :multi-selection-key-code="null"
          @node-drag-start="moveStart" @node-drag-stop="moveEnd" @connect-start="connectStart" @connect-end="connectEnd"
          @pane-click="pinned = ''" @pane-mouse-move.self="hotLink = undefined"
          @edge-mouse-enter="hotLink = $event.edge.data?.link" @edge-click="hotLink = $event.edge.data?.link"
          @move-start="hotLink = undefined">
          <Background :gap="18" :size="1" color="#353840" />
          <template #node-network="{ data: { network: n, count, color } }">
            <button class="node net" :style="{ '--hue': color }" :aria-pressed="pinned === n.id"
              :title="[n.name, n.shortId, ...n.subnets ?? [], ...n.gateways ?? []].join(' · ')"
              :data-network="n.id" :class="dropClass(n.id)"
              @mouseenter="hover = n.id; hotLink = undefined" @mouseleave="hover = ''" @click="pin(n.id)">
              <span class="title">
                <Network :size="16" /><strong><span v-for="(part, i) in topologyName(n.name)" :key="i">{{ part }}</span></strong>
              </span>
              <span class="line address">{{ n.subnets?.join(' · ') || n.shortId }}</span>
              <span class="meta">
                <span class="line">{{ n.driver }} · {{ n.scope }}{{ n.internal ? ' · 内部网络' : '' }}</span>
                <small>{{ count }} 个容器</small>
              </span>
              <Handle class="port" type="source" :position="Position.Bottom" title="拖到容器以连接此网络" @click.stop />
            </button>
          </template>
          <template #node-container="{ data: { container: c, links } }">
            <button class="node peer" :aria-pressed="pinned === c.id"
              :title="c.name + ' · ' + c.image + ' · ' + c.status + '\n拖动卡片移动，拖动圆点连接网络'"
              :data-peer="c.id" :class="dropClass(c.id)"
              @mouseenter="hover = c.id; hotLink = undefined" @mouseleave="hover = ''" @click="pin(c.id)">
              <span class="title">
                <Box :size="16" /><strong><span v-for="(part, i) in topologyName(c.name)" :key="i">{{ part }}</span></strong>
                <ContainerIndicator :container="c" />
              </span>
              <template v-if="!links.length">
                <span class="line">{{ c.networks?.length ? "未匹配网络" : "未关联网络" }}</span>
                <Handle class="port" type="target" :position="Position.Top" title="拖到网络或其他容器以加入网络" @click.stop />
              </template>
              <template v-for="(l, index) in links" :key="l.network.id">
                <Handle class="port" type="target" :id="l.network.id" :position="Position.Top" title="拖到网络或其他容器以加入网络"
                  :style="{ '--hue': graph.colors.get(l.network.id), left: (index + 1) / (links.length + 1) * 100 + '%' }" @click.stop />
                <span class="endpoint" :style="{ '--hue': graph.colors.get(l.network.id) }" :title="l.network.name + ' · ' + l.addresses.join(' · ')">
                  <span class="line address">{{ l.addresses.join(' · ') || (c.state === "exited" ? "已停止" : "未分配 IP") }}{{ l.byName ? " · 按名称匹配" : "" }}</span>
                </span>
              </template>
            </button>
            <template v-for="(l, i) in links" :key="l.network.id">
              <button v-if="!connectionProblem(l.container, l.network, true)" type="button" class="unlink nodrag nopan"
                :aria-label="disconnectLabel(l)" :title="disconnectLabel(l)" :disabled="busy"
                :style="{ top: (39 + i * 20) + 'px' }" @mouseenter="hotLink = l" @mouseleave="hotLink = undefined"
                @focus="hotLink = l" @blur="hotLink = undefined" @click.stop="disconnect(l, $event)">
                <Unlink2 :size="14" />
              </button>
            </template>
          </template>
          <template #edge-attachment="edge">
            <!-- 插槽复用同一个对象，传递坐标快照让移动中的端点同步更新。 -->
            <NetworkEdge v-if="edge.data" :edge="{ ...edge }" :color="graph.colors.get(edge.source)!" :running="edge.data.link.container.state === 'running'"
              :gap="graph.layout.gap" :active="activeEdge(edge.id, edge.source, edge.target)" :dim="!!(hotLink || focus)">
              <button v-if="hotLink && !source && !connectionProblem(hotLink.container, hotLink.network, true)" type="button"
                class="cut" tabindex="-1" :title="disconnectLabel(hotLink)" :disabled="busy" @click.stop="disconnect(hotLink, $event)">
                <Unlink2 :size="13" />断开
              </button>
            </NetworkEdge>
          </template>
        </VueFlow>
      </div>
    </template>
    <div class="details">
      <template v-if="source || moving">
        <Link2 :size="14" /><span role="status" :class="{ blocked: problem }">{{ problem ||
          (over ? "松开确认加入网络" : source ? "拖到目标节点连线，松在空白处取消" : "松开放置节点，按 Esc 取消") }}</span>
      </template>
      <template v-else-if="hotLink">
        <span :title="disconnectLabel(hotLink)">{{ connectionProblem(hotLink.container, hotLink.network, true) || disconnectLabel(hotLink) }}</span>
      </template>
      <template v-else-if="selectedNet">
        <strong :title="selectedNet.name">{{ selectedNet.name }}</strong><span class="extra">网关　{{ selectedNet.gateways?.join(", ") || '—' }}</span>
        <button class="btn-ghost btn-sm" @click="emit('inspect', 'network', selectedNet.id)">查看网络详情</button>
        <button class="btn-danger btn-sm" :disabled="busy || !!removalProblem" :title="removalProblem || '删除此网络'"
          @click="emit('remove', selectedNet)"><Trash2 :size="13" />删除网络</button>
      </template>
      <template v-else-if="selectedContainer">
        <strong :title="selectedContainer.name">{{ selectedContainer.name }}</strong><span class="extra">{{ selectedContainer.image }}</span>
        <span v-if="selectedContainer.ports.length" class="extra">端口　{{ formatPortMappings(selectedContainer.ports) }}</span>
        <button class="btn-ghost btn-sm" :disabled="busy" @click="emit('connection', { containerId: selectedContainer.id })">
          <Link2 :size="13" />加入网络
        </button>
        <button class="btn-ghost btn-sm" @click="emit('inspect', 'container', selectedContainer.id)">查看容器详情</button>
      </template>
      <template v-else>
        <span class="legend"><i />运行中<i class="stopped" />未运行</span>
        <span class="hint" title="拖空白处平移，滚轮缩放。拖动圆点到网络或其他容器上加入，点击连线上的「断开」或 IP 旁的图标断开。">
          拖圆点连线 · 拖卡片移动<span> · 滚轮缩放 · 点 IP 旁图标断开</span>
        </span>
      </template>
      <button v-if="pinned && !source" class="btn-ghost btn-icon" title="取消选中" @click="pinned = ''"><X :size="14" /></button>
    </div>
  </section>
</template>

<style scoped>
.topology { container-type: inline-size; }
.resource-tools { flex: none; flex-wrap: nowrap; gap: 8px; }
.resource-tools select { flex: 1 1 0; min-width: 0; text-overflow: ellipsis; padding-block: 0; }
.resource-search { flex: 1.2 1 0; min-width: 0; max-width: 300px; }
.resource-search svg { flex: none; }
.resource-search input { width: 100%; min-width: 0; }
.actions, .zoom { display: flex; align-items: center; flex: none; }
.actions { margin-left: auto; gap: 6px; }
.create { color: #a7c8ff; }
.zoom { padding-inline: 5px; border-inline: 1px solid var(--border); }
.zoom .percent { width: 44px; padding: 0; font-variant-numeric: tabular-nums; }
.scroller { position: relative; flex: 1; min-height: 0; overflow: clip; user-select: none; }
.dragging .node { cursor: grabbing; }
.dragging .unlink { pointer-events: none; }
.headings { display: flex; align-items: center; flex: none; height: 32px; padding: 0 10px 0 16px; gap: 15px; color: #a2a7b0; font-size: 12px; }
.headings span { display: flex; gap: 7px; align-items: center; }
.headings b { color: var(--text); font-weight: 500; padding: 0 6px; background: var(--bg-panel-alt); border-radius: 5px; }
.headings button { margin-left: auto; }
.cut { font-size: 12px; height: 24px; padding: 0 8px; background: #40282c; border-color: #a24e55; color: #ffbbbd; }
.unlink { position: absolute; right: 5px; transform: translateY(-50%); padding: 0; width: 24px; height: 20px; border: none; background: #ffffff08; color: #9faabd; }
.unlink:hover:not(:disabled), .unlink:focus-visible, .cut:hover:not(:disabled) { color: #ffd0d2; background: #833944; }
.node {
  --inset: 9px;
  position: relative; display: block; width: 100%; height: 100%; text-align: left; cursor: grab; touch-action: none;
  padding: 4px var(--inset); border-radius: 9px; background: #24272e; border: 1px solid #424852;
  color: #e5e9f0; font-size: 12px; box-shadow: inset 0 1px #ffffff06, 0 2px 5px #0002;
}
.net {
  border-color: color-mix(in srgb, var(--hue) 45%, #343942);
  background: linear-gradient(110deg, color-mix(in srgb, var(--hue) 11%, #1e222a), #23262c 90%);
}
.peer { --hue: #94bbff; }
.node .title svg {
  width: 20px; height: 20px; padding: 2px; border-radius: 5px;
  background: color-mix(in srgb, var(--hue) 14%, transparent); color: var(--hue);
}
.title .container-indicator { margin-right: 3px; box-shadow: 0 0 0 3px color-mix(in srgb, currentColor 15%, transparent); }
.title .container-indicator.running { color: #61cf9b; }
.node:hover, .node[aria-pressed=true] { border-color: var(--hue); background: color-mix(in srgb, var(--hue) 16%, #20232a); }
.node[aria-pressed=true] { box-shadow: 0 0 0 2px color-mix(in srgb, var(--hue) 28%, transparent); }
.node.dim { opacity: .48; }
.dragging .origin { z-index: 1; background: #26344b; border-color: var(--hue); box-shadow: 0 5px 14px #0005; }
.dragging .accepting { background: #1d3934; border-color: #69d5b1; box-shadow: 0 0 0 2px #69d5b136; }
.dragging .rejected { background: #41292b; border-color: #ef9994; }
.blocked { color: #ef9994; }
.title { display: flex; gap: 6px; align-items: center; height: 24px; }
.title > :not(strong) { flex: none; }
strong { font-weight: 600; }
.title strong { display: flex; flex: 1; min-width: 0; }
.title strong span, .line, .details > span, .details strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.title strong span + span { flex: none; max-width: 70%; }
.meta { display: flex; align-items: center; gap: 6px; }
.meta small { flex: none; margin-left: auto; font-size: 11px; color: #b7c1ce; }
.line, .endpoint { display: block; height: 20px; line-height: 20px; font-size: 12px; }
.net .line { height: 18px; line-height: 18px; }
.meta .line { font-size: 11px; }
.line, small { color: #a2a7b0; }
.address { font-family: var(--font-mono); color: #bfcee2; }
.net .address { color: color-mix(in srgb, var(--hue) 75%, white); }
.endpoint { display: flex; gap: 6px; align-items: center; padding-right: 22px; }
.endpoint::before { content: ""; width: 5px; height: 5px; border-radius: 50%; background: var(--hue); flex: none; }
.port {
  display: grid; place-items: center; width: 10px; height: 10px;
  background: transparent; cursor: crosshair;
}
.port::before { content: ""; position: absolute; inset: -6px; }
.port::after {
  content: ""; position: absolute; width: 6px; height: 6px; border-radius: 50%; background: var(--hue);
  border: 2px solid #20232a; box-shadow: 0 0 0 1px var(--hue);
}
.port:hover::after, .accepting .port::after {
  content: "+"; width: 13px; height: 13px; font: bold 13px/13px sans-serif; text-align: center; color: #171a20;
}
.details { display: flex; align-items: center; flex: none; gap: 10px; padding: 4px 12px; height: 35px; background: var(--bg-root); color: var(--text-muted); border-top: 1px solid var(--bg-panel); font-size: 12px; }
.legend { display: flex; align-items: center; flex: none; gap: 6px; }
.details i { width: 16px; border-top: 2px solid #79a6ea; }
.details i.stopped { border-top: 2px dashed var(--text-muted); margin-left: 6px; }
.details button:first-of-type, .hint { margin-left: auto; }
.details button { flex: none; }
.details strong { color: var(--text); }
@container (max-width: 600px) {
  .resource-tools, .details { padding-inline: 8px; gap: 5px; }
  .actions { gap: 3px; }
  .details .extra { display: none; }
}
@container (max-width: 508px) {
  .resource-tools { flex-wrap: wrap; }
  .actions { width: 100%; }
  .zoom { margin-left: auto; }
  .hint span { display: none; }
  .node { --inset: 8px; }
  .details button.btn-sm { padding-inline: 6px; }
}
</style>
