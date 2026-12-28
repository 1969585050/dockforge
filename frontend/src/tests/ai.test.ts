import { afterEach, describe, expect, it, vi } from "vitest";
import { effectScope, ref } from "vue";
import { useAiApproval } from "../composables/useAiChat";
import type { McpStatus } from "../utils/mcp";
import { aiTarget, canAttachFile, chatMessages, previewText, type Turn } from "../utils/ai";
import { clampAiWidth, clampSidebarWidth, PANEL_GAP, RAIL_WIDTH } from "../utils/layout";
import { promptSuggestions, replyChoices } from "../utils/promptSuggestions";
import { readAiHistory, saveAiHistory } from "../utils/aiHistory";

describe("AI 确认和刷新恢复", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("同一对话等待 MCP 加载后恢复审批模式，权限变化和断开后不再沿用", () => {
    let raw = "";
    vi.stubGlobal("sessionStorage", {
      getItem: () => raw, setItem: (_: string, value: string) => { raw = value; }, removeItem: () => { raw = ""; },
    });
    const mcp: McpStatus = {
      port: 17836, allowControl: true, allowProjects: true, allowResources: false, allowGit: false, allowDesktop: false,
    };
    const connection = ref<McpStatus | null>(mcp);
    const target = ref({ baseUrl: "https://example.test", model: "demo" });
    function open() {
      const scope = effectScope();
      const state = scope.run(() => useAiApproval(() => connection.value, () => target.value))!;
      return { ...state, close: () => scope.stop() };
    }
    const first = open();
    first.approval.value = "assist";
    first.close();
    connection.value = null;
    const second = open();
    expect(second.approval.value).toBe("ask");
    connection.value = mcp;
    expect(second.approval.value).toBe("assist");
    connection.value = { ...mcp };
    expect(second.approval.value).toBe("assist");
    connection.value.allowGit = true;
    expect(second.approval.value).toBe("ask");
    expect(raw).toBe("");
    second.approval.value = "full";
    second.close();
    const third = open();
    expect(third.approval.value).toBe("full");
    target.value.model = "other";
    expect(third.approval.value).toBe("ask");
    third.approval.value = "assist";
    connection.value = null;
    connection.value = mcp;
    expect(third.approval.value).toBe("ask");
    third.approval.value = "full";
    raw = "";
    third.restoreApproval();
    expect(third.approval.value).toBe("ask");
    third.approval.value = "assist";
    third.resetApproval();
    expect(raw).toBe("");
    third.close();
  });

  it("提取模型选项，普通确认问题提供兜底选项，示例代码和普通陈述不显示选项", () => {
    expect(replyChoices("操作哪一个？\n可选回复：仅处理 A｜仅处理 B｜取消")).toEqual({
      answer: "操作哪一个？", options: ["仅处理 A", "仅处理 B", "取消"],
    });
    expect(replyChoices("请确认是否删除这两个网络？（回复确认后我执行）").options).toEqual(["确认", "取消"]);
    expect(replyChoices("当前没有容器接入。").options).toEqual([]);
    expect(replyChoices("```txt\n请确认是否继续？\n```").options).toEqual([]);
    expect(replyChoices("操作哪一个？\n可选回复：token=secret｜取消").options).toEqual([]);
  });

  it("恢复历史和选项，隔离模型接口，排除附件、凭据和中断回复的上下文", () => {
    let raw = "";
    vi.stubGlobal("sessionStorage", {
      getItem: () => raw, setItem: (_: string, value: string) => { raw = value; }, removeItem: () => { raw = ""; },
    });
    saveAiHistory("one", [
      { question: "查看", attachment: { name: "a.yml", text: "private-file" }, answer: "请确认", options: ["确认", "取消"] },
      { question: "password=private-key", answer: "partial", steps: [{ id: "x", name: "list_networks", phase: "running" }] },
    ], true);
    expect(raw).not.toMatch(/private-file|private-key/);
    expect(readAiHistory("two")).toEqual([]);
    const history = readAiHistory("one");
    expect(history[0].options).toEqual(["确认", "取消"]);
    expect(history[1]).toMatchObject({ stopped: true, steps: [{ phase: "error" }] });
    const messages = chatMessages([...history, { question: "继续", answer: "" }]);
    expect(messages[1].content).toContain("确认｜取消");
    expect(messages).toHaveLength(3);
    saveAiHistory("one", []);
    expect(raw).toBe("");
    raw = "{bad";
    expect(readAiHistory("one")).toEqual([]);
  });
});

