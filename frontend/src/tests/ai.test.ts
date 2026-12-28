import { describe, expect, it } from "vitest";
import { aiTarget, canAttachFile, chatMessages, previewText, type Turn } from "../utils/ai";
import { clampAiWidth, clampSidebarWidth, PANEL_GAP, RAIL_WIDTH } from "../utils/layout";

describe("AI side panel", () => {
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
