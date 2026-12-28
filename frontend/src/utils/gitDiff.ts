import {
  getFiletypeFromFileName, i18n, parseDiffFromFile, parsePatchFiles, setLanguageOverride,
  type CodeViewLineScrollTarget, type FileDiffMetadata,
} from "@pierre/diffs";
import { bundledLanguages } from "./diffLanguages";
import { isDockerfile, isEnvFile } from "./editorSyntax";

export { CodeView } from "@pierre/diffs";

i18n.set({
  locale: "zh-CN",
  messages: {
    unmodifiedLines: "已省略 {count} 行",
    unknownUnmodifiedLines: "已省略未修改行",
    noNewlineAtEndOfFile: "文件末尾无换行",
  },
});

export function prepareDiff(path: string, patch: string) {
  if (!patch.startsWith("+") && !patch.startsWith("diff --git ") && !patch.startsWith("--- ")) return;
  // 未跟踪文件的预览只有带 + 前缀的正文，交给库按新文件处理。
  let file: FileDiffMetadata | undefined;
  try {
    file = patch.startsWith("+")
      ? parseDiffFromFile(null, { name: path, contents: patch.replace(/^\+/gm, "") })
      : parsePatchFiles(patch, { throwOnError: true })[0]?.files[0];
  } catch {
    // 非标准补丁保留原文，方便定位 Git 的实际输出。
    return;
  }
  if (!file?.hunks.length) return;
  const lang = isEnvFile(path) ? "dotenv" : isDockerfile(path) ? "dockerfile" : getFiletypeFromFileName(path);
  const syntax = lang === "yml" ? "yaml" : lang === "zsh" || lang === "bash" ? "shellscript" : lang;
  return {
    file: setLanguageOverride(file, Object.hasOwn(bundledLanguages, syntax) ? syntax : "text"),
    ...changeSummary(file),
  };
}

function changeSummary(file: FileDiffMetadata) {
  let added = 0;
  let removed = 0;
  const targets: CodeViewLineScrollTarget[] = [];
  for (const hunk of file.hunks) {
    added += hunk.additionLines;
    removed += hunk.deletionLines;
    for (const block of hunk.hunkContent) {
      if (block.type !== "change") continue;
      // 局部补丁的数组只含已返回的行，跳转目标使用源文件的实际行号。
      targets.push({
        id: file.name, type: "line", align: "center",
        side: block.additions ? "additions" : "deletions",
        lineNumber: block.additions
          ? hunk.additionStart + block.additionLineIndex - hunk.additionLineIndex
          : hunk.deletionStart + block.deletionLineIndex - hunk.deletionLineIndex,
      });
    }
  }
  return { added, removed, targets };
}
