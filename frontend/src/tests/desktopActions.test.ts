import { describe, expect, expectTypeOf, it, vi } from "vitest";
import type { GitAction } from "../types/dockforge";
import catalog from "../mcp/actions.json";
import { dispatch, handlers, isAction, safePath, validateAction, type Desktop } from "../mcp/registry";

describe("MCP desktop action catalog", () => {
  it("registers every listed action and prompts for writes and sensitive queries", () => {
    expectTypeOf<Exclude<`git.${GitAction["kind"]}`, keyof typeof catalog>>().toEqualTypeOf<never>();
    expect(Object.keys(handlers).sort()).toEqual(Object.keys(catalog).sort());
    const automatic = ["app.state", "app.config", "app.environment", "app.refresh", "layout.get", "ui.search",
      "ui.aiSettings", "ui.mcpSettings", "docker.overview", "git.status", "git.history"];
    for (const [name, entry] of Object.entries(catalog)) {
      expect(entry.title.length).toBeGreaterThan(0);
      expect(entry.confirm, name).toBe(!automatic.includes(name));
      expect(["workspace", "project", "resources", "git", "docker", "uninstall"]).toContain(entry.scope);
    }
  });

  it("rejects unknown names, forged options, invalid types and unsupported enum values", async () => {
    for (const name of ["__proto__", "constructor", "ai_key_status", "mcp_access_token", "eval"]) {
      expect(isAction(name)).toBe(false);
      await expect(dispatch({} as Desktop, name, {})).rejects.toThrow();
    }
    expect(() => validateAction("docker.container", { id:"test", action:"remove", force:"false" })).toThrow();
    expect(() => validateAction("git.reset", { mode:"hard" })).toThrow();
    expect(() => validateAction("ui.panel", { panel:"test" })).toThrow();
    expect(() => validateAction("git.init", { extra: false })).toThrow();
    expect(() => validateAction("git.switch", { branch: "demo", tracking: "origin/demo" })).toThrow();
    expect(() => validateAction("git.conflictFile", {path: "app/.env"})).toThrow();
    expect(() => validateAction("git.resolve", {path: "app.yml", version: "id", choice: "edited"})).toThrow();
    expect(() => validateAction("git.resolve", {path: "app.yml", version: "id", choice: "mine", confirmed: true})).toThrow();
    expect(() => validateAction("git.sequence", {step: "force", token: "id"})).toThrow();
    expect(() => validateAction("git.commit", {
      message: "message", files: [{ path: "config.yml", status: "M", confirmed: true }],
    })).toThrow();
  });

  it("uses the existing Git and workbench handlers after validation", async () => {
    const runGit = vi.fn(async () => true);
    const selectService = vi.fn();
    const ui = { runGit, selectService } as unknown as Desktop;
    await dispatch(ui,"git.switch",{branch:"main"});
    expect(runGit).toHaveBeenCalledWith({kind:"switch",branch:"main",create:false});
    await dispatch(ui,"git.switch",{branch:"demo",create:true,tracking:"origin/demo"});
    expect(runGit).toHaveBeenCalledWith({kind:"switch",branch:"demo",create:true,tracking:"origin/demo"});
    await dispatch(ui,"ui.service",{kind:"container",target:"test",tab:"logs"});
    expect(selectService).toHaveBeenCalledWith({kind:"container",id:"test"},"logs");
  });

  it("keeps sensitive paths off the file and Git interfaces", () => {
    for (const name of ["..\\secret", ".env", "app/.env.production", ".git/config", ".SSH/private", "key.pem", "file:stream"]) {
      expect(() => safePath(name)).toThrow();
    }
    expect(safePath("web/compose.yaml")).toBe("web/compose.yaml");
  });
});
