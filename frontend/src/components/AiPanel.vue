<script setup lang="ts">
import { computed, nextTick, onActivated, onBeforeUnmount, ref, shallowRef, useTemplateRef, watch } from "vue";
import {
  ArrowUp, ChevronDown, CircleHelp, Copy, FileCode2, FileText, Logs, MessageSquarePlus, PanelRightClose,
  Paperclip, Plug, RotateCcw, Settings2, Sparkles, Square, X,
} from "lucide-vue-next";
import { api } from "../api/tauri";
import { useAiChat } from "../composables/useAiChat";
import type { TaskLogEvent } from "../types/dockforge";
import { canAttachFile, previewText, toolLabel, type Attachment } from "../utils/ai";
import type { McpStatus } from "../utils/mcp";
import { replyQuestion } from "../utils/promptSuggestions";
import AiReply from "./AiReply.vue";
import AiApprovalMenu from "./AiApprovalMenu.vue";
import AiPromptInput from "./AiPromptInput.vue";
import AiSettings from "./AiSettings.vue";

const props = defineProps<{
  mcp: McpStatus | null;
  settingsRequest: number;
  fileName: string;
  fileContent: string;
  containerId?: string;
  projectName: string | null;
  consoleLogs?: TaskLogEvent[];
}>();
const emit = defineEmits<{ close: []; openMcp: []; changed: [] }>();
const useTools = shallowRef(true);
const connected = computed(() => useTools.value && !!props.mcp);
const grants = computed(() => {
  const mcp = props.mcp;
  if (!mcp) return "未启动";
  return [mcp.allowProjects && "项目", mcp.allowControl && "容器", mcp.allowResources && "资源",
    mcp.allowGit && "Git", mcp.allowDesktop && "工作区"].filter(Boolean).join(" · ") || "只读";
});
const phases = { running: "调用中", done: "已完成", declined: "已取消", error: "未完成" };
const { settings, target, turns, prompt, attachment, approval, busy, send, stop, reset, configure, retry, skipQuestion } =
  useAiChat(() => connected.value ? props.mcp : null, () => emit("changed"));
const latest = computed(() => turns.value.at(-1));
const collapsed = shallowRef(false);
watch(latest, () => { collapsed.value = false; });
const question = computed(() => busy.value || collapsed.value ? undefined : replyQuestion(latest.value));
const questionOnly = computed(() => question.value && !question.value.body ? latest.value : undefined);
const editing = shallowRef(!!props.settingsRequest);
watch(() => props.settingsRequest, () => { if (!busy.value) editing.value = true; });
const preview = ref<Attachment>();
const loading = shallowRef(false);
const notice = shallowRef("");
const messages = useTemplateRef<HTMLElement>("messages");
const input = useTemplateRef<InstanceType<typeof AiPromptInput>>("input");
const fileAvailable = computed(() => canAttachFile(props.fileName) && !!props.fileContent);
const logsAvailable = computed(() => props.consoleLogs ? !!props.consoleLogs.length : !!(props.containerId || props.projectName));
const logLabel = computed(() => props.consoleLogs ? "控制台输出" : props.containerId
  ? "容器日志 · " + props.containerId.slice(0, 12) : "服务日志 · " + (props.projectName ?? "未选择项目"));
let follow = true;
let noticeTimer: number | undefined;

function flash(text: string) {
  notice.value = text;
  clearTimeout(noticeTimer);
  noticeTimer = window.setTimeout(() => notice.value = "", 3500);
}

async function copy(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    flash("已复制");
  } catch { flash("无法写入剪贴板，请手动复制"); }
}

function focus() {
  void nextTick(() => {
    input.value?.focus();
    if (messages.value && follow) messages.value.scrollTop = messages.value.scrollHeight;
  });
}

function onScroll() {
  const node = messages.value;
  if (node) follow = node.scrollHeight - node.clientHeight - node.scrollTop < 48;
}

watch(() => [turns.value.at(-1)?.answer, turns.value.at(-1)?.error, turns.value.at(-1)?.steps?.length, busy.value], () => {
  if (follow && messages.value) messages.value.scrollTop = messages.value.scrollHeight;
}, { flush: "post" });
onActivated(focus);
onBeforeUnmount(() => clearTimeout(noticeTimer));

function submit() {
  if (loading.value || busy.value || !prompt.value.trim()) return;
  follow = true;
  notice.value = "";
  void send();
  focus();
}

function dismiss(skip: boolean) {
  if (skip) {
    if (question.value?.options.includes(prompt.value)) prompt.value = "";
    skipQuestion(true);
  } else collapsed.value = true;
  focus();
}

