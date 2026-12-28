import { Lexer, type Tokens } from "marked";

export function batchText(append: (text: string) => void) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pending = "";
  function flush() {
    clearTimeout(timer);
    timer = undefined;
    if (pending) append(pending);
    pending = "";
  }
  function push(text: string) {
    pending += text;
    timer ??= setTimeout(flush, 32);
  }
  return { push, flush };
}

function inline(text: string) {
  return text.split(/(\x60[^\x60\n]+\x60|\*\*[^*\n]+\*\*|^#{1,5}\s+.+$)/gm).map(part => {
    if (/^\x60.+\x60$/.test(part)) return { tag: "code", text: part.slice(1, -1) };
    if (/^\*\*.+\*\*$/.test(part)) return { tag: "strong", text: part.slice(2, -2) };
    if (/^#{1,5}\s+/.test(part)) return { tag: "strong", text: part.replace(/^#+\s+/, "") };
    return { tag: "span", text: part };
  });
}

const fence = /^\s*\x60{3}([^\s\x60]*)\s*$/;
type Parts = ReturnType<typeof inline>;
export type ReplyTable = { headers: string[]; rows: Parts[][]; align: Tokens.Table["align"] };
type Block = { language?: string; text: string; parts: Parts; table?: ReplyTable };

function possibleDivider(line: string) {
  return line.includes("|") && line.includes("-") && /^[-|: \t]+$/.test(line);
}

function tableCell(cell: Tokens.TableCell) {
  if (!cell.text) return [];
  return inline(cell.text).map(part => part.tag === "code" ? part
    : { ...part, text: part.text.replace(/<br\s*\/?>/gi, "\n") });
}

// 只取 GFM 表格的结构，所有单元格仍用 Vue 文本插值，模型返回的 HTML 不执行。
function splitTables(block: Block): Block[] {
  const blocks: Block[] = [];
  let start = 0;
  function prose(text: string) {
    const value = text.replace(/^\n+|\n+$/g, "");
    if (value) blocks.push({ text: value, parts: inline(value) });
  }
  for (const token of Lexer.lex(block.text, { gfm: true })) {
    if (token.type !== "table") continue;
    const at = block.text.indexOf(token.raw, start);
    if (at < 0) continue;
    const table = token as Tokens.Table;
    const lines = table.raw.trimEnd().split("\n");
    // 模型有时省略表格与后文之间的空行，不把说明文字塞进第一列。
    const end = lines.findIndex((line, i) => i > 1 && !line.includes("|"));
    const text = end < 0 ? table.raw.trimEnd() : lines.slice(0, end).join("\n");
    prose(block.text.slice(start, at));
    blocks.push({ text, parts: [], table: {
      headers: table.header.map(cell => tableCell(cell).map(part => part.text).join("")),
      rows: table.rows.slice(0, end < 0 ? undefined : end - 2).map(row => row.map(tableCell)),
      align: table.align,
    } });
    start = at + text.length;
  }
  if (!blocks.length) return [block];
  prose(block.text.slice(start));
  return blocks;
}

// 只有收到换行后才提交该行的解析结果，避免把分段传来的围栏、语言名或 CRLF 提前定型。
export function createReplyParser() {
  let previous = "";
  let cursor = 0;
  let completed: Block[] = [];
  let language: string | undefined;
  let text = "";
  let hasLine = false;
  let parts: Block["parts"] = [];
  let multilineHeading = false;
  let hasDivider = false;

  function block(tail?: string): Block {
    const suffix = tail === undefined ? "" : (hasLine ? "\n" : "") + tail;
    const value = text + suffix;
    if (language) return { language, text: value, parts: [] };
    // 原有标题语法允许井号和标题分行，保留这种跨行匹配。
    if (multilineHeading) return { text: value, parts: inline(value) };
    return { text: value, parts: suffix ? parts.concat(inline(suffix)) : parts.slice() };
  }

  function resetBlock() {
    text = "";
    parts = [];
    hasLine = false;
    multilineHeading = false;
    hasDivider = false;
  }

  function render(tail?: string) {
    const current = block(tail);
    return !language && (hasDivider || (tail && possibleDivider(tail))) ? splitTables(current) : [current];
  }

  return (answer: string) => {
    if (!answer.startsWith(previous)) {
      cursor = 0;
      completed = [];
      language = undefined;
      resetBlock();
    }
    previous = answer;
    for (let end = answer.indexOf("\n", cursor); end !== -1; end = answer.indexOf("\n", cursor)) {
      const line = answer.slice(cursor, end).replace(/\r$/, "");
      cursor = end + 1;
      const match = line.match(fence);
      if (match) {
        if (hasLine) completed.push(...render());
        resetBlock();
        language = language === undefined ? match[1] || "code" : undefined;
        continue;
      }
      if (hasDivider && !line.trim()) {
        // 完整表格只解析到段落结束，后续流式输出复用已有行。
        const blocks = render();
        if (blocks.some(item => item.table)) {
          completed.push(...blocks);
          resetBlock();
          continue;
        }
        hasDivider = false;
      }
      const addition = (hasLine ? "\n" : "") + line;
      text += addition;
      hasLine = true;
      if (!language) {
        hasDivider ||= possibleDivider(line);
        multilineHeading ||= /^#{1,5}\s*$/.test(line);
        for (const part of inline(addition)) parts.push(part);
      }
    }
    const tail = answer.slice(cursor);
    if (!fence.test(tail)) return [...completed, ...render(tail)];
    return hasLine ? [...completed, ...render()] : completed.slice();
  };
}