describe("AI side panel", () => {
  it("预测优先复用本轮最近的输入，保留前缀和缩进，合并重复建议", () => {
    const turns = ["检查历史容器", "检查老项目", "检查历史容器"].map(question => ({question, answer: "检查模型建议"}));
    expect(promptSuggestions(" 检查", turns, "demo")).toEqual([" 检查历史容器", " 检查老项目", " 检查项目 demo 中异常退出的容器"]);
    expect(promptSuggestions("检查com", [], "demo", "Compose.yaml")).toEqual(["检查compose.yaml 是否有配置错误"]);
    expect(promptSuggestions("清理", [])).toHaveLength(2);
    expect(promptSuggestions("检查历史容器", turns)).toEqual([]);
  });

  it("空输入、长段落、敏感片段、附件和模型回复不进入预测", () => {
    const history: Turn[] = [
      { question: "上次 password: example", answer: "上次答案" },
      { question: "上次失败", error: "error", answer: "" },
      { question: "上次中止", stopped: true, answer: "" },
      { question: "上次\n换行", answer: "" },
      { question: "分析", attachment: { name: "上次附件", text: "上次日志" }, answer: "" },
    ];
    for (const input of ["", "  ", "上次", "上次\n", "x".repeat(121)]) expect(promptSuggestions(input, history)).toEqual([]);
  });

  it("keeps the editor visible next to the two resizable panels", () => {
    for (const viewport of [960, 1280, 1920]) {
      const width = clampAiWidth(900, viewport);
      const sidebar = clampSidebarWidth(560, viewport - width);
      expect(viewport - width - sidebar - RAIL_WIDTH - 2 * PANEL_GAP).toBeGreaterThanOrEqual(380);
    }
  });

  it("keeps custom and built-in targets separate", () => {
    const settings = { deepseekModel: "deepseek-flash", customUrl: "http://localhost:8080/v1", customModel: "demo" };
    expect(aiTarget({ ...settings, provider: "deepseek" })).toEqual({
      baseUrl: "https://api.deepseek.com", model: "deepseek-flash",
    });
    expect(aiTarget({ ...settings, provider: "custom" })).toEqual({
      baseUrl: settings.customUrl, model: "demo",
    });
  });

  it("only offers Dockerfiles and YAML as file attachments", () => {
    expect(canAttachFile("Dockerfile")).toBe(true);
    expect(canAttachFile("demo/docker-compose.yml")).toBe(true);
    for (const file of [".env", ".env.dev.yaml", ".env.prod", "secrets/.env", "private.pem"]) {
      expect(canAttachFile(file)).toBe(false);
    }
  });

  it("masks common secrets before preview and clips long logs from the start", () => {
    const text = [
      "  POSTGRES_PASSWORD: sensitive", "url: redis://user:sensitive@localhost:6379",
      "Authorization: Bearer sensitive", "GITHUB_TOKEN=sensitive", "api_key: sensitive",
      "-----BEGIN PRIVATE KEY-----", "sensitive", "-----END PRIVATE KEY-----", "image: db",
    ].join("\n");
    expect(previewText(text, false)).not.toContain("sensitive");
    expect(previewText(text, false)).toContain("image: db");
    const large = "start" + "a".repeat(20000) + "end";
    expect(previewText(large, true)).toMatch(/end$/);
    expect(previewText(large, false)).toMatch(/^start/);
  });

  it("sends only completed turns and the current question", () => {
    const turns: Turn[] = [
      { question: "cancel", stopped: true, answer: "partial" },
      { question: "failure", error: "bad address", answer: "" },
      { question: "review", attachment: { name: "Dockerfile", text: "FROM scratch" }, answer: "ok" },
      { question: "explain", answer: "" },
    ];
    const messages = chatMessages(turns);
    expect(messages.map(m => m.role)).toEqual(["user", "assistant", "user"]);
    expect(messages[0].content).toContain("FROM scratch");
    expect(messages[2].content).toBe("explain");
    turns[2].answer = "X".repeat(65000);
    expect(chatMessages(turns)).toEqual([{ role: "user", content: "explain" }]);
  });
});
