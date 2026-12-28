<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, useTemplateRef, watch } from "vue";
import {
  Hammer,
  MoreHorizontal,
  Save,
} from "lucide-vue-next";
import CodeEditor from "./CodeEditor.vue";
import { isComposeFile, isDockerfile } from "../utils/editorSyntax";
import { composeFileFor } from "../utils/compose";
import type {
  ComposeAction,
  DockerfileBuildRequest,
  StackDetail,
  UninstallStackOptions,
} from "../types/dockforge";
import type { ContextMenuTarget } from "../utils/contextMenu";
import type { FileStatusLookup } from "../utils/git";
import { api } from "../api/tauri";
import { useWorkspaceState } from "../composables/useWorkspaceState";

const props = defineProps<{
  detail: StackDetail;
  background?: boolean;
  fileStatus: FileStatusLookup;
  busy: boolean;
}>();

const emit = defineEmits<{
  (
    e: "compose-action",
    payload: {
      stackName: string;
      composeFile?: string;
      action: ComposeAction;
      service?: string;
    },
  ): void;
  (e: "uninstall", options: UninstallStackOptions): void;
  (e: "build-dockerfile", request: DockerfileBuildRequest): void;
  (e: "context-menu", payload: { x: number; y: number; target: ContextMenuTarget }): void;
  (e: "notify", payload: { kind: "success" | "error"; text: string }): void;
  (e: "generate-env-example", stackName: string): void;
  (e: "saved"): void;
  (e: "show-file"): void;
}>();

const activeFile = ref<string>("");
const fileContent = ref("");
const savedSnapshot = ref("");
const saving = ref(false);
const loadingFile = ref(false);

const selectedCompose = computed(() => composeFileFor(props.detail.summary, activeFile.value));
const selectedDockerfile = computed(() => isDockerfile(activeFile.value) ? activeFile.value : props.detail.summary.dockerfiles[0]);
const isDirty = computed(() => fileContent.value !== savedSnapshot.value);
const nestedTabs = ref<string[]>([]);
const workspace = useWorkspaceState();
const tabs = computed(() => [...props.detail.files.map(f => f.name), ...nestedTabs.value]);
const tabBar = useTemplateRef<HTMLDivElement>("tabBar");
watch(activeFile, () => {
  tabBar.value?.querySelector(".active")?.scrollIntoView({ block: "nearest", inline: "nearest" });
}, { flush: "post" });
let loadRequest = 0;

const imageTag = ref("");
const noCache = ref(false);
const editorMeta = ref("1:1");
const codeEditorRef = ref<InstanceType<typeof CodeEditor> | null>(null);

const showUninstallModal = ref(false);
const removeVolumes = ref(false);
const removeLocalImages = ref(false);
const deleteTemplateDir = ref(false);

const showMoreMenu = ref(false);
const moreMenuRef = ref<HTMLElement | null>(null);

function handleMoreOutside(e: MouseEvent) {
  if (!showMoreMenu.value) return;
  if (moreMenuRef.value && moreMenuRef.value.contains(e.target as Node)) return;
  showMoreMenu.value = false;
}

function handleMoreEsc(e: KeyboardEvent) {
  if (showMoreMenu.value && e.key === "Escape") {
    showMoreMenu.value = false;
  }
}

onMounted(() => {
  window.addEventListener("mousedown", handleMoreOutside, true);
  window.addEventListener("keydown", handleMoreEsc);
});

onBeforeUnmount(() => {
  window.removeEventListener("mousedown", handleMoreOutside, true);
  window.removeEventListener("keydown", handleMoreEsc);
});

