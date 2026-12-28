import { describe, expect, it } from "vitest";
import { commitGroups, commitSelection, fileStatusLookup, fileTree, repositoryName, retainSelection, canRollback } from "../utils/git";

const files = [
  { path: "rustfs/conf/compose.yaml", status: "M", sensitive: false },
  { path: "rustfs/.env", status: "?", sensitive: true },
  { path: "redis/compose.yaml", status: "?", sensitive: false },
  { path: ".gitignore", status: "A", sensitive: false },
];

describe("Git 面板", () => {
  it("新文件跟踪后保持绿色，取消跟踪只提交移除记录", () => {
    const changes = [
      { path: "demo/new.txt", status: "AM", sensitive: false },
      { path: "demo/old.txt", status: "D", untracking: true, sensitive: false },
    ];
    const status = fileStatusLookup({ changes, ignored: [] });
    expect(status("demo/new.txt", true)).toBe("A");
    expect(status("demo/old.txt")).toBe("?");
    expect(commitGroups(changes)[0].paths).toEqual(["demo/new.txt", "demo/old.txt"]);
  });

  it("按相对路径着色，忽略整目录，编辑时保留未跟踪和忽略状态", () => {
    const status = fileStatusLookup({ changes: files, ignored: ["rustfs/cache/", "redis/.env"] });
    expect(status("rustfs/conf/compose.yaml")).toBe("M");
    expect(status("redis/compose.yaml", true)).toBe("?");
    expect(status("redis/.env", true)).toBe("!");
    expect(status("rustfs/cache")).toBe("!");
    expect(status("rustfs/cache/目录/a.json")).toBe("!");
    expect(status("rustfs/cache-bak/a.json")).toBeUndefined();
    expect(status("redis/cache/a.json", true)).toBe("M");
    expect(status("redis/cache/a.json")).toBeUndefined();
    expect(fileStatusLookup(null)("redis/compose.yaml")).toBeUndefined();
  });

  it("按目录聚合文件数量，保留同名文件的完整路径", () => {
    const rows = fileTree(files, "docker-apps");
    expect(rows.filter(r => !r.file).map(r => [r.path, r.count])).toEqual([
      ["", 4], ["rustfs/", 2], ["rustfs/conf/", 1], ["redis/", 1],
    ]);
    expect(rows.filter(r => r.file).map(r => r.path)).toEqual(files.map(f => f.path));
    expect(fileTree([], "empty")).toEqual([]);
  });

  it("未跟踪组允许主动勾选，默认提交的更改组不含未跟踪文件", () => {
    const groups = commitGroups(files);
    expect(groups.map(g => g.paths)).toEqual([["rustfs/conf/compose.yaml", ".gitignore"], ["redis/compose.yaml"]]);
    expect(groups[1].files).toHaveLength(2);
    expect(commitGroups([])).toEqual([]);
  });

  it("只将明确勾选的新文件交给 Git，跳过敏感文件、嵌套仓库和冲突", () => {
    const changes = [...files, { path: "nested/", status: "?", sensitive: false }, { path:"merge", status:"U", sensitive:false }];
    const selected = commitSelection(changes, new Set(changes.map(f => f.path)));
    expect(selected.files).toEqual([files[0], files[2], files[3]]);
    expect(selected.untracked).toEqual(["redis/compose.yaml"]);
    expect(selected.counts).toEqual({ added: 2, modified: 1, deleted: 0 });
    expect(commitSelection(changes, new Set([files[0].path])).untracked).toEqual([]);
    expect(changes.filter(canRollback).map(f=> f.path)).toEqual([files[0].path, ".gitignore"]);
  });

  it("主动添加已勾选的红色文件后，保留本次提交的勾选", () => {
    const file = files[2];
    expect(retainSelection([file.path], [file], [{ ...file, status: "A" }])).toEqual([file.path]);
  });

  it("取消忽略的敏感文件必须先单独添加，已添加的敏感文件也不跟随全选", () => {
    const red = files[1];
    const added = { ...red, status: "A" };
    const changes = [files[0], added];
    expect(commitSelection([red], new Set([red.path])).files).toEqual([]);
    expect(commitGroups(changes)[0].paths).toEqual([files[0].path]);
    expect(commitSelection(changes, new Set([added.path])).files).toEqual([added]);
    expect(canRollback(added)).toBe(true);
    expect(canRollback({ ...added, status: "M" })).toBe(false);
  });

  it("取消跟踪后如果又被忽略，项目树显示橙色而提交面板保留删除记录", () => {
    const file = { ...files[1], status: "D", untracking: true };
    expect(fileStatusLookup({ changes: [file], ignored: [file.path] })(file.path)).toBe("!");
    expect(commitSelection([file], new Set([file.path])).counts.deleted).toBe(1);
    expect(canRollback(file)).toBe(true);
  });

  it("刷新时不把之前的勾选带到取消跟踪或未跟踪文件", () => {
    const selected = [files[0].path, files[3].path];
    const removal = { ...files[0], status: "D", untracking: true };
    expect(retainSelection(selected, files, [removal, files[3]])).toEqual([files[3].path]);
    expect(retainSelection(selected, [removal], [removal])).toEqual([removal.path]);
    expect(retainSelection(selected, files, [{ ...files[3], status: "?" }])).toEqual([]);
    expect(retainSelection(selected, files, [{ ...files[0], status: "MD" }])).toEqual([]);
  });

  it("提取 HTTPS、SSH 和本地仓库名称", () => {
    for (const url of ["https://example.com/me/docker-apps.git", "git@example.com:me/docker-apps", "C:\\repos\\docker-apps\\"]) {
      expect(repositoryName(url)).toBe("docker-apps");
    }
  });
});