function reopen() {
  collapsed.value = false;
  skipQuestion(false);
  focus();
}

async function attach(kind: "file" | "logs", suggestion?: string) {
  if (loading.value || busy.value) return;
  loading.value = true;
  try {
    let text: string;
    const name = kind === "file" ? props.fileName : logLabel.value;
    if (kind === "file") {
      if (!fileAvailable.value) return;
      text = props.fileContent;
    } else if (props.consoleLogs) {
      text = props.consoleLogs.slice(-80).map(item => item.line).join("\n");
    } else if (props.containerId) {
      text = await api.getContainerLogs(props.containerId, 80);
    } else if (props.projectName) {
      const lines = await api.getComposeProjectLogs(props.projectName, 80);
      text = lines.slice(-80).map(item => item.containerName + "  " + item.line).join("\n");
    } else return;
    if (!text.trim()) return flash("没有可附加的内容");
    preview.value = { name, text: previewText(text, kind === "logs") };
    if (suggestion && !prompt.value) prompt.value = suggestion;
  } catch (e) { flash(String(e)); }
  finally { loading.value = false; }
}

function finishPreview(add: boolean) {
  if (add && preview.value) attachment.value = { ...preview.value };
  preview.value = undefined;
  focus();
}
</script>

<template>
  <aside id="ai-panel" aria-label="AI 助手">
    <header>
      <Sparkles :size="16" class="spark" /><strong>AI 助手</strong>
      <button class="btn-icon btn-ghost" title="新对话" aria-label="新对话" :disabled="busy || loading || editing || !!preview"
        @click="reset(); notice = ''; focus()"><MessageSquarePlus :size="15" /></button>
      <button class="btn-icon btn-ghost" title="模型设置" aria-label="模型设置" :disabled="busy || loading || !!preview"
        :aria-pressed="editing" @click="editing = !editing"><Settings2 :size="16" /></button>
      <button class="btn-icon btn-ghost" title="收起 AI 助手" aria-label="收起 AI 助手" @click="$emit('close')">
        <PanelRightClose :size="15" />
      </button>
    </header>

    <AiSettings v-if="editing" :settings="settings" @close="editing = false; focus()"
      @saved="configure($event); editing = false; flash('模型设置已保存'); focus()" />
    <div v-else-if="preview" class="preview">
      <strong>{{ preview.name }}</strong>
      <span>请检查敏感信息，可直接编辑。点击发送后，附件会随对话发往 {{ target.baseUrl }}。</span>
      <textarea v-model="preview.text" spellcheck="false" aria-label="附件预览" maxlength="18000" />
      <div>
        <button @click="finishPreview(false)">取消</button>
        <button class="btn-primary" :disabled="!preview.text.trim()" @click="finishPreview(true)">确认附件</button>
      </div>
    </div>
    <template v-else>
      <div ref="messages" class="messages" @scroll="onScroll">
        <div v-if="!turns.length" class="welcome">
          <span class="mark"><Sparkles :size="24" /></span>
          <h3>有什么可以帮你？</h3>
          <span v-if="connected">{{ grants === "只读" ? "可查询本机资源，在权限设置中开启管理功能" :
            approval === "full" ? "当前对话可直接执行已授权的 MCP 操作" :
            approval === "assist" ? "自动批准常用操作，删除和敏感读取仍需确认" : "可查询本机资源，修改前由你确认" }}</span>
          <span v-else>检查配置、排查日志或编写 Compose 文件</span>
          <div class="suggestions">
            <button v-if="connected" @click="prompt = '列出当前项目和容器，帮我检查哪些服务没有正常运行。'; focus()">
              <Plug :size="15" /> 检查项目和容器状态
            </button>
            <button :disabled="!fileAvailable || loading" :title="fileAvailable ? fileName : '先打开 YAML 或 Dockerfile'"
              @click="attach('file', '请检查这份配置，指出可能导致启动失败的问题，并给出修改建议。')">
              <FileCode2 :size="15" /> 检查当前配置
            </button>
            <button :disabled="!logsAvailable || loading" :title="logLabel"
              @click="attach('logs', '请分析这些日志，找出最可能的原因，并列出验证步骤。')">
              <Logs :size="15" /> 分析最近日志
            </button>
            <button @click="prompt = '请帮我编写一份 compose.yaml，服务需求如下：'; focus()">
              <FileText :size="15" /> 编写 Compose 文件
            </button>
          </div>
        </div>

        <article v-for="(turn, i) in turns" :key="i">
          <div class="question">
            <span v-if="turn.attachment"><Paperclip :size="12" />{{ turn.attachment.name }}</span>
            {{ turn.question }}
          </div>
          <div v-if="turn !== questionOnly || turn.steps?.length" class="byline">
            <Sparkles :size="14" class="spark" /> DockForge
            <button v-if="turn.answer && turn !== questionOnly" class="btn-icon btn-ghost" title="复制回复" aria-label="复制回复"
              @click="copy(turn.answer)"><Copy :size="13" /></button>
          </div>
          <div v-for="step in turn.steps" :key="step.id" class="tool-step" :class="step.phase">
            <Plug :size="13" />{{ toolLabel(step.name) }}<span>{{ phases[step.phase] }}</span>
          </div>
          <AiReply v-if="turn.answer && turn !== questionOnly" :answer="turn === latest && question ? question.body : turn.answer" @copy="copy" />
          <button v-if="turn === latest && !busy && !question && turn.options?.length && !turn.error && !turn.stopped"
            class="btn-ghost btn-sm reopen" @click="reopen"><CircleHelp :size="14" />{{ turn.skipped ? "重新回答" : "展开问题" }}</button>
          <div v-if="turn.error" class="error" role="alert">{{ turn.error }}</div>
          <span v-else-if="turn.stopped" class="subtle">已停止生成</span>
          <span v-else-if="busy && !turn.answer && i === turns.length - 1" class="waiting" role="status">正在思考…</span>
          <div v-if="i === turns.length - 1 && !busy && (turn.error || turn.stopped) && !turn.steps?.length" class="retry">
            <button class="btn-ghost btn-sm" :disabled="!!prompt || !!attachment" @click="follow = true; retry()">
              <RotateCcw :size="13" />重试
            </button>
            <button v-if="turn.error" class="btn-ghost btn-sm" @click="editing = true">模型设置</button>
          </div>
        </article>
      </div>
      <div v-if="notice || loading" class="notice" role="status">{{ loading ? "正在读取日志…" : notice }}</div>
      <div class="mcp-row">
        <button class="btn-ghost btn-sm" :aria-pressed="connected" :disabled="busy"
          :title="!mcp ? '打开 MCP 设置' : connected ? '本机查询结果会发送给当前模型。点击切换为普通对话' : '允许当前模型调用本机 MCP'"
          @click="mcp ? useTools = !useTools : emit('openMcp')">
          <span class="dot" :class="{ ok: connected }" />MCP
          <span>{{ mcp && !useTools ? '已关闭' : grants }}</span>
        </button>
        <button class="btn-ghost btn-icon" aria-label="权限设置" title="MCP 权限设置" :disabled="busy" @click="emit('openMcp')">
          <Settings2 :size="14" />
        </button>
        <AiApprovalMenu v-if="connected" v-model="approval" :disabled="busy" />
      </div>
      <div class="composer" :class="{ answering: question }">
        <div v-if="attachment" class="attached">
          <button class="btn-ghost btn-sm" title="预览附件" @click="preview = { ...attachment }">
            <Paperclip :size="12" /><span>{{ attachment.name }}</span>
          </button>
          <button class="btn-ghost btn-icon" aria-label="移除附件" @click="attachment = undefined"><X :size="13" /></button>
        </div>
        <AiPromptInput ref="input" v-model="prompt" :turns="turns" :project="projectName" :file="fileName"
          :question="question" :loading="loading" @submit="submit" @dismiss="dismiss" @copy="copy" />
        <div class="controls">
          <button class="btn-ghost btn-icon" aria-label="附加当前文件" :title="fileAvailable ? '附加 ' + fileName : '先打开 YAML 或 Dockerfile'"
            :disabled="!fileAvailable || loading || busy" @click="attach('file')"><FileCode2 :size="15" /></button>
          <button class="btn-ghost btn-icon" aria-label="附加日志" :title="'附加' + logLabel"
            :disabled="!logsAvailable || loading || busy" @click="attach('logs')"><Logs :size="16" /></button>
          <button class="btn-ghost btn-sm model" :title="target.baseUrl" :disabled="busy || loading" @click="editing = true">
            <span>{{ target.model }}</span><ChevronDown :size="13" />
          </button>
          <button v-if="busy" class="send" title="停止生成" aria-label="停止生成" @click="stop">
            <Square :size="12" fill="currentColor" />
          </button>
          <button v-else-if="!question" class="send" title="发送 (Enter)" aria-label="发送" :disabled="!prompt.trim() || loading" @click="submit">
            <ArrowUp :size="17" />
          </button>
        </div>
      </div>
    </template>
  </aside>
