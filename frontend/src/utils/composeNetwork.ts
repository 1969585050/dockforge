import { isMap, isNode, isScalar, isSeq, parseDocument, visit, type YAMLMap, type YAMLSeq } from "yaml";
import type { ContainerInfo, NetworkInfo, StackSummary } from "../types/dockforge";

// 仅返回项目库相对路径。运行目录和 Docker 标签不能直接决定任意本机写入路径。
export function composeFilesForConnection(container: ContainerInfo, stacks: StackSummary[]) {
  const stack = stacks.find(s => s.name === container.composeProject);
  if (!stack) return [];
  const files = new Set<string>();
  const normalize = (path: string) => path.replaceAll("\\", "/").replace(/\/+$/, "")
    .replace(/^\/(?:run\/desktop\/mnt\/host|host_mnt|mnt)\/([a-z])\//i, "$1:/");
  if (!container.composeConfigFiles?.length) return stack.composeFiles;
  for (const raw of container.composeConfigFiles) {
    const path = normalize(raw);
    if (path.split("/").some(part => part === ".." || part.toLowerCase() === ".git")) continue;
    const filename = path.replace(/^\.\//, "");
    if (stack.composeFiles.includes(filename)) {
      files.add(filename);
      continue;
    }
    for (const root of [stack.path, stack.workingDir]) {
      if (!root) continue;
      const prefix = normalize(root) + "/";
      if (!path.startsWith(prefix) && !(/^[a-z]:/i.test(prefix) && path.toLowerCase().startsWith(prefix.toLowerCase()))) continue;
      const relative = path.slice(prefix.length);
      if (/\.ya?ml$/i.test(relative) && !relative.split("/").some(part => !part || part === ".." || part === ".git")) {
        files.add(relative);
        break;
      }
    }
  }
  return [...files];
}

function readCompose(text: string, service: string) {
  const doc = parseDocument(text, { prettyErrors: false });
  if (doc.errors.length || !isMap(doc.contents)) throw new Error("Compose YAML 无效或包含多个文档，请先检查文件。");
  const root = doc.contents;
  const services = root.get("services", true);
  const item = isMap(services) && services.get(service, true);
  if (!isMap(item)) throw new Error("文件中找不到可直接编辑的服务 " + service);
  const mode = item.get("network_mode", true);
  const isolated = isScalar(mode) && mode.value === "none" && !mode.anchor && !mode.tag && !item.has("networks");
  if (item.has("network_mode") && !isolated) throw new Error("服务已设置 network_mode，无法修改 networks。");
  const declared = root.get("networks", true);
  const joined = item.get("networks", true);
  if (isMap(services) && services.anchor || item.has("extends") ||
      [root, item, declared, joined].some(node => (isMap(node) || isSeq(node)) &&
        (node.anchor || node.tag || (isMap(node) && node.has("<<"))))) {
    throw new Error("服务或网络使用了共享锚点、继承或自定义标签，请手动确认配置。");
  }
  const empty = (node: unknown) => node == null || (isScalar(node) && node.value === null && !node.tag && !node.anchor);
  if ((!empty(declared) && !isMap(declared)) || (!empty(joined) && !isMap(joined) && !isSeq(joined))) {
    throw new Error("无法安全编辑当前 networks 配置。");
  }
  const keys = (list: YAMLMap | YAMLSeq) => (isMap(list) ? list.items.map(p => p.key) : list.items).map(key => {
    if (!isScalar(key) || typeof key.value !== "string") throw new Error("网络名称需要是明确的字符串。");
    return key.value;
  });
  return {
    root, item, declared, joined, isolated,
    resources: isMap(declared) ? keys(declared) : [],
    members: isMap(joined) || isSeq(joined) ? keys(joined) : [],
  };
}

function networkKey(config: ReturnType<typeof readCompose>, project: string, network: NetworkInfo) {
  const { resources, declared } = config;
  const own = network.composeProject === project ? network.composeNetwork : undefined;
  const resolved = (key: string) => {
    const def = isMap(declared) ? declared.get(key, true) : null;
    const name = isMap(def) ? def.get("name") : undefined;
    const external = isMap(def) ? def.get("external", true) : undefined;
    const legacy = isMap(external) ? external.get("name") : undefined;
    if (typeof name === "string" || typeof legacy === "string") return name ?? legacy;
    if (isScalar(external) && external.value === true) return key;
    return project + "_" + key;
  };
  const candidates = resources.includes("default") ? resources : [...resources, "default"];
  const matches = candidates.filter(key => resolved(key) === network.name);
  if (matches.length > 1) throw new Error("多个网络声明指向同一网络，请先检查顶层 networks。");
  const existing = matches[0];
  if (existing) return { key: existing, external: false };
  if (own && candidates.includes(own)) {
    const name = resolved(own);
    if (typeof name === "string" && name.includes("$")) return { key: own, external: false };
    throw new Error("项目中的网络声明与 Docker 名称不一致，请检查顶层 networks。");
  }
  if (resources.some(key => {
    const name = resolved(key);
    return typeof name === "string" && name.includes("$") && (config.members.includes(key) || key === network.name);
  })) throw new Error("网络名称由变量决定，无法可靠匹配，请先核对 Compose 配置。");
  if (!/^[a-zA-Z0-9_.-]+$/.test(network.name)) throw new Error("目标网络名称无法安全写入 Compose。");
  let key = network.name;
  for (let i = 2; candidates.includes(key); i++) key = network.name + "_" + i;
  return { key, external: true };
}

const quote = (key: string) => /^[a-zA-Z_][\w.-]*$/.test(key) && !/^(null|true|false|yes|no|on|off)$/i.test(key)
  ? key : JSON.stringify(key);

// 只改目标节点的原文范围，避免重新序列化密码、变量、注释、块字符串和不相关服务。
export function editComposeNetwork(text: string, project: string, service: string, network: NetworkInfo, disconnect: boolean) {
  const config = readCompose(text, service);
  const { root, item, declared, joined, members } = config;
  const { key, external } = networkKey(config, project, network);
  const eol = text.includes("\r\n") ? "\r\n" : "\n";
  const edits: { from: number; to: number; insert: string }[] = [];
  function append(node: YAMLMap | YAMLSeq, rows: string[], flow: string) {
    const [start, end] = node.range!;
    if (node.flow) {
      const offset = end - 1;
      const comma = node.items.length && !text.slice(start, offset).trimEnd().endsWith(",") ? ", " : "";
      edits.push({ from: offset, to: offset, insert: comma + flow });
      return;
    }
    const indent = text.slice(text.lastIndexOf("\n", start - 1) + 1, start).replace(/^\uFEFF/, "");
    if (indent.trim()) throw new Error("无法识别 YAML 缩进，请先检查配置。");
    const lines = rows.map(s => indent + s).join(eol);
    const insert = text[end - 1] === "\n" ? lines + eol : eol + lines;
    edits.push({ from: end, to: end, insert });
  }
  function addProperty(parent: YAMLMap, value: unknown, rows: string[], flow: string) {
    if (isScalar(value)) {
      const [from, to] = value.range!;
      edits.push({ from, to, insert: " " + flow + " " });
    } else {
      append(parent, ["networks:", ...rows.map(r => "  " + r)], "networks: " + flow);
    }
  }
  function replaceProperty(name: string, replacement: string) {
    const property = item.items.find(p => isScalar(p.key) && p.key.value === name);
    if (!property) {
      append(item, [replacement], replacement);
      return;
    }
    if (!isScalar(property.key) || !isNode(property.value)) throw new Error("无法确定配置位置。");
    const from = property.key.range![0], to = property.value.range![1];
    edits.push({ from, to, insert: replacement + (text[to - 1] === "\n" ? eol : "") });
  }
  const current = members.length || config.isolated ? members : ["default"];
  const remaining = current.filter(k => k !== key);
  const last = disconnect && current.includes(key) && !remaining.length;
  if (!disconnect && external) {
    const name = quote(network.name);
    const rows = [quote(key) + ":", "  external: true", "  name: " + name];
    const flow = quote(key) + ": { external: true, name: " + name + " }";
    if (isMap(declared)) append(declared, rows, flow);
    else addProperty(root, declared, rows, "{ " + flow + " }");
  }
  if (disconnect && current.includes(key)) {
    if (isSeq(joined) || isMap(joined)) {
      visit(joined, { Node(_, node) {
        if ("anchor" in node && node.anchor) throw new Error("网络配置包含共享锚点，请手动确认配置。");
      } });
    }
    if (last) replaceProperty("networks", "network_mode: none");
    else if (isMap(joined) || isSeq(joined)) {
      const index = members.indexOf(key);
      const span = (i: number) => {
        const pair = isMap(joined) ? joined.items[i] : undefined;
        const first = pair ? pair.key : joined.items[i];
        const end = pair?.value ?? first;
        if (!isNode(first) || !isNode(end)) throw new Error("无法定位要移除的网络。");
        return { start: first.range![0], end: end.range![1], after: end.range![2] };
      };
      let { start: from, end: to, after } = span(index);
      if (joined.flow) {
        if (index + 1 < members.length) to = span(index + 1).start;
        else {
          const prev = span(index - 1).end;
          const comma = text.indexOf(",", prev);
          if (comma < 0 || comma >= from) throw new Error("无法定位网络分隔符。");
          from = comma;
        }
      } else {
        from = text.lastIndexOf("\n", from - 1) + 1;
        to = after;
        if (text[to - 1] !== "\n") to += text.slice(to).match(/^[ \t]*(?:#[^\n]*)?\r?\n/)?.[0].length ?? 0;
      }
      edits.push({ from, to, insert: "" });
    }
  } else if (!disconnect && config.isolated) {
    replaceProperty("network_mode", "networks: [" + quote(key) + "]");
  } else if (!disconnect && !current.includes(key)) {
    const names = (members.length ? [key] : ["default", key]).map(quote);
    if (isMap(joined)) {
      const entries = names.map(n => n + ": {}");
      append(joined, entries, entries.join(", "));
    } else if (isSeq(joined)) {
      append(joined, names.map(n => "- " + n), names.join(", "));
    } else {
      addProperty(item, joined, names.map(n => "- " + n), "[" + names.join(", ") + "]");
    }
  }
  let content = text;
  for (const edit of edits.sort((a, b) => b.from - a.from)) {
    content = content.slice(0, edit.from) + edit.insert + content.slice(edit.to);
  }
  const updated = readCompose(content, service);
  const after = updated.members.length || updated.isolated ? updated.members : ["default"];
  const expected = disconnect ? remaining : [...new Set([...current, key])];
  if (after.length !== expected.length || !expected.every(k => after.includes(k)) ||
      (!disconnect && external && !updated.resources.includes(key))) {
    throw new Error("Compose 网络校验失败，未修改文件。");
  }
  return { content, key, external, last };
}
