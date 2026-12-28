import { onBeforeUnmount, onMounted, shallowRef, watch } from "vue";
import { api, isTauriRuntime } from "../api/tauri";
import { integrationMessage } from "../utils/git";
import { refreshQueue } from "../utils/refresh";
import { useBranchRefresh } from "./useBranchRefresh";
import type { GitAction, GitActivity, GitAddPolicy, GitOverview } from "../types/dockforge";

const addPolicyKey = "dockforge.git.addNewFiles";

const feedback = {
  init: "已在项目根目录创建 Git 仓库",
  track: "已将文件添加到 Git",
  forceAdd: "已单独添加文件，原忽略规则保持不变",
  ignore: "已更新忽略规则",
  untrack: "已取消跟踪，本地文件已保留",
  rollback: "已回滚所选更改",
  reset: "已重置本地分支",
  squash: "已将所选提交压缩为一条本地提交",
  commit: "已提交所选更改",
  switch: "已切换分支",
  checkout: "已检出修订，当前处于分离 HEAD 状态",
  worktree: "已创建独立工作树，当前工作区保持不变",
  integrate: "已完成分支更新",
  sequence: "已更新 Git 操作进度",
  resolve: "已暂存冲突解决结果",
  remote: "已保存远程仓库",
  removeRemote: "已移除本地远程关联",
  fetch: "已获取远程更新",
  pull: "已拉取当前分支",
  push: "已推送当前分支",
};

export function useGit(options: {
  hasUnsavedChanges: () => boolean;
  reloadFiles: () => Promise<void>;
  notify: (message: { kind: "success" | "error"; text: string }) => void;
}) {
  const repo = shallowRef<GitOverview | null>(null);
  const busy = shallowRef(false);
  const error = shallowRef("");
  const activity = shallowRef<GitActivity[]>([]);
  const saved = localStorage.getItem(addPolicyKey);
  const addPolicy = shallowRef<GitAddPolicy>(saved === "auto" || saved === "manual" ? saved : "ask");
  watch(addPolicy, (value) => localStorage.setItem(addPolicyKey, value));
  const tracking = shallowRef<Extract<GitAction, { kind: "track" | "untrack" }>>();
  let focusTimer: number | undefined;
  let lastRefresh = 0;

  // 控制台只记录动作和结果，不保存命令参数、文件内容、远程地址或凭据。
  function record(message: string, status: GitActivity["status"]) {
    const time = new Date().toLocaleTimeString("zh-CN", { hour12: false });
    activity.value = [...activity.value.slice(-199), { time, message, status }];
  }

  const read = refreshQueue(async () => {
    if (!isTauriRuntime()) return;
    try {
      repo.value = await api.gitOverview();
      error.value = "";
    } catch (err) {
      error.value = String(err);
    } finally {
      lastRefresh = Date.now();
    }
  });

  function refresh() {
    window.clearTimeout(focusTimer);
    return read("all");
  }

  function onFocus() {
    window.clearTimeout(focusTimer);
    if (busy.value) return;
    // 窗口切换和文件选择器可能连续触发 focus，保留最后一次检查。
    focusTimer = window.setTimeout(() => {
      if (!busy.value) void read("poll");
    }, Math.max(150, lastRefresh + 1200 - Date.now()));
  }

  const branchRefresh = useBranchRefresh(() => {
    if (!repo.value?.initialized || repo.value.operation || busy.value || error.value) return [];
    return repo.value.remotes.map(remote => remote.name);
  }, refresh);

  async function run(action: GitAction) {
    if (busy.value) return false;
    const integrating = ["integrate", "sequence", "resolve"].includes(action.kind);
    const changesFiles = integrating || ["pull", "switch", "checkout", "reset", "rollback", "ignore"].includes(action.kind);
    if ((changesFiles || ["commit", "squash", "forceAdd", "track"].includes(action.kind)) && options.hasUnsavedChanges()) {
      options.notify({ kind: "error", text: "请先保存编辑器中的更改" });
      return false;
    }
    const operation = repo.value?.operation;
    const label = operation?.kind === "rebase" ? "变基" : "合并";
    const branch = operation?.branch || repo.value?.branch || "HEAD";
    const actionName = action.kind === "integrate" ? action.method : action.kind === "sequence" ? action.step : action.kind;
    const prefix = "[" + branch + "] " + actionName + " · ";
    busy.value = true;
    let refreshed = false;
    try {
      await api.gitAction(action);
      if (integrating) {
        await refresh();
        refreshed = true;
      }
      if (changesFiles) {
        try {
          await options.reloadFiles();
        } catch (err) {
          options.notify({ kind: "error", text: feedback[action.kind] + "，文件刷新失败，" + String(err) });
          return true;
        }
      }
      if (integrating && (repo.value?.operation || error.value)) {
        const count = repo.value?.changes.filter(c => c.status === "U").length ?? 0;
        record(prefix + (error.value ? "无法刷新 Git 状态" : count ? count + " 个文件有冲突" : "已暂存，等待继续"), "pending");
        return true;
      }
      let text = feedback[action.kind];
      if (action.kind === "commit" && action.amend) text = "已修正上次提交";
      if (action.kind === "integrate") text = integrationMessage(action.method, action.head, repo.value?.head);
      if (action.kind === "sequence") text = (action.step === "abort" ? "已中止" : "已完成") + label;
      record(prefix + text, "success");
      options.notify({ kind: "success", text });
      return true;
    } catch (err) {
      record(prefix + "操作失败", "error");
      options.notify({ kind: "error", text: String(err) });
      return false;
    } finally {
      if (!refreshed) await refresh();
      busy.value = false;
    }
  }

  function offerTracking(created: string[]) {
    if (addPolicy.value === "manual" || !repo.value?.initialized || error.value) return;
    const createdPaths = new Set(created);
    const paths = repo.value.changes
      .filter(file => file.status === "?" && !file.sensitive && createdPaths.has(file.path))
      .map(file => file.path);
    if (!paths.length) return;
    if (addPolicy.value === "auto") void run({ kind: "track", paths });
    else tracking.value = { kind: "track", paths };
  }

  async function answerTracking(accept: boolean, remember = false) {
    const action = tracking.value;
    if (!action || busy.value) return;
    if (accept && !await run(action)) return;
    if (remember && action.kind === "track") addPolicy.value = accept ? "auto" : "manual";
    tracking.value = undefined;
  }

  onMounted(() => window.addEventListener("focus", onFocus));
  onBeforeUnmount(() => {
    window.removeEventListener("focus", onFocus);
    window.clearTimeout(focusTimer);
  });
  return { repo, busy, error, activity, refresh, branchRefresh, run, addPolicy, tracking, offerTracking, answerTracking };
}
