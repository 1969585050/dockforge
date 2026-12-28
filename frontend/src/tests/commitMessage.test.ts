import { effectScope, nextTick, reactive, ref } from "vue";
import { afterEach, describe, expect, it, vi } from "vitest";
import { mockIPC } from "@tauri-apps/api/mocks";
import { api } from "../api/tauri";
import { useCommitAi } from "../composables/useCommitAi";
import type { GitChange, GitOverview } from "../types/dockforge";
import { commitPrompt, commitSubject } from "../utils/commitMessage";

const compose = { path: "app/compose.yml", status: "M", sensitive: false };
const secret = { path: "db/access.key", status: "M", sensitive: true };
const reply = "fix(app): 调整 Web 服务的端口";

function panel() {
  const scope = effectScope();
  const message = ref("");
  const files = ref<GitChange[]>([compose]);
  const amend = ref(false);
  const state = reactive({
    repo: { initialized: true, head: "abc", branch: "main", hasConflicts: false } as GitOverview,
    visible: true, dirty: false, busy: false, error: "",
  });
  const ai = scope.run(() => useCommitAi(state, message, () => files.value, () => amend.value))!;
  vi.spyOn(api, "gitDiffStream").mockImplementation(async (_, __, ___, send) => send("+ports: [8080:80]\n"));
  const ask = vi.spyOn(api, "askAi").mockResolvedValue(reply);
  return { ai, files, state, message, amend, ask, scope };
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

describe("AI 提交信息", () => {
  it("仅发送可提交的普通文件变更，过滤上下文、敏感路径和常见凭据", async () => {
    const read = vi.spyOn(api, "gitDiffStream").mockImplementation(async (_, __, ___, send) => {
      send("diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,2 +1,5 @@\n unchanged\n-image: old\n");
      send("+image: new\n+PASSWORD: hide-me\n+url: redis://user:hide-me@db\n+command: --requirepass hide-me\n");
      send("-  RUSTFS_SECRET_KEY=hide-me\n+  AWS_SECRET_ACCESS_KEY: hide-me\n");
    });
    const files = [compose, secret, { ...compose, path: "db/.env" }, { ...compose, path: "conflict", status: "U" },
      { ...compose, path: "old.yml", status: "D", untracking: true }];
    const prompt = await commitPrompt(files, false, new AbortController().signal);
    expect(read.mock.calls.map(args => args[0])).toEqual([compose.path]);
    expect(prompt).toContain("-image: old");
    expect(prompt).toContain("+image: new");
    expect(prompt).toContain("取消跟踪");
    expect(prompt).not.toMatch(/unchanged|hide-me|db\/|conflict|--- a\/f/);
    await expect(commitPrompt([secret], false, new AbortController().signal)).rejects.toThrow("非敏感文件");
  });

  it("多个大文件共享输入预算，超出读取数量的文件仍有名称和状态", async () => {
    const files = Array.from({ length: 20 }, (_, n) => ({ ...compose, path: n + ".yaml" }));
    const read = vi.spyOn(api, "gitDiffStream").mockImplementation(async (_, __, ___, send) => {
      send("+" + "a".repeat(65536));
      send("+end");
    });
    const prompt = await commitPrompt(files, false, new AbortController().signal);
    expect(read).toHaveBeenCalledTimes(16);
    expect(prompt).toContain("19.yaml");
    expect(prompt.length).toBeLessThan(19000);
  });

  it("一次请求复用 AI 接口，不携带对话历史或 MCP 工具", async () => {
    vi.stubGlobal("window", { crypto: globalThis.crypto });
    const target = { baseUrl: "https://example.test/v1", model: "test" };
    mockIPC((cmd, args) => {
      expect(cmd).toBe("ai_chat");
      const payload = args as { input: unknown; output: { onmessage: (text: string) => void } };
      expect(payload.input).toEqual({ requestId: expect.any(String), ...target, mcp: null,
        messages: [{ role: "user", content: "变更" }] });
      payload.output.onmessage("fix(app): ");
      payload.output.onmessage("调整端口");
    });
    await expect(api.askAi(target, "变更")).resolves.toBe("fix(app): 调整端口");
  });

  it("启用自动填写后合并连续勾选，重复刷新不重发，收起面板即关闭", async () => {
    vi.useFakeTimers();
    const { ai, files, state, message, ask, scope } = panel();
    expect(ai.automatic.value).toBe(false);
    ai.automatic.value = true;
    await vi.advanceTimersByTimeAsync(500);
    files.value = [compose, { ...compose, path: "db/docker-compose.yml" }];
    await vi.advanceTimersByTimeAsync(500);
    expect(ask).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(300);
    expect(message.value).toBe(reply);
    files.value = files.value.map(file => ({ ...file }));
    await vi.advanceTimersByTimeAsync(800);
    expect(ask).toHaveBeenCalledTimes(1);
    state.visible = false;
    await nextTick();
    expect(ai.automatic.value).toBe(false);
    scope.stop();
  });

  it("手写内容不自动覆盖，主动重写可撤销，失败保留草稿", async () => {
    vi.useFakeTimers();
    const { ai, message, ask, scope } = panel();
    message.value = "手动草稿";
    ai.automatic.value = true;
    await vi.advanceTimersByTimeAsync(850);
    expect(ask).not.toHaveBeenCalled();
    await ai.generate();
    expect(message.value).toBe(reply);
    expect(ask.mock.calls[0][1]).not.toContain("手动草稿");
    ai.restore();
    expect(message.value).toBe("手动草稿");
    ask.mockRejectedValueOnce("请检查 API Key");
    await ai.generate();
    expect(ai.error.value).toContain("API Key");
    expect(message.value).toBe("手动草稿");
    scope.stop();
  });

  it.each(["改选", "手写", "停止", "卸载"])("%s后忽略迟到的结果", async action => {
    const { ai, files, message, ask, scope } = panel();
    let finish!: (value: string) => void;
    ask.mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    const pending = ai.generate();
    await vi.waitFor(() => expect(ask).toHaveBeenCalledOnce());
    if (action === "改选") files.value = [secret];
    if (action === "手写") { message.value = "继续写"; ai.edited(); }
    if (action === "停止") ai.stop();
    if (action === "卸载") scope.stop();
    await nextTick();
    expect(ask.mock.calls[0][2]?.aborted).toBe(true);
    finish(reply);
    await pending;
    expect(message.value).toBe(action === "手写" ? "继续写" : "");
    expect(ai.generating.value).toBe(false);
    scope.stop();
  });

  it("修正时只补充一次变更说明，去掉模型的思考过程和 Markdown 包裹", async () => {
    const { ai, message, ask, amend, scope } = panel();
    amend.value = true;
    message.value = "原始提交";
    await nextTick();
    ask.mockResolvedValue("<think>分析</think>\n```text\n调整端口\n```");
    await ai.generate();
    await ai.generate();
    expect(message.value).toBe("原始提交\n\n调整端口");
    expect(() => commitSubject("<think>尚未结束")).toThrow("未返回");
    scope.stop();
  });
});
