<script setup lang="ts">
import { computed, onMounted, reactive, shallowRef, toRef, useTemplateRef } from "vue";
import { invoke } from "@tauri-apps/api/core";
import {
  Box, Check, CircleAlert, Copy, Folder, KeyRound, Link2, LockKeyhole,
  GitBranch, Layers, PanelsTopLeft, Play, Plug, PlugZap, ShieldCheck, Square, X,
} from "lucide-vue-next";
import { isTauriRuntime } from "../api/tauri";
import {
  clearSavedApproval, clientConfig, loadMcpPreferences, mcpUrl, saveMcpPreferences, validMcpPort,
  type McpClient, type McpPreferences, type McpStatus,
} from "../utils/mcp";

const dialog = useTemplateRef<HTMLDialogElement>("dialog");
const running = shallowRef<McpStatus | null>(null);
const saved = shallowRef(loadMcpPreferences(localStorage));
const { autoStart: _autoStart, ...initial } = saved.value;
const draft = reactive<McpStatus>(initial);
const port = toRef(draft, "port");
const busy = shallowRef(false);
const error = shallowRef("");
const feedback = shallowRef("");
const validPort = computed(() => validMcpPort(port.value));
const clients = [
  { name: "Codex", file: "config.toml" },
  { name: "WorkBuddy", file: "mcp.json" },
] as const;
const permissions = [
  {
    name: "项目和配置文件", icon: Folder, key: "allowProjects",
    read: "查看项目列表和文件信息",
    manage: "可新建、重命名项目和读写配置。\n删除项目会永久移除整个目录（含 .env）。",
  },
  {
    name: "容器和 Compose 服务", icon: Box, key: "allowControl",
    read: "查看本机容器和日志",
    manage: "可启停本机容器、拉取项目镜像或重新部署服务。",
  },
  {
    name: "镜像、数据卷和网络", icon: Layers, key: "allowResources",
    read: "查看镜像、数据卷和网络",
    manage: "可拉取镜像、删除闲置资源。删除数据卷会永久丢失数据。",
  },
  {
    name: "Git 版本管理", icon: GitBranch, key: "allowGit",
    read: "不开放 Git 工具", manage: "可查看历史和差异，提交、推送、切换或重置分支。",
  },
  {
    name: "工作区和高级操作", icon: PanelsTopLeft, key: "allowDesktop",
    read: "不开放桌面操作", manage: "可操作面板、布局和设置，使用已授权项目和 Docker 的高级功能。",
  },
] as const;

function remember(next: McpPreferences) {
  try {
    saveMcpPreferences(localStorage, next);
    saved.value = next;
  } catch {
    error.value = "无法保存 MCP 设置，下次启动时可能仍使用原设置。";
  }
}

function applyStatus(status: McpStatus | null) {
  running.value = status;
  if (status) {
    Object.assign(draft, status);
    remember({ ...status, autoStart: saved.value.autoStart });
  } else clearSavedApproval();
}

async function refresh() {
  applyStatus(await invoke<McpStatus | null>("mcp_status"));
}

async function changeService(action: "start" | "stop" | "refresh") {
  if (busy.value) return;
  busy.value = true;
  error.value = feedback.value = "";
  try {
    if (action === "start") {
      if (!validPort.value) throw new Error("请输入 1024 至 65535 之间的端口号");
      applyStatus(await invoke<McpStatus>("start_mcp", {
        options: { ...draft },
      }));
    } else if (action === "stop") {
      await invoke("stop_mcp");
      applyStatus(null);
    } else {
      await refresh();
    }
  } catch (e) {
    error.value = String(e);
    applyStatus(null);
    if (action !== "refresh") await refresh().catch(() => {});
  } finally {
    busy.value = false;
  }
}

onMounted(async () => {
  if (!isTauriRuntime()) return;
  await changeService("refresh");
  if (!error.value && !running.value && saved.value.autoStart) await changeService("start");
});