watch(
  () => props.detail.summary.path,
  () => {
    imageTag.value = `${props.detail.summary.name.toLowerCase()}:latest`;
    const project = props.detail.summary.path;
    const saved = workspace.editor.project === project ? workspace.editor : undefined;
    ++loadRequest;
    loadingFile.value = false;
    activeFile.value = fileContent.value = savedSnapshot.value = "";
    nestedTabs.value = saved?.nested.slice() ?? [];
    if (!saved) workspace.editor = { project, file: "", nested: [] };
    if (saved?.file || nestedTabs.value.length) void reloadFiles(saved?.file);
    else resetFile();
  },
  { immediate: true },
);

watch([activeFile, () => nestedTabs.value.slice()], ([file, nested]) => {
  if (file) workspace.editor = { project: props.detail.summary.path, file, nested };
});

function resetFile() {
  ++loadRequest;
  loadingFile.value = false;
  activeFile.value = fileContent.value = savedSnapshot.value = "";
  if (tabs.value.length) void loadFile(tabs.value[0]);
}

function forgetFile(name: string) {
  nestedTabs.value = nestedTabs.value.filter(path => path !== name);
  if (name === activeFile.value) resetFile();
}

async function reloadFiles(preferred = activeFile.value) {
  const request = loadRequest;
  const project = props.detail.summary.name;
  // 切换分支或重置后，项目详情只包含根目录文件。每个打开的子目录只读取一次。
  const folders = new Set(nestedTabs.value.map(path => path.slice(0, path.lastIndexOf("/"))));
  const existing = new Set<string>();
  await Promise.all([...folders].map(async folder => {
    const entries = await api.listStackEntries(project, folder).catch(() => []);
    for (const entry of entries) {
      if (!entry.isDirectory) existing.add(folder + "/" + entry.name);
    }
  }));
  if (request !== loadRequest || isDirty.value || saving.value) return;
  nestedTabs.value = nestedTabs.value.filter(path => existing.has(path));
  if (tabs.value.includes(preferred)) await loadFile(preferred);
  else resetFile();
}

async function loadFile(name: string) {
  if (isDirty.value || saving.value) {
    emit("notify", { kind: "error", text: "请先保存当前文件，再切换文件" });
    return;
  }
  const request = ++loadRequest;
  loadingFile.value = true;
  try {
    const content = await api.readStackFile(props.detail.summary.name, name);
    if (request !== loadRequest) return;
    if (name.includes("/") && !nestedTabs.value.includes(name)) nestedTabs.value.push(name);
    activeFile.value = name;
    fileContent.value = content;
    savedSnapshot.value = content;
  } catch (err) {
    if (request === loadRequest) emit("notify", { kind: "error", text: String(err) });
  } finally {
    if (request === loadRequest) loadingFile.value = false;
  }
}

async function saveCurrentFile() {
  if (!activeFile.value || loadingFile.value || saving.value) return;
  const content = fileContent.value;
  saving.value = true;
  try {
    await api.saveStackFile(props.detail.summary.name, activeFile.value, content);
    savedSnapshot.value = content;
    emit("saved");
    emit("notify", { kind: "success", text: `已保存 ${activeFile.value}` });
  } catch (err) {
    emit("notify", { kind: "error", text: String(err) });
  } finally {
    saving.value = false;
  }
}

async function handleOpenFolder() {
  try {
    await api.openStackFolder(props.detail.summary.name);
  } catch (err) {
    emit("notify", { kind: "error", text: String(err) });
  }
}

function confirmUninstall() {
  showUninstallModal.value = false;
  emit("uninstall", {
    stackName: props.detail.summary.name,
    composeFile: selectedCompose.value,
    removeVolumes: removeVolumes.value,
    removeLocalImages: removeLocalImages.value,
    deleteTemplateDir: deleteTemplateDir.value,
  });
}

function triggerBuild() {
  if (!selectedDockerfile.value || !imageTag.value.trim()) return;
  emit("build-dockerfile", {
    stackName: props.detail.summary.name,
    dockerfile: selectedDockerfile.value,
    tag: imageTag.value.trim(),
    noCache: noCache.value,
  });
}

