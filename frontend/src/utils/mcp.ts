export type McpClient = "Codex" | "WorkBuddy";
export interface McpStatus {
  port: number;
  allowControl: boolean;
  allowProjects: boolean;
  allowResources: boolean;
  allowGit: boolean;
  allowDesktop: boolean;
}

export interface McpPreferences extends McpStatus {
  autoStart: boolean;
}

const preferencesKey = "dockforge.mcp.preferences";
export const approvalKey = "dockforge.ai.approval.v1";

export function clearSavedApproval() {
  try { sessionStorage.removeItem(approvalKey); } catch { /* 存储受限时不保留审批模式 */ }
}

export const validMcpPort = (port: number) => Number.isInteger(port) && port >= 1024 && port <= 65535;

export function loadMcpPreferences(storage: Pick<Storage, "getItem">): McpPreferences {
  const defaults = { port: 17836, allowControl: false, allowProjects: false, allowResources: false, allowGit: false, allowDesktop: false, autoStart: false };
  try {
    const raw = storage.getItem(preferencesKey);
    if (raw === null) {
      // Earlier versions only saved the port and a read-only startup flag.
      const port = Number(storage.getItem("dockforge.mcp.port"));
      return {
        ...defaults,
        port: validMcpPort(port) ? port : defaults.port,
        autoStart: storage.getItem("dockforge.mcp.autoReadOnly") === "true",
      };
    }
    const { port, allowControl, allowProjects, allowResources = false, allowGit = false, allowDesktop = false, autoStart } = JSON.parse(raw);
    if (validMcpPort(port) && typeof allowControl === "boolean" &&
        typeof allowGit === "boolean" && typeof allowDesktop === "boolean" &&
        typeof allowProjects === "boolean" && typeof allowResources === "boolean" && typeof autoStart === "boolean") {
      return { port, allowControl, allowProjects, allowResources, allowGit, allowDesktop, autoStart };
    }
  } catch {
    // Never infer management permissions from unreadable settings.
  }
  return defaults;
}

export function saveMcpPreferences(storage: Pick<Storage, "setItem">, prefs: McpPreferences) {
  const { port, allowControl, allowProjects, allowResources, allowGit, allowDesktop, autoStart } = prefs;
  storage.setItem(preferencesKey, JSON.stringify({ port, allowControl, allowProjects, allowResources, allowGit, allowDesktop, autoStart }));
}

export const mcpUrl = (port: number) => `http://127.0.0.1:${port}/mcp`;

export function clientConfig(client: McpClient, port: number, token: string): string {
  const url = mcpUrl(port);
  const headers = { Authorization: `Bearer ${token}` };
  if (client === "Codex") {
    return [
      "[mcp_servers.dockforge]",
      `url = "${url}"`,
      `http_headers = { Authorization = "${headers.Authorization}" }`,
      "tool_timeout_sec = 260",
      'default_tools_approval_mode = "writes"',
    ].join("\n");
  }
  return JSON.stringify({
    mcpServers: {
      dockforge: { type: "streamableHttp", url, headers, timeout: 260000 },
    },
  }, null, 2);
}
