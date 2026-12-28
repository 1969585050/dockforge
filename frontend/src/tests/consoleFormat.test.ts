import { describe, expect, it } from "vitest";
import { formatConsoleLineHtml } from "../utils/consoleFormat";
import type { TaskLogEvent } from "../types/dockforge";

function makeLine(stream: TaskLogEvent["stream"], line: string): TaskLogEvent {
  return { taskId: "t1", title: "rustfs", stream, line, timestamp: "" };
}

describe("consoleFormat utilities", () => {
  it("styles system command lines in blue and completion lines in green", () => {
    expect(formatConsoleLineHtml(makeLine("system", "$ docker compose up -d"))).toBe(
      '<span class="con-cmd">$ docker compose up -d</span>',
    );
    expect(formatConsoleLineHtml(makeLine("system", "✓ rustfs · 执行完成"))).toBe(
      '<span class="con-ok">✓ rustfs · 执行完成</span>',
    );
  });

  it("highlights checkmarks, status words, and durations inline", () => {
    const html = formatConsoleLineHtml(
      makeLine("stderr", " ✓ Container rustfs-server Started   1.2s"),
    );
    expect(html).toContain('<span class="con-ok"> ✓</span>');
    expect(html).toContain("Container rustfs-server");
    expect(html).toContain('<span class="con-ok">Started</span>');
    expect(html).toContain('<span class="con-time">1.2s</span>');
    expect(html).not.toContain("con-err");
  });

  it("highlights real errors in red and escapes html", () => {
    const html = formatConsoleLineHtml(
      makeLine("stderr", "Container <x> Error: permission denied"),
    );
    expect(html).toBe('<span class="con-err">Container &lt;x&gt; Error: permission denied</span>');
  });
});
