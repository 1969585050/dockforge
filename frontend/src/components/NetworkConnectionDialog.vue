<script setup lang="ts">
import { computed, onMounted, shallowRef, useTemplateRef, watch } from "vue";
import { Box, FileCode2, Network, Unlink2, X } from "lucide-vue-next";
import { api } from "../api/tauri";
import type { DockerOverview, NetworkConnectionRequest, StackSummary } from "../types/dockforge";
import { editComposeNetwork, composeFilesForConnection } from "../utils/composeNetwork";
import { attached, connectionProblem, connectionTargets, type NetworkDrop } from "../utils/networkTopology";

const props = defineProps<{
  target: NetworkDrop;
  overview: DockerOverview;
  stacks: StackSummary[];
  dirtyFile?: string;
  blocked: boolean;
}>();
const emit = defineEmits<{
  close: [];
  updated: [message: string, file?: { project: string; file: string }];
  failed: [message: string];
  refresh: [];
}>();
const busy = defineModel<boolean>("busy", { required: true });
const panel = useTemplateRef<HTMLDialogElement>("panel");
const container = computed(() => props.overview.containers.find(c => c.id === props.target.containerId));
const peer = computed(() => props.overview.containers.find(c => c.id === props.target.peerId));
const disconnect = computed(() => !!props.target.disconnect);
const title = computed(() => disconnect.value ? "移除网络连接" : "加入网络");
const choices = computed(() => connectionTargets(props.overview, props.target));
const networkId = shallowRef(props.target.networkId ?? (choices.value.length === 1 ? choices.value[0].id : ""));
const network = computed(() => choices.value.find(n => n.id === networkId.value));
const connected = computed(() => !!container.value && !!network.value && attached(container.value, network.value));
const project = computed(() => container.value?.composeProject);
const service = computed(() => container.value?.composeService);
const files = computed(() => container.value && project.value ? composeFilesForConnection(container.value, props.stacks) : []);
const direct = disconnect.value && !!props.target.networkId && files.value.length <= 1;
const file = shallowRef(files.value.length === 1 ? files.value[0] : "");
const original = shallowRef<string>();
const error = shallowRef("");
const loading = shallowRef(false);
const problem = computed(() => {
  if (!props.overview.connected || !container.value) return "Docker 已断开或容器已移除，请刷新。";
  if (props.blocked) return "请等待当前任务完成。";
  if (!choices.value.length) return connectionProblem(container.value) ||
    (disconnect.value ? "没有可移除的连接，请检查拓扑。" : "没有可加入的网络，请检查拓扑。");
  if (networkId.value && !network.value) return "网络已变化，请刷新拓扑。";
  if (!project.value && !service.value) return "";
  if (!project.value || !service.value) return "Compose 项目或服务标签缺失，无法确定同步目标。";
  if (network.value && props.overview.networks.filter(n => n.name === network.value?.name).length > 1) {
    return "Docker 中有多个同名网络，无法在 Compose 中唯一指定目标。";
  }
  if (!files.value.length) return "项目库中找不到对应的 Compose 文件，请先导入该项目。";
  if (file.value && !files.value.includes(file.value)) return "项目文件已变化，请重新选择。";
  if (props.dirtyFile?.replaceAll("\\", "/").toLowerCase() === (project.value + "/" + file.value).toLowerCase()) {
    return "该 Compose 文件有未保存的编辑，请先保存。";
  }
  return "";
});

watch([project, file, problem], async ([stack, path, reason], _, cleanup) => {
  let stale = false;
  cleanup(() => { stale = true; });
  error.value = "";
  original.value = undefined;
  loading.value = false;
  if (!stack || !path || reason) return;
  loading.value = true;
  try {
    const content = await api.readStackFile(stack, path);
    if (!stale) original.value = content;
  } catch (e) {
    if (!stale) error.value = String(e);
  } finally {
    if (!stale) loading.value = false;
  }
}, { immediate: true });
watch(networkId, () => { if (original.value !== undefined || !project.value) error.value = ""; });
const plan = computed(() => {
  if (!project.value || !service.value || original.value === undefined || !network.value || problem.value) return;
  try {
    return editComposeNetwork(original.value, project.value, service.value, network.value, disconnect.value);
  } catch (e) {
    return { error: e instanceof Error ? e.message : String(e) };
  }
});
const change = computed(() => plan.value && "content" in plan.value ? plan.value : undefined);
const changed = computed(() => !!change.value && change.value.content !== original.value);
const warning = computed(() => problem.value || error.value || (plan.value && "error" in plan.value ? plan.value.error : ""));
const ready = computed(() => !busy.value && !loading.value && !warning.value && !!network.value &&
  (!project.value || !!change.value) && (disconnect.value ? connected.value : !connected.value || changed.value));
const action = computed(() => {
  if (busy.value) return "处理中…";
  if (disconnect.value) return changed.value ? "移除并同步" : "移除连接";
  return connected.value ? "同步 Compose" : changed.value ? "加入并同步" : "加入网络";
});

