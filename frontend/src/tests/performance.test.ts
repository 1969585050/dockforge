import { Text } from "@codemirror/state";
import { expect, it, vi } from "vitest";
import { rowWindow } from "../composables/useRowWindow";
import type { TaskLogEvent } from "../types/dockforge";
import { editorText, runTargetsFor } from "../utils/cmSetup";
import { appendTaskLogs } from "../utils/consoleFormat";
import { refreshQueue } from "../utils/refresh";
import { batchText, createReplyParser } from "../utils/aiStream";

it("相同文档只读取一次，修改后更新服务名，其他文件不分析行号栏", () => {
  const doc = Text.of(["services:", "  app:", "    image: nginx"]);
  const flatten = vi.spyOn(doc, "toString");
  const envTargets = runTargetsFor(".env");
  expect(envTargets(doc).actions.size).toBe(0);
  expect(envTargets(Text.of(["PORT=9000"]))).toBe(envTargets(doc));
  expect(flatten).not.toHaveBeenCalled();
  const targets = runTargetsFor("compose.yaml");
  const first = targets(doc);
  expect(first.actions.get(2)).toMatchObject({ serviceName: "app" });
  expect(first.serviceAtLine(3)).toBe("app");
  for (let i = 0; i < 40; ++i) expect(targets(doc)).toBe(first);
  expect(editorText(doc)).toContain("app");
  expect(flatten).toHaveBeenCalledTimes(1);
  const edited = targets(doc.replace(12, 15, Text.of(["web"])));
  expect(edited.actions.get(2)).toMatchObject({ serviceName: "web" });
  expect(edited.serviceAtLine(3)).toBe("web");
});

it("批量日志滚动保留最近 2000 条，末尾事件不丢失，清空后从头记录", () => {
  const rows = Array.from({ length: 2501 }, (_, i) => ({ line: String(i) } as TaskLogEvent));
  let logs: TaskLogEvent[] = [];
  for (let i = 0; i < rows.length; i += 128) logs = appendTaskLogs(logs, rows.slice(i, i + 128));
  expect(logs).toEqual(rows.slice(-2000));
  expect(appendTaskLogs([], rows)).toEqual(logs);
  expect(appendTaskLogs([], rows.slice(-1))).toEqual([rows.at(-1)]);
});

it("视口渲染前后占位保留完整高度，切换小列表、换行或缩短数据不会空白", () => {
  for (const top of [0, 123456, 9999999]) {
    const { start, end, before, after } = rowWindow(100000, 25, top, 600);
    expect(end - start).toBeLessThanOrEqual(56);
    expect(before + (end - start) * 25 + after).toBe(2500000);
    expect(end).toBeGreaterThan(start);
  }
  expect(rowWindow(130, 22, 99999, 440).end).toBe(130);
  expect(rowWindow(10, 22, 99999, 440).start).toBe(0);
  expect(rowWindow(2000, 0, 1000, 500).end).toBe(2000);
  expect(rowWindow(2000, 21, 30000, 400, 10).start).toBe(10);
  expect(rowWindow(2000, 21, 0, 400, 1800).end).toBe(1801);
});

it("定时刷新合并，强制刷新按最大范围补读，执行期间不会重叠", async () => {
  const calls: string[] = [];
  let finish!: () => void;
  const wait = new Promise<void>(resolve => { finish = resolve; });
  const refresh = refreshQueue(async mode => { calls.push(mode); await wait; });
  const first = refresh("poll");
  await Promise.resolve();
  expect(refresh("poll")).toBe(first);
  refresh("docker");
  refresh("all");
  refresh("projects");
  expect(calls).toEqual(["poll"]);
  finish();
  await first;
  expect(calls).toEqual(["poll", "all"]);
  await refresh("docker");
  expect(calls.at(-1)).toBe("docker");
});

it("流式文本按时间合并，工具切换或停止时立即清空余量且不重复追加", () => {
  vi.useFakeTimers();
  try {
    const output: string[] = [];
    const batch = batchText(value => output.push(value));
    batch.push("a");
    batch.push("b");
    expect(output).toEqual([]);
    vi.advanceTimersByTime(32);
    batch.push("c");
    batch.flush();
    batch.flush();
    vi.runAllTimers();
    expect(output).toEqual(["ab", "c"]);
  } finally {
    vi.useRealTimers();
  }
});

it("逐字符输入保留 Markdown、代码复制文本和未闭合围栏，重试时清除旧解析状态", () => {
  const parse = createReplyParser();
  const input = "# 标题\r\n**说明** 和 \x60示例\x60\r\n\x60\x60\x60yaml\r\n服务: 1\r\n\r\n\x60\x60\x60\r\n尾部";
  for (let i = 1; i < input.length; i++) parse(input.slice(0, i));
  const result = parse(input);
  expect(result.map(block => [block.language, block.text])).toEqual([
    [undefined, "# 标题\n**说明** 和 \x60示例\x60"], ["yaml", "服务: 1\n"], [undefined, "尾部"],
  ]);
  expect(result[0].parts.filter(part => part.tag !== "span").map(part => part.text))
    .toEqual(["标题", "说明", "示例"]);
  expect(parse(input + "追加")[0]).toBe(result[0]);
  expect(parse("\x60\x60\x60\n<a>")[0]).toMatchObject({ text: "<a>", language: "code" });
  expect(parse("重试")[0].text).toBe("重试");
});