</template>

<style scoped>
#ai-panel {
  grid-area: 2 / 3;
  display: flex;
  flex-direction: column;
  margin: 0 var(--panel-gap) var(--panel-gap) 0;
  min-width: 0;
  overflow: hidden;
  background: var(--bg-root);
  border-radius: 10px;
}
header, .byline, .controls, .attached, .question span, .preview > div { display: flex; align-items: center; gap: 5px; }
header { min-height: 39px; border-bottom: 1px solid var(--border); padding: 0 8px 0 14px; gap: 3px; }
header strong { flex: 1; margin-left: 5px; font-weight: 600; color: #e3e6ec; }
header button[aria-pressed="true"] { background: var(--bg-active); }
.spark, .suggestions svg { color: #8db6fc; }
.messages { flex: 1; min-height: 0; overflow: auto; padding: 13px 15px; user-select: text; }
.welcome { display: flex; min-height: 100%; flex-direction: column; align-items: center; justify-content: center; padding-bottom: 9%; color: #9ca2ab; font-size: 12px; }
.mark { display: grid; place-items: center; height: 46px; width: 46px; border-radius: 14px; color: #a1c4ff; background: linear-gradient(145deg, #24385b, #2d2b42); }
h3 { font-size: 16px; font-weight: 600; margin: 14px 0 5px; color: #e1e5ed; }
.suggestions { display: grid; width: min(100%, 268px); gap: 7px; margin-top: 23px; }
.suggestions button { padding: 10px 12px; gap: 10px; font-size: 13px; border-radius: 8px; background: #222427; color: #ccd1db; justify-content: start; }
.suggestions button:hover:not(:disabled) { background: var(--bg-panel-alt); }
article { margin-bottom: 24px; }
.question { width: fit-content; max-width: 95%; margin: 2px 0 13px auto; background: #263653; color: #e4ecff; padding: 9px 12px; border-radius: 10px 10px 2px 10px; white-space: pre-wrap; overflow-wrap: anywhere; line-height: 1.65; }
.question span { color: #9cbeff; font-size: 11.5px; margin-bottom: 3px; }
.byline { font-size: 12px; height: 26px; margin-bottom: 4px; font-weight: 600; color: #a9c9ff; }
.byline button { margin-left: auto; color: var(--text-muted); }
.error, .preview, .notice { overflow-wrap: anywhere; line-height: 1.65; }
.error { color: #f5aaa4; }
.retry { margin-top: 5px; color: #91baff; }
.reopen { margin-top: 9px; border-color: var(--border-strong); color: #b6d2ff; }
.subtle, .waiting { font-size: 12px; color: #a9afb9; }
.mcp-row, .tool-step { display: flex; align-items: center; font-size: 12px; gap: 6px; color: #a8b2c0; }
.mcp-row { justify-content: space-between; padding: 5px 9px 0; }
.mcp-row button:first-child { min-width: 0; margin-right: auto; }
.mcp-row .btn-icon { flex: none; color: #94bafa; }
.mcp-row button span:last-child { overflow: hidden; text-overflow: ellipsis; }
.tool-step { margin: 4px 0 8px; padding: 6px 9px; background: #24272c; border-radius: 6px; }
.tool-step span { margin-left: auto; color: #e2b977; }
.tool-step.done span { color: #87cf9b; }
.tool-step.error span { color: #ffa6a6; }
.notice { font-size: 12px; padding: 4px 13px 0; color: #c4d7f7; }
.composer { padding: 7px; background: #232529; border: 1px solid #444850; margin: 10px 12px 12px; border-radius: 11px; }
.composer:focus-within { border-color: #5478b5; }
.composer.answering { display: flex; flex-direction: column; min-height: 0; margin: 3px 9px 9px; padding: 0; border: 0; background: transparent; }
.answering .controls { order: -1; margin: 0 0 5px; }
.answering .attached { margin: 0 0 6px; }
.controls { gap: 2px; }
.controls button { flex-shrink: 0; }
.controls .model { flex-shrink: 1; min-width: 0; padding: 0 6px; color: #b5c5e0; }
.model span, .attached span { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.controls .send { margin-left: auto; width: 28px; height: 28px; padding: 0; border-radius: 8px; background: var(--accent); border: none; color: white; }
.send:hover:not(:disabled) { background: #538bfa; }
.attached { background: #29374e; color: #b5d3ff; width: fit-content; max-width: 100%; margin-bottom: 4px; border-radius: 6px; }
.attached button:first-child { min-width: 0; }
.preview { display: flex; flex: 1; flex-direction: column; padding: 15px; gap: 11px; min-height: 0; }
.preview span { color: #e6be8a; font-size: 12px; }
.preview textarea { flex: 1; min-height: 0; resize: none; font: 12px/1.6 var(--font-mono); background: var(--bg-panel); }
.preview > div { justify-content: flex-end; }
</style>
