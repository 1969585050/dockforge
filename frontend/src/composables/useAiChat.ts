import { computed, onActivated, onBeforeUnmount, ref, shallowRef, watch } from "vue";
import { Channel, invoke } from "@tauri-apps/api/core";
import { aiTarget, chatMessages, readAiSettings, type AiSettings, type ApprovalMode, type Attachment, type ToolStep, type Turn } from "../utils/ai";
import { approvalKey, clearSavedApproval, type McpStatus } from "../utils/mcp";
import { batchText } from "../utils/aiStream";
import { replyChoices } from "../utils/promptSuggestions";
import { readAiHistory, saveAiHistory } from "../utils/aiHistory";

// MCP 状态在挂载后异步返回。仅首次连接允许恢复，之后断开、换模型或变更权限均需重新选择。
export function useAiApproval(connection: () => McpStatus | null, target: () => ReturnType<typeof aiTarget>) {
  const approval = shallowRef<ApprovalMode>("ask");
  const scope = computed(() => {
    const m = connection();
    return m && JSON.stringify([target().baseUrl, target().model, m.port, m.allowControl, m.allowProjects,
      m.allowResources, m.allowGit, m.allowDesktop]);
  });
  function resetApproval() {
    approval.value = "ask";
    clearSavedApproval();
  }
  function restoreApproval() {
    const current = scope.value;
    if (!current) return;
    try {
      const saved = JSON.parse(sessionStorage.getItem(approvalKey) ?? "null");
      if (saved?.scope === current && (saved.mode === "assist" || saved.mode === "full")) approval.value = saved.mode;
      else resetApproval();
    } catch { resetApproval(); }
  }
  watch(scope, (_, previous) => previous ? resetApproval() : restoreApproval(), { immediate: true, flush: "sync" });
  watch(approval, mode => {
    try {
      if (scope.value && mode !== "ask") sessionStorage.setItem(approvalKey, JSON.stringify({ scope: scope.value, mode }));
      else clearSavedApproval();
    } catch { /* 存储不可用时刷新后回到请求批准 */ }
  }, { flush: "sync" });
  return { approval, resetApproval, restoreApproval };
}

export function useAiChat(connection: () => McpStatus | null, changed: () => void) {
  const settings = shallowRef(readAiSettings());
  const target = computed(() => aiTarget(settings.value));
  const turns = ref<Turn[]>(readAiHistory(target.value.baseUrl));
  const { approval, resetApproval, restoreApproval } = useAiApproval(connection, () => target.value);
  // 面板隐藏期间服务也可能已停止并重新启动。
  onActivated(restoreApproval);
  const prompt = ref("");
  const attachment = shallowRef<Attachment>();
  const active = shallowRef("");
  const busy = computed(() => !!active.value);
  let flushPending: (() => void) | undefined;

  function saveHistory() {
    flushPending?.();
    saveAiHistory(target.value.baseUrl, turns.value, busy.value);
  }

  function reset() {
    if (busy.value) return;
    turns.value = [];
    saveHistory();
    resetApproval();
    prompt.value = "";
    attachment.value = undefined;
  }

  function configure(next: AiSettings) {
    resetApproval();
    if (target.value.baseUrl !== aiTarget(next).baseUrl) reset();
    settings.value = next;
  }

  function skipQuestion(skipped: boolean) {
    const turn = turns.value.at(-1);
    if (busy.value || !turn?.options?.length) return;
    turn.skipped = skipped;
    saveHistory();
  }

  async function send() {
    if (busy.value || !prompt.value.trim()) return;
    const id = crypto.randomUUID();
    active.value = id;
    turns.value.push({ question: prompt.value.trim(), attachment: attachment.value, answer: "" });
    saveHistory();
    prompt.value = "";
    attachment.value = undefined;
    const turn = turns.value.at(-1)!;
    const batch = batchText(text => { turn.answer += text; });
    flushPending = batch.flush;
    const output = new Channel<string | ToolStep>();
    output.onmessage = (part) => {
      if (active.value !== id || turn.stopped) return;
      if (typeof part === "string") {
        batch.push(part);
        return;
      }
      batch.flush();
      const steps = turn.steps ??= [];
      const current = steps.find(step => step.id === part.id);
      if (current) current.phase = part.phase;
      else steps.push(part);
      if (part.phase === "done" && ["container_action","compose_action","pull_image","remove_resource"].includes(part.name)) changed();
    };
    try {
      const mcp = connection();
      const input = { requestId: id, ...target.value, messages: chatMessages(turns.value), mcp, approval: mcp ? approval.value : "ask" };
      await invoke("ai_chat", { input, output });
    } catch (e) {
      if (!turn.stopped) turn.error = String(e);
    } finally {
      batch.flush();
      flushPending = undefined;
      if (!turn.error && !turn.stopped) Object.assign(turn, replyChoices(turn.answer));
      for (const step of turn.steps ?? []) {
        if (step.phase === "running") step.phase = turn.stopped ? "declined" : "error";
      }
      active.value = "";
      saveHistory();
    }
  }

  async function stop() {
    if (!active.value) return;
    flushPending?.();
    const turn = turns.value.at(-1)!;
    turn.stopped = true;
    try {
      await invoke("stop_ai_chat", { requestId: active.value });
    } catch (e) {
      turn.stopped = false;
      turn.error = String(e);
    }
  }

  function retry() {
    if (busy.value || prompt.value || attachment.value) return;
    const last = turns.value.pop();
    if (!last) return;
    prompt.value = last.question;
    attachment.value = last.attachment;
    void send();
  }

  function interrupt() {
    if (busy.value) {
      saveHistory();
      void stop();
    }
  }
  window.addEventListener("pagehide", interrupt);
  onBeforeUnmount(() => {
    window.removeEventListener("pagehide", interrupt);
    interrupt();
  });
  return { settings, target, turns, prompt, attachment, approval, busy, send, stop, reset, configure, retry, skipQuestion };
}
