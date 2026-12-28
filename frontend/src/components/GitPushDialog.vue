<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import { ArrowRight, ChevronDown } from "lucide-vue-next";
import { api } from "../api/tauri";
import type { GitAction, GitOverview, GitPushPreview, GitRange } from "../types/dockforge";
import { repositoryName } from "../utils/git";
import GitDialog from "./GitDialog.vue";
import GitRevisionFiles from "./GitRevisionFiles.vue";

const props = defineProps<{
  repo: GitOverview;
  busy: boolean;
  run: (action: GitAction) => Promise<boolean>;
}>();
const emit = defineEmits<{ close: []; history: [] }>();
const remote = shallowRef(props.repo.defaultRemote ?? "");
const preview = shallowRef<GitPushPreview>();
const selected = shallowRef("");
const error = shallowRef("");
const loading = shallowRef(false);
const filesBlocked = shallowRef(false);
const confirmed = shallowRef(false);
const sensitive = computed(() => preview.value?.sensitivePaths ?? []);
const refresh = shallowRef(0);
const withTags = shallowRef(false);
const tagMode = shallowRef<"all" | "follow">("all");
const menu = shallowRef(false);
const url = computed(() => props.repo.remotes.find(item => item.name === remote.value)?.url || "");
const name = computed(() => repositoryName(url.value) || remote.value);
const range = computed<GitRange | undefined>(() => {
  if (!preview.value?.commits.length) return;
  return selected.value ? { head: selected.value } : { head: preview.value.target.head, base: preview.value.base };
});
const canPush = computed(() => !props.busy && !loading.value && !filesBlocked.value && !error.value && preview.value &&
  (!sensitive.value.length || confirmed.value) &&
  (preview.value.commits.length > 0 || withTags.value));

watch([remote, refresh], async ([name], _, onCleanup) => {
  let stale = false;
  onCleanup(() => { stale = true; });
  loading.value = true;
  confirmed.value = false;
  menu.value = false;
  preview.value = undefined;
  error.value = selected.value = "";
  withTags.value = false;
  try {
    const result = await api.gitPushPreview(name);
    if (!stale) preview.value = result;
  } catch (err) {
    if (!stale) error.value = String(err);
  } finally {
    if (!stale) loading.value = false;
  }
}, { immediate: true });

async function push(openLog: boolean) {
  if (!canPush.value || !preview.value) return;
  menu.value = false;
  if (await props.run({ kind: "push", target: preview.value.target, tags: withTags.value ? tagMode.value : "none", confirmed: confirmed.value })) {
    emit("close");
    if (openLog) emit("history");
  }
}
</script>

<template>
  <GitDialog :title="'将提交推送到 ' + name" :width="800" :busy="busy" @close="emit('close')">
    <section class="push-layout" @click="menu = false">
      <div class="commits">
        <div class="target" :class="{ active: !selected }" :title="url">
          <button class="line" @click="selected = ''">
            {{ preview?.target.branch ?? repo.branch }} <ArrowRight :size="14" />
            <span v-if="repo.remotes.length === 1" class="destination">{{ remote }} : {{ preview?.target.remoteBranch ?? repo.branch }}</span>
          </button>
          <template v-if="repo.remotes.length > 1">
            <select v-model="remote" :disabled="busy" aria-label="推送到远程">
              <option v-for="item in repo.remotes" :key="item.name" :value="item.name">{{ item.name }}</option>
            </select>
            <button class="line destination" @click="selected = ''">: {{ preview?.target.remoteBranch ?? repo.branch }}</button>
          </template>
        </div>
        <button v-for="commit in preview?.commits" :key="commit.hash" class="line subject"
          :class="{ active: selected === commit.hash }"
          :title="[commit.subject, commit.author, commit.date, commit.hash.slice(0, 8)].join(' · ')"
          @click="selected = commit.hash"><span>{{ commit.subject }}</span></button>
        <p v-if="loading && !preview">正在检查远程分支…</p>
        <p v-else-if="preview && !preview.commits.length">没有待推送的提交</p>
        <p v-if="error" class="error" role="alert">{{ error }}</p>
      </div>
      <GitRevisionFiles :range="range" :name="name" :url="url" :busy="busy || loading"
        @blocked="filesBlocked = $event" @refresh="refresh++" />
    </section>
    <label v-if="sensitive.length" class="checkbox-row private-files" :title="sensitive.join('\n')">
      <input v-model="confirmed" type="checkbox" :disabled="busy" />
      确认推送包含 {{ sensitive[0] }} {{ sensitive.length > 1 ? '等 ' + sensitive.length + ' 个敏感文件' : '' }} 的提交历史
    </label>
    <template #footer>
      <label class="checkbox-row"><input v-model="withTags" type="checkbox" :disabled="busy" />推送标记</label>
      <select v-model="tagMode" class="tags" aria-label="推送标记范围" :disabled="!withTags || busy">
        <option value="all">所有</option><option value="follow">可达的附注标记</option>
      </select>
      <div class="push-controls" @focusout="!($event.currentTarget as HTMLElement).contains($event.relatedTarget as Node) && (menu = false)">
        <button class="btn-primary" :disabled="!canPush" @click="push(false)">{{ busy ? "推送中…" : "推送" }}</button>
        <button class="btn-primary btn-icon" title="更多推送选项" :disabled="!canPush"
          :aria-expanded="menu" @click="menu = !menu"><ChevronDown :size="14" /></button>
        <div v-if="menu" class="popover-menu">
          <button class="context-menu-item" @click="push(true)">推送并查看 Git 日志</button>
        </div>
      </div>
      <button :disabled="busy" @click="emit('close')">取消</button>
    </template>
  </GitDialog>
</template>

<style scoped>
.private-files { color: #edab68; padding: 8px 14px; overflow-wrap: anywhere; }
.push-layout { display: grid; grid-template-columns: 1fr 1fr; height: min(450px, 68vh); min-height: 0; }
.commits, .files { min-width: 0; min-height: 0; }
.commits { overflow: auto; padding: 10px 0; }
.target, .push-controls { display: flex; align-items: center; }
.target { padding-left: 14px; }
.target button:first-child { flex: 1; }
.target:has(select) button:first-child { flex: none; }
.destination, .target select { color: #94bbff; text-decoration: underline; text-underline-offset: 2px; }
.target select { background: transparent; padding: 0; border: 0; max-width: 45%; }
.target option { background: var(--bg-root); color: var(--text); }
.line { border: 0; border-radius: 0; min-height: 21px; padding: 0 6px; background: transparent; justify-content: flex-start; gap: 5px; }
.line:hover { background: var(--bg-hover); }
.active, .active:hover { background: var(--bg-active); }
.target button:hover { background: transparent; }
.subject { width: 100%; padding-left: 30px; }
.subject span { overflow: hidden; text-overflow: ellipsis; }
p { color: var(--text-muted); margin: 12px 16px; }
.error { color: #f4a2a5; overflow-wrap: anywhere; white-space: pre-wrap; }
.files { border-left: 1px solid var(--bg-panel); }
.tags { margin-right: auto; padding: 4px 7px; width: 131px; }
.tags:disabled { opacity: 0.45; }
.push-controls { position: relative; }
.push-controls > button { background: var(--accent); height: 29px; border: 0; }
.push-controls > button:first-child { border-radius: 5px 0 0 5px; min-width: 75px; }
.push-controls > button:nth-child(2) { border-radius: 0 5px 5px 0; border-left: 1px solid #ffffff44; }
.popover-menu { bottom: calc(100% + 6px); top: auto; right: 0; }
</style>
