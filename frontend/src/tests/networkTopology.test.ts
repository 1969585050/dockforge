import { describe, expect, it } from "vitest";
import { h } from "vue";
import { renderToString } from "vue/server-renderer";
import NetworkTopology from "../components/NetworkTopology.vue";
import { connectionTargets, networkRemovalProblem, topologyDrop, topologyGraph, topologyLayout, topologyName } from "../utils/networkTopology";
import type { ContainerInfo, NetworkInfo } from "../types/dockforge";

const net = (id: string, name = id): NetworkInfo => ({
  id, name, shortId: id, driver: "bridge", scope: "local", internal: false,
  subnets: ["172.18.0.0/16"], gateways: ["172.18.0.1"],
});
const container = (id: string, project: string, ...nets: string[]): ContainerInfo => ({
  id, name: id, shortId: id, composeProject: project, image: "test", ports: [], created: 0,
  state: "running", status: "Up", networks: nets.map((n, i) => ({ id: n, name: n, addresses: ["172.18.0." + (i + 2)] })),
});
const overview = {
  networks: [net("public"), net("private"), net("unused")],
  containers: [container("proxy", "web", "public", "private"), container("db", "db", "private"),
    container("other", "other", "public")],
};
describe("网络拓扑", () => {
  it("节点随面板排列且限制宽度，同项目前缀的服务保留名称末尾", () => {
    for (const width of [350, 400, 649, 1000]) {
      const layout = topologyLayout(width);
      expect(layout.width).toBeLessThan(width);
      expect(layout.card).toBeLessThanOrEqual(188);
      expect(layout.columns * layout.card + (layout.columns - 1) * layout.gap).toBeLessThanOrEqual(layout.width);
    }
    for (const suffix of ["-mysql-1", "-redis-1", "_default", "-embedding-1"]) {
      const name = "henan-barter-java-dev" + suffix;
      const parts = topologyName(name);
      expect(parts.join("")).toBe(name);
      expect(parts.at(-1)).toBe(suffix);
    }
    expect(topologyName("bridge")).toEqual(["bridge"]);
  });

  it("端口可双向连线，容器之间保持发起方向，空白、自己和网络间不触发挂载", () => {
    const networks = new Set(["public", "private"]);
    const target = { containerId: "db", networkId: "public" };
    expect(topologyDrop("db", "public", networks)).toEqual(target);
    expect(topologyDrop("public", "db", networks)).toEqual(target);
    expect(topologyDrop("db", "proxy", networks)).toEqual({ containerId: "db", peerId: "proxy" });
    for (const [from, to] of [["db", ""], ["", "public"], ["db", "db"], ["public", "private"]]) {
      expect(topologyDrop(from, to, networks)).toBeUndefined();
    }
  });

  it("网络在上、容器在下，同网容器优先并排，跨行节点互不覆盖", () => {
    const data = { networks: [net("a"), net("b"), net("free")],
      containers: Array.from({ length: 8 }, (_, i) => container("peer" + i, "", i < 6 ? "a" : "b")) };
    for (const width of [350, 400, 649, 980]) {
      const graph = topologyGraph(data, "all", "", width);
      const { card, columns } = graph.layout;
      const nodes = [...graph.networks, ...graph.containers];
      for (const [i, n] of nodes.entries()) {
        expect(n.x).toBeGreaterThanOrEqual(0);
        expect(n.x + card).toBeLessThanOrEqual(graph.layout.width);
        for (const other of nodes.slice(i + 1)) {
          expect(Math.abs(n.x - other.x) >= card || n.y + n.height <= other.y || other.y + other.height <= n.y).toBe(true);
        }
      }
      const [first, second] = graph.containers;
      expect(first.y).toBeGreaterThan(graph.networks[0].y + graph.networks[0].height);
      expect(first.y === second.y).toBe(columns > 1);
      expect(graph.containers[columns].y).toBeGreaterThan(first.y + first.height);
      expect(graph.links).toHaveLength(8);
    }
  });

  it("多网卡容器只占一个节点，每条线连接对应网络的端口", () => {
    const graph = topologyGraph(overview, "all", "", 649);
    const proxy = graph.containers.filter(item => item.container.id === "proxy");
    expect(proxy).toHaveLength(1);
    expect(proxy[0].links.map(link => link.network.id)).toEqual(["public", "private"]);
    expect(proxy[0].height - graph.containers.find(item => item.container.id === "db")!.height).toBe(20);
  });
  it("删除网络检查全部容器，不受搜索结果和项目范围影响", () => {
    for (const name of ["bridge", "host", "none"]) expect(networkRemovalProblem(net(name), [])).toContain("内置");
    expect(networkRemovalProblem(net("public"), overview.containers)).toContain("2 个容器");
    expect(networkRemovalProblem(net("unused"), overview.containers)).toBe("");
  });

  it("按容器和网络 ID 选择加入或移除的目标，跨项目可选多个共用网络", () => {
    const source = container("plain", "", "public");
    const data = { ...overview, containers: [...overview.containers, source] };
    expect(connectionTargets(data, { containerId: "db", peerId: "proxy" }).map(n => n.id)).toEqual(["public", "private"]);
    expect(connectionTargets(data, { containerId: "plain", peerId: "proxy" }).map(n => n.id)).toEqual(["private"]);
    expect(connectionTargets(data, { containerId: "plain", networkId: "public" })).toEqual([]);
    expect(connectionTargets(data, { containerId: "plain", disconnect: true }).map(n => n.id)).toEqual(["public"]);
    expect(connectionTargets(data, { containerId: "plain", peerId: "plain" })).toEqual([]);
    expect(connectionTargets(data, { containerId: "plain", peerId: "gone" })).toEqual([]);
  });

  it("排除特殊网络、网络命名空间共享容器和已变化的端点", () => {
    const source = container("plain", "", "old");
    const data = { networks: [net("host"), net("none"), { ...net("sys"), connectable: false }, net("new", "old")], containers: [source] };
    expect(connectionTargets(data, { containerId: "plain", disconnect: true })).toEqual([]);
    source.networkMode = "container:abcd";
    expect(connectionTargets(data, { containerId: "plain" })).toEqual([]);
    source.networkMode = "bridge";
    expect(connectionTargets(data, { containerId: "plain" }).map(n => n.id)).toEqual(["new"]);
  });

  it("全局范围覆盖跨项目、已停止和没有可用网络的容器，筛选不会凭空创建连线", () => {
    const idle = { ...container("idle", "web"), state: "exited", status: "Exited (0)" };
    const lone = { ...container("single", "other", "gone"), composeProject: undefined };
    const data = { ...overview, containers: [...overview.containers, idle, lone] };
    const graph = topologyGraph(data, "all", "");
    expect(graph.containers.map(b => b.container.id).sort()).toEqual(["db", "idle", "other", "proxy", "single"]);
    expect(graph.links).toHaveLength(4);
    expect(graph.containers.filter(b => !b.links.length).map(b => b.container.id)).toEqual(["idle", "single"]);
    expect(topologyGraph(data, "all", "IDLE").containers.map(b => b.container.id)).toEqual(["idle"]);
    expect(topologyGraph(data, "project:web", "").containers.map(b => b.container.id)).toContain("idle");
    expect(topologyGraph(data, "network:public", "").containers.map(b => b.container.id)).toEqual(["proxy", "other"]);
    for (const [index, node] of graph.containers.entries()) {
      expect(node.y + node.height).toBeLessThan(graph.height);
      if (index) expect(node.y).toBeGreaterThan(graph.containers[index - 1].y + graph.containers[index - 1].height);
    }
  });

  it("网络列表为空时仍在默认视图中显示容器和未关联原因", async () => {
    const html = await renderToString(h(NetworkTopology, {
      overview: { networks: [], containers: [container("solo", "demo"), container("legacy", "app", "gone")],
        connected: true, images: [], volumes: [] }, refreshing: false,
    }));
    for (const label of ["全部容器", "solo", "legacy", "未关联网络", "未匹配网络"]) expect(html).toContain(label);
    expect(html).not.toContain("当前范围没有可显示的网络");
  });

  it("多网卡容器只显示一次，每个连接保留地址，未使用的网络也显示", () => {
    const graph = topologyGraph(overview, "all", "");
    expect(graph.networks).toHaveLength(3);
    expect(graph.containers).toHaveLength(3);
    expect(graph.links).toHaveLength(4);
    expect(graph.links.filter(l => l.container.id === "proxy").map(l => l.addresses[0]).sort())
      .toEqual(["172.18.0.2", "172.18.0.3"]);
    expect(graph.networks.find(n => n.network.id === "unused")?.count).toBe(0);
    for (const nodes of [graph.networks, graph.containers]) {
      for (let i = 1; i < nodes.length; i++) expect(nodes[i].y).toBeGreaterThan(nodes[i - 1].y + nodes[i - 1].height);
    }
  });

  it("项目和容器视图保留同网的跨项目节点，隐藏无关网络", () => {
    for (const scope of ["project:db", "container:db", "network:private"]) {
      const graph = topologyGraph(overview, scope, "");
      expect(graph.networks.map(n => n.network.name)).toEqual(["private"]);
      expect(graph.containers.map(n => n.container.id).sort()).toEqual(["db", "proxy"]);
      expect(graph.links).toHaveLength(2);
    }
    expect(topologyGraph(overview, "all", "172.18.0.3").links.map(l => l.container.id)).toEqual(["proxy"]);
    expect(topologyGraph(overview, "network:gone", "").links).toHaveLength(0);
  });

  it("停止容器保留的旧网络 ID 仅在无地址且同名网络唯一时按配置展示", () => {
    const stale = { ...container("old", "app"), state: "exited",
      networks: [{ id: "removed", name: "bridge", addresses: [] }] };
    const sample = { networks: [net("new", "bridge")], containers: [stale] };
    const graph = topologyGraph(sample, "all", "");
    expect(graph.links).toHaveLength(1);
    expect(graph.links[0].byName).toBe(true);
    stale.state = "running";
    expect(topologyGraph(sample, "all", "").links).toHaveLength(0);
    stale.state = "exited";
    sample.networks.push(net("another", "bridge"));
    expect(topologyGraph(sample, "all", "").links).toHaveLength(0);
  });

  it("按网络 ID 区分重名网络，停止且没有 IP 的容器仍显示，兼容仅有名称的记录", () => {
    const stopped = { ...container("idle", "a"), state: "exited", status: "Exited (0)",
      networks: [{ name: "same", id: "second", addresses: [] }, { name: "legacy", addresses: [] }] };
    const sample = { networks: [net("first", "same"), net("second", "same"), net("legacy")], containers: [stopped] };
    expect(topologyGraph(sample, "network:first", "").links).toHaveLength(0);
    expect(topologyGraph(sample, "network:second", "").links).toHaveLength(1);
    expect(topologyGraph(sample, "network:legacy", "").links).toHaveLength(1);
  });
});
