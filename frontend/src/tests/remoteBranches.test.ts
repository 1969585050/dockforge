import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "../api/tauri";
import { useBranchRefresh } from "../composables/useBranchRefresh";

describe("远程分支刷新", () => {
  afterEach(() => vi.restoreAllMocks());

  it("同时打开分支菜单和日志只提取一次，部分失败仍刷新成功的仓库", async () => {
    const action = vi.spyOn(api, "gitAction").mockResolvedValueOnce(undefined)
      .mockRejectedValueOnce(new Error("private error"));
    const read = vi.fn(async () => {});
    const refresh = useBranchRefresh(() => ["origin", "offline"], read);
    const first = refresh.refresh();
    expect(refresh.pending).toBe(true);
    await Promise.all([first, refresh.refresh()]);
    expect(action.mock.calls).toEqual([
      [{ kind: "fetch", remote: "origin", background: true }],
      [{ kind: "fetch", remote: "offline", background: true }],
    ]);
    expect(read).toHaveBeenCalledTimes(2);
    expect(refresh.pending).toBe(false);
    expect(refresh.warning).toContain("offline");
    expect(refresh.warning).not.toContain("private error");
    action.mockResolvedValue(undefined);
    await refresh.refresh();
    expect(refresh.warning).toBe("");
  });

  it("未关联远程时只刷新本地分支，离线时不清空本地结果", async () => {
    const names: string[] = [];
    const read = vi.fn(async () => {});
    const action = vi.spyOn(api, "gitAction").mockRejectedValue(new Error("offline"));
    const refresh = useBranchRefresh(() => names, read);
    await refresh.refresh();
    expect(action).not.toHaveBeenCalled();
    expect(read).toHaveBeenCalledTimes(1);
    names.push("origin");
    await refresh.refresh();
    expect(read).toHaveBeenCalledTimes(2);
    expect(refresh.warning).toContain("origin");
  });
});
