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
type Block = { language?: string; text: string; parts: ReturnType<typeof inline> };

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
        if (hasLine) completed.push(block());
        resetBlock();
        language = language === undefined ? match[1] || "code" : undefined;
      } else {
        const addition = (hasLine ? "\n" : "") + line;
        text += addition;
        hasLine = true;
        if (!language) {
          multilineHeading ||= /^#{1,5}\s*$/.test(line);
          for (const part of inline(addition)) parts.push(part);
        }
      }
    }
    const tail = answer.slice(cursor);
    if (!fence.test(tail)) return [...completed, block(tail)];
    return hasLine ? [...completed, block()] : completed.slice();
  };
}
