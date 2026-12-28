import type { SidebarSectionsState, UiLayoutConfig } from "../types/dockforge";

export const PANEL_GAP = 5;
export const TOPBAR_HEIGHT = 40;
export const RAIL_WIDTH = 42;
export const STATUS_HEIGHT = 26;

export type Sidebar = "project" | "commit";
export function nextSidebar(current: Sidebar | null, clicked: Sidebar) {
  return current === clicked ? null : clicked;
}

export const DEFAULT_SIDEBAR_WIDTH = 280;
export const MIN_SIDEBAR_WIDTH = 180;
export const MAX_SIDEBAR_WIDTH = 560;
export const DEFAULT_AI_WIDTH = 370;

export const DEFAULT_CONSOLE_HEIGHT = 170;
export const MIN_CONSOLE_HEIGHT = 90;
export const MAX_CONSOLE_HEIGHT = 480;

const MIN_MAIN_WIDTH = 380;
const MIN_MAIN_HEIGHT = 220;
const LAYOUT_STORAGE_KEY = "dockforge.layout.v1";

export function defaultSidebarSections(): SidebarSectionsState {
  return {
    stacks: true,
    containers: true,
    images: false,
    volumes: false,
    networks: false,
  };
}

export function defaultLayoutConfig(): UiLayoutConfig {
  return {
    version: 1,
    sidebarWidth: DEFAULT_SIDEBAR_WIDTH,
    servicesWidth: undefined,
    consoleHeight: DEFAULT_CONSOLE_HEIGHT,
    consoleWidescreen: true,
    consoleExpanded: true,
    sidebarSections: defaultSidebarSections(),
  };
}

export function clampSidebarWidth(width: number, viewportWidth: number): number {
  const maxAllowed = Math.max(
    MIN_SIDEBAR_WIDTH,
    Math.min(MAX_SIDEBAR_WIDTH, viewportWidth - RAIL_WIDTH - 2 * PANEL_GAP - MIN_MAIN_WIDTH),
  );
  return Math.round(Math.min(Math.max(MIN_SIDEBAR_WIDTH, width), maxAllowed));
}

export function clampAiWidth(width: number, viewportWidth: number): number {
  const available = viewportWidth - RAIL_WIDTH - 2 * PANEL_GAP - MIN_SIDEBAR_WIDTH - MIN_MAIN_WIDTH;
  return Math.round(Math.max(300, Math.min(640, width, available)));
}

export function clampServicesWidth(width: number, panelWidth = Infinity): number {
  const limit = Math.min(1200, Math.max(panelWidth * 0.4, panelWidth - 320));
  return Math.round(Math.min(limit, Math.max(144, width)));
}

export function clampConsoleHeight(height: number, viewportHeight: number): number {
  const maxAllowed = Math.max(
    MIN_CONSOLE_HEIGHT,
    Math.min(MAX_CONSOLE_HEIGHT, viewportHeight - TOPBAR_HEIGHT - STATUS_HEIGHT - 2 * PANEL_GAP - MIN_MAIN_HEIGHT),
  );
  return Math.round(Math.min(Math.max(MIN_CONSOLE_HEIGHT, height), maxAllowed));
}

export function clampGitHeight(height: number, viewportHeight: number): number {
  const max = Math.max(180, viewportHeight - TOPBAR_HEIGHT - STATUS_HEIGHT - 2 * PANEL_GAP - 150);
  return Math.round(Math.min(max, Math.max(180, height)));
}

export function normalizeLayoutConfig(
  raw: Partial<UiLayoutConfig> | null | undefined,
  viewportWidth: number,
  viewportHeight: number,
): UiLayoutConfig {
  const base = defaultLayoutConfig();
  const s = raw?.sidebarSections;
  return {
    version: 1,
    servicesWidth: typeof raw?.servicesWidth === "number" && Number.isFinite(raw.servicesWidth)
      ? clampServicesWidth(raw.servicesWidth) : undefined,
    sidebarWidth: clampSidebarWidth(
      typeof raw?.sidebarWidth === "number" && Number.isFinite(raw.sidebarWidth)
        ? raw.sidebarWidth
        : base.sidebarWidth,
      viewportWidth,
    ),
    consoleHeight: clampConsoleHeight(
      typeof raw?.consoleHeight === "number" && Number.isFinite(raw.consoleHeight)
        ? raw.consoleHeight
        : base.consoleHeight,
      viewportHeight,
    ),
    consoleWidescreen:
      typeof raw?.consoleWidescreen === "boolean"
        ? raw.consoleWidescreen
        : base.consoleWidescreen,
    consoleExpanded:
      typeof raw?.consoleExpanded === "boolean" ? raw.consoleExpanded : base.consoleExpanded,
    sidebarSections: {
      stacks: typeof s?.stacks === "boolean" ? s.stacks : base.sidebarSections.stacks,
      containers:
        typeof s?.containers === "boolean" ? s.containers : base.sidebarSections.containers,
      images: typeof s?.images === "boolean" ? s.images : base.sidebarSections.images,
      volumes: typeof s?.volumes === "boolean" ? s.volumes : base.sidebarSections.volumes,
      networks: typeof s?.networks === "boolean" ? s.networks : base.sidebarSections.networks,
    },
  };
}

export function readStoredNumber(key: string, fallback: number): number {
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return fallback;
    const num = Number(raw);
    return Number.isFinite(num) ? num : fallback;
  } catch {
    return fallback;
  }
}

export function readStoredLayout(viewportWidth: number, viewportHeight: number): UiLayoutConfig {
  try {
    const raw = localStorage.getItem(LAYOUT_STORAGE_KEY);
    if (raw) {
      return normalizeLayoutConfig(JSON.parse(raw) as Partial<UiLayoutConfig>, viewportWidth, viewportHeight);
    }
    // 兼容旧版分散存储键
    const legacyWidescreen = localStorage.getItem("dockforge.consoleWidescreen");
    return normalizeLayoutConfig(
      {
        sidebarWidth: readStoredNumber("dockforge.sidebarWidth", DEFAULT_SIDEBAR_WIDTH),
        consoleHeight: readStoredNumber("dockforge.consoleHeight", DEFAULT_CONSOLE_HEIGHT),
        consoleWidescreen: legacyWidescreen !== "false",
      },
      viewportWidth,
      viewportHeight,
    );
  } catch {
    return normalizeLayoutConfig(null, viewportWidth, viewportHeight);
  }
}

export function hasPendingLayout(): boolean {
  try {
    return JSON.parse(localStorage.getItem(LAYOUT_STORAGE_KEY) ?? "null")?.pending === true;
  } catch { return false; }
}

export function writeStoredLayout(layout: UiLayoutConfig, pending = false): void {
  try {
    localStorage.setItem(LAYOUT_STORAGE_KEY, JSON.stringify({ ...layout, pending }));
  } catch {
    // ignore storage quota errors
  }
}
