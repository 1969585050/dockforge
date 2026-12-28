import { computed, onBeforeUnmount, ref, shallowRef } from "vue";
import { Channel, invoke } from "@tauri-apps/api/core";
import { aiTarget, chatMessages, readAiSettings, type AiSettings, type ApprovalMode, type Attachment, type ToolStep, type Turn } from "../utils/ai";
import type { McpStatus } from "../utils/mcp";
import { batchText } from "../utils/aiStream";
import { replyChoices } from "../utils/promptSuggestions";
import { readAiHistory, saveAiHistory } from "../utils/aiHistory";

export function useAiChat(connection: () => McpStatus | null, changed: () => void) {
  const settings = shallowRef(readAiSettings());
  const target = computed(() => aiTarget(settings.value));
  const turns = ref<Turn[]>(readAiHistory(target.value.baseUrl));
  const approval = shallowRef<ApprovalMode>("ask");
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
    approval.value = "ask";
    prompt.value = "";
    attachment.value = undefined;
  }

  function configure(next: AiSettings) {
    approval.value = "ask";
    if (target.value.baseUrl !== aiTarget(next).baseUrl) reset();
    settings.value = next;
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
  return { settings, target, turns, prompt, attachment, approval, busy, send, stop, reset, configure, retry };
}
