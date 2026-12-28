import { describe, expect, it } from "vitest";
import { branchRows, graphRows, logDate, refGroups, refLabels, selectCommits, squashProblem } from "../utils/gitLog";
import { clampGitHeight } from "../utils/layout";
import { integrationMessage } from "../utils/git";

describe("Git log", () => {
  it("分支菜单按远程名称分组，优先显示当前分支，搜索可穿透折叠组", () => {
    const data = { branch: "main", branches: ["dev", "main"], tags: ["v1"],
      remotes: [{name:"origin",url:""}, {name:"team/app",url:""}, {name:"empty",url:""}],
      remoteBranches: ["origin/main", "team/app/feat/a"] };
    const closed = new Set(["remote"]);
    expect(branchRows(data, "", closed).map(r => r.label)).toEqual(["本地","main","dev","远程","标签","v1"]);
    expect(branchRows(data, "FEAT", closed).map(r => r.label)).toEqual(["远程","team/app","feat/a"]);
    expect(branchRows(data, "empty", closed).map(r => r.label)).toEqual(["远程","empty"]);
    expect(branchRows(data, "main", new Set()).map(r => r.label)).toEqual(["本地","main","远程","origin","main"]);
  });
  it("按日志顺序多选，支持反向 Shift 选择和 Ctrl 取消选择", () => {
    const hashes = ["c", "b", "a"];
    expect(selectCommits(hashes, ["a"], "a", "c", "range")).toEqual(hashes);
    expect(selectCommits(hashes, hashes, "a", "b", "toggle")).toEqual(["c", "a"]);
    expect(selectCommits(hashes, ["a"], "a", "b", "toggle")).toEqual(["b", "a"]);
    expect(selectCommits(hashes, ["c"], "c", "a", "single")).toEqual(["a"]);
  });

  it("仅允许压缩连续的非合并提交，包含根提交", () => {
    const c = { hash: "c", parents: ["b"] };
    const b = { hash: "b", parents: ["a"] };
    const a = { hash: "a", parents: [] };
    expect(squashProblem([b, a])).toBe("");
    expect(squashProblem([c, a])).toContain("连续");
    expect(squashProblem([c, { ...b, parents: ["a", "other"] }])).toContain("合并提交");
    expect(squashProblem([a])).toBeTruthy();
  });
  it("distinguishes an up-to-date branch from an integration that moved HEAD", () => {
    expect(integrationMessage("merge", "aaa", "aaa")).toBe("当前分支已是最新");
    expect(integrationMessage("mergeCommit", "aaa", "bbb")).toBe("已完成合并");
    expect(integrationMessage("rebase", "aaa", "bbb")).toBe("已完成变基");
    expect(integrationMessage("fastForward", null, "bbb")).toBe("已拉取当前分支");
  });

  it("splits at a merge and rejoins the shared ancestor without losing either lane", () => {
    const graph = graphRows([
      { hash: "other", parents: ["root"] },
      { hash: "merge", parents: ["a", "b"] },
      { hash: "b", parents: ["base"] },
      { hash: "a", parents: ["base"] },
      { hash: "base", parents: ["root"] },
      { hash: "root", parents: [] },
    ], "merge");
    expect(graph.map(x => x.current)).toEqual([false, true, true, true, true, true]);
    expect(graph[2].x).toBeGreaterThan(graph[3].x);
    expect(graph[1].color).toBe(graph[3].color);
    expect(graph[2].color).not.toBe(graph[3].color);
    expect(graph[5].x).toBe(graph[0].x);
    expect(graph[4].edges.some(e => e.path.includes("C"))).toBe(true);
  });

  it("does not invent lines between unrelated matches in a filtered history", () => {
    const graph = graphRows([{ hash:"one", parents:["hidden"] }, { hash:"two", parents:[] }], "two");
    expect(graph.map(x => x.edges)).toEqual([[], []]);
    expect(graph.map(x => x.current)).toEqual([false, true]);
  });

  it("distinguishes tags and branch names and preserves slashes on nested remotes", () => {
    const groups = refGroups({
      branches: ["feature/a", "v1"], remoteBranches: ["team/dev/fix/a", "origin/main"],
      tags: ["v1"], remotes: [{name:"team",url:""}, {name:"team/dev",url:""}],
    });
    const items = groups.flatMap(g => g.items);
    expect(items.map(i => i.value)).toContain("refs/heads/v1");
    expect(items.map(i => i.value)).toContain("refs/tags/v1");
    expect(items.find(i => i.value.endsWith("fix/a"))?.label).toBe("fix/a");
    expect(refLabels("HEAD -> main, tag: v1, origin/main, origin/HEAD", ["origin/main"]))
      .toEqual([{name:"main",kind:"local"}, {name:"v1", kind:"tag"}, {name:"origin/main",kind:"remote"}]);
  });

  it("formats calendar dates locally and reserves space for the editor", () => {
    const now = new Date(2026, 1, 1, 0, 2);
    expect(logDate("2026-01-31T23:01:00", now)).toBe("昨天 23:01");
    expect(logDate("2026-02-01T00:01:00", now)).toBe("今天 00:01");
    expect(clampGitHeight(900, 840)).toBeLessThanOrEqual(640);
    expect(clampGitHeight(510, 840)).toBe(510);
    expect(clampGitHeight(100, 840)).toBeGreaterThanOrEqual(180);
  });
});
