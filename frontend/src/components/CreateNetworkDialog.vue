<script setup lang="ts">
import { computed, onMounted, ref, useTemplateRef } from "vue";
import { Network, X } from "lucide-vue-next";
import { api } from "../api/tauri";
import type { NetworkInfo } from "../types/dockforge";

const props = defineProps<{ networks: NetworkInfo[]; connected: boolean }>();
const emit = defineEmits<{ close: []; created: [id: string, name: string] }>();
const panel = useTemplateRef<HTMLDialogElement>("panel");
const name = ref("");
const subnet = ref("");
const gateway = ref("");
const internal = ref(false);
const busy = ref(false);
const error = ref("");
const problem = computed(() => {
  if (!props.connected) return "Docker 已断开，请刷新后再试。";
  if (name.value && !/^[a-zA-Z0-9][a-zA-Z0-9._-]*$/.test(name.value)) return "请以字母或数字开头，仅使用字母、数字、点、短横线和下划线。";
  if (props.networks.some(n => n.name === name.value)) return "同名网络已存在。";
  if (gateway.value && !subnet.value) return "指定网关时请填写子网。";
  return "";
});

async function create() {
  if (busy.value || !name.value || problem.value) return;
  busy.value = true;
  error.value = "";
  try {
    const id = await api.createNetwork({
      name: name.value, subnet: subnet.value || undefined, gateway: gateway.value || undefined, internal: internal.value,
    });
    emit("created", id, name.value);
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}
onMounted(() => panel.value?.showModal());
</script>

<template>
  <dialog ref="panel" class="modal-card" aria-label="新建网络" @cancel.prevent="!busy && emit('close')">
    <form @submit.prevent="create" @input="error = ''">
      <header class="modal-header">
        <span><Network :size="16" />新建网络</span>
        <button type="button" class="btn-ghost btn-icon" title="关闭" :disabled="busy" @click="emit('close')"><X :size="15" /></button>
      </header>
      <div class="modal-body">
        <label class="field">网络名称<input v-model.trim="name" type="text" placeholder="例如 shared-net" required autofocus :disabled="busy" /></label>
        <div class="addresses">
          <label class="field">IPv4 子网（可选）<input v-model.trim="subnet" type="text" placeholder="172.28.0.0/16" :disabled="busy" /></label>
          <label class="field">网关（可选）<input v-model.trim="gateway" type="text" placeholder="172.28.0.1" :disabled="busy" /></label>
        </div>
        <label class="internal"><input v-model="internal" type="checkbox" :disabled="busy" />内部网络，限制外部访问</label>
        <small>在本机创建 bridge 网络。留空时 Docker 自动分配地址，拖入容器时同步对应服务的 Compose 配置。</small>
        <span v-if="problem || error" role="alert">{{ problem || error }}</span>
      </div>
      <footer class="modal-footer">
        <button type="button" :disabled="busy" @click="emit('close')">取消</button>
        <button class="btn-primary" :disabled="busy || !name || !!problem">{{ busy ? "创建中…" : "创建网络" }}</button>
      </footer>
    </form>
  </dialog>
</template>

<style scoped>
dialog { padding: 0; color: var(--text); }
.modal-header span, .internal { display: flex; align-items: center; gap: 8px; }
.addresses { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
.field { font-size: 12px; color: #c3c8d1; }
input[type=text] { width: 100%; }
small { color: var(--text-muted); line-height: 1.6; }
[role=alert] { color: #f4a2a5; overflow-wrap: anywhere; }
</style>
