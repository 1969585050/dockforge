import { describe, expect, it, vi } from "vitest";
import { useAppUpdate } from "../composables/useAppUpdate";

function setup() {
  const offer = { version: "1.1.0", notes: "新版说明" };
  const backend = {
    check: vi.fn(async () => ({ current: "1.0.0", update: offer })),
    download: vi.fn(async (_: string, report: (n: number) => void) => report(64)),
    install: vi.fn(async (_: string) => {}),
  };
  const idle = vi.fn(() => {});
  const save = vi.fn(async () => {});
  return { backend, idle, save, updater: useAppUpdate(backend, idle, save) };
}

describe("应用更新", () => {
  it("启动检查与手动检查共用同一请求，关闭提示不安装", async () => {
    const { backend, updater } = setup();
    const pending = updater.check(true);
    expect(updater.visible.value).toBe(false);
    await updater.check();
    await pending;
    expect(backend.check).toHaveBeenCalledTimes(1);
    expect(updater.visible.value).toBe(true);
    expect(updater.offer.value?.notes).toBe("新版说明");
    updater.close();
    expect(backend.download).not.toHaveBeenCalled();
    expect(backend.install).not.toHaveBeenCalled();
  });

  it("后台离线静默，手动检查可以重试", async () => {
    const { backend, updater } = setup();
    backend.check.mockRejectedValueOnce("离线").mockRejectedValueOnce("离线");
    await updater.check(true);
    expect(updater.visible.value).toBe(false);
    await updater.check();
    expect(updater.error.value).toContain("离线");
    expect(updater.visible.value).toBe(true);
    await updater.check();
    expect(updater.error.value).toBe("");
    expect(updater.phase.value).toBe("available");
  });

  it("签名失败、下载前后有未保存编辑均不触发安装", async () => {
    const { backend, idle, updater } = setup();
    await updater.check();
    idle.mockImplementationOnce(() => { throw Error("请先保存"); });
    await updater.install();
    expect(backend.download).not.toHaveBeenCalled();
    backend.download.mockRejectedValueOnce("签名无效");
    await updater.install();
    expect(updater.error.value).toContain("签名无效");
    idle.mockImplementationOnce(() => {}).mockImplementationOnce(() => { throw Error("仍有任务"); });
    await updater.install();
    expect(backend.install).not.toHaveBeenCalled();
    expect(updater.error.value).toContain("仍有任务");
  });

  it("确认后仅下载一次，保存布局后安装同一版本", async () => {
    const { backend, updater, save } = setup();
    await updater.check();
    await Promise.all([updater.install(), updater.install()]);
    expect(backend.download).toHaveBeenCalledTimes(1);
    expect(save).toHaveBeenCalledBefore(backend.install);
    expect(backend.install).toHaveBeenCalledWith("1.1.0");
  });
});
