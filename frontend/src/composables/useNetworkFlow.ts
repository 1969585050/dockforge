import { computed, nextTick, shallowRef, watch } from "vue";
import {
  setupVueFlow, useVueFlowStore, type ConnectEndEvent, type Edge, type Node, type NodeDragEvent, type XYPosition,
} from "@xyflow/vue";
import type { DockerOverview } from "../types/dockforge";
import { topologyDrop, topologyGraph, type NetworkDrop, type TopologyGraph, type TopologyLink } from "../utils/networkTopology";

type FlowNode = Node<TopologyGraph["networks"][number], "network"> | Node<TopologyGraph["containers"][number], "container">;
type FlowEdge = Edge<{ link: TopologyLink }, "attachment">;

export function useNetworkFlow(overview: () => DockerOverview, scope: () => string, search: () => string,
  drop: (target: NetworkDrop) => void) {
  const flow = setupVueFlow<FlowNode, FlowEdge>();
  const state = useVueFlowStore<FlowNode, FlowEdge>();
  const width = computed(() => state.dimensions.width);
  const graph = computed(() => topologyGraph(overview(), scope(), search(), width.value));
  const networkIds = computed(() => new Set(graph.value.networks.map(n => n.network.id)));
  const nodes = shallowRef<FlowNode[]>([]);
  const edges = shallowRef<FlowEdge[]>([]);
  const positions = new Map<string, XYPosition>();
  const zoom = computed(() => Math.round(flow.viewport.value.zoom * 100));
  const autoPan = computed(() => {
    const bounds = flow.getNodesBounds(nodes.value);
    const scale = flow.viewport.value.zoom;
    return bounds.width * scale > width.value || bounds.height * scale > state.dimensions.height;
  });
  const source = shallowRef("");
  const targetId = shallowRef("");
  const over = computed(() => topologyDrop(source.value, targetId.value, networkIds.value));
  const moving = shallowRef("");
  const hotLink = shallowRef<TopologyLink>();

  function arrange() {
    const { networks, containers, layout, links } = graph.value;
    const left = Math.round((width.value - layout.width) / 2);
    const position = (id: string, box: XYPosition) => positions.get(id) ?? { x: box.x + left, y: box.y };
    nodes.value = [
      ...networks.map(data => ({
        id: data.network.id, type: "network" as const, data, width: layout.card, height: data.height,
        position: position(data.network.id, data),
      })),
      ...containers.map(data => ({
        id: data.container.id, type: "container" as const, data, width: layout.card, height: data.height,
        position: position(data.container.id, data),
      })),
    ];
    // 仅 Docker 返回的真实挂载绘制为边，连线手势只发起确认流程。
    edges.value = links.map(link => ({
      id: link.network.id + "/" + link.container.id, type: "attachment", data: { link },
      source: link.network.id, target: link.container.id, targetHandle: link.network.id,
    }));
    hotLink.value = undefined;
  }
  watch(graph, () => {
    if (positions.size && scope() === "all" && !search()) {
      const ids = new Set([...overview().containers, ...overview().networks].map(n => n.id));
      for (const id of positions.keys()) if (!ids.has(id)) positions.delete(id);
    }
    arrange();
  }, { immediate: true });

  function reset() {
    void flow.setViewport({ x: 0, y: 0, zoom: 1 });
  }
  function fit() {
    void flow.fitView({ padding: .08, maxZoom: 1 });
  }
  function autoLayout() {
    positions.clear();
    arrange();
    reset();
  }
  function zoomBy(delta: number) {
    void flow.zoomTo((zoom.value + delta) / 100);
  }
  async function reveal(id: string) {
    await nextTick();
    const node = nodes.value.find(n => n.id === id);
    if (!node) return;
    const { x, y, zoom } = flow.viewport.value;
    const left = node.position.x * zoom + x, top = node.position.y * zoom + y;
    const right = left + graph.value.layout.card * zoom, bottom = top + (node.height ?? 0) * zoom;
    if (left < 0 || right > state.dimensions.width || top < 0 || bottom > state.dimensions.height) {
      await flow.setCenter(node.position.x + graph.value.layout.card / 2, node.position.y + (node.height ?? 0) / 2, { zoom });
    }
  }

  let initial: XYPosition | undefined;
  let cancelled = false;
  function moveStart({ node }: NodeDragEvent) {
    initial = { ...node.position };
    moving.value = node.id;
    hotLink.value = undefined;
    cancelled = false;
  }
  function moveEnd({ node }: NodeDragEvent) {
    if (cancelled && initial) flow.updateNode(node.id, { position: initial });
    else positions.set(node.id, { ...node.position });
    moving.value = "";
  }

  // Vue Flow 处理手柄吸附。另接受松在整张卡片上的连线，保留原有拖入目标的操作。
  function cardAt(event: MouseEvent | TouchEvent) {
    const point = "changedTouches" in event ? event.changedTouches[0] : event;
    const hit = point && document.elementFromPoint(point.clientX, point.clientY)?.closest<HTMLElement>("[data-network],[data-peer]");
    return hit && state.vueFlowRef?.contains(hit) ? hit.dataset.network || hit.dataset.peer || "" : "";
  }
  function connectStart({ nodeId }: { nodeId: string | null }) {
    source.value = nodeId ?? "";
    hotLink.value = undefined;
  }
  function trackTarget(event: MouseEvent | TouchEvent) {
    if (source.value) targetId.value = cardAt(event);
  }
  function connectEnd({ event, connectionState }: ConnectEndEvent) {
    const target = topologyDrop(source.value, cardAt(event) || connectionState.toNode?.id || "", networkIds.value);
    targetId.value = source.value = "";
    if (target) drop(target);
  }
  function cancel() {
    if (moving.value) cancelled = true;
    if (source.value) flow.cancelConnection();
    source.value = targetId.value = "";
  }
  watch(() => !!(source.value || moving.value), (active, _, cleanup) => {
    if (!active) return;
    const escape = (event: KeyboardEvent) => { if (event.key === "Escape") cancel(); };
    window.addEventListener("keydown", escape);
    window.addEventListener("blur", cancel);
    cleanup(() => {
      window.removeEventListener("keydown", escape);
      window.removeEventListener("blur", cancel);
    });
  });
  return { graph, nodes, edges, zoom, autoPan, reset, fit, autoLayout, zoomBy, reveal, hotLink, moving, moveStart, moveEnd,
    source, over, targetId, connectStart, trackTarget, connectEnd, cancel };
}
