import { describe, expect, it } from "vitest";
import { topologyGraph } from "../utils/networkTopology";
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
