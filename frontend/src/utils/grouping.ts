import type { ContainerInfo, PortMapping, ProjectLogLine } from "../types/dockforge";

export function containerIndicator({ state, status }: Pick<ContainerInfo, "state" | "status">) {
  if (state === "running") return { tone: "running", label: status || "运行中" };

  // Docker 的容器列表将退出码放在 Status 里。只在明确异常退出时标红。
  const exit = state === "exited" && /^Exited\s+\((-?\d+)\)/i.exec(status);
  if (exit) {
    const code = Number(exit[1]);
    return code === 0
      ? { tone: "inactive", label: "正常退出 · 退出码 0" }
      : { tone: "failed", label: `异常退出 · 退出码 ${code}` };
  }
  return { tone: "inactive", label: status || state };
}

export interface ContainerGroup {
  key: string;
  label: string;
  isCompose: boolean;
  containers: ContainerInfo[];
  runningCount: number;
}

export function groupContainersByProject(containers: ContainerInfo[], projects: string[] = []): ContainerGroup[] {
  const map = new Map<string, ContainerInfo[]>();
  // down 会移除容器，保留项目库里的 Compose 入口以便重新启动。
  for (const name of projects) map.set(name, []);
  const standalone: ContainerInfo[] = [];

  for (const c of containers) {
    const project = c.composeProject?.trim();
    if (project) {
      const bucket = map.get(project) ?? [];
      bucket.push(c);
      map.set(project, bucket);
    } else {
      standalone.push(c);
    }
  }

  const groups: ContainerGroup[] = [];
  const projectNames = Array.from(map.keys()).sort((a, b) => a.localeCompare(b));
  for (const name of projectNames) {
    const list = (map.get(name) ?? []).sort((a, b) => a.name.localeCompare(b.name));
    groups.push({
      key: `compose:${name}`,
      label: name,
      isCompose: true,
      containers: list,
      runningCount: list.filter((c) => c.state === "running").length,
    });
  }

  if (standalone.length > 0) {
    const sorted = standalone.sort((a, b) => a.name.localeCompare(b.name));
    groups.push({
      key: "standalone",
      label: "独立容器",
      isCompose: false,
      containers: sorted,
      runningCount: sorted.filter((c) => c.state === "running").length,
    });
  }

  return groups;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let idx = 0;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx += 1;
  }
  return `${value >= 100 || idx === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[idx]}`;
}

export function portMappings(ports: PortMapping[]): string[] {
  const unique = new Set<string>();
  for (const p of ports) {
    if (p.publicPort) {
      const host = p.ip && p.ip !== "0.0.0.0" && p.ip !== "::" ? `${p.ip}:` : "";
      unique.add(`${host}${p.publicPort}→${p.privatePort}/${p.protocol}`);
    } else {
      unique.add(`${p.privatePort}/${p.protocol}`);
    }
  }
  return Array.from(unique);
}

export function formatPortMappings(ports: PortMapping[]): string {
  return portMappings(ports).join(", ") || "-";
}

export function formatTimestamp(epochSeconds: number): string {
  if (!epochSeconds) return "-";
  const d = new Date(epochSeconds * 1000);
  return d.toLocaleString("zh-CN", { hour12: false });
}

export interface ContainerEndpoint {
  url: string;
  host: string;
  publicPort: number;
  privatePort: number;
  protocol: string;
}

export interface ProjectEndpoint extends ContainerEndpoint {
  containerId: string;
  containerName: string;
}

export interface LogSegment {
  text: string;
  url?: string;
}

function normalizeEndpointHost(rawIp?: string): string {
  const ip = (rawIp ?? "").trim();
  if (!ip || ip === "0.0.0.0" || ip === "::" || ip === "[::]" || ip === "::1") {
    return "localhost";
  }
  if (ip.includes(":") && !ip.startsWith("[")) {
    return `[${ip}]`;
  }
  return ip;
}

