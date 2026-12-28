import { describe, expect, it, vi } from "vitest";
import { h } from "vue";
import { renderToString } from "vue/server-renderer";
import ImageLibrary from "../components/ImageLibrary.vue";
import { api } from "../api/tauri";
import { useImageExport } from "../composables/useImageExport";
import type { DockerOverview } from "../types/dockforge";

describe("全部镜像", () => {
  it("列出有标签和无标签镜像，按镜像 ID 关联容器", async () => {
    const info = { size: 1024, created: 0, containers: 0 };
    const overview: DockerOverview = { connected: true, networks: [], volumes: [],
      containers: [{ id: "c", shortId: "c", name: "demo-web", image: "app:1", imageId: "old",
        state: "exited", status: "Exited (0)", ports: [], created: 0 }],
      images: [
        { ...info, id: "new", shortId: "new", repoTags: ["app:1", "app:latest"] },
        { ...info, id: "old", shortId: "old", repoTags: [] },
      ],
    };
    const html = await renderToString(h(ImageLibrary, { overview, refreshing: false }));
    expect(html).toContain("app:latest");
    expect(html).toContain("无标签");
    expect(html).toContain("demo-web");
    expect(html).toContain("打包下载");
    expect(html.indexOf("demo-web")).toBeGreaterThan(html.indexOf("old"));
  });

  it("下载期间禁止并发操作，取消保存不报错，失败后允许重试", async () => {
    const notify = vi.fn();
    const download = vi.spyOn(api, "exportImages").mockResolvedValueOnce(null)
      .mockRejectedValueOnce(new Error("disk full")).mockResolvedValueOnce("images.tar");
    const { exporting, downloadImages } = useImageExport(notify);
    const first = downloadImages(["x"], "demo");
    expect(exporting.value).toBe(true);
    await downloadImages(["x"], "duplicate");
    await first;
    expect(notify).not.toHaveBeenCalled();
    expect(download).toHaveBeenCalledTimes(1);
    await downloadImages(["x"], "demo");
    expect(notify).toHaveBeenCalledWith(expect.objectContaining({ kind: "error" }));
    expect(exporting.value).toBe(false);
    await downloadImages(["x", "y"], "demo");
    expect(notify).toHaveBeenCalledWith(expect.objectContaining({ kind: "success" }));
    download.mockRestore();
  });
});
