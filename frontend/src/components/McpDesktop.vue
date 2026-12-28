<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, shallowRef, useTemplateRef } from "vue";
import { ShieldCheck } from "lucide-vue-next";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { isTauriRuntime } from "../api/tauri";
import catalog from "../mcp/actions.json";
import { dispatch, isAction, validateAction, type Desktop, type Params } from "../mcp/registry";
import { toolLabel } from "../utils/ai";

const props = defineProps<{ desktop: Desktop }>();
type Request = {
  id: string; action: string; params: Params; execute: boolean;
  internal: boolean; automatic: boolean; imageCount: number;
};
const pending = shallowRef<Request>();
const modal = useTemplateRef<HTMLDialogElement>("approval");
const unlisten: UnlistenFn[] = [];

function dismiss(id: string) {
  if (pending.value?.id !== id) return;
  pending.value = undefined;
  modal.value?.close();
}

async function finish(id: string, result?: unknown, error?: string) {
  try {
    await invoke("finish_mcp_request", { id, result: result ?? null, error });
  } catch { /* The caller timed out or stopped the service. */ }
}

function canAllowImages(request: Request) {
  return request.internal && !request.execute && request.action === "remove_resource" &&
    request.params.kind === "image" && request.imageCount > 1;
}

async function decide(request: Request, approved: boolean, allowImages = false) {
  const { action, id, params } = request;
  dismiss(id);
  if (!approved) return finish(id, null, "用户已拒绝本次操作，不得重试");
  try {
    await invoke("claim_mcp_request", { id });
    const result = request.execute ? await dispatch(props.desktop, action, params) :
      allowImages && canAllowImages(request) ? { allowImages: true } : null;
    await finish(id, result);
  } catch (e) {
    await finish(id, null, String(e));
  }
}

async function receive(request: Request) {
  try {
    if (request.execute) {
      if (!isAction(request.action)) throw new Error("未知桌面操作");
      validateAction(request.action, request.params);
      if (catalog[request.action].confirm === false || (request.internal && request.automatic)) return decide(request, true);
    }
    pending.value = request;
    await nextTick();
    if (pending.value === request) modal.value?.showModal();
  } catch (e) {
    dismiss(request.id);
    await finish(request.id, null, String(e));
  }
}

onMounted(async () => {
  if (!isTauriRuntime()) return;
  unlisten.push(await listen<string>("dockforge://mcp-dismiss", e => dismiss(e.payload)));
  unlisten.push(await listen<Request>("dockforge://mcp-request", e => void receive(e.payload)));
});
onBeforeUnmount(() => {
  for (const stop of unlisten) stop();
  if (pending.value) void decide(pending.value, false);
});
</script>

<template>
  <dialog ref="approval" class="modal-card request" aria-labelledby="request-title"
    @cancel.prevent="pending && decide(pending, false)">
    <template v-if="pending">
      <header class="modal-header"><ShieldCheck :size="16" />{{ pending.internal ? "AI 助手" : "外部 MCP" }}操作确认</header>
      <div class="modal-body">
        <strong id="request-title">{{ toolLabel(pending.action) }}</strong>
        <div class="hint">请核对目标和完整参数。操作结果会返回给发起请求的客户端或 AI 模型。</div>
        <div v-if="pending.action === 'delete_project'" class="warning">将永久删除整个项目目录，包括 .env 和子目录。</div>
        <div v-if="pending.action === 'remove_resource' && pending.params.kind === 'volume'" class="warning">数据卷中的所有数据都将永久丢失。</div>
        <div v-if="canAllowImages(pending)" class="batch">
          当前有 {{ pending.imageCount }} 张无标签且未被容器引用的镜像。选择本轮允许后，助手可按你的要求删除其中的镜像，直至本次回复结束。带标签镜像、卷和网络仍需单独批准。
        </div>
        <div v-if="pending.action === 'docker.container' && pending.params.action === 'remove'" class="warning">
          移除容器将删除其可写层。{{ pending.params.removeVolumes ? "同时移除关联的匿名卷。" : "" }}
        </div>
        <dl>
          <template v-for="(value, name) in pending.params" :key="name">
            <dt>{{ name }}</dt><dd>{{ typeof value === 'string' ? value : JSON.stringify(value, null, 2) }}</dd>
          </template>
        </dl>
      </div>
      <footer class="modal-footer">
        <button @click="decide(pending, false)">拒绝</button>
        <button v-if="canAllowImages(pending)" @click="decide(pending, true, true)">本轮允许清理无标签镜像</button>
        <button class="btn-primary" @click="decide(pending, true)">仅允许本次</button>
      </footer>
    </template>
  </dialog>
</template>

<style scoped>
.request { width: 540px; max-height: 85vh; padding: 0; color: var(--text); }
.request:not([open]) { display: none; }
.request[open] { display: flex; flex-direction: column; }
.modal-header, .modal-footer { flex-shrink: 0; }
.request::backdrop { background: #090a0cb0; }
.modal-header { justify-content: flex-start; gap: 7px; }
.modal-body { overflow: auto; }
strong { color: #eef1f7; font-size: 15px; }
.hint { color: #a9afba; line-height: 1.65; }
.warning { color: #ffc18b; }
.batch { color: #c3d9fa; background: #253144; border-radius: 6px; padding: 9px 12px; font-size: 12px; line-height: 1.65; }
.modal-footer { flex-wrap: wrap; }
dl { margin: 0; background: var(--bg-root); border-radius: 7px; padding: 0 13px; }
dt { color: #91b8ff; padding-top: 9px; font-size: 12px; }
dd { padding: 3px 0 9px; margin: 0; white-space: pre-wrap; overflow-wrap: anywhere; font: 12px/1.65 var(--font-mono); user-select: text; }
</style>
