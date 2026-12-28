import { describe, expect, it } from "vitest";
import { buildContextMenuItems, clampMenuPosition, entryParent } from "../utils/contextMenu";

describe("contextMenu utilities", () => {
  it("按当前文件状态提供提交、跟踪和回滚操作", () => {
    const target = { kind: "git_change", path: "demo/11.md" } as const;
    const file = { path: target.path, status: "?", sensitive: false };
    const added = { ...file, status: "A" };
    const red = buildContextMenuItems(target, "track", file);
    expect(red.map(item => item.id)).toEqual(["git:commit", "git:diff", "git:track", "git:ignore", "stack_root:history"]);
    expect(red.find(item => item.id === "git:track")?.shortcut).toBe("Ctrl+Alt+A");
    expect(buildContextMenuItems(target, "untrack", added).map(item => item.id))
      .toEqual(["git:commit", "git:diff", "git:rollback", "git:untrack", "stack_root:history"]);
    expect(buildContextMenuItems(target, undefined, { ...file, sensitive: true }).map(item => item.id))
      .toEqual(["stack_root:history"]);
  });

  it("区分已忽略、未跟踪和已跟踪文件，目录不提供强制添加", () => {
    const items = (path: string) => buildContextMenuItems({ kind: "git_change", path }, "ignored").map(i => i.id);
    expect(items("demo/.env")).toEqual(["git:unignore", "git:forceAdd", "stack_root:history"]);
    expect(items("demo/cache/")).toEqual(["git:unignore", "stack_root:history"]);
    expect(items("demo/.gitignore")).not.toContain("git:unignore");
  });

  it("builds compose stack menu with env example when .env exists", () => {
    const items = buildContextMenuItems({
      kind: "stack",
      stack: {
        name: "rustfs",
        path: "C:\\lib\\rustfs",
        kind: "compose",
        composeFiles: ["compose.yaml"],
        dockerfiles: [],
        hasEnv: true,
        hasEnvExample: true,
        fileCount: 3,
      },
    });
    const ids = items.map((i) => i.id);
    expect(ids).toContain("stack:up");
    expect(ids).toContain("stack:uninstall");
    expect(ids).toContain("stack:gen_env_example");
    expect(ids).toContain("stack:delete");
  });

  it("omits compose actions for dockerfile-only stack", () => {
    const items = buildContextMenuItems({
      kind: "stack",
      stack: {
        name: "app-img",
        path: "C:\\lib\\app-img",
        kind: "dockerfile",
        composeFiles: [],
        dockerfiles: ["Dockerfile"],
        hasEnv: false,
        hasEnvExample: false,
        fileCount: 1,
      },
    });
    const ids = items.map((i) => i.id);
    expect(ids).not.toContain("stack:up");
    expect(ids).not.toContain("stack:gen_env_example");
    expect(ids).toContain("stack:open_folder");
    expect(ids).toContain("stack:delete");
  });

  it("toggles start/stop disabled state by container state", () => {
    const runningItems = buildContextMenuItems({
      kind: "container",
      container: {
        id: "abc",
        shortId: "abc",
        name: "rustfs-server",
        image: "rustfs/rustfs:latest",
        state: "running",
        status: "Up 1h",
        ports: [],
        created: 0,
      },
    });
    expect(runningItems.find((i) => i.id === "container:start")?.disabled).toBe(true);
    expect(runningItems.find((i) => i.id === "container:stop")?.disabled).toBe(false);
    expect(runningItems.map(i => i.id)).toEqual(expect.arrayContaining([
      "container:logs", "container:dashboard", "container:inspect",
    ]));

    const exitedItems = buildContextMenuItems({
      kind: "container",
      container: {
        id: "def",
        shortId: "def",
        name: "old-box",
        image: "alpine",
        state: "exited",
        status: "Exited (0)",
        ports: [],
        created: 0,
      },
    });
    expect(exitedItems.find((i) => i.id === "container:start")?.disabled).toBe(false);
    expect(exitedItems.find((i) => i.id === "container:stop")?.disabled).toBe(true);
  });

  it("builds image, volume, and network menus", () => {
    expect(
      buildContextMenuItems({
        kind: "image",
        image: { id: "img1", shortId: "img1", repoTags: ["alpine:latest"], size: 1, created: 0, containers: 0 },
      }).map((i) => i.id),
    ).toContain("image:remove");

    expect(
      buildContextMenuItems({
        kind: "volume",
        volume: { name: "vol1", driver: "local", mountpoint: "/var" },
      }).map((i) => i.id),
    ).toContain("volume:remove");

    expect(
      buildContextMenuItems({
        kind: "network",
        network: { id: "net1", shortId: "net1", name: "bridge", driver: "bridge", scope: "local", internal: false },
      }).map((i) => i.id),
    ).toContain("network:remove");
  });

  it("builds stack_root, stack_file, and stack_files_bar menus", () => {
    const rootIds = buildContextMenuItems({ kind: "stack_root" }).map((i) => i.id);
    expect(rootIds).toContain("stack_root:new_compose");
    expect(rootIds).toContain("stack_root:new_dockerfile");
    expect(rootIds).toContain("stack_root:upload_files");
    expect(rootIds).toContain("stack_root:import");
    expect(rootIds).toContain("stack_root:commit");
    expect(rootIds).toContain("stack_root:history");
    expect(rootIds).toContain("stack_root:open_library");

    const envFileIds = buildContextMenuItems({
      kind: "stack_file",
      stackName: "rustfs",
      stackPath: "C:\\lib\\rustfs",
      fileName: ".env",
      dirty: true,
    }).map((i) => i.id);
    expect(envFileIds).toContain("stack_file:gen_env_example");
    expect(envFileIds).toContain("stack_file:delete");

    const normalFileIds = buildContextMenuItems({
      kind: "stack_file",
      stackName: "rustfs",
      stackPath: "C:\\lib\\rustfs",
      fileName: "compose.yaml",
      dirty: false,
    }).map((i) => i.id);
    expect(normalFileIds).not.toContain("stack_file:gen_env_example");
    expect(normalFileIds).toContain("stack_file:copy_path");

    const bar = buildContextMenuItems({ kind: "stack_files_bar", stackName: "rustfs" });
    const barIds = bar.map((i) => i.id);
    expect(bar.find(i => i.id === "entry:new")?.children?.map(i => i.id))
      .toEqual(["entry:new_file", "entry:new_folder"]);
    expect(barIds).toContain("stack_files_bar:refresh");
  });

  it("在文件 Git 菜单中按跟踪状态提供对应操作", () => {
    const target = { kind: "stack_file" as const, stackName: "demo", stackPath: "C:/demo", fileName: "a.yml", dirty: false };
    const ids = (action: "track" | "untrack") => buildContextMenuItems(target, action)
      .find(item => item.id === "project:git")?.children?.map(item => item.id);
    expect(ids("track")).toContain("git:track");
    expect(ids("track")).not.toContain("git:untrack");
    expect(ids("untrack")).toContain("git:untrack");
  });

  it("在文件所在目录创建条目，保护正在编辑的文件", () => {
    const file = {
      kind: "stack_file", stackName: "rustfs", stackPath: "C:/lib/rustfs",
      fileName: ".data/开发/test.json", dirty: true,
    } as const;
    const parent = entryParent(file);
    expect(parent).toEqual({ stackName: "rustfs", folder: ".data/开发" });
    expect(buildContextMenuItems({ kind: "stack_root", parent })[0].id).toBe("entry:new");
    const menu = buildContextMenuItems(file);
    expect(menu.find(i => i.id === "stack_file:delete")?.disabled).toBe(true);
    expect(menu.find(i => i.id === "stack_file:save")?.disabled).toBe(false);
  });

  it("builds editor context menu for compose service and dockerfile", () => {
    const svcItems = buildContextMenuItems({
      kind: "editor",
      stackName: "rustfs",
      fileName: "compose.yaml",
      isCompose: true,
      isDockerfile: false,
      serviceName: "rustfs",
      hasSelection: false,
      isDirty: true,
    });
    const svcIds = svcItems.map((i) => i.id);
    expect(svcIds).toContain("editor:start_service");
    expect(svcIds).toContain("editor:up_all");
    expect(svcIds).toContain("editor:uninstall");
    expect(svcIds).toContain("editor:undo");
    expect(svcIds).toContain("editor:redo");
    expect(svcIds).toContain("editor:select_all");
    expect(svcIds).toContain("editor:find");
    expect(svcItems.find((i) => i.id === "editor:save")?.disabled).toBe(false);
    expect(svcItems.find((i) => i.id === "editor:copy")?.disabled).toBe(true);
    expect(svcItems.find((i) => i.id === "editor:cut")?.disabled).toBe(true);

    const dfItems = buildContextMenuItems({
      kind: "editor",
      stackName: "demo",
      fileName: "Dockerfile",
      isCompose: false,
      isDockerfile: true,
      serviceName: null,
      hasSelection: true,
      isDirty: false,
    });
    const dfIds = dfItems.map((i) => i.id);
    expect(dfIds).toContain("editor:build_dockerfile");
    expect(dfIds).not.toContain("editor:up_all");
    expect(dfItems.find((i) => i.id === "editor:cut")?.disabled).toBe(false);
  });

  it("includes open_url and copy_urls only for running containers with mapped TCP ports", () => {
    const runningIds = buildContextMenuItems({
      kind: "container",
      container: {
        id: "r1",
        shortId: "r1",
        name: "rustfs-server",
        image: "rustfs/rustfs:latest",
        state: "running",
        status: "Up 1h",
        ports: [{ ip: "127.0.0.1", publicPort: 19001, privatePort: 9001, protocol: "tcp" }],
        created: 0,
      },
    }).map((i) => i.id);
    expect(runningIds).toContain("container:open_url:http://127.0.0.1:19001");
    expect(runningIds).toContain("container:copy_urls");

    const stoppedIds = buildContextMenuItems({
      kind: "container",
      container: {
        id: "s1",
        shortId: "s1",
        name: "rustfs-server",
        image: "rustfs/rustfs:latest",
        state: "exited",
        status: "Exited (0)",
        ports: [{ ip: "127.0.0.1", publicPort: 19001, privatePort: 9001, protocol: "tcp" }],
        created: 0,
      },
    }).map((i) => i.id);
    expect(stoppedIds.some((id) => id.startsWith("container:open_url:"))).toBe(false);
    expect(stoppedIds).not.toContain("container:copy_urls");
  });

  it("clamps menu position inside viewport bounds", () => {
    expect(clampMenuPosition(980, 760, 180, 220, 1000, 800)).toEqual({
      left: 812,
      top: 572,
    });
    expect(clampMenuPosition(-10, 2, 180, 220, 1000, 800)).toEqual({
      left: 8,
      top: 8,
    });
  });
});
