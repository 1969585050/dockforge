import { expect, it } from "vitest";
import { h } from "vue";
import { renderToString } from "vue/server-renderer";
import AiReply from "../components/AiReply.vue";
import { createReplyParser } from "../utils/aiStream";

const table = [
  "| 容器 | 所在 Compose 项目 | 状态 | 挂载的数据卷 |",
  "|:---|---|:---:|---:|",
  "| \x60mysql-backup-check-20261022-152124\x60 | mysql-backup-check | **created** | mysql-backup-check-data |",
  "| embedding | plm-knowledge-e03-research | created | research_model-runtime |",
  "| qdrant | plm-knowledge-e03-research | created | research_e03-qdrant |",
].join("\n");

it("逐字接收带表格的回复，保留列对齐、富文本、复制原文和前后说明", () => {
  const parse = createReplyParser();
  const answer = ("候选容器\n" + table + "\n其余容器保持运行").replaceAll("\n", "\r\n");
  for (let i = 1; i < answer.length; i++) parse(answer.slice(0, i));
  const blocks = parse(answer);
  expect(blocks.map(block => block.text)).toEqual(["候选容器", table, "其余容器保持运行"]);
  const data = blocks[1].table!;
  expect(data.headers).toEqual(["容器", "所在 Compose 项目", "状态", "挂载的数据卷"]);
  expect(data.align).toEqual(["left", null, "center", "right"]);
  expect(data.rows).toHaveLength(3);
  expect(data.rows[0][0]).toContainEqual({ tag: "code", text: "mysql-backup-check-20261022-152124" });
  expect(data.rows[0][2]).toContainEqual({ tag: "strong", text: "created" });
});

it("流式追加第二张表时复用已结束的表格，重试后清空旧表", () => {
  const parse = createReplyParser();
  const first = parse(table + "\n\n")[0];
  const result = parse(table + "\n\n网络 | 容器\n---|---\nbridge | docker");
  expect(result[0]).toBe(first);
  expect(result[1].table?.headers).toEqual(["网络", "容器"]);
  expect(result[1].table?.rows).toHaveLength(1);
  expect(parse("重试").map(block => block.text)).toEqual(["重试"]);
});

it("支持转义竖线、空单元格和换行，代码中的换行标记保持字面值", () => {
  const row = createReplyParser()("列一 | 列二 | 列三\n---|---|---\na\\|b<br/>c | \x60<br>\x60 |")[0].table!.rows[0];
  expect(row[0]).toEqual([{ tag: "span", text: "a|b\nc" }]);
  expect(row[1]).toContainEqual({ tag: "code", text: "<br>" });
  expect(row[2]).toEqual([]);
});

it("代码块和不完整表头中的管道符不改变原内容", () => {
  const parse = createReplyParser();
  const prose = "docker ps | grep app\n---|---|---\n\n说明";
  const blocks = parse(prose + "\n\x60\x60\x60markdown\n" + table + "\n\x60\x60\x60");
  expect(blocks.map(block => block.text)).toEqual([prose, table]);
  expect(blocks.every(block => !block.table)).toBe(true);
  expect(blocks[1].language).toBe("markdown");
});

it("表格以文本渲染模型给出的 HTML，不加载图片或执行脚本", async () => {
  const answer = "| 名称 | 内容 |\n|---|---|\n| <img src=x onerror=alert(1)> | <script>bad()</script> |";
  const html = await renderToString(h(AiReply, { answer }));
  expect(html).toContain("<table");
  expect(html).toContain("放大查看表格");
  expect(html).toContain("复制表格");
  expect(html).toContain("&lt;img");
  expect(html).toContain("&lt;script&gt;");
  expect(html).not.toMatch(/<img|<script|\|---/);
});
