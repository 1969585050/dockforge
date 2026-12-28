<script setup lang="ts">
import { computed, onMounted, ref, shallowRef, useTemplateRef } from "vue";
import { Check, FileArchive, Layers, X } from "lucide-vue-next";
import { api } from "../api/tauri";
import { formatBytes } from "../utils/grouping";
import { removalIssues, type ImageBatch } from "../utils/imageLibrary";

const props = defineProps<{ batch: ImageBatch; connected: boolean }>();
const emit = defineEmits<{ close: []; finished: [completed: string[]] }>();
const dialog = useTemplateRef<HTMLDialogElement>("dialog");
const removing = props.batch.kind === "remove";
const action = removing ? "删除" : "加载";
const targets = props.batch.items.filter(item => !item.blocked);
const hidden = targets.filter(item => item.hidden).length;
const busy = shallowRef(false);
const finished = shallowRef(false);
const progress = shallowRef("");
const completed = ref(new Set<string>());
const issues = ref(new Map<string, string>());
const message = shallowRef("");
const summary = computed(() => "成功 " + completed.value.size + "，未完成 " + issues.value.size +
  "，已跳过 " + (props.batch.items.length - targets.length));

async function submit() {
  if (busy.value || finished.value || !props.connected || !targets.length) return;
  busy.value = true;
  message.value = "";
  try {
    if (removing) {
      progress.value = "正在核对镜像和关联容器…";
      const live = await api.getDockerOverview();
      if (!live.connected) throw new Error("Docker 已断开，无法核对镜像。");
      issues.value = removalIssues(targets, live);
    }
    for (const [index, item] of targets.entries()) {
      if (issues.value.has(item.key)) continue;
      const prefix = action + " " + (index + 1) + " / " + targets.length;
      progress.value = prefix + " · " + item.name;
      try {
        if (removing) await api.removeImage(item.key, false);
        else await api.loadImageArchive(item.key, bytes => { progress.value = prefix + " · 已读取 " + formatBytes(bytes); });
        completed.value.add(item.key);
      } catch (error) {
        issues.value.set(item.key, String(error));
      }
    }
    finished.value = true;
    emit("finished", [...completed.value]);
    if (completed.value.size === props.batch.items.length) emit("close");
  } catch (error) {
    message.value = String(error);
  } finally {
    busy.value = false;
  }
}

onMounted(() => dialog.value?.showModal());
</script>

<template>
  <dialog ref="dialog" class="modal-card" :aria-label="action + '镜像'" @cancel.prevent="!busy && emit('close')">
    <header class="modal-header">
      <span>{{ action }}镜像 · {{ batch.items.length }} 项</span>
      <button class="btn-ghost btn-icon" title="关闭" :disabled="busy" @click="emit('close')"><X :size="15" /></button>
    </header>
    <div class="modal-body">
      <div v-if="finished" role="status">{{ summary }}</div>
      <div v-else-if="removing">将从本机删除所选镜像及其标签。已关联容器的镜像会跳过，包括已停止的容器。不会强制删除。</div>
      <div v-else>请仅加载可信的 Docker 镜像归档。同名标签可能指向新镜像，不会自动启动容器。</div>
      <div v-if="hidden && !finished" class="warning">待删除项中有 {{ hidden }} 个镜像在当前筛选外，请核对下方列表。</div>
      <ul>
        <li v-for="item in batch.items" :key="item.key">
          <Check v-if="completed.has(item.key)" :size="16" class="ok" />
          <component v-else :is="removing ? Layers : FileArchive" :size="16" />
          <div>
            <strong>{{ item.name }}</strong> <span v-if="item.hidden" class="warning">筛选外</span>
            <small>{{ item.detail }}</small>
            <small v-if="item.blocked" class="warning">{{ item.blocked }}</small>
            <small v-if="issues.has(item.key)" class="error">{{ issues.get(item.key) }}</small>
          </div>
        </li>
      </ul>
      <div v-if="busy" role="status">{{ progress }}</div>
      <div v-else-if="message || !connected" class="error" role="alert">{{ message || "Docker 未连接" }}</div>
    </div>
    <footer class="modal-footer">
      <button :disabled="busy" autofocus @click="emit('close')">{{ finished || !targets.length ? "关闭" : "取消" }}</button>
      <button v-if="!finished && targets.length" :class="removing ? 'btn-danger' : 'btn-primary'"
        :disabled="busy || !connected" @click="submit">{{ busy ? action + '中…' : '确认' + action + ' (' + targets.length + ')' }}</button>
    </footer>
  </dialog>
</template>

<style scoped>
dialog { padding: 0; color: var(--text); width: 510px; }
.modal-body { overflow-wrap: anywhere; }
ul { padding: 0; margin: 0; overflow: auto; max-height: 43vh; border: 1px solid var(--border); border-radius: 6px; background: var(--bg-root); }
li { display: flex; gap: 9px; align-items: flex-start; padding: 9px 11px; }
li + li { border-top: 1px solid var(--bg-panel); }
li svg { flex: none; margin-top: 2px; color: #8ab4f8; }
small { display: block; font-size: 12px; color: var(--text-muted); }
.warning { color: #e6b66a; }
.ok { color: #8ccf95; }
.error { color: #f4a2a5; }
</style>
