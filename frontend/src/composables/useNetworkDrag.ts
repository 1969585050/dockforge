import { onScopeDispose, shallowRef, type Ref } from "vue";
import type { ContainerInfo } from "../types/dockforge";
import type { NetworkDrop } from "../utils/networkTopology";

// WebView 的原生拖放交给文件导入，拓扑连线只捕获当前指针。
export function useNetworkDrag(scroller: Readonly<Ref<HTMLElement | null>>, drop: (target: NetworkDrop) => void) {
  const source = shallowRef("");
  const over = shallowRef<NetworkDrop>();
  const wire = shallowRef<{ x: number; y: number; width: number; height: number; path: string }>();
  let cancel = () => {};
  let suppressClick = false;

  function start(event: PointerEvent, container: ContainerInfo) {
    if (event.button !== 0 || !event.isPrimary || !scroller.value) return;
    cancel();
    suppressClick = false;
    const view = scroller.value;
    const node = event.currentTarget as HTMLElement;
    const { pointerId, clientX, clientY } = event;
    let x = clientX, y = clientY, frame = 0;
    node.setPointerCapture(pointerId);

    function update() {
      frame = 0;
      const rect = view.getBoundingClientRect();
      const inside = x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom;
      const speed = (a: number, b: number) => a < 36 ? -Math.ceil((36 - a) / 3) : b < 36 ? Math.ceil((36 - b) / 3) : 0;
      const dx = inside ? speed(x - rect.left, rect.right - x) : 0;
      const dy = inside ? speed(y - rect.top, rect.bottom - y) : 0;
      if (dx || dy) {
        const left = view.scrollLeft, top = view.scrollTop;
        view.scrollBy(dx, dy);
        if (view.scrollLeft !== left || view.scrollTop !== top) frame = requestAnimationFrame(update);
      }
      const hit = inside ? document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-network],[data-peer]") : null;
      const target = hit && view.contains(hit) && hit !== node ? hit : null;
      const networkId = target?.dataset.network;
      const peerId = target?.dataset.peer;
      if (networkId !== over.value?.networkId || peerId !== over.value?.peerId) {
        over.value = networkId || peerId ? { containerId: container.id, networkId, peerId } : undefined;
      }
      const card = node.getBoundingClientRect();
      const sx = card.left - rect.left, sy = card.top + card.height / 2 - rect.top;
      const tx = x - rect.left, ty = y - rect.top;
      const bend = Math.max(45, Math.abs(sx - tx) / 2);
      wire.value = { x: view.scrollLeft, y: view.scrollTop, width: view.clientWidth, height: view.clientHeight,
        path: `M ${sx} ${sy} C ${sx - bend} ${sy} ${tx + (peerId ? -bend : bend)} ${ty} ${tx} ${ty}` };
    }
    function move(e: PointerEvent) {
      if (e.pointerId !== pointerId) return;
      x = e.clientX;
      y = e.clientY;
      if (!source.value && Math.hypot(x - clientX, y - clientY) < 6) return;
      source.value = container.id;
      suppressClick = true;
      if (!frame) frame = requestAnimationFrame(update);
    }
    function finish(e: PointerEvent) {
      if (e.pointerId !== pointerId) return;
      if (source.value) {
        x = e.clientX;
        y = e.clientY;
        cancelAnimationFrame(frame);
        update();
      }
      const result = over.value;
      cancel();
      if (result) drop(result);
    }
    function escape(e: KeyboardEvent) {
      if (e.key === "Escape") cancel();
    }
    cancel = () => {
      cancelAnimationFrame(frame);
      node.removeEventListener("pointermove", move);
      node.removeEventListener("pointerup", finish);
      node.removeEventListener("lostpointercapture", cancel);
      node.removeEventListener("pointercancel", cancel);
      window.removeEventListener("keydown", escape);
      window.removeEventListener("blur", cancel);
      if (node.hasPointerCapture(pointerId)) node.releasePointerCapture(pointerId);
      source.value = "";
      over.value = wire.value = undefined;
      cancel = () => {};
    };
    node.addEventListener("pointermove", move);
    node.addEventListener("pointerup", finish);
    node.addEventListener("lostpointercapture", cancel);
    node.addEventListener("pointercancel", cancel);
    window.addEventListener("keydown", escape);
    window.addEventListener("blur", cancel);
  }
  onScopeDispose(() => cancel());
  return { source, over, wire, start, cancel: () => cancel(), wasDrag: (e: MouseEvent) => suppressClick && !!e.detail };
}
