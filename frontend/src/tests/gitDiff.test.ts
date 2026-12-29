import { describe, expect, it } from "vitest";
import { prepareDiff } from "../utils/gitDiff";

describe("Git 差异视图", () => {
  it("差异视图使用的深色主题可由两种高亮引擎加载", async () => {
    const { themes } = await import("../utils/diffThemes");
    const name = "github-dark-dimmed";
    expect((await themes.getTheme(name)?.load())?.default).toMatchObject({ name, type: "dark" });
    expect((await themes[name]()).default).toHaveProperty("style");
    expect(themes.getTheme("unused")).toBeUndefined();
  });

  it("跨区块跳转时保留文件实际行号，替换算一处，纯删除定位到左栏", () => {
    const patch = [
      "diff --git a/compose.yml b/compose.yml",
      "--- a/compose.yml",
      "+++ b/compose.yml",
      "@@ -4,3 +4,4 @@",
      "     networks:",
      "-      - old",
      "+      - private",
      "+      - public",
      "     volumes:",
      "@@ -38,3 +39,2 @@",
      " networks:",
      "-  old:",
      "   shared:",
      "",
    ].join("\n");
    const diff = prepareDiff("compose.yml", patch);
    expect(diff).toMatchObject({
      added: 2, removed: 2, file: { lang: "yaml" },
      targets: [
        { id: "compose.yml", side: "additions", lineNumber: 5 },
        { id: "compose.yml", side: "deletions", lineNumber: 39 },
      ],
    });
  });

  it("同一区块中的多处修改可以分别跳转，末尾换行提示不计入行数", () => {
    const patch = [
      "diff --git a/demo b/demo",
      "--- a/demo",
      "+++ b/demo",
      "@@ -1,2 +1,3 @@",
      "+first",
      " middle",
      "-before",
      "+after",
      "\\ No newline at end of file",
      "",
    ].join("\n");
    expect(prepareDiff("demo", patch)).toMatchObject({
      added: 2, removed: 1,
      targets: [{ lineNumber: 1 }, { lineNumber: 3 }],
    });
  });

  it("未跟踪文件只移除预览前缀，保留正文的加号和空行", () => {
    const diff = prepareDiff("app/new.unknown", "+one\n+++two\n+\n");
    expect(diff).toMatchObject({
      file: { type: "new", name: "app/new.unknown", lang: "text", additionLines: ["one\n", "++two\n", "\n"] },
      added: 3, removed: 0,
      targets: [{ side: "additions", lineNumber: 1 }],
    });
  });

  it.each([
    "新增空文件",
    "二进制文件",
    "diff --git a/logo.png b/logo.png\nBinary files a/logo.png and b/logo.png differ\n",
    "diff --git a/start b/start\nold mode 100644\nnew mode 100755\n",
  ])("没有文本区块时保留后端原文 %s", patch => {
    expect(prepareDiff("demo", patch)).toBeUndefined();
  });
});
