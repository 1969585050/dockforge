import { describe, expect, it } from "vitest";
import { h } from "vue";
import { renderToString } from "vue/server-renderer";
import ServiceTree from "../components/ServiceTree.vue";
import { defaultSidebarSections } from "../utils/layout";
import {
  containerIndicator,
  containerLogLines,
  extractContainerEndpoints,
  extractProjectEndpoints,
  formatBytes,
  formatPortMappings,
  groupContainersByProject,
  parseLogLineSegments,
} from "../utils/grouping";
import type { ContainerInfo } from "../types/dockforge";

function makeContainer(overrides: Partial<ContainerInfo>): ContainerInfo {
  return {
    id: "id-1",
    shortId: "id-1",
    name: "demo",
    image: "nginx:alpine",
    state: "running",
    status: "Up 1 hour",
    ports: [],
    created: 0,
    ...overrides,
  };
}

describe("grouping utilities", () => {
  it.each([
    ["running", "Up 3 minutes (healthy)", "running"],
    ["exited", "Exited (0) 2 days ago", "inactive"],
    ["exited", "Exited (1) 5 seconds ago", "failed"],
    ["exited", "Exited (137) About a minute ago", "failed"],
    ["exited", "Exited", "inactive"],
    ["created", "Created", "inactive"],
    ["paused", "Up 2 minutes (Paused)", "inactive"],
    ["restarting", "Restarting (1) 3 seconds ago", "inactive"],
  ])("classifies %s / %s for the container indicator", (state, status, tone) => {
    expect(containerIndicator({ state, status }).tone).toBe(tone);
  });

  it("keeps blank lines and the port lookup ID without repeating the selected container name", () => {
    expect(containerLogLines("c1", "")).toEqual([]);
    expect(containerLogLines("c1", "a\r\n\r\nb\n")).toEqual(
      ["a", "", "b"].map(line => ({ containerId: "c1", containerName: "", line })),
    );
  });

  it("groups compose containers and standalone containers", () => {
    const groups = groupContainersByProject([
      makeContainer({ id: "1", name: "app-web", composeProject: "alpha", state: "running" }),
      makeContainer({ id: "2", name: "app-db", composeProject: "alpha", state: "exited" }),
      makeContainer({ id: "3", name: "rustfs-server", composeProject: "rustfs", state: "running" }),
      makeContainer({ id: "4", name: "podux", state: "running" }),
    ]);

    expect(groups.map((g) => g.label)).toEqual(["alpha", "rustfs", "独立容器"]);
    expect(groups[0].runningCount).toBe(1);
    expect(groups[0].containers.length).toBe(2);
    expect(groups[2].isCompose).toBe(false);
  });

  it("keeps managed Compose projects after down and adds Docker-only projects once", () => {
    const groups = groupContainersByProject([
      makeContainer({ composeProject: "redis" }), makeContainer({ composeProject: "local-infra" }),
    ], ["redis", "mysql"]);
    expect(groups.map(g => [g.label, g.runningCount])).toEqual([["local-infra", 1], ["mysql", 0], ["redis", 1]]);
    expect(groups[1].containers).toEqual([]);
  });

  it("keeps stopped Compose icons gray and highlights projects with a running container", async () => {
    const containers = [
      makeContainer({ id: "a", composeProject: "db", state: "exited", status: "Exited (0)" }),
      makeContainer({ id: "b", composeProject: "db", state: "exited", status: "Exited (1)" }),
    ];
    const renderTree = () => renderToString(h(ServiceTree, {
      sections: defaultSidebarSections(), selected: { kind: "compose", project: "db" },
      overview: { connected: true, containers, images: [], networks: [], volumes: [] },
    }));
    const stopped = await renderTree();
    expect(stopped).toContain("Compose: db · 已停止");
    expect(stopped).not.toContain("compose-running");
    containers.push(makeContainer({ id: "c", composeProject: "db" }));
    const active = await renderTree();
    expect(active).toContain("Compose: db · 运行中");
    expect(active).toContain("compose-running");
  });

  it("formats byte sizes cleanly", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1024)).toBe("1.0 KB");
    expect(formatBytes(256 * 1024 * 1024)).toBe("256 MB");
  });

  it("deduplicates port mappings", () => {
    const out = formatPortMappings([
      { ip: "127.0.0.1", publicPort: 19000, privatePort: 9000, protocol: "tcp" },
      { ip: "127.0.0.1", publicPort: 19000, privatePort: 9000, protocol: "tcp" },
      { ip: "0.0.0.0", publicPort: 19001, privatePort: 9001, protocol: "tcp" },
    ]);
    expect(out).toBe("127.0.0.1:19000→9000/tcp, 19001→9001/tcp");
  });

  it("extracts deduplicated TCP HTTP/HTTPS container and project endpoints", () => {
    const endpoints = extractContainerEndpoints([
      { ip: "0.0.0.0", publicPort: 8090, privatePort: 8090, protocol: "tcp" },
      { ip: "::", publicPort: 8090, privatePort: 8090, protocol: "tcp" },
      { ip: "127.0.0.1", publicPort: 19001, privatePort: 9001, protocol: "tcp" },
      { ip: "0.0.0.0", publicPort: 8443, privatePort: 443, protocol: "tcp" },
      { ip: "0.0.0.0", publicPort: 5353, privatePort: 5353, protocol: "udp" },
      { privatePort: 80, protocol: "tcp" },
    ]);
    expect(endpoints.map((e) => e.url)).toEqual([
      "http://localhost:8090",
      "https://localhost:8443",
      "http://127.0.0.1:19001",
    ]);

    const projectEndpoints = extractProjectEndpoints([
      makeContainer({
        id: "c1",
        name: "rustfs-server",
        state: "running",
        ports: [{ ip: "127.0.0.1", publicPort: 19001, privatePort: 9001, protocol: "tcp" }],
      }),
      makeContainer({
        id: "c2",
        name: "stopped-box",
        state: "exited",
        ports: [{ ip: "0.0.0.0", publicPort: 8080, privatePort: 80, protocol: "tcp" }],
      }),
    ]);
    expect(projectEndpoints.map((e) => e.url)).toEqual(["http://127.0.0.1:19001"]);
  });

  it("parses clickable URLs in log lines and remaps wildcard/mapped ports", () => {
    const segs = parseLogLineSegments(
      "Console: http://0.0.0.0:9001/login, API http://0.0.0.0:8090/api/.",
      [{ ip: "127.0.0.1", publicPort: 19001, privatePort: 9001, protocol: "tcp" }],
    );
    const urls = segs.filter((s) => s.url).map((s) => s.url);
    expect(urls).toEqual([
      "http://127.0.0.1:19001/login",
      "http://localhost:8090/api/",
    ]);
  });
});
