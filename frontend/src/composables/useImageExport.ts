import { computed, shallowRef } from "vue";
import { api } from "../api/tauri";
import { formatBytes } from "../utils/grouping";

// 服务面板和镜像列表共用一个任务，切换视图时保留进度。
const exportedBytes = shallowRef<number | null>(null);
const exporting = computed(() => exportedBytes.value !== null);
const progress = computed(() => exportedBytes.value ? "已写入 " + formatBytes(exportedBytes.value) : "正在打包镜像");

export function useImageExport(notify: (message: { kind: "success" | "error"; text: string }) => void) {
  async function downloadImages(ids: string[], name: string) {
    if (exporting.value || !ids.length) return;
    exportedBytes.value = 0;
    try {
      const path = await api.exportImages(ids, name, bytes => { exportedBytes.value = bytes; });
      if (path) notify({ kind: "success", text: "镜像已保存到 " + path });
    } catch (e) {
      notify({ kind: "error", text: "镜像下载失败，" + String(e) });
    } finally {
      exportedBytes.value = null;
    }
  }

  return { exporting, progress, downloadImages };
}