function openUninstallModal() {
  if (!selectedCompose.value) return;
  removeVolumes.value = false;
  removeLocalImages.value = false;
  deleteTemplateDir.value = false;
  showUninstallModal.value = true;
}

function openFileMenu(e: MouseEvent, name: string) {
  emit("context-menu", {
    x: e.clientX,
    y: e.clientY,
    target: {
      kind: "stack_file",
      stackName: props.detail.summary.name,
      stackPath: props.detail.summary.path,
      fileName: name,
      dirty: name === activeFile.value && isDirty.value,
    },
  });
}

function openFilesBarMenu(e: MouseEvent) {
  emit("context-menu", {
    x: e.clientX,
    y: e.clientY,
    target: {
      kind: "stack_files_bar",
      stackName: props.detail.summary.name,
    },
  });
}

const composeActions = [
  ["up", "启动 (up -d)"], ["up_build", "构建并启动"], ["pull", "拉取镜像"],
  ["restart", "重启"], ["stop", "停止"],
] as const;

function runCompose(action: ComposeAction, service?: string) {
  showMoreMenu.value = false;
  if (!selectedCompose.value || props.busy) return;
  emit("compose-action", {
    stackName: props.detail.summary.name, composeFile: selectedCompose.value, action, service,
  });
}
function handleEditorContextMenu(payload: {
  x: number;
  y: number;
  serviceName: string | null;
  hasSelection: boolean;
}) {
  if (!activeFile.value) return;
  emit("context-menu", {
    x: payload.x,
    y: payload.y,
    target: {
      kind: "editor",
      stackName: props.detail.summary.name,
      fileName: activeFile.value,
      isCompose: isComposeFile(activeFile.value),
      isDockerfile: isDockerfile(activeFile.value),
      serviceName: payload.serviceName,
      hasSelection: payload.hasSelection,
      isDirty: isDirty.value,
    },
  });
}

defineExpose({
  editorMeta,
  isDirty,
  selectedCompose,
  activeFile,
  fileContent,
  forgetFile,
  reloadFiles,
  openUninstallModal,
  saveCurrentFile,
  selectFile: loadFile,
  openEditorFind: () => codeEditorRef.value?.openFind(),
  getEditorSelectedText: () => codeEditorRef.value?.getSelectedText() ?? "",
  pasteEditorText: (text: string) => codeEditorRef.value?.pasteText(text),
  undoEditor: () => codeEditorRef.value?.undoEdit(),
  redoEditor: () => codeEditorRef.value?.redoEdit(),
  selectAllEditor: () => codeEditorRef.value?.selectAllText(),
  cutEditorSelection: () => codeEditorRef.value?.cutSelection() ?? "",
});
</script>

