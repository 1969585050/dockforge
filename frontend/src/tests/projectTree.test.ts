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

  it("展开后立即折叠，迟到的目录内容不会重新打开节点", async () => {
    vi.spyOn(api, "listStackEntries").mockResolvedValue([entry("compose.yaml")]);
    const tree = useProjectTree(() => [stack]);
    const pending = tree.toggle(tree.rows.value[0]);
    await tree.toggle(tree.rows.value[0]);
    await pending;
    expect(tree.rows.value).toHaveLength(1);
    expect(tree.rows.value[0].expanded).toBe(false);
  });

  it("切换项目只保留新路径，旧目录迟到的响应和刷新不会重新展开", async () => {
    const other = { ...stack, name: "app-dev" };
    const read = vi.spyOn(api, "listStackEntries").mockResolvedValue([entry("compose.yaml")]);
    const tree = useProjectTree(() => [stack, other]);
    const previous = tree.reveal("app", "dev/compose.yaml");
    await tree.reveal("app-dev", "compose.yaml");
    await previous;
    read.mockClear();
    await tree.refresh();
    expect(read.mock.calls).toEqual([["app-dev", ""]]);
    expect(tree.rows.value.map(r => r.key)).toEqual(["app/", "app-dev/", "app-dev/compose.yaml"]);
    expect(tree.current.value?.key).toBe("app-dev/compose.yaml");
    await tree.toggle(tree.rows.value[0]);
    expect([...tree.folders.keys()]).toEqual(["app/"]);
  });

  it("切换同级目录会收起上一分支，保留共同父节点并允许手动折叠", async () => {
    vi.spyOn(api, "listStackEntries").mockImplementation(async (_, path) =>
      path === "" ? [entry("部署", true)] : path === "部署"
        ? [entry("dev", true), entry("dev2", true)] : [entry("compose.yaml")]);
    const tree = useProjectTree(() => [stack]);
    await tree.reveal("app", "部署/dev/compose.yaml");
    await tree.toggle(tree.rows.value.find(row => row.path === "部署/dev2")!);
    expect([...tree.folders.keys()]).toEqual(["app/", "app/部署", "app/部署/dev2"]);
    await tree.reveal("app", "部署/dev/compose.yaml");
    expect([...tree.folders.keys()]).toEqual(["app/", "app/部署", "app/部署/dev"]);
    await tree.toggle(tree.rows.value[1]);
    await tree.refresh();
    expect([...tree.folders.keys()]).toEqual(["app/"]);
  });
});