export function extractContainerEndpoints(ports: PortMapping[]): ContainerEndpoint[] {
  const seen = new Set<string>();
  const endpoints: ContainerEndpoint[] = [];
  for (const p of ports) {
    if (!p.publicPort || p.publicPort <= 0) continue;
    const proto = (p.protocol || "tcp").toLowerCase();
    if (proto !== "tcp") continue;
    const host = normalizeEndpointHost(p.ip);
    const key = `${host}:${p.publicPort}`;
    if (seen.has(key)) continue;
    seen.add(key);
    const isHttps =
      p.privatePort === 443 ||
      p.publicPort === 443 ||
      p.privatePort === 8443 ||
      p.publicPort === 8443;
    const scheme = isHttps ? "https" : "http";
    endpoints.push({
      url: `${scheme}://${host}:${p.publicPort}`,
      host,
      publicPort: p.publicPort,
      privatePort: p.privatePort,
      protocol: proto,
    });
  }
  endpoints.sort((a, b) => a.publicPort - b.publicPort);
  return endpoints;
}

export function extractProjectEndpoints(containers: ContainerInfo[]): ProjectEndpoint[] {
  const seen = new Set<string>();
  const out: ProjectEndpoint[] = [];
  for (const c of containers) {
    if (c.state !== "running") continue;
    for (const ep of extractContainerEndpoints(c.ports)) {
      if (seen.has(ep.url)) continue;
      seen.add(ep.url);
      out.push({
        ...ep,
        containerId: c.id,
        containerName: c.name,
      });
    }
  }
  out.sort((a, b) => a.publicPort - b.publicPort);
  return out;
}

const LOG_URL_RE = /https?:\/\/[^\s"'<>()]+/g;

export function containerLogLines(containerId: string, text: string): ProjectLogLine[] {
  if (!text) return [];
  const lines = text.split(/\r?\n/);
  if (lines.at(-1) === "") lines.pop();
  return lines.map(line => ({ containerId, containerName: "", line }));
}

export function resolveClickableLogUrl(rawUrl: string, ports?: PortMapping[]): string {
  try {
    const parsed = new URL(rawUrl);
    const urlPort = parsed.port ? Number(parsed.port) : parsed.protocol === "https:" ? 443 : 80;
    const isWildcardHost =
      parsed.hostname === "0.0.0.0" || parsed.hostname === "::" || parsed.hostname === "[::]";
    const matchedMapping = ports?.find(
      (p) =>
        p.publicPort != null &&
        p.publicPort > 0 &&
        (p.protocol || "tcp").toLowerCase() === "tcp" &&
        p.privatePort === urlPort,
    );
    if (matchedMapping && matchedMapping.publicPort) {
      const targetHost = normalizeEndpointHost(matchedMapping.ip);
      parsed.hostname = targetHost;
      parsed.port = String(matchedMapping.publicPort);
      return parsed.toString();
    }
    if (isWildcardHost) {
      parsed.hostname = "localhost";
      return parsed.toString();
    }
    return parsed.toString();
  } catch {
    return rawUrl;
  }
}

export function parseLogLineSegments(line: string, ports?: PortMapping[]): LogSegment[] {
  const segments: LogSegment[] = [];
  let cursor = 0;
  LOG_URL_RE.lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = LOG_URL_RE.exec(line)) !== null) {
    const start = match.index;
    const rawMatched = match[0];
    const trimmedUrl = rawMatched.replace(/[.,;:!?)]+$/, "");
    if (!trimmedUrl) continue;
    if (start > cursor) {
      segments.push({ text: line.slice(cursor, start) });
    }
    segments.push({
      text: trimmedUrl,
      url: resolveClickableLogUrl(trimmedUrl, ports),
    });
    cursor = start + trimmedUrl.length;
  }
  if (cursor < line.length) {
    segments.push({ text: line.slice(cursor) });
  }
  return segments.length > 0 ? segments : [{ text: line }];
}
