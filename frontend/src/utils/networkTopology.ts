import type { ContainerInfo, DockerOverview, NetworkInfo } from "../types/dockforge";

export interface NetworkDrop {
  containerId: string;
  networkId?: string;
  peerId?: string;
  disconnect?: boolean;
}

export function attached(container: ContainerInfo, network: NetworkInfo) {
  return container.networks?.some(endpoint => endpoint.id ? endpoint.id === network.id : endpoint.name === network.name) ?? false;
}

export function networkRemovalProblem(network: NetworkInfo, containers: ContainerInfo[]) {
  if (["host", "none", "bridge"].includes(network.name)) return "内置网络无法删除";
  const used = containers.filter(c => attached(c, network)).length;
  return used ? "仍有 " + used + " 个容器使用，请先断开连接" : "";
}

export function connectionProblem(container: ContainerInfo, network?: NetworkInfo, disconnect = false): string {
  if (["dead", "removing", "restarting"].includes(container.state)) return "容器当前状态不允许修改网络连接";
  const mode = container.networkMode ?? "";
  if (mode === "host" || mode === "none" || mode.startsWith("container:")) return "当前容器的网络模式不允许修改连接";
  if (!network) return "";
  if (network.connectable === false || ["null", "host"].includes(network.driver) || ["host", "none"].includes(network.name)) {
    return "此网络不支持手动修改连接";
  }
  if (disconnect) return attached(container, network) ? "" : "未找到此网络连接";
  if (attached(container, network) && !container.composeProject) return "容器已加入此网络";
  return "";
}

export function connectionTargets(overview: Pick<DockerOverview, "containers" | "networks">, drop: NetworkDrop) {
  const source = overview.containers.find(c => c.id === drop.containerId);
  const peer = overview.containers.find(c => c.id === drop.peerId);
  if (!source || (drop.peerId && (!peer || peer === source))) return [];
  return overview.networks.filter(n => (!drop.networkId || drop.networkId === n.id)
    && (!peer || attached(peer, n)) && !connectionProblem(source, n, drop.disconnect));
}

type Endpoint = { container: ContainerInfo; network: NetworkInfo; addresses: string[]; byName: boolean };
const palette = ["#70a7fa", "#5ec7ae", "#c493f6", "#e6ab62", "#62bedb", "#dd82a1"];
const matches = (q: string, ...parts: (string | undefined)[]) => parts.some(part => part?.toLowerCase().includes(q));

export function topologyGraph(overview: Pick<DockerOverview, "networks" | "containers">, scope: string, query: string) {
  const { networks, containers } = overview;
  const byId = new Map(networks.map(n => [n.id, n]));
  const byName = new Map<string, NetworkInfo | null>();
  for (const net of networks) byName.set(net.name, byName.has(net.name) ? null : net);

  const q = query.trim().toLowerCase();
  const related = new Set<string>();
  const standalone: ContainerInfo[] = [];
  const endpoints: Endpoint[] = [];
  for (const container of containers) {
    const inScope = scope === "container:" + container.id ||
      (!!container.composeProject && scope === "project:" + container.composeProject);
    const start = endpoints.length;
    for (const port of container.networks ?? []) {
      // Docker 重建网络后，已退出的容器可能仍保留旧 ID。仅在名称唯一时显示这条配置。
      const exact = port.id ? byId.get(port.id) : undefined;
      const canUseName = !port.id || (container.state === "exited" && !port.addresses.length);
      const network = exact ?? (canUseName ? byName.get(port.name) : null);
      if (!network) continue;
      if (inScope) related.add(network.id);
      endpoints.push({ container, network, addresses: port.addresses, byName: !exact && !!port.id });
    }
    if (start === endpoints.length && (scope === "all" || inScope) &&
        (!q || matches(q, container.name, container.composeProject, container.shortId) ||
          container.networks?.some(n => matches(q, n.name, ...n.addresses)))) {
      standalone.push(container);
    }
  }

  const candidates = networks.filter(n => scope === "all" || scope === "network:" + n.id ||
    (n.composeProject && scope === "project:" + n.composeProject) || related.has(n.id));
  const matched = new Set(candidates.filter(n => !q || matches(q, n.name, n.driver, n.shortId, ...n.subnets ?? [], ...n.gateways ?? [])).map(n => n.id));
  const included = new Set(candidates.map(n => n.id));
  const groups = new Map<string, Endpoint[]>();
  const peers = new Map<string, Endpoint[]>();
  for (const link of endpoints) {
    const { network, container, addresses } = link;
    if (!included.has(network.id) || (!matched.has(network.id) &&
        !matches(q, container.name, container.composeProject, container.shortId, ...addresses))) continue;
    if (!groups.has(network.id)) groups.set(network.id, []);
    if (!peers.has(container.id)) peers.set(container.id, []);
    groups.get(network.id)!.push(link);
    peers.get(container.id)!.push(link);
  }

  // 以网络为一组排列。多网卡容器只绘制一次，其余网络连到对应的地址行。
  const visible = candidates.filter(n => matched.has(n.id) || groups.has(n.id))
    .sort((a, b) => Number(groups.has(b.id)) - Number(groups.has(a.id)));
  const colors = new Map(networks.map((n, i) => [n.id, palette[i % palette.length]]));
  const placed = new Set<string>();
  const boxes: { container: ContainerInfo; y: number; height: number; links: Endpoint[] }[] = [];
  let y = 20;
  const hubs = visible.map(network => {
    const linked = groups.get(network.id) ?? [];
    const members = linked.filter(l => !placed.has(l.container.id)).map(l => {
      placed.add(l.container.id);
      const links = peers.get(l.container.id)!;
      return { container: l.container, y: 0, height: 40 + links.length * 20, links };
    });
    const total = members.reduce((sum, box) => sum + box.height + 12, -12);
    const height = 78;
    const band = Math.max(height, total);
    let top = y + (band - total) / 2;
    for (const box of members) {
      box.y = top;
      top += box.height + 12;
      boxes.push(box);
    }
    const hub = { network, y: y + (band - height) / 2, height, count: linked.length, color: colors.get(network.id)! };
    y += band + 20;
    return hub;
  });
  // 没有可匹配网络的容器也属于全局视图，保留节点，不推断连线。
  const last = boxes.at(-1);
  let top = last ? last.y + last.height + 12 : 20;
  for (const container of standalone) {
    boxes.push({ container, y: top, height: 60, links: [] });
    top += 72;
  }
  const origins = new Map(hubs.map(h => [h.network.id, h.y + h.height / 2]));
  const links = boxes.flatMap(box => box.links.map((link, i) => ({
    ...link, color: colors.get(link.network.id)!, from: origins.get(link.network.id)!, to: box.y + 40 + 20 * i,
  })));
  return { networks: hubs, containers: boxes, links, height: Math.max(y, top + 8), colors };
}
