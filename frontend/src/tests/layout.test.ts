import { afterEach, describe, expect, it, vi } from "vitest";
import { restoreWorkspace } from "../composables/useWorkspaceState";
import {
  clampConsoleHeight,
  clampServicesWidth,
  clampSidebarWidth,
  defaultLayoutConfig,
  hasPendingLayout,
  MIN_CONSOLE_HEIGHT,
  MIN_SIDEBAR_WIDTH,
  normalizeLayoutConfig,
  nextSidebar,
  readStoredLayout,
  writeStoredLayout,
} from "../utils/layout";

describe("layout utilities", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("恢复工作区和当前文件，过滤越界路径和未知标签，按资源重建服务标签标识", () => {
    const state = restoreWorkspace({
      sidebar: null, aiOpen: true, showHistory: true, imageGrid: true, consoleActiveTab: "dashboard",
      service: { kind: "compose", project: "app" },
      serviceTabs: [{ key: "other", label: "web", selection: { kind: "container", id: "abc" } }],
      editor: { project: "C:/app", file: "conf/app.yml", nested: ["conf/app.yml", "conf/app.yml", "../token", "C:/test", "a\\bad", "/outside"] },
      folders: ["app/", "app/conf", "app/../other"],
      viewTabs: ["networks", "networks"], activeView: "images",
      gitSizes: { left: 32, right: 400, files: 50 },
    });
    expect(state).toMatchObject({
      sidebar: null, aiOpen: true, showHistory: true, imageGrid: true, consoleActiveTab: "dashboard",
      service: { kind: "compose", project: "app" }, serviceTabs: [{ key: "container:abc", label: "web" }],
      editor: { project: "C:/app", file: "conf/app.yml", nested: ["conf/app.yml"] },
      folders: ["app/", "app/conf"], viewTabs: ["networks"], activeView: null,
      gitSizes: { left: 32, right: 24, files: 50 },
    });
    expect(restoreWorkspace(JSON.parse('{"editor":{"project":"C:/app","file":"../bad"},"viewTabs":["toString"],"serviceTabs":[null],"sidebar":42}')))
      .toMatchObject({ sidebar: "project", editor: { file: "" }, viewTabs: [], serviceTabs: [] });
  });

  it("在后端保存前刷新可识别本机待同步尺寸，成功后清除标记，损坏缓存回退默认值", () => {
    let raw = "";
    vi.stubGlobal("localStorage", {
      getItem: () => raw, setItem: (_: string, value: string) => { raw = value; },
    });
    const changed = { ...defaultLayoutConfig(), sidebarWidth: 518 };
    writeStoredLayout(changed, true);
    expect(hasPendingLayout()).toBe(true);
    expect(readStoredLayout(Infinity, Infinity).sidebarWidth).toBe(518);
    expect(readStoredLayout(800, 820).sidebarWidth).toBe(368);
    writeStoredLayout(changed);
    expect(hasPendingLayout()).toBe(false);
    raw = "{";
    expect(hasPendingLayout()).toBe(false);
    expect(readStoredLayout(1280, 820)).toEqual(defaultLayoutConfig());
  });

  it("再次点击项目和提交收起面板，点击另一项直接切换", () => {
    expect(nextSidebar("project", "project")).toBeNull();
    expect(nextSidebar(null, "project")).toBe("project");
    expect(nextSidebar("project", "commit")).toBe("commit");
    expect(nextSidebar("commit", "commit")).toBeNull();
  });

  it("服务树独立保存宽度，窄面板保留日志空间，旧布局继续跟随项目栏", () => {
    expect(normalizeLayoutConfig({}, 1280, 820).servicesWidth).toBeUndefined();
    const layout = normalizeLayoutConfig({ sidebarWidth: 220, servicesWidth: 448 }, 1280, 820);
    expect(layout.sidebarWidth).toBe(220);
    expect(layout.servicesWidth).toBe(448);
    expect({ ...layout, ...defaultLayoutConfig() }.servicesWidth).toBeUndefined();
    expect(clampServicesWidth(40, 1000)).toBe(144);
    expect(clampServicesWidth(448, 1000)).toBe(448);
    expect(clampServicesWidth(448, 620)).toBe(300);
    expect(clampServicesWidth(448, 400)).toBe(160);
  });

  it("clamps sidebar width within normal and narrow viewports", () => {
    expect(clampSidebarWidth(120, 1280)).toBe(MIN_SIDEBAR_WIDTH);
    expect(clampSidebarWidth(340, 1280)).toBe(340);
    expect(clampSidebarWidth(900, 1280)).toBe(560);
    // Reserve the tool rail, vertical splitter and right margin.
    expect(clampSidebarWidth(500, 800)).toBe(368);
    expect(clampSidebarWidth(560, 960)).toBe(528);
  });

  it("clamps console height within normal and short viewports", () => {
    expect(clampConsoleHeight(40, 820)).toBe(MIN_CONSOLE_HEIGHT);
    expect(clampConsoleHeight(240, 820)).toBe(240);
    expect(clampConsoleHeight(700, 820)).toBe(480);
    // Reserve the top bar, horizontal splitter, bottom margin and status bar.
    expect(clampConsoleHeight(400, 500)).toBe(204);
    expect(clampConsoleHeight(480, 640)).toBe(344);
  });

  it("normalizes partial and out-of-range layout config", () => {
    const normalized = normalizeLayoutConfig(
      {
        sidebarWidth: 999,
        consoleHeight: 20,
        consoleWidescreen: false,
        sidebarSections: {
          stacks: true,
          containers: false,
          images: true,
          volumes: false,
          networks: true,
        },
      },
      1280,
      820,
    );
    expect(normalized.version).toBe(1);
    expect(normalized.sidebarWidth).toBe(560);
    expect(normalized.consoleHeight).toBe(MIN_CONSOLE_HEIGHT);
    expect(normalized.consoleWidescreen).toBe(false);
    expect(normalized.consoleExpanded).toBe(true);
    expect(normalized.sidebarSections.images).toBe(true);
    expect(normalized.sidebarSections.containers).toBe(false);
  });
});
