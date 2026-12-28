import { maskAiText, type Turn } from "./ai";

const historyKey = "dockforge.ai.history.v1";
const maxTurns = 100;

// 会话存储可跨页面刷新，随窗口关闭释放。只保存可见文本和工具状态，排除附件原文和授权。
export function saveAiHistory(baseUrl: string, turns: Turn[], pending = false) {
  try {
    if (!turns.length) {
      sessionStorage.removeItem(historyKey);
      return;
    }
    const saved: Turn[] = [];
    let remaining = 500_000;
    for (let i = turns.length - 1; i >= 0 && saved.length < maxTurns; i--) {
      const turn = turns[i];
      const stopped = turn.stopped || (pending && i === turns.length - 1);
      const item: Turn = {
        question: maskAiText(turn.question),
        answer: maskAiText(turn.answer).slice(0, 200_000),
        stopped,
        error: turn.error && maskAiText(turn.error),
        options: stopped ? undefined : turn.options,
        skipped: turn.skipped || undefined,
        steps: turn.steps?.map(({ id, name, phase }) => ({ id, name, phase: phase === "running" ? "error" : phase })),
      };
      remaining -= JSON.stringify(item).length;
      if (remaining < 0) break;
      saved.unshift(item);
    }
    sessionStorage.setItem(historyKey, JSON.stringify({ baseUrl, turns: saved }));
  } catch { /* 存储不可用时仍可使用当前对话。 */ }
}

export function readAiHistory(baseUrl: string): Turn[] {
  try {
    const data = JSON.parse(sessionStorage.getItem(historyKey) || "null");
    if (data?.baseUrl !== baseUrl || !Array.isArray(data.turns)) return [];
    return data.turns.slice(-maxTurns).filter((turn: Turn) =>
      typeof turn?.question === "string" && typeof turn.answer === "string" &&
      (!turn.options || (Array.isArray(turn.options) && turn.options.every(item => typeof item === "string"))) &&
      (!turn.steps || (Array.isArray(turn.steps) && turn.steps.every(step => typeof step?.name === "string"))));
  } catch { return []; }
}
