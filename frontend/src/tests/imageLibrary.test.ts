import { describe, expect, it, vi } from "vitest";
import { h } from "vue";
import { renderToString } from "vue/server-renderer";
import ImageLibrary from "../components/ImageLibrary.vue";
import { api } from "../api/tauri";
import { useImageExport } from "../composables/useImageExport";
import { archiveBatch, imageNames, imageRows, removalBatch, removalIssues } from "../utils/imageLibrary";
import type { DockerOverview } from "../types/dockforge";

describe("全部镜像", () => {
  it("合并同仓库版本，保留注册表端口和独立的镜像名", () => {
    expect(imageNames(["host:5000/a/api:1.3", "host:5000/a/api:latest", "host:5000/b/api", "api:v2"])).toEqual([
      { name: "host:5000/a/api", versions: ["1.3", "latest"] },
      { name: "host:5000/b/api", versions: [] },
      { name: "api", versions: ["v2"] },
    ]);
  });

  it("归档去重并保留原始路径，跳过非镜像文件", () => {
    const path = "C:/镜像包/web 1.TAR.GZ";
    const { items } = archiveBatch([path, path, "/temp/db.tar", "/temp/mq.tgz", "/temp/a.yml", "/temp/a.tar.bak"]);
    expect(items).toHaveLength(5);
    expect(items[0]).toMatchObject({ key: path, name: "web 1.TAR.GZ" });
    expect(items.map(i => !!i.blocked)).toEqual([false, false, false, true, true]);
  });

  it("删除预览包含筛选外的勾选项，确认后跳过容器占用、标签变化和已消失的镜像", () => {
    const overview: DockerOverview = { connected: true, volumes: [], networks: [], containers: [],
      images: ["web", "db", "empty", "gone", "cache"].map(id => ({
        id, shortId: id, repoTags: [id + ":1"], created: 0, size: 1024, containers: -1,
      })),
    };
    const stopped = { id: "c", name: "demo", shortId: "c", state: "exited", status: "Exited (0)", image: "db:1", imageId: "db", ports: [], created: 0 };
    const rows = imageRows({ ...overview, containers: [stopped] });
    const { items } = removalBatch(rows, rows.slice(1));
    expect(items[0].hidden).toBe(true);
    expect(items[1].blocked).toContain("已关联");
    const live = { ...overview, containers: [stopped, { ...stopped, id: "c2", imageId: "cache" }],
      images: overview.images.filter(img => img.id !== "gone").map(img => img.id === "web" ? { ...img, repoTags: ["web:2"] } : img) };
    const issues = removalIssues(items, live);
    expect(issues.get("web")).toContain("标签");
    expect(issues.get("gone")).toContain("已不存在");
    expect(issues.get("cache")).toContain("已关联");
    expect(issues.has("empty")).toBe(false);
  });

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
