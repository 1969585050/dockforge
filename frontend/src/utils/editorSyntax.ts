export type GutterAction =
  | { kind: "compose_all" }
  | { kind: "compose_service"; serviceName: string }
  | { kind: "dockerfile_build" };

function baseName(fileName: string) {
  return fileName.slice(fileName.lastIndexOf("/") + 1).toLowerCase();
}

export function isComposeFile(fileName: string): boolean {
  return /^(?:(?:docker-)?compose(?:[.-].+)?|.+\.compose)\.ya?ml$/.test(baseName(fileName));
}

export function isDockerfile(fileName: string): boolean {
  const lower = baseName(fileName);
  return lower === "dockerfile" || lower.endsWith(".dockerfile");
}

export function isEnvFile(fileName: string): boolean {
  const lower = baseName(fileName);
  return lower === ".env" || lower.startsWith(".env.");
}

// 行号栏与右键菜单共用一次扫描，只记录服务范围，不为每行创建对象。
export function parseRunTargets(fileName: string, content: string) {
  const actions = new Map<number, GutterAction>();
  type ServiceRange = { name: string; from: number; to: number };
  const services: ServiceRange[] = [];
  const targets = {
    actions,
    serviceAtLine(line: number) {
      return services.find(s => s.from <= line && line <= s.to)?.name ?? null;
    },
  };

  const dockerfile = isDockerfile(fileName);
  if (!dockerfile && !isComposeFile(fileName)) return targets;
  const lines = content.split(/\r?\n/);
  if (dockerfile) {
    const first = lines.findIndex(line => /^\s*FROM\s+\S+/i.test(line));
    if (first >= 0) actions.set(first + 1, { kind: "dockerfile_build" });
    return targets;
  }

  let inServices = false;
  let serviceIndent: number | undefined;
  let current: ServiceRange | undefined;
  for (const [index, line] of lines.entries()) {
    const lineNo = index + 1;
    const indent = line.search(/\S/);
    const isContent = indent >= 0 && line[indent] !== "#";
    if (isContent && indent === 0) {
      inServices = /^services\s*:/.test(line);
      serviceIndent = undefined;
      current = undefined;
      if (inServices) actions.set(lineNo, { kind: "compose_all" });
      continue;
    }
    if (!inServices) continue;
    if (isContent) {
      serviceIndent ??= indent;
      const name = indent === serviceIndent && line.match(/^\s*([\w.-]+)\s*:(?:\s|$)/)?.[1];
      if (name) {
        actions.set(lineNo, { kind: "compose_service", serviceName: name });
        current = { name, from: lineNo, to: lineNo };
        services.push(current);
      }
    }
    if (current) current.to = lineNo;
  }
  return targets;
}
