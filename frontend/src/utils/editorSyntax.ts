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

export function extractGutterActions(
  fileName: string,
  content: string,
): Map<number, GutterAction> {
  const actions = new Map<number, GutterAction>();
  const lines = content.split(/\r?\n/);

  if (isDockerfile(fileName)) {
    for (let i = 0; i < lines.length; i += 1) {
      if (/^\s*FROM\s+\S+/i.test(lines[i])) {
        actions.set(i + 1, { kind: "dockerfile_build" });
        break;
      }
    }
    return actions;
  }

  if (!isComposeFile(fileName)) {
    return actions;
  }

  let inServices = false;
  let serviceIndent: number | null = null;

  for (let i = 0; i < lines.length; i += 1) {
    const raw = lines[i];
    const trimmed = raw.trim();
    if (!trimmed || trimmed.startsWith("#")) continue;

    const indent = raw.search(/\S/);
    if (indent === 0) {
      if (/^services\s*:/.test(raw)) {
        inServices = true;
        serviceIndent = null;
        actions.set(i + 1, { kind: "compose_all" });
      } else {
        inServices = false;
        serviceIndent = null;
      }
      continue;
    }

    if (inServices && indent > 0) {
      if (serviceIndent === null) {
        serviceIndent = indent;
      }
      if (indent === serviceIndent) {
        const match = raw.match(/^\s*([a-zA-Z0-9._-]+)\s*:(?:\s|$)/);
        if (match) {
          actions.set(i + 1, { kind: "compose_service", serviceName: match[1] });
        }
      }
    }
  }

  return actions;
}

export function findServiceAtLine(
  fileName: string,
  content: string,
  targetLineNo: number,
): string | null {
  if (!isComposeFile(fileName) || targetLineNo < 1) {
    return null;
  }

  const lines = content.split(/\r?\n/);
  let inServices = false;
  let serviceIndent: number | null = null;
  let currentService: string | null = null;

  for (let i = 0; i < lines.length; i += 1) {
    const lineNo = i + 1;
    const raw = lines[i];
    const trimmed = raw.trim();

    if (trimmed && !trimmed.startsWith("#")) {
      const indent = raw.search(/\S/);
      if (indent === 0) {
        if (/^services\s*:/.test(raw)) {
          inServices = true;
          serviceIndent = null;
          currentService = null;
        } else {
          inServices = false;
          serviceIndent = null;
          currentService = null;
        }
      } else if (inServices && indent > 0) {
        if (serviceIndent === null) {
          serviceIndent = indent;
        }
        if (indent === serviceIndent) {
          const match = raw.match(/^\s*([a-zA-Z0-9._-]+)\s*:(?:\s|$)/);
          if (match) {
            currentService = match[1];
          }
        }
      }
    }

    if (lineNo === targetLineNo) {
      return currentService;
    }
  }

  return null;
}

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function highlightVars(escaped: string): string {
  return escaped.replace(/\$\{[^}]+\}/g, (m) => `<span class="tok-var">${m}</span>`);
}

function highlightYamlLine(line: string): string {
  const escaped = escapeHtml(line);
  if (/^\s*#/.test(line)) {
    return `<span class="tok-comment">${escaped}</span>`;
  }

  const kv = escaped.match(/^(\s*-?\s*)([a-zA-Z0-9_.-]+)(:)(\s*)(.*)$/);
  if (kv) {
    const [, prefix, key, colon, space, rest] = kv;
    let valHtml = highlightVars(rest);
    if (/^(&quot;.*&quot;|'.*')$/.test(rest.trim())) {
      valHtml = `<span class="tok-str">${highlightVars(rest)}</span>`;
    } else if (/^(true|false|null|yes|no)$/i.test(rest.trim())) {
      valHtml = `<span class="tok-kw">${rest}</span>`;
    } else if (/^\d+(\.\d+)?$/.test(rest.trim())) {
      valHtml = `<span class="tok-num">${rest}</span>`;
    }
    return `${prefix}<span class="tok-key">${key}</span>${colon}${space}${valHtml}`;
  }

  const listItem = escaped.match(/^(\s*-\s+)(.*)$/);
  if (listItem) {
    const [, dash, rest] = listItem;
    const styled = /^&quot;.*&quot;$/.test(rest.trim())
      ? `<span class="tok-str">${highlightVars(rest)}</span>`
      : highlightVars(rest);
    return `<span class="tok-dim">${dash}</span>${styled}`;
  }

  return highlightVars(escaped);
}

function highlightDockerfileLine(line: string): string {
  const escaped = escapeHtml(line);
  if (/^\s*#/.test(line)) {
    return `<span class="tok-comment">${escaped}</span>`;
  }
  const instr = escaped.match(/^(\s*)(FROM|RUN|CMD|ENTRYPOINT|WORKDIR|COPY|ADD|ENV|ARG|EXPOSE|VOLUME|USER|LABEL|HEALTHCHECK|STOPSIGNAL|SHELL|ONBUILD|AS)(\b.*)$/i);
  if (instr) {
    const [, space, kw, rest] = instr;
    return `${space}<span class="tok-kw">${kw}</span>${highlightVars(rest)}`;
  }
  return highlightVars(escaped);
}

function highlightEnvLine(line: string): string {
  const escaped = escapeHtml(line);
  if (/^\s*#/.test(line)) {
    return `<span class="tok-comment">${escaped}</span>`;
  }
  const eq = escaped.indexOf("=");
  if (eq > 0) {
    const key = escaped.slice(0, eq);
    const val = escaped.slice(eq + 1);
    return `<span class="tok-key">${key}</span>=<span class="tok-str">${val}</span>`;
  }
  return escaped;
}

export function highlightCodeToHtml(fileName: string, content: string): string {
  const lines = content.split("\n");
  const lower = fileName.toLowerCase();
  const isYaml = lower.endsWith(".yaml") || lower.endsWith(".yml");
  const isDf = isDockerfile(fileName);
  const isEnv = isEnvFile(fileName);

  const rendered = lines.map((raw) => {
    const line = raw.endsWith("\r") ? raw.slice(0, -1) : raw;
    if (isYaml) return highlightYamlLine(line);
    if (isDf) return highlightDockerfileLine(line);
    if (isEnv) return highlightEnvLine(line);
    return escapeHtml(line);
  });

  // 保证尾部空行高度与 textarea 一致
  return `${rendered.join("\n")}\n`;
}
