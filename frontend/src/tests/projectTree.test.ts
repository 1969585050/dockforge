import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "../api/tauri";
import { useProjectTree } from "../composables/useProjectTree";
import type { StackFileEntry, StackSummary } from "../types/dockforge";

const stack: StackSummary = {
  name: "app", path: "C:/lib/app", kind: "compose", composeFiles: ["compose.yaml"],
  dockerfiles: [], hasEnv: false, hasEnvExample: false, fileCount: 1,
};
function entry(name: string, isDirectory = false): StackFileEntry {
  return { name, isDirectory, isSensitive: false, size: 0 };
}

describe("项目树", () => {
  afterEach(() => vi.restoreAllMocks());

  it("刷新只恢复仍存在且父目录已展开的路径，跳过失效目录和已折叠的项目", async () => {
    const read = vi.spyOn(api, "listStackEntries")
      .mockResolvedValueOnce([entry("docs", true), entry("src", true)])
      .mockResolvedValueOnce([entry("file.md")]);
    const tree = useProjectTree(() => [stack, { ...stack, name: "db" }]);
    await tree.restoreFolders(["app/", "app/docs", "app/removed", "db/sub", "gone/"]);
    expect(read.mock.calls).toEqual([["app", ""], ["app", "docs"]]);
    expect([...tree.folders.keys()]).toEqual(["app/", "app/docs"]);
  });

  it("定位文件时只读取祖先目录，折叠后释放对应的子树", async () => {
    const read = vi.spyOn(api, "listStackEntries")
      .mockResolvedValueOnce([entry(".data", true), entry("docs", true)])
      .mockResolvedValueOnce([entry("配置", true)])
      .mockResolvedValueOnce([entry("app.json")]);
    const tree = useProjectTree(() => [stack]);
    await tree.reveal("app", ".data/配置/app.json");
    expect(read.mock.calls).toEqual([["app", ""], ["app", ".data"], ["app", ".data/配置"]]);
    expect(tree.current.value?.depth).toEqual(3);
    expect(tree.rows.value.map(r => r.key)).toEqual([
      "app/", "app/.data", "app/.data/配置", "app/.data/配置/app.json", "app/docs",
    ]);
    await tree.toggle(tree.rows.value[1]);
    expect([...tree.folders.keys()]).toEqual(["app/"]);
    expect(tree.rows.value.map(r => r.path)).toEqual(["", ".data", "docs"]);
  });

  it("展开空文件夹后刷新可见新文件，项目移除后清空旧目录", async () => {
    const stacks = [stack];
    vi.spyOn(api, "listStackEntries")
      .mockResolvedValueOnce([entry("开发", true)]).mockResolvedValueOnce([])
      .mockResolvedValueOnce([entry("开发", true)]).mockResolvedValueOnce([entry("demo.txt")]);
    const tree = useProjectTree(() => stacks);
    await tree.reveal("app", "开发", true);
    expect(tree.current.value?.expanded).toBe(true);
    await tree.refresh();
    expect(tree.rows.value.at(-1)?.path).toBe("开发/demo.txt");
    stacks.pop();
    await tree.refresh();
    expect(tree.folders.size).toBe(0);
  });

  it("单击选中不读取目录，全部展开含子目录，全部折叠后不再加载", async () => {
    const read = vi.spyOn(api, "listStackEntries").mockImplementation(async (_, path) =>
      !path ? [entry("docs", true)] : path === "docs" ? [entry("sub", true)] : [entry("file.md")]);
    const tree = useProjectTree(() => [stack, { ...stack, name: "db" }]);
    tree.select(tree.rows.value[0]);
    expect(tree.selected.value).toBe("app/");
    expect(read).not.toHaveBeenCalled();
    await tree.expandAll();
    expect(tree.rows.value.filter(r => !r.expanded).map(r => r.key)).toEqual(["app/docs/sub/file.md", "db/docs/sub/file.md"]);
    tree.select(tree.rows.value[1]);
    expect(tree.selected.value).toBe("app/docs");
    expect(tree.folders.size).toBe(6);
    tree.collapseAll();
    await tree.refresh();
    expect(tree.rows.value.map(r => r.key)).toEqual(["app/", "db/"]);
    expect(tree.selected.value).toBe("app/");
    expect(read).toHaveBeenCalledTimes(6);
  });

  it("全部展开期间全部折叠不会被迟到的响应覆盖", async () => {
    const read = vi.spyOn(api, "listStackEntries").mockResolvedValueOnce([entry("docs", true)]).mockResolvedValue([]);
    const tree = useProjectTree(() => [stack]);
    const pending = tree.expandAll();
    tree.collapseAll();
    await pending;
    expect(tree.folders.size).toBe(0);
    expect(read).toHaveBeenCalledTimes(1);
  });

  it("大量目录刷新限制并发，全部折叠会取消排队中的加载", async () => {
    const stacks = Array.from({ length: 23 }, (_, i) => ({ ...stack, name: "site-" + i }));
    const read = vi.spyOn(api, "listStackEntries").mockResolvedValue([]);
    const tree = useProjectTree(() => stacks);
    await tree.expandAll();
    expect(tree.folders.size).toBe(23);
    read.mockClear();
    const pending = tree.refresh();
    tree.collapseAll();
    await pending;
    expect(read.mock.calls.length).toBeLessThan(23);
    expect(tree.folders.size).toBe(0);
  });

  it("展开后立即折叠，迟到的目录内容不会重新打开节点", async () => {
    vi.spyOn(api, "listStackEntries").mockResolvedValue([entry("compose.yaml")]);
    const tree = useProjectTree(() => [stack]);
    const pending = tree.toggle(tree.rows.value[0]);
    await tree.toggle(tree.rows.value[0]);
    await pending;
    expect(tree.rows.value).toHaveLength(1);
    expect(tree.rows.value[0].expanded).toBe(false);
  });

  it("打开其他项目保留之前的目录，手动折叠只影响目标子树", async () => {
    const other = { ...stack, name: "app-dev" };
    const read = vi.spyOn(api, "listStackEntries").mockResolvedValue([entry("compose.yaml")]);
    const tree = useProjectTree(() => [stack, other]);
    const previous = tree.reveal("app", "compose.yaml");
    await tree.reveal("app-dev", "compose.yaml");
    await previous;
    read.mockClear();
    await tree.refresh();
    expect(read.mock.calls).toEqual([["app", ""], ["app-dev", ""]]);
    expect(tree.rows.value.map(r => r.key)).toEqual(["app/", "app/compose.yaml", "app-dev/", "app-dev/compose.yaml"]);
    expect(tree.current.value?.key).toBe("app-dev/compose.yaml");
    await tree.toggle(tree.rows.value[0]);
    expect([...tree.folders.keys()]).toEqual(["app-dev/"]);
  });

  it("同级目录独立展开，定位文件时保留其他分支", async () => {
    vi.spyOn(api, "listStackEntries").mockImplementation(async (_, path) =>
      path === "" ? [entry("部署", true)] : path === "部署"
        ? [entry("dev", true), entry("dev2", true)] : [entry("compose.yaml")]);
    const tree = useProjectTree(() => [stack]);
    await tree.reveal("app", "部署/dev/compose.yaml");
    await tree.toggle(tree.rows.value.find(row => row.path === "部署/dev2")!);
    expect([...tree.folders.keys()]).toEqual(["app/", "app/部署", "app/部署/dev", "app/部署/dev2"]);
    await tree.reveal("app", "部署/dev/compose.yaml");
    expect([...tree.folders.keys()]).toEqual(["app/", "app/部署", "app/部署/dev", "app/部署/dev2"]);
    await tree.toggle(tree.rows.value[1]);
    await tree.refresh();
    expect([...tree.folders.keys()]).toEqual(["app/"]);
  });
});