function open() {
  feedback.value = "";
  dialog.value?.showModal();
  if (!isTauriRuntime()) {
    error.value = "请在 DockForge 桌面版中启动本机服务";
  } else if (!error.value) {
    void changeService("refresh");
  }
}

function setAutoStart(event: Event) {
  const input = event.target as HTMLInputElement;
  remember({ ...saved.value, autoStart: input.checked });
  input.checked = saved.value.autoStart;
}

async function copy(target: McpClient | "url" | "token") {
  const status = running.value;
  if (!status || busy.value) return;
  busy.value = true;
  feedback.value = error.value = "";
  try {
    let content = mcpUrl(status.port);
    if (target !== "url") {
      const token = await invoke<string>("mcp_access_token", { options: status });
      content = target === "token" ? token : clientConfig(target, status.port, token);
    }
    await navigator.clipboard.writeText(content);
    feedback.value = target === "url" ? "已复制服务地址" : target === "token"
      ? "已复制访问令牌" : `已复制 ${target} 配置，请合并到客户端的配置文件中`;
  } catch (e) {
    error.value = `复制失败，${String(e)}`;
  } finally {
    busy.value = false;
  }
}
function configure(autoStart: boolean) {
  remember({ ...saved.value, autoStart });
  if (saved.value.autoStart !== autoStart) throw new Error("无法保存自动启动设置");
}

function scheduleStop(restart: boolean, nextPort?: number) {
  if (busy.value || !running.value) throw new Error("MCP 服务未就绪");
  const current = running.value;
  // Let the current MCP response reach its client before closing its transport.
  window.setTimeout(async () => {
    if (running.value !== current || busy.value) return;
    await changeService("stop");
    if (restart && !running.value && !error.value) {
      port.value = nextPort ?? current.port;
      await changeService("start");
    }
  }, 600);
  return { scheduled: restart ? "restart" : "stop" };
}

defineExpose({ running, open, saved, configure, scheduleStop });
</script>

