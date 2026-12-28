import type { TaskLogEvent } from "../types/dockforge";

export function appendTaskLogs(previous: TaskLogEvent[], batch: TaskLogEvent[]) {
  const limit = 2000;
  if (batch.length >= limit) return batch.slice(-limit);
  return previous.slice(Math.max(0, previous.length + batch.length - limit)).concat(batch);
}

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

const ERROR_PATTERN = /\b(error|failed|denied|fatal|conflict|cannot|not found|panic)\b/i;
const STATUS_OK_PATTERN =
  /\b(Started|Running|Created|Healthy|Exited|Stopped|Removed|Pulled|Built|Done)\b/g;

export function formatConsoleLineHtml(line: TaskLogEvent): string {
  const escaped = escapeHtml(line.line);

  if (line.stream === "system") {
    if (line.line.startsWith("✓")) {
      return `<span class="con-ok">${escaped}</span>`;
    }
    if (line.line.startsWith("✗")) {
      return `<span class="con-err">${escaped}</span>`;
    }
    return `<span class="con-cmd">${escaped}</span>`;
  }

  if (ERROR_PATTERN.test(line.line)) {
    return `<span class="con-err">${escaped}</span>`;
  }

  let html = escaped;
  // 绿色勾选符（兼容 ✓ / ✔）
  html = html.replace(/^(\s*[✓✔])/u, '<span class="con-ok">$1</span>');
  // 绿色状态词
  html = html.replace(STATUS_OK_PATTERN, '<span class="con-ok">$1</span>');
  // 行尾蓝色耗时（如 1.2s / 0.7s / 120ms）
  html = html.replace(/(\s)(\d+(?:\.\d+)?(?:ms|s))$/i, '$1<span class="con-time">$2</span>');
  return html;
}
