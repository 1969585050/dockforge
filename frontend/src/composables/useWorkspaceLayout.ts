import { computed, onBeforeUnmount, onMounted, ref, toRef, watch } from "vue";
import { provideWorkspaceState } from "./useWorkspaceState";
import { api, isTauriRuntime } from "../api/tauri";
import type { UiLayoutConfig } from "../types/dockforge";
import {
  clampAiWidth,
  clampConsoleHeight,
  clampGitHeight,
  clampServicesWidth,
  clampSidebarWidth,
  DEFAULT_AI_WIDTH,
  DEFAULT_CONSOLE_HEIGHT,
  DEFAULT_SIDEBAR_WIDTH,
  hasPendingLayout,
  normalizeLayoutConfig,
  PANEL_GAP,
  RAIL_WIDTH,
  readStoredLayout,
  readStoredNumber,
  STATUS_HEIGHT,
  TOPBAR_HEIGHT,
  writeStoredLayout,
} from "../utils/layout";

type Panel = "sidebar" | "console" | "ai" | "git" | "services";
const aiWidthKey = "dockforge.ai.width";
const gitHeightKey = "dockforge.git.height";

export function useWorkspaceLayout() {
  const { workspace, resetWorkspace } = provideWorkspaceState();
  const layout = ref(readStoredLayout(Infinity, Infinity));
  const aiOpen = toRef(workspace, "aiOpen");
  const viewportWidth = ref(window.innerWidth);
  const viewportHeight = ref(window.innerHeight);
  const consoleHeight = computed(() => clampConsoleHeight(layout.value.consoleHeight, viewportHeight.value));
  const aiWidth = ref(readStoredNumber(aiWidthKey, DEFAULT_AI_WIDTH));
  const gitHeight = ref(clampGitHeight(readStoredNumber(gitHeightKey, window.innerHeight * 0.53), window.innerHeight));
  const visibleAiWidth = computed(() => aiOpen.value ? clampAiWidth(aiWidth.value, viewportWidth.value) : 0);
  const sidebarWidth = computed(() => clampSidebarWidth(layout.value.sidebarWidth, viewportWidth.value - visibleAiWidth.value));
  const shellStyle = computed(() => ({
    "--status-height": `${STATUS_HEIGHT}px`,
    "--panel-gap": `${PANEL_GAP}px`,
    "--rail-width": `${RAIL_WIDTH}px`,
    "--topbar-height": `${TOPBAR_HEIGHT}px`,
    "--ai-width": `${visibleAiWidth.value}px`,
    "--sidebar-width": `${sidebarWidth.value}px`,
    "--services-request": layout.value.servicesWidth ? `${layout.value.servicesWidth}px` : undefined,
    "--console-height": layout.value.consoleExpanded ? `${consoleHeight.value}px` : "auto",
  }));

  let syncTimer: number | undefined;
  let stopResize: (() => void) | undefined;
  let revision = 0;

  function applyLayout(config: UiLayoutConfig) {
    window.clearTimeout(syncTimer);
    revision++;
    layout.value = normalizeLayoutConfig(config, Infinity, Infinity);
    writeStoredLayout(layout.value);
  }

  function loadLayout(config: UiLayoutConfig) {
    // 页面可能在防抖写入完成前刷新，优先恢复本机待保存的尺寸。
    if (hasPendingLayout()) persistLayout();
    else applyLayout(config);
    if (!layout.value.consoleExpanded) workspace.showHistory = false;
  }

  function persistLayout() {
    const current = ++revision;
    writeStoredLayout(layout.value, true);
    if (!isTauriRuntime()) return;
    window.clearTimeout(syncTimer);
    syncTimer = window.setTimeout(() => {
      void api.saveLayoutConfig(layout.value).then(() => {
        if (current === revision) writeStoredLayout(layout.value);
      }).catch(() => {
        // 本地缓存仍可用于下次恢复。
      });
    }, 250);
  }

  // 整体替换来自加载或导入。拖拽只在松开时保存。
  watch(layout, (current, previous) => {
    if (current === previous && !stopResize) persistLayout();
  }, { deep: true, flush: "sync" });

  function setSize(panel: Panel, size: number, panelWidth?: number) {
    if (panel === "services") {
      layout.value.servicesWidth = clampServicesWidth(size, panelWidth);
    } else if (panel === "git") {
      gitHeight.value = clampGitHeight(size, window.innerHeight);
    } else if (panel === "ai") {
      aiWidth.value = clampAiWidth(size, window.innerWidth);
    } else if (panel === "sidebar") {
      layout.value.sidebarWidth = clampSidebarWidth(size, window.innerWidth - visibleAiWidth.value);
    } else {
      layout.value.consoleHeight = clampConsoleHeight(size, window.innerHeight);
    }
  }

  function resetSize(panel: Panel) {
    if (panel === "services") {
      layout.value.servicesWidth = undefined;
      return;
    }
    if (panel === "git") {
      setSize("git", window.innerHeight * 0.53);
      localStorage.removeItem(gitHeightKey);
      return;
    }
    if (panel === "ai") {
      aiWidth.value = DEFAULT_AI_WIDTH;
      localStorage.removeItem(aiWidthKey);
      return;
    }
    setSize(panel, panel === "sidebar" ? DEFAULT_SIDEBAR_WIDTH : DEFAULT_CONSOLE_HEIGHT);
  }

  function setAiWidth(width: number) {
    setSize("ai", width);
    localStorage.setItem(aiWidthKey, String(aiWidth.value));
  }

  function startResize(panel: Panel, event: MouseEvent) {
    stopResize?.();
    const horizontal = panel === "console" || panel === "git";
    const cursor = horizontal ? "resizing-row" : "resizing-col";
    const divider = event.currentTarget as HTMLElement;
    const panelWidth = panel === "services" ? divider.parentElement?.clientWidth : undefined;
    const start = panel === "services" ? divider.previousElementSibling!.getBoundingClientRect().width
      : { sidebar: sidebarWidth.value, console: consoleHeight.value, ai: visibleAiWidth.value, git: gitHeight.value }[panel];

    function move(e: MouseEvent) {
      const delta = horizontal ? event.clientY - e.clientY
        : panel === "ai" ? event.clientX - e.clientX : e.clientX - event.clientX;
      setSize(panel, start + delta, panelWidth);
    }

    function finish() {
      document.body.classList.remove(cursor);
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", finish);
      window.removeEventListener("blur", finish);
      stopResize = undefined;
      if (panel === "ai") localStorage.setItem(aiWidthKey, String(aiWidth.value));
      else if (panel === "git") localStorage.setItem(gitHeightKey, String(gitHeight.value));
      else persistLayout();
    }

    stopResize = finish;
    document.body.classList.add(cursor);
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", finish);
    window.addEventListener("blur", finish);
  }

  function resizeToWindow() {
    viewportWidth.value = window.innerWidth;
    viewportHeight.value = window.innerHeight;
    setSize("git", readStoredNumber(gitHeightKey, window.innerHeight * 0.53));
  }

  onMounted(() => window.addEventListener("resize", resizeToWindow));
  onBeforeUnmount(() => {
    stopResize?.();
    window.clearTimeout(syncTimer);
    window.removeEventListener("resize", resizeToWindow);
  });

  return { layout, workspace, resetWorkspace, aiOpen, aiWidth, gitHeight, setAiWidth, shellStyle, loadLayout, applyLayout, startResize, resetSize };
}