<template>
  <button class="btn-ghost btn-sm mcp-entry" title="MCP 服务与客户端配置" @click="open">
    <Plug :size="14" /> MCP
    <span class="dot" :class="{ ok: running, err: error && !running }" />
  </button>
  <dialog ref="dialog" class="modal-card mcp-dialog" aria-labelledby="mcp-title">
    <header class="service-header">
      <span class="service-icon"><PlugZap :size="21" aria-hidden="true" /></span>
      <div class="service-info">
        <div class="title-row">
          <h2 id="mcp-title">MCP 服务</h2>
          <span class="status" :class="{ live: running }" role="status">
            {{ running ? "运行中" : "已停止" }}
          </span>
        </div>
        <span class="hint">仅限本机 · Streamable HTTP</span>
      </div>
      <button v-if="running" class="service-action stop" :disabled="busy" @click="changeService('stop')">
        <Square :size="11" fill="currentColor" /> 停止服务
      </button>
      <button v-else class="service-action start" :disabled="busy || !validPort || !isTauriRuntime()" @click="changeService('start')">
        <Play :size="12" fill="currentColor" /> 启动服务
      </button>
      <button class="btn-ghost btn-icon close" aria-label="关闭" @click="dialog?.close()">
        <X :size="16" />
      </button>
    </header>

    <div class="settings">
      <div class="connection">
        <label class="port">
          监听端口
          <input v-model.number="port" type="number" min="1024" max="65535"
            :aria-invalid="!validPort" :disabled="busy || !!running" />
        </label>
        <label class="autostart" title="沿用上次成功启动时的端口和权限">
          随 DockForge 自动启动
          <input class="toggle" type="checkbox" role="switch" :checked="saved.autoStart"
            :disabled="busy" @change="setAutoStart" />
        </label>
      </div>

      <section aria-labelledby="permission-title">
        <div class="section-heading">
          <h3 id="permission-title">访问权限</h3>
          <span v-if="running" class="hint lock">
            <LockKeyhole :size="12" /> 停止服务后可修改端口和权限
          </span>
        </div>
        <div class="permission-list">
          <label v-for="item in permissions" :key="item.name" class="permission">
            <component :is="item.icon" :size="18" class="scope-icon" aria-hidden="true" />
            <span class="permission-text">
              <span>{{ item.name }}</span>
              <span class="hint" :class="{ warning: draft[item.key] }">
                {{ draft[item.key] ? item.manage : item.read }}
              </span>
            </span>
            <span class="scope-state">{{ draft[item.key] ? "可管理" : item.key === "allowGit" || item.key === "allowDesktop" ? "关闭" : "只读" }}</span>
            <input v-model="draft[item.key]" class="toggle" type="checkbox" role="switch"
              :aria-label="'允许管理' + item.name" :disabled="busy || !!running" />
          </label>
        </div>
      </section>

      <section aria-labelledby="clients-title">
        <div class="section-heading">
          <h3 id="clients-title">客户端接入</h3>
          <button class="btn-ghost btn-sm token" :disabled="busy || !running" @click="copy('token')">
            <KeyRound :size="13" /> 复制令牌
          </button>
        </div>
        <div class="endpoint">
          <Link2 :size="16" aria-hidden="true" />
          <code>{{ validPort ? mcpUrl(port) : "请输入有效端口" }}</code>
          <button class="btn-ghost btn-icon" aria-label="复制地址" title="复制地址"
            :disabled="busy || !running" @click="copy('url')">
            <Copy :size="14" />
          </button>
        </div>
        <div class="clients">
          <button v-for="client in clients" :key="client.name" class="client"
            :aria-label="'复制 ' + client.name + ' 配置'" :title="'复制 ' + client.name + ' 配置'"
            :disabled="busy || !running" @click="copy(client.name)">
            <span>{{ client.name }}</span>
            <span class="filename">{{ client.file }}</span>
            <Copy :size="14" />
          </button>
        </div>
      </section>
    </div>

    <footer aria-live="polite" class="notice hint" :class="{ failure: error || !validPort, success: feedback }">
      <CircleAlert v-if="error || !validPort" :size="14" />
      <Check v-else-if="feedback" :size="14" />
      <ShieldCheck v-else :size="15" />
      {{ error || (!validPort ? "端口号应为 1024 至 65535 之间的整数。" : feedback)
        || (running ? "配置包含访问令牌，请妥善保管。更改端口或权限后请重新复制。" : "启动后可复制客户端配置。退出 DockForge 时服务自动停止。") }}
    </footer>
  </dialog>
</template>

