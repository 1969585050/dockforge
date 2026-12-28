import { computed, onScopeDispose, shallowRef, watch, type Ref } from "vue";
import { api } from "../api/tauri";
import type { GitChange, GitOverview } from "../types/dockforge";
import { aiTarget, readAiSettings } from "../utils/ai";
import { canDescribe, commitPrompt, commitSubject } from "../utils/commitMessage";

interface CommitState {
  repo: GitOverview | null;
  visible: boolean;
  busy: boolean;
  dirty: boolean;
  error: string;
}

export function useCommitAi(
  state: CommitState, message: Ref<string>, files: () => GitChange[], amending: () => boolean,
) {
  const automatic = shallowRef(false);
  const error = shallowRef("");
  const active = shallowRef<AbortController>();
  const generated = shallowRef<{ before: string; text: string }>();
  const generating = computed(() => !!active.value);
  const canRestore = computed(() => !!generated.value && generated.value.text === message.value);
  const excluded = computed(() => files().filter(file => !canDescribe(file)).length);
  const available = computed(() => state.visible && !state.busy && !state.dirty && !state.error &&
    state.repo?.initialized && !state.repo.operation && !state.repo.hasConflicts && files().length > excluded.value);
  // Git 在窗口重新获得焦点时也会刷新，等价的文件列表不重复调用模型。
  const scope = computed(() => JSON.stringify([state.repo?.branch, state.repo?.head, amending(), files()]));
  let timer: ReturnType<typeof setTimeout> | undefined;

  function stop() {
    clearTimeout(timer);
    active.value?.abort();
    active.value = undefined;
    error.value = "";
  }

  function edited() {
    stop();
    generated.value = undefined;
  }

  function restore() {
    if (canRestore.value) message.value = generated.value!.before;
    edited();
  }

  async function generate() {
    if (!available.value || generating.value) return;
    stop();
    const controller = new AbortController();
    active.value = controller;
    const { signal } = controller;
    const draft = message.value;
    const before = canRestore.value ? generated.value!.before : draft;
    const amend = amending();
    try {
      const target = aiTarget(readAiSettings());
      const prompt = await commitPrompt(files(), amend, signal);
      const reply = await api.askAi(target, prompt, signal);
      if (signal.aborted || draft !== message.value) return;
      const subject = commitSubject(reply);
      // 修正提交时保留原标题和正文，已有草稿不发送给模型。
      const text = amend && before.trim() ? before.trimEnd() + "\n\n" + subject : subject;
      generated.value = { before, text };
      message.value = text;
    } catch (e) {
      if (!signal.aborted) error.value = String(e);
    } finally {
      if (active.value === controller) active.value = undefined;
    }
  }

  watch([scope, automatic], ([next, enabled], [previous]) => {
    if (next !== previous) restore();
    else stop();
    if (enabled && available.value && !message.value.trim()) {
      timer = setTimeout(generate, 700);
    }
  });
  watch(available, value => { if (!value) stop(); });
  watch(() => state.visible, visible => { if (!visible) automatic.value = false; });
  onScopeDispose(stop);

  return { automatic, available, excluded, generating, error, canRestore, generate, stop, edited, restore };
}
