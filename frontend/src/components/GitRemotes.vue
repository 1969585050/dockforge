<script setup lang="ts">
import { ref, shallowRef } from "vue";
import { Minus, Pencil, Plus } from "lucide-vue-next";
import type { GitRemote, GitAction } from "../types/dockforge";
import GitDialog from "./GitDialog.vue";

const props = defineProps<{
  remotes: GitRemote[];
  busy: boolean;
  run: (action: GitAction) => Promise<boolean>;
}>();
defineEmits<{ close: [] }>();

const selected = shallowRef("");
const editing = ref<GitRemote | null>(null);
const previous = shallowRef<string>();
const fetchAfterSave = shallowRef(true);
const removing = shallowRef(false);

function edit(remote?: GitRemote) {
  previous.value = remote?.name;
  editing.value = remote ? { ...remote } : { name: props.remotes.length ? "" : "origin", url: "" };
  fetchAfterSave.value = true;
}

async function save() {
  if (!editing.value || props.busy) return;
  const { name, url } = editing.value;
  if (!await props.run({ kind: "remote", name, url, previous: previous.value })) return;
  selected.value = name;
  editing.value = null;
  if (fetchAfterSave.value) await props.run({ kind: "fetch", remote: name });
}

async function remove() {
  if (await props.run({ kind: "removeRemote", name: selected.value })) {
    selected.value = "";
    removing.value = false;
  }
}
</script>

<template>
  <GitDialog v-if="editing" title="定义远程" :busy="busy" @close="editing = null">
    <form id="remote-definition" @submit.prevent="save">
      <label for="remote-name">名称</label>
      <input id="remote-name" v-model.trim="editing.name" type="text" required :disabled="busy" />
      <label for="remote-url">URL</label>
      <input id="remote-url" v-model.trim="editing.url" type="text" required :disabled="busy" />
      <label class="checkbox-row"><input v-model="fetchAfterSave" type="checkbox" :disabled="busy" />提取远程</label>
    </form>
    <template #footer>
      <button class="btn-primary" form="remote-definition"
        :disabled="busy || !editing.name || !editing.url">确定</button>
      <button :disabled="busy" @click="editing = null">取消</button>
    </template>
  </GitDialog>
  <GitDialog v-else-if="removing" title="移除远程" :busy="busy" @close="removing = false">
    <div class="modal-body">移除 {{ selected }} 的本地关联及跟踪分支？远程仓库和本地项目文件都会保留。</div>
    <template #footer>
      <button class="btn-danger" :disabled="busy" @click="remove">移除</button>
      <button :disabled="busy" @click="removing = false">取消</button>
    </template>
  </GitDialog>
  <GitDialog v-else title="Git 远程" :width="602" :busy="busy" @close="$emit('close')">
    <section class="remotes">
      <div class="actions">
        <button class="btn-ghost btn-icon" :disabled="busy" title="添加远程" @click="edit()"><Plus :size="17" /></button>
        <button class="btn-ghost btn-icon" :disabled="busy || !selected" title="移除远程" @click="removing = true"><Minus :size="16" /></button>
        <button class="btn-ghost btn-icon" :disabled="busy || !selected" title="编辑远程"
          @click="edit(remotes.find(row => row.name === selected))"><Pencil :size="14" /></button>
      </div>
      <div class="row headings"><span>名称</span><span>URL</span></div>
      <button v-for="row in remotes" :key="row.name" class="row" :aria-pressed="selected === row.name"
        :disabled="busy" @click="selected = row.name" @dblclick="edit(row)" @keydown.enter.prevent="edit(row)">
        <span>{{ row.name }}</span><span :title="row.url">{{ row.url || "地址已隐藏，请重新设置" }}</span>
      </button>
      <button v-if="!remotes.length" class="btn-ghost add" :disabled="busy" @click="edit()">
        <Plus :size="14" /> 添加远程
      </button>
    </section>
    <template #footer><button class="btn-primary" :disabled="busy" @click="$emit('close')">确定</button></template>
  </GitDialog>
</template>

<style scoped>
.remotes { margin: 8px 12px 0; min-height: 140px; max-height: 55vh; overflow: auto; border: 1px solid var(--bg-panel); }
.actions { display: flex; }
.row { display: grid; grid-template-columns: 28% minmax(0, 1fr); gap: 0; padding: 1px 0; width: 100%; text-align: left; background: transparent; border: 0; border-radius: 0; }
.row[aria-pressed="true"] { background: var(--bg-active); }
.row span { overflow: hidden; text-overflow: ellipsis; padding: 2px 6px; }
.headings { border-block: 1px solid var(--bg-panel); }
.headings span + span { border-left: 1px solid var(--bg-panel); }
.add { display: flex; margin: 24px auto; color: #86afff; }
form { display: grid; grid-template-columns: auto 1fr; align-items: center; gap: 12px 7px; padding: 13px 16px 4px; }
input[type=text] { width: 100%; padding: 4px 8px; border-radius: 4px; }
input[type=text]:focus { box-shadow: 0 0 0 1px var(--accent); }
.checkbox-row { grid-column: 1 / -1; }
</style>
