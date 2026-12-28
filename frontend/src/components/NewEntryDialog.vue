<script setup lang="ts">
import { computed, onMounted, shallowRef, useTemplateRef } from "vue";
import { FilePlus2, FolderPlus, X } from "lucide-vue-next";
import { api } from "../api/tauri";
import type { EntryLocation } from "../types/dockforge";

const props = defineProps<{ location: EntryLocation }>();
const emit = defineEmits<{ close: []; created: [path: string] }>();
const label = computed(() => props.location.isDirectory ? "文件夹" : "文件");
const input = useTemplateRef<HTMLInputElement>("input");
const name = shallowRef("");
const error = shallowRef("");
const busy = shallowRef(false);
onMounted(() => input.value?.focus());

async function submit() {
  const { stackName, folder, isDirectory } = props.location;
  const relative = name.value.trim().replaceAll("\\", "/");
  if (busy.value || !relative) return;
  if (relative.split("/").some(part => !part || part === "." || part === "..")) {
    error.value = "请输入当前目录下的相对路径";
    return;
  }
  const path = folder ? folder + "/" + relative : relative;
  busy.value = true;
  try {
    await api.createStackEntry(stackName, path, isDirectory);
    emit("created", path);
  } catch (err) {
    error.value = String(err);
    input.value?.focus();
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div class="modal-backdrop" @click.self="!busy && emit('close')" @keydown.esc.stop="!busy && emit('close')">
    <form class="modal-card" role="dialog" aria-modal="true" :aria-label="'新建' + label" @submit.prevent="submit">
      <header class="modal-header">
        <component :is="location.isDirectory ? FolderPlus : FilePlus2" :size="16" />
        新建{{ label }}
        <button type="button" title="关闭" class="btn-ghost btn-icon" :disabled="busy" @click="emit('close')"><X :size="15" /></button>
      </header>
      <div class="modal-body">
        <span class="parent">{{ location.stackName }}/{{ location.folder }}</span>
        <input ref="input" v-model="name" :placeholder="label + '名或相对路径'" :aria-label="label + '名'"
          type="text" autocomplete="off" spellcheck="false" :readonly="busy" @input="error = ''" />
        <span v-if="error" role="alert">{{ error }}</span>
      </div>
      <footer class="modal-footer">
        <button class="btn-primary" :disabled="busy || !name.trim()">创建</button>
        <button type="button" :disabled="busy" @click="emit('close')">取消</button>
      </footer>
    </form>
  </div>
</template>

<style scoped>
.modal-card { width: 410px; background: var(--bg-root); }
.modal-header { gap: 8px; justify-content: flex-start; padding: 7px 10px 7px 15px; border: none; }
.btn-icon { margin-left: auto; }
.modal-body { padding-top: 2px; gap: 7px; overflow-wrap: anywhere; }
.parent { color: var(--text-muted); font-size: 12px; }
[role=alert] { color: #f4a2a5; }
.modal-footer { border: 0; padding-top: 0; }
.modal-footer button { min-width: 70px; }
.btn-primary { background: var(--accent); border-color: transparent; }
</style>
