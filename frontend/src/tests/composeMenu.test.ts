import { describe, expect, it } from "vitest";
import { h } from "vue";
import { renderToString } from "vue/server-renderer";
import TaskConsole from "../components/TaskConsole.vue";
import { composeMenu, composeTabs, mergeTabs } from "../utils/serviceMenu";
import type { ContainerInfo, DockerOverview, StackSummary } from "../types/dockforge";

const stack: StackSummary = {
  name: "demo", path: "C:/apps/demo", workingDir: "E:/demo", kind: "compose",
  composeFiles: ["compose.yaml"], dockerfiles: [], hasEnv: false, hasEnvExample: false, fileCount: 1,
};
function container(id: string, service: string, project = "demo", state = "running"): ContainerInfo {
  return { id, shortId: id, name: id, composeProject: project, composeService: service,
    ports: [], created: 0, image: "demo:v1", state, status: state };
}
const rows = [container("web-1", "web"), container("web-2", "web"),
  container("db-1", "db", "demo", "exited"), container("other-1", "db", "other")];
const overview: DockerOverview = { containers: rows, connected: true, images: [], networks: [], volumes: [] };
const menu = (containers = rows, busy = false, connected = true) =>
  composeMenu("demo", [stack], { ...overview, containers, connected }, busy);

describe("Compose 服务菜单", () => {
  it("以右击的项目为准，只有运行中的容器能创建终端", () => {
    const items = menu();
    expect(items.slice(0, 4).map(i => i.label)).toEqual(["部署", "重启", "停止", "下线"]);
    expect(items.find(i => i.id === "compose:stop")).toMatchObject({ shortcut: "Ctrl+F2", disabled: false });
    expect(items.find(i => i.id === "compose:source")?.shortcut).toBe("F4");
    expect(items.find(i => i.id === "compose:terminal")?.children?.map(i => i.label)).toEqual(["web-1", "web-2"]);
  });

  it("已停止的项目仍可部署、重启和下线，下线后仍可重新部署", () => {
    expect(menu([rows[2], rows[3]]).slice(0, 4).map(i => i.disabled)).toEqual([false, false, true, false]);
    expect(menu([]).slice(0, 4).map(i => i.disabled)).toEqual([false, true, true, true]);
  });

  it("多份配置在操作子菜单里逐一列出，不会默认执行首项", () => {
    const multiple = { ...stack, composeFiles: ["compose.yaml", "docker-compose.dev.yml"] };
    const items = composeMenu("demo", [multiple], overview, false);
    expect(items[0].children?.map(item => item.id)).toEqual(["compose:up:compose.yaml", "compose:up:docker-compose.dev.yml"]);
    expect(items[3].children?.map(item => item.id)).toEqual(["compose:down:compose.yaml", "compose:down:docker-compose.dev.yml"]);
  });

  it("离线、忙碌或未加入库时不执行项目命令，仍能查找源文件", () => {
    for (const items of [menu(rows, true), menu([], false, false), composeMenu("demo", [], overview, false)]) {
      expect(items.slice(0, 4).every(i => i.disabled)).toBe(true);
      expect(items.find(i => i.id === "compose:source")?.disabled).not.toBe(true);
    }
    expect(composeMenu("demo", [], overview, false).some(i => i.id === "compose:import")).toBe(true);
  });

  it("按项目、容器和服务分别打开标签，多个副本按服务合并，重复打开不重复创建", () => {
    const project = composeTabs("demo", rows, "project");
    const containers = composeTabs("demo", rows, "items");
    const services = composeTabs("demo", rows, "types");
    expect(project.map(t => t.label)).toEqual(["demo"]);
    expect(containers.map(t => t.label)).toEqual(["web-1", "web-2", "db-1"]);
    expect(services.map(t => t.label)).toEqual(["demo / web", "demo / db"]);
    const all = [...project, ...containers, ...services];
    expect(mergeTabs(all, services)).toEqual(all);
  });

  it("服务标签的仪表盘只显示该服务的副本，不提供整个项目的下线命令", async () => {
    const html = await renderToString(h(TaskConsole, {
      expanded: true, activeTab: "dashboard", activeTitle: "", logs: [], running: false,
      containerBusy: false, widescreen: true, overview, projectName: "demo",
      serviceSelected: { kind: "compose", project: "demo", service: "web" },
    }));
    expect(html).toContain("web-1");
    expect(html).toContain("web-2");
    expect(html).not.toContain("db-1");
    expect(html).not.toContain("other-1");
    expect(html).not.toContain("下线");
  });
});
