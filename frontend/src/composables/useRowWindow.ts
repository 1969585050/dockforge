import { computed, shallowRef, watch, type Ref } from "vue";

// 固定行高的列表只渲染视口和两侧缓冲区。行高不确定时保留原始排版。
export function rowWindow(count: number, height: number, top: number, viewport: number, anchor?: number) {
  if (!height || count <= 120) return { start: 0, end: count, before: 0, after: 0 };
  const visible = Math.max(1, Math.ceil(viewport / height));
  const first = Math.max(0, Math.min(Math.floor(top / height), count - visible));
  const start = Math.max(0, Math.min(first - 16, anchor ?? count));
  const end = Math.min(count, Math.max(first + visible + 16, (anchor ?? -1) + 1));
  return { start, end, before: start * height, after: (count - end) * height };
}

export function useRowWindow(element: Readonly<Ref<HTMLElement | null>>, count: () => number, height: () => number) {
  const top = shallowRef(0);
  const viewport = shallowRef(0);
  const anchor = shallowRef<number>();
  const range = computed<ReturnType<typeof rowWindow>>(previous => {
    const next = rowWindow(count(), height(), top.value, viewport.value, anchor.value);
    return previous && previous.start === next.start && previous.end === next.end
      && previous.before === next.before && previous.after === next.after ? previous : next;
  });
  function sync() {
    const el = element.value;
    if (!el) return;
    top.value = el.scrollTop;
    viewport.value = el.clientHeight;
  }
  watch(element, (el, _, cleanup) => {
    if (!el) return;
    // 拖选跨屏日志或差异时保留选择起点，松开并清除选区后恢复常规窗口。
    function keepSelection() {
      const selection = document.getSelection();
      const node = selection?.anchorNode;
      const row = node && el?.contains(node) && !selection?.isCollapsed
        ? (node instanceof Element ? node : node.parentElement)?.closest<HTMLElement>("[data-row-index]")
        : null;
      anchor.value = row ? Number(row.dataset.rowIndex) : undefined;
    }
    sync();
    const resize = new ResizeObserver(sync);
    resize.observe(el);
    el.addEventListener("scroll", sync, { passive: true });
    document.addEventListener("selectionchange", keepSelection);
    cleanup(() => {
      resize.disconnect();
      el.removeEventListener("scroll", sync);
      document.removeEventListener("selectionchange", keepSelection);
      anchor.value = undefined;
    });
  }, { flush: "post", immediate: true });
  function reveal(index: number) {
    const el = element.value;
    if (!el || index < 0 || (range.value.start <= index && index < range.value.end)) return;
    el.scrollTop = Math.max(0, index * height() - el.clientHeight / 2);
    sync();
  }
  return { range, reveal, sync };
}
