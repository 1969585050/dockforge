import { describe, expect, it } from "vitest";
import { conflictBlocks, applyBlock, containsMarkers } from "../utils/gitMerge";

describe("Git 三方合并", () => {
  const one = "<<<<<<< HEAD\nlocal\n=======\nother\n>>>>>>> feature\n";
  const two = "<<<<<<< HEAD\n||||||| base\nremoved\n=======\nnew\n>>>>>>> feature\n";
  const value = "first\n" + one + "clean\n" + two + "last";
  it("逐段应用保留自动合并内容，识别 diff3 与空的一侧", () => {
    const blocks = conflictBlocks(value, false);
    expect(blocks).toHaveLength(2);
    expect(blocks[1].mine).toBe("");
    expect(blocks[1].theirs).toBe("new\n");
    const second = applyBlock(value, blocks[1], "mine");
    expect(second).toBe("first\n" + one + "clean\nlast");
    const done = applyBlock(second, blocks[0], "both");
    expect(done).toBe("first\nlocal\nother\nclean\nlast");
    expect(containsMarkers(done)).toBe(false);
  });
  it("变基时将工作分支放在左侧，重放基底放在右侧", () => {
    const [block] = conflictBlocks(one, true);
    expect(applyBlock(one, block, "mine")).toBe("other\n");
    expect(applyBlock(one, block, "theirs")).toBe("local\n");
  });
  it("支持不同长度的标记与文件末尾，拒绝残留半个冲突", () => {
    const body = "<<<<<<<<< ours\nalpha\n=========\nbeta\n>>>>>>>>> theirs";
    const blocks = conflictBlocks(body, false);
    expect(blocks).toHaveLength(1);
    expect(applyBlock(body, blocks[0], "theirs")).toBe("beta\n");
    expect(containsMarkers(body)).toBe(true);
    expect(containsMarkers("unrelated\n>>>>>>> topic\n")).toBe(true);
    expect(containsMarkers("x: '<<<<<<< marker'\n=======\n")).toBe(false);
  });
});
