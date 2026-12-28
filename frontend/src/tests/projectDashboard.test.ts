import { describe, expect, it } from "vitest";
import { h } from "vue";
import { renderToString } from "vue/server-renderer";
import ProjectDashboard from "../components/ProjectDashboard.vue";
import ResourceInspector from "../components/ResourceInspector.vue";
import type { ContainerInfo, DockerOverview } from "../types/dockforge";

const app: ContainerInfo = {
  id: "one", shortId: "one", name: "app-1", image: "repo/app:1", imageId: "sha256:abc", state: "running",
  status: "Up", ports: [{ protocol: "tcp", publicPort: 8080, privatePort: 80 }], created: 0,
  mounts: [
    { kind: "volume", source: "demo_data", destination: "/data", writable: true },
    { kind: "bind", source: "/etc/demo", destination: "/config", writable: false },
  ],
  networks: [{ name: "demo_default", addresses: ["172.22.0.3", "fd00::2"] }],
};

describe("仪表盘", () => {
  it("长服务名保留完整提示，多条端口映射分别排版并去重", async () => {
    const name = "henan-barter-java-dev-mysql-1";
    const port = { ip: "127.0.0.1", publicPort: 53326, privatePort: 3306, protocol: "tcp" };
    const html = await renderToString(h(ProjectDashboard, {
      containers: [{ ...app, name, ports: [port, port, ...app.ports] }], project: "henan-barter-java-dev", exporting: false,
    }));
    expect(html).toContain("查看日志 · " + name);
    expect(html.match(/>127\.0\.0\.1:53326→3306\/tcp</g)).toHaveLength(1);
    expect(html).toContain(">8080→80/tcp<");
  });

  it("同镜像的多个副本只打包一次，显示卷、绑定目录、访问模式和网络地址", async () => {
    const html = await renderToString(h(ProjectDashboard, {
      containers: [app, { ...app, id: "two", name: "app-2" }], project: "demo", exporting: false,
    }));
    for (const text of ["app-1", "app-2", "1 个镜像", "1 个卷", "1 个网络", "demo_data", "/data",
      "/etc/demo", "/config", "只读", "读写", "demo_default", "172.22.0.3", "fd00::2", "8080→80/tcp",
      "打包下载镜像", "下载镜像 repo/app:1"]) expect(html).toContain(text);
  });

  it("缺少镜像 ID 时不按可能已变更的标签打包，空资源仍可展示", async () => {
    const html = await renderToString(h(ProjectDashboard, {
      containers: [{ ...app, imageId: "", mounts: [], networks: [] }], project: "demo", exporting: false,
    }));
    expect(html).toContain("disabled");
    expect(html).not.toContain("undefined");
  });

  it("单个容器和镜像详情也有下载入口", async () => {
    const overview: DockerOverview = {
      connected: true, containers: [app], volumes: [], networks: [],
      images: [{ id: "sha256:abc", shortId: "abc", repoTags: [app.image], size: 1024, created: 0, containers: 1 }],
    };
    const container = await renderToString(h(ResourceInspector, {
      container: app, overview, selected: { kind: "container", id: app.id }, inspect: false, exporting: false,
    }));
    expect(container).toContain("demo_default");
    expect(container).toContain("下载镜像");
    const image = await renderToString(h(ResourceInspector, {
      overview, selected: { kind: "image", id: "sha256:abc" }, inspect: false, exporting: false,
    }));
    expect(image).toContain("下载镜像");
  });
});
