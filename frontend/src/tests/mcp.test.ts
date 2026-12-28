import { describe, expect, it } from "vitest";
import { clientConfig, loadMcpPreferences, mcpUrl, saveMcpPreferences } from "../utils/mcp";

function settingsStorage() {
  const items = new Map<string, string>();
  return {
    getItem: (key: string) => items.get(key) ?? null,
    setItem: (key: string, value: string) => items.set(key, value),
  };
}

describe("DockForge MCP startup settings", () => {
  it.each(Array.from({ length: 32 }, (_, bits) => bits))("restores each permission combination %i", (bits) => {
    const storage = settingsStorage();
    const prefs = {
      port: 18008, autoStart: true, allowProjects: !!(bits & 1), allowControl: !!(bits & 2),
      allowResources: !!(bits & 4), allowGit: !!(bits & 8), allowDesktop: !!(bits & 16),
    };
    saveMcpPreferences(storage, prefs);
    expect(loadMcpPreferences(storage)).toEqual(prefs);
  });

  it("keeps the legacy port and startup choice without granting new permissions", () => {
    const storage = settingsStorage();
    storage.setItem("dockforge.mcp.port", "18200");
    storage.setItem("dockforge.mcp.autoReadOnly", "true");
    const legacy = loadMcpPreferences(storage);
    expect(legacy).toEqual({ port: 18200, autoStart: true, allowProjects: false, allowControl: false, allowResources: false, allowGit: false, allowDesktop: false });
    saveMcpPreferences(storage, { ...legacy, autoStart: false });
    expect(loadMcpPreferences(storage).autoStart).toBe(false);
  });

  it("remembers revoked permissions and only stores settings", () => {
    const storage = settingsStorage();
    const prefs = { port: 18008, autoStart: true, allowProjects: true, allowControl: true, allowResources: true, allowGit: true, allowDesktop: true };
    const old = { port: 18008, autoStart: true, allowProjects: true, allowControl: true };
    storage.setItem("dockforge.mcp.preferences", JSON.stringify(old));
    expect(loadMcpPreferences(storage)).toEqual({ ...old, allowResources: false, allowGit: false, allowDesktop: false });
    saveMcpPreferences(storage, prefs);
    const revoked = { ...prefs, allowControl: false, allowProjects: false, allowResources: false, allowGit: false, allowDesktop: false };
    const withToken = { ...revoked, token: "do-not-save" };
    saveMcpPreferences(storage, withToken);
    expect(loadMcpPreferences(storage)).toEqual(revoked);
    expect(storage.getItem("dockforge.mcp.preferences")).not.toContain("do-not-save");
  });

  it.each(["{", '{"port":17836,"allowControl":"false","allowProjects":true,"autoStart":true}',
    '{"port":80,"allowControl":true,"allowProjects":true,"autoStart":true}'])(
    "never starts with invalid settings %s", (raw) => {
      const storage = settingsStorage();
      storage.setItem("dockforge.mcp.preferences", raw);
      expect(loadMcpPreferences(storage)).toEqual({
        port: 17836, autoStart: false, allowControl: false, allowProjects: false, allowResources: false, allowGit: false, allowDesktop: false,
      });
    },
  );
});

describe("DockForge MCP client configuration", () => {
  it("configures a local authenticated HTTP server in Codex", () => {
    const config = clientConfig("Codex", 18200, "read-test");
    expect(config).toContain("[mcp_servers.dockforge]");
    expect(config).toContain('url = "http://127.0.0.1:18200/mcp"');
    expect(config).toContain('Authorization = "Bearer read-test"');
    expect(config).toContain('default_tools_approval_mode = "writes"');
  });

  it("generates WorkBuddy JSON with the same endpoint and no secret in the URL", () => {
    const config = JSON.parse(clientConfig("WorkBuddy", 17836, "work-test"));
    const server = config.mcpServers.dockforge;
    expect(server.type).toBe("streamableHttp");
    expect(server.url).toBe(mcpUrl(17836));
    expect(server.url).not.toContain("work-test");
    expect(server.headers.Authorization).toBe("Bearer work-test");
  });
});