async function submit() {
  const c = container.value, n = network.value;
  if (!ready.value || !c || !n) return;
  const request: NetworkConnectionRequest = { containerId: c.id, networkId: n.id, networkName: n.name, disconnect: disconnect.value };
  if (project.value && service.value && change.value && original.value !== undefined) {
    request.compose = { stack: project.value, service: service.value, file: file.value, original: original.value, content: change.value.content };
  }
  busy.value = true;
  const sync = changed.value && request.compose ? { project: request.compose.stack, file: request.compose.file } : undefined;
  try {
    const updated = await api.updateNetworkConnection(request);
    const status = request.disconnect ? " 已断开 " : updated ? " 已加入 " : " 已连接 ";
    const detail = change.value?.last ? "，已同步 Compose，重新部署后网络模式为 none" : sync ? "，已同步 Compose" : "";
    emit("updated", c.name + status + n.name + detail, sync);
  } catch (e) {
    if (direct) emit("failed", String(e));
    else error.value = String(e);
    emit("refresh");
  } finally {
    busy.value = false;
  }
}
onMounted(() => {
  if (!direct) return panel.value?.showModal();
  // 连线上已明确容器和网络。文件唯一时直接执行，读取和校验仍与对话框共用。
  const prepared = computed(() => warning.value || (ready.value ? true : undefined));
  watch(prepared, result => {
    if (result === true) void submit();
    else if (result) emit("failed", result);
  }, { immediate: !!prepared.value, once: true });
});
</script>

<template>
  <dialog v-if="!direct" ref="panel" class="modal-card" role="dialog" :aria-label="title" @cancel.prevent="!busy && emit('close')">
    <form @submit.prevent="submit">
      <header class="modal-header">
        <Unlink2 v-if="disconnect" :size="16" /><Network v-else :size="16" />{{ title }}
        <button class="btn-ghost btn-icon" title="关闭" type="button" :disabled="busy" @click="emit('close')"><X :size="15" /></button>
      </header>
      <div class="modal-body">
        <strong class="entity"><Box :size="15" />{{ container?.name }}</strong>
        <label class="field">
          <span>{{ peer ? "与 " + peer.name + " 共享的网络" : "目标网络" }}</span>
          <select v-model="networkId" aria-label="目标网络" :disabled="busy || !!target.networkId">
            <option disabled value="">{{ disconnect ? "请选择要断开的网络" : "请选择要加入的网络" }}</option>
            <option v-for="n in choices" :key="n.id" :value="n.id">{{ n.name }} · {{ n.subnets?.join(", ") || n.shortId }}</option>
          </select>
        </label>
        <section v-if="project" class="compose">
          <strong class="entity"><FileCode2 :size="15" />同步 Compose · {{ project }} / {{ service }}</strong>
          <select v-if="files.length > 1" v-model="file" aria-label="Compose 文件" :disabled="busy">
            <option disabled value="">选择包含该服务的配置文件</option>
            <option v-for="f in files" :key="f" :value="f">{{ f }}</option>
          </select>
          <span v-else-if="file">项目库文件　{{ project }}/{{ file }}</span>
          <span v-if="loading">正在读取配置…</span>
          <span v-else-if="change && disconnect">{{ changed ? "从服务中移除网络 " + change.key + "，保留顶层网络声明" : "服务未配置此网络，无需修改文件" }}</span>
          <span v-else-if="change">{{ !changed ? "配置已包含此网络" :
            (change.external ? "声明并加入外部网络 " : "加入已声明的网络 ") + change.key }}</span>
          <span v-if="change?.last" class="risk">这是该服务的最后一个网络。将写入 network_mode: none，重新部署后服务将没有网络连接。</span>
        </section>
        <span v-if="warning" role="alert">{{ warning }}</span>
        <span v-else-if="disconnect" class="risk">只断开所选容器，保留网络和其他容器。依赖此连接的通信会中断。{{ project ? "后续部署按服务配置生效。" : "" }}</span>
        <span v-else-if="connected && !changed && change">容器和 Compose 已同步，无需重复加入。</span>
        <span v-else class="hint">保留现有网络，不重启容器。{{ project ? "本次只连接选中的容器，后续部署按服务配置生效。" : "独立容器仅更新 Docker 连接。" }}</span>
      </div>
      <footer class="modal-footer">
        <button type="button" :disabled="busy" @click="emit('close')">取消</button>
        <button class="btn-primary" :class="{ destructive: disconnect }" :disabled="!ready">{{ action }}</button>
      </footer>
    </form>
  </dialog>
</template>

<style scoped>
dialog { padding: 0; background: var(--bg-root); color: var(--text); width: 450px; }
dialog::backdrop { background: #05080eb3; }
.modal-header, .entity { display: flex; align-items: center; justify-content: flex-start; gap: 8px; color: #e2e5ea; }
.modal-header { padding: 8px 8px 8px 16px; }
.modal-header button { margin-left: auto; }
svg { flex: none; color: #8aadf4; }
.modal-body { overflow-wrap: anywhere; }
select { width: 100%; min-width: 0; text-overflow: ellipsis; }
.compose { display: grid; grid-template-columns: minmax(0, 1fr); gap: 6px; padding: 10px 12px; background: var(--bg-panel); border: 1px solid var(--border); border-radius: 6px; }
.hint, .field span, .compose span { font-size: 12px; color: #acb2bb; }
[role=alert], .risk, .compose .risk { color: #f4a2a5; }
.btn-primary { background: var(--accent); border-color: transparent; }
.btn-primary.destructive { background: #ac3945; color: white; }
</style>
