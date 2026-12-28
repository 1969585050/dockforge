export interface TextRange { from: number; to: number }
interface ConflictBlock extends TextRange { mine: string; theirs: string }
export type BlockChoice = "mine" | "theirs" | "both";

export const containsMarkers = (text: string) => /^(?:<{7,}|>{7,}|\|{7,})(?:[ \t]|$)/m.test(text);

// 只替换当前完整冲突块，保留 Git 已自动合并的部分和用户在其他位置的手动修改。
export function conflictBlocks(text: string, reversed: boolean): ConflictBlock[] {
  const blocks: ConflictBlock[] = [];
  let start: { from: number; body: number; size: number } | undefined;
  let base: number | undefined;
  let split: TextRange | undefined;
  for (const match of text.matchAll(/^(<{7,}|>{7,}|\|{7,}|={7,})(?:[ \t][^\n]*)?(?:\n|$)/gm)) {
    const mark = match[1];
    const from = match.index!;
    const to = from + match[0].length;
    if (mark[0] === "<") {
      start = { from, body: to, size: mark.length };
      base = split = undefined;
    } else if (start && mark.length === start.size) {
      if (mark[0] === "|" && !split) base = from;
      if (mark[0] === "=" && !split && match[0].trimEnd() === mark) split = { from, to };
      if (mark[0] === ">" && split) {
        const a = text.slice(start.body, base ?? split.from);
        const b = text.slice(split.to, from);
        blocks.push({ from: start.from, to, mine: reversed ? b : a, theirs: reversed ? a : b });
        start = undefined;
      }
    }
  }
  return blocks;
}

export function applyBlock(text: string, block: ConflictBlock, choice: BlockChoice) {
  const result = choice === "both" ? block.mine + block.theirs : block[choice];
  return text.slice(0, block.from) + result + text.slice(block.to);
}

export function locateBlock(text: string, part: string | undefined, near: number): TextRange | undefined {
  if (!part) return;
  let from = text.indexOf(part);
  if (from < 0) return;
  for (let next = from; next < near;) {
    next = text.indexOf(part, next + part.length);
    if (next < 0 || Math.abs(next - near) >= Math.abs(from - near)) break;
    from = next;
  }
  return { from, to: from + part.length };
}
