import { reactive } from "vue";
import { api } from "../api/tauri";

export type BranchRefresh = ReturnType<typeof useBranchRefresh>;

export function useBranchRefresh(remotes: () => string[], readLocal: () => Promise<void>) {
  let pending: Promise<void> | undefined;
  const state = reactive({ pending: false, warning: "", refresh });

  // 先展示本地引用。后台提取不占用提交、签出等前台操作的忙碌状态。
  async function update() {
    state.warning = "";
    await readLocal();
    const names = remotes();
    if (!names.length) return;
    const results = await Promise.allSettled(names.map(remote =>
      api.gitAction({ kind: "fetch", remote, background: true })));
    const failed = names.filter((_, i) => results[i].status === "rejected");
    if (failed.length) state.warning = "未能刷新 " + failed.join("、") + "，已保留本地记录";
    if (failed.length < names.length) await readLocal();
  }

  function refresh(): Promise<void> {
    if (pending) return pending;
    state.pending = true;
    pending = update().finally(() => {
      state.pending = false;
      pending = undefined;
    });
    return pending;
  }

  return state;
}