<style scoped>
.mcp-dialog {
  --primary: #e5e7eb;
  --secondary: #a4a9b3;
  --line: #414449;
  width: 512px;
  max-height: 92vh;
  overflow-y: auto;
  padding: 0;
  color: var(--primary);
  background: #27292d;
  border: 1px solid var(--border-strong);
  border-radius: 12px;
  box-shadow: 0 18px 64px #0008, 0 2px 8px #0003;
}
.mcp-dialog::backdrop { background: rgb(7 9 13 / 60%); }
.service-header { position: sticky; top: 0; z-index: 1; }
.mcp-dialog :focus-visible { outline: 2px solid #78a5fa; outline-offset: 2px; }
.mcp-entry, .service-header, .title-row, .connection, .port, .autostart, .section-heading,
.lock, .permission, .endpoint, .notice { display: flex; align-items: center; gap: 8px; }
.service-header {
  padding: 16px 16px 16px 20px;
  background: var(--bg-panel);
  border-bottom: 1px solid var(--line);
  gap: 12px;
}
.service-icon {
  display: grid;
  place-items: center;
  width: 38px;
  height: 38px;
  border-radius: 10px;
  color: #90b7ff;
  background: #303e57;
}
.service-info { flex: 1; }
.title-row { margin-bottom: 2px; }
h2, h3 { margin: 0; font-weight: 600; }
h2 { font-size: 16px; line-height: 22px; }
h3 { font-size: 13px; }
.hint, .scope-state { font-size: 12px; color: var(--secondary); }
.status {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 11px;
  font-weight: 500;
  line-height: 19px;
  border-radius: 10px;
  padding: 0 7px;
  color: #b6bac1;
  background: #393b40;
}
.status::before { content: ""; width: 6px; height: 6px; border-radius: 50%; background: currentColor; }
.status.live { color: #80d4a1; background: #253e34; }
.service-action { height: 30px; padding: 0 11px; font-size: 12px; font-weight: 500; }
.start { background: var(--accent); color: #fff; border-color: transparent; }
.start:hover:not(:disabled) { background: #447ff3; }
.stop { background: #e56a6e10; color: #ff9b9d; border-color: #75474e; }
.stop:hover:not(:disabled) { background: #e56a6e29; border-color: var(--danger); }
.close { color: var(--text); }
.settings { padding: 16px 20px 18px; display: grid; gap: 17px; }
.connection, .section-heading { justify-content: space-between; }
.port input {
  width: 82px;
  height: 30px;
  font: 13px var(--font-mono);
  background: var(--bg-root);
  border-color: var(--line);
  color: var(--primary);
}
.port input:disabled { color: var(--text); cursor: not-allowed; }
.port input[aria-invalid="true"] { border-color: var(--danger); }
.autostart { font-size: 12px; color: #c7cbd2; }
.toggle[type="checkbox"] {
  appearance: none;
  position: relative;
  flex-shrink: 0;
  width: 30px;
  height: 17px;
  border-radius: 12px;
  background: #51555e;
  transition: background-color .15s ease;
}
.toggle::after {
  position: absolute;
  content: "";
  top: 3px;
  left: 3px;
  width: 11px;
  height: 11px;
  border-radius: 50%;
  background: #fff;
  transition: transform .15s ease;
}
.toggle:checked { background: var(--accent); }
.toggle:checked::after { transform: translateX(13px); }
.toggle:disabled { opacity: .65; }
.autostart, .permission { cursor: pointer; }
.autostart:has(:disabled), .permission:has(:disabled), .toggle:disabled { cursor: not-allowed; }
.section-heading { min-height: 22px; margin-bottom: 8px; }
.lock { font-size: 11.5px; gap: 5px; }
.permission-list { background: #212327; border: 1px solid var(--line); border-radius: 8px; overflow: hidden; }
.permission { padding: 11px 13px; gap: 10px; }
.permission + .permission { border-top: 1px solid var(--border); }
.permission:hover:not(:has(:disabled)) { background: var(--bg-panel-alt); }
.scope-icon { color: #83abf6; flex-shrink: 0; }
.permission:first-child .scope-icon { color: #e4b972; }
.permission-text { flex: 1; display: grid; gap: 2px; }
.warning { color: #ecc078; white-space: pre-line; }
.token.btn-sm { margin: -2px -6px -2px 0; padding: 0 6px; color: #89b3ff; }
.endpoint {
  padding: 5px 6px 5px 12px;
  border-radius: 7px;
  border: 1px solid var(--line);
  background: var(--bg-root);
  color: var(--secondary);
}
.endpoint code { flex: 1; color: #d6dbe4; font: 12.5px var(--font-mono); user-select: text; }
.clients { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; margin-top: 10px; }
.client { justify-content: flex-start; height: 35px; padding: 0 12px; gap: 8px; border-color: #494c54; }
.filename { color: var(--secondary); font: 11px var(--font-mono); }
.client svg { margin-left: auto; color: var(--text); }
.client:hover:not(:disabled) { background: #343f53; border-color: #5775a8; }
.notice {
  padding: 12px 20px;
  border-top: 1px solid var(--line);
  background: #242529;
  overflow-wrap: anywhere;
}
.notice svg { flex-shrink: 0; }
.notice.failure { color: #ff9b9d; }
.notice.success { color: #80d4a1; }
@media (max-width: 520px) {
  .filename, .service-icon { display: none; }
  .service-header, .settings, .notice { padding-inline: 14px; }
  .connection, .section-heading { flex-wrap: wrap; }
}
</style>
