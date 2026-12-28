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

// 只让前半段参与省略，保留 Compose 服务名和实例编号。
export function topologyName(name: string) {
  if (name.length <= 12) return [name];
  const tail = name.match(/[-_.][a-zA-Z0-9]{2,10}(?:[-_]\d{1,3})?$/)?.[0] ?? name.slice(-8);
  return [name.slice(0, -tail.length), tail];
}

export function topologyLayout(viewWidth: number) {
  const gap = 22;
  const width = Math.max(168, Math.min(1028, viewWidth - 32));
  const columns = Math.max(1, Math.floor((width + gap) / (168 + gap)));
  const card = Math.min(188, Math.floor((width + gap) / columns) - gap);
  return { width, card, gap, columns };
}

export function topologyDrop(from: string, to: string, networks: ReadonlySet<string>): NetworkDrop | undefined {
  if (!from || !to || from === to) return;
  if (networks.has(from)) return networks.has(to) ? undefined : { containerId: to, networkId: from };
  return networks.has(to) ? { containerId: from, networkId: to } : { containerId: from, peerId: to };
}

export function topologyGraph(overview: Pick<DockerOverview, "networks" | "containers">, scope: string, query: string, viewWidth = 320) {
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

  // 网络在上，容器在下。按整组换行，同一容器只摆放一次。
  const layout = topologyLayout(viewWidth);
  const { card, gap, width, columns } = layout;
  const step = card + gap;
  const visible = candidates.filter(n => matched.has(n.id) || groups.has(n.id))
    .sort((a, b) => Number(groups.has(b.id)) - Number(groups.has(a.id)));
  const colors = new Map(networks.map((n, i) => [n.id, palette[i % palette.length]]));
  const placed = new Set<string>();
  function box(container: ContainerInfo) {
    const links = peers.get(container.id) ?? [];
    return { container, links, x: 0, y: 0, height: 34 + Math.max(1, links.length) * 20 };
  }
  const hubs = visible.map(network => {
    const linked = groups.get(network.id) ?? [];
    const members = linked.filter(l => !placed.has(l.container.id)).map(l => {
      placed.add(l.container.id);
      return box(l.container);
    });
    return { network, color: colors.get(network.id)!, count: linked.length, x: 0, y: 0, height: 70, members,
      slots: Math.max(1, Math.min(columns, members.length)) };
  });
  function placeRow(items: ReturnType<typeof box>[], center: number, top: number) {
    const left = center - (Math.min(columns, items.length) * step - gap) / 2;
    let bottom = top;
    for (let i = 0; i < items.length; i += columns) {
      const row = items.slice(i, i + columns);
      for (const [j, item] of row.entries()) {
        item.x = Math.round(left + j * step);
        item.y = top;
        bottom = Math.max(bottom, top + item.height);
      }
      top = bottom + 36;
    }
    return bottom;
  }
  let y = 10;
  for (let i = 0; i < hubs.length;) {
    let end = i, used = 0;
    while (end < hubs.length && used + hubs[end].slots <= columns && !!hubs[i].count === !!hubs[end].count) {
      used += hubs[end++].slots;
    }
    let left = (width - (used * step - gap)) / 2, bottom = y;
    for (const hub of hubs.slice(i, end)) {
      const center = left + (hub.slots * step - gap) / 2;
      hub.x = Math.round(center - card / 2);
      hub.y = y;
      const base = y + hub.height;
      bottom = Math.max(bottom, hub.members.length ? placeRow(hub.members, center, base + 38) : base);
      left += hub.slots * step;
    }
    y = bottom + 18;
    i = end;
  }
  const loose = standalone.map(box);
  if (loose.length) y = placeRow(loose, width / 2, y) + 10;
  const boxes = [...hubs.flatMap(h => h.members), ...loose];
  return { networks: hubs, containers: boxes, links: boxes.flatMap(b => b.links), layout, height: y, colors };
}

export type TopologyGraph = ReturnType<typeof topologyGraph>;
export type TopologyLink = TopologyGraph["links"][number];
