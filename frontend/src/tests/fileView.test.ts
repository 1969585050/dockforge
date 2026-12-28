import { afterEach, expect, it, vi } from "vitest";
import { pathSegments } from "../utils/projectPath";
import { api } from "../api/tauri";
import { projectFiles } from "../composables/useProjectFiles";
import type { StackSummary } from "../types/dockforge";

it("路径栏按完整相对目录导航，点文件列出同目录内容，目录名允许重复", () => {
  expect(pathSegments("应用", "src\\src\\说明.md")).toEqual([
    { name: "应用", folder: "", file: false },
    { name: "src", folder: "src", file: false },
    { name: "src", folder: "src/src", file: false },
    { name: "说明.md", folder: "src/src", file: true },
  ]);
  expect(pathSegments("项目", "")).toEqual([{ name: "项目", folder: "", file: false }]);
  expect(pathSegments("项目", "compose.yaml").at(-1)?.folder).toBe("");
  expect(pathSegments(null, "")).toEqual([]);
});

const stacks = ["red", "blue"].map(name => ({ name, path: name, composeFiles: ["compose.yaml"] } as StackSummary));
const file = (name: string, isDirectory = false) => ({ name, isDirectory, isSensitive: false, size: 1 });
afterEach(() => { vi.restoreAllMocks(); vi.unstubAllGlobals(); });

it("同轮多个目录只发一次 IPC，批内错误只返回给对应目录", async () => {
  const invoke = vi.fn().mockResolvedValueOnce([{ Ok: [file("a")] }, { Err: "拒绝访问" }]);
  vi.stubGlobal("window", { __TAURI_INTERNALS__: { invoke } });
  const results = await Promise.allSettled([api.listStackEntries("red", ""), api.listStackEntries("blue", "src")]);
  expect(invoke).toHaveBeenCalledTimes(1);
  expect(invoke.mock.calls[0].slice(0, 2)).toEqual(["list_stack_folders", { folders: [["red", ""], ["blue", "src"]] }]);
  expect(results).toEqual([{ status: "fulfilled", value: [file("a")] }, { status: "rejected", reason: "拒绝访问" }]);
});

it("目录分批读取，按项目保留广度优先顺序，取消后不会继续下钻", async () => {
  const read = vi.spyOn(api, "listStackEntries").mockImplementation(async (_, folder) =>
    folder ? [file(folder + ".txt")] : [file("a", true), file("b", true), file("root")]);
  const files = await projectFiles(stacks, () => false);
  expect(files.rows.map(r => r.key)).toEqual([
    "red/root", "red/a/a.txt", "red/b/b.txt", "blue/root", "blue/a/a.txt", "blue/b/b.txt",
  ]);
  read.mockClear();
  const cancelled = await projectFiles(stacks, () => read.mock.calls.length > 0);
  expect(read).toHaveBeenCalledTimes(2);
  expect(cancelled.rows).toEqual([]);
});

it("文件视图不显示目录，区分同名文件，包含嵌套文件，Compose 视图只显示编排文件", async () => {
  vi.spyOn(api, "listStackEntries").mockImplementation(async (name, folder) =>
    folder ? [file("docker-compose.dev.yml"), file("自述.md")] : [
      file("compose.yaml"), ...(name === "blue" ? [file("部署", true)] : []),
    ]);
  const files = await projectFiles(stacks, () => false);
  expect(files.rows.map(r => r.key)).toEqual(["red/compose.yaml","blue/compose.yaml","blue/部署/docker-compose.dev.yml","blue/部署/自述.md"]);
  expect(files.rows.every(r => r.depth === 0 && !r.entry?.isDirectory)).toBe(true);
  expect(files.rows.filter(r => r.compose)).toHaveLength(3);
});

it("某项目无法读取时不影响其余项目，停止扫描后不再访问目录", async () => {
  const read = vi.spyOn(api, "listStackEntries").mockRejectedValueOnce(Error("无权限")).mockResolvedValue([file("compose.yaml")]);
  const files = await projectFiles(stacks, () => false);
  expect(files.rows[0].key).toBe("blue/compose.yaml");
  expect(files.errors[0]).toContain("red");
  await projectFiles(stacks, () => true);
  expect(read).toHaveBeenCalledTimes(2);
});