<template>
  <section class="main-pane" :class="{ 'tabs-only': background }">
    <div class="file-tabs" @contextmenu.prevent="openFilesBarMenu">
      <div ref="tabBar" class="file-tabs-scroll">
        <button
          v-for="file in tabs"
          :key="file"
          class="file-tab"
          :title="file"
          :class="{ active: !background && activeFile === file }"
          @click="emit('show-file'); activeFile !== file && loadFile(file)"
          @contextmenu.prevent.stop="openFileMenu($event, file)"
        >
          <span :data-git-status="fileStatus(detail.summary.name + '/' + file, isDirty && activeFile === file)">{{ file }}</span>
          <span v-if="isDirty && activeFile === file" class="tab-dirty-dot" />
        </button>
      </div>
      <slot />
      <div v-show="!background" class="file-tabs-actions">
        <button
          class="btn-ghost btn-icon save-tab-icon"
          :class="{ 'is-dirty': isDirty }"
          :disabled="!isDirty || saving"
          title="保存 (Ctrl+S)"
          @click="saveCurrentFile"
        >
          <Save :size="13" />
        </button>
        <div ref="moreMenuRef" class="popover-anchor">
          <button
            class="btn-ghost btn-icon"
            title="项目操作"
            @click="showMoreMenu = !showMoreMenu"
          >
            <MoreHorizontal :size="15" />
          </button>
          <div v-if="showMoreMenu" class="popover-menu" role="menu">
            <template v-if="selectedCompose">
              <button v-for="[action, label] in composeActions" :key="action" class="context-menu-item"
                :disabled="busy" role="menuitem" :title="detail.summary.name + '/' + selectedCompose"
                @click="runCompose(action)">{{ label }}</button>
              <div class="context-menu-sep" />
            </template>
            <button
              type="button"
              class="context-menu-item"
              role="menuitem"
              @click="showMoreMenu = false; handleOpenFolder()"
            >
              打开所在目录
            </button>
            <button
              v-if="detail.summary.hasEnv"
              type="button"
              class="context-menu-item"
              role="menuitem"
              @click="showMoreMenu = false; emit('generate-env-example', detail.summary.name)"
            >
              生成 .env.example
            </button>
            <template v-if="selectedCompose">
              <div class="context-menu-sep" />
              <button
                type="button"
                class="context-menu-item danger"
                :disabled="busy"
                role="menuitem"
                @click="showMoreMenu = false; openUninstallModal()"
              >
                清理卸载...
              </button>
            </template>
          </div>
        </div>
      </div>
    </div>

    <div v-if="selectedDockerfile" v-show="!background" class="build-bar compact">
      <input
        v-model="imageTag"
        type="text"
        style="width: 200px; height: 24px; font-size: 12px"
        placeholder="镜像标签如 app:latest"
      />
      <label class="checkbox-row" style="font-size: 12px; color: var(--text-muted)">
        <input v-model="noCache" type="checkbox" />
        <span>--no-cache</span>
      </label>
      <button class="btn-ghost btn-icon" :disabled="busy" title="构建镜像" @click="triggerBuild">
        <Hammer :size="13" style="color: var(--success)" />
      </button>
    </div>

    <div v-show="!background" class="editor-wrap">
      <CodeEditor
        ref="codeEditorRef"
        v-model="fileContent"
        :stack-name="detail.summary.name"
        :file-name="activeFile"
        :disabled="!activeFile || loadingFile"
        :busy="busy"
        @save="saveCurrentFile"
        @run-compose-all="runCompose('up')"
        @run-compose-service="runCompose('up', $event)"
        @run-dockerfile="triggerBuild"
        @cursor-change="(m) => (editorMeta = `${m.line}:${m.col} · ${m.language}`)"
        @editor-context-menu="handleEditorContextMenu"
      />
    </div>

    <!-- 清理卸载弹窗 -->
    <div v-if="showUninstallModal" class="modal-backdrop" @click.self="showUninstallModal = false">
      <div class="modal-card">
        <div class="modal-header">
          <span>清理卸载 · {{ detail.summary.name }}</span>
          <button class="btn-ghost btn-sm" @click="showUninstallModal = false">关闭</button>
        </div>
        <div class="modal-body">
          <div style="color: var(--text-muted)">
            默认执行 <code>docker compose down --remove-orphans</code>。
          </div>
          <label class="checkbox-row">
            <input v-model="removeVolumes" type="checkbox" />
            <span>同时删除关联数据卷（<code>--volumes</code>，数据不可恢复）</span>
          </label>
          <label class="checkbox-row">
            <input v-model="removeLocalImages" type="checkbox" />
            <span>同时删除本地构建镜像（<code>--rmi local</code>）</span>
          </label>
          <label class="checkbox-row">
            <input v-model="deleteTemplateDir" type="checkbox" />
            <span>卸载成功后同时删除项目库中的整个项目目录</span>
          </label>
        </div>
        <div class="modal-footer">
          <button @click="showUninstallModal = false">取消</button>
          <button class="btn-danger" @click="confirmUninstall">确认卸载</button>
        </div>
      </div>
    </div>
  </section>
</template>
