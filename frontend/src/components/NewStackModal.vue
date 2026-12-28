<script setup lang="ts">
import { ref, watch } from "vue";
import { FolderSearch, Upload } from "lucide-vue-next";
import type { ProjectKind } from "../types/dockforge";
import type { ComposeLocation } from "../utils/compose";
import { api } from "../api/tauri";

const props = defineProps<{
  open: boolean;
  initialMode?: "create" | "import" | "upload";
  initialKind?: ProjectKind;
  initialFiles?: string[];
  initialSourceDir?: string;
  source?: ComposeLocation;
}>();

const emit = defineEmits<{
  (e: "close"): void;
  (e: "created", name: string, files?: string[]): void;
  (e: "notify", payload: { kind: "success" | "error"; text: string }): void;
}>();

const mode = ref<"create" | "import" | "upload">("create");
const name = ref("");
const kind = ref<ProjectKind>("compose");
const sourceDir = ref("");
const targetName = ref("");
const selectedFiles = ref<string[]>([]);
const overwrite = ref(false);
const keepWorkingDir = ref(false);
const busy = ref(false);

function inferNameFromDir(dir: string): string {
  const parts = dir.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? "";
}

function inferNameFromFile(file: string): string {
  const parts = file.split(/[\\/]/).filter(Boolean);
  const parent = parts.length >= 2 ? parts[parts.length - 2] : "";
  const base = parts[parts.length - 1]?.replace(/\.[^.]+$/, "") ?? "";
  return parent || base;
}

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      mode.value = props.initialMode ?? "create";
      kind.value = props.initialKind ?? "compose";
      name.value = "";
      sourceDir.value = props.initialSourceDir ?? "";
      selectedFiles.value = props.initialFiles ? [...props.initialFiles] : [];
      targetName.value = props.initialSourceDir
        ? inferNameFromDir(props.initialSourceDir)
        : props.initialFiles && props.initialFiles.length > 0
          ? inferNameFromFile(props.initialFiles[0])
          : "";
      overwrite.value = false;
      if (props.source) targetName.value = props.source.name;
      keepWorkingDir.value = !!props.source?.workingDir;
    }
  },
);

async function browseDir() {
  try {
    const picked = await api.pickDirectory();
    if (picked) {
      sourceDir.value = picked;
      if (!targetName.value) {
        const parts = picked.split(/[\\/]/).filter(Boolean);
        targetName.value = parts[parts.length - 1] ?? "";
      }
    }
  } catch (err) {
    emit("notify", { kind: "error", text: String(err) });
  }
}

async function browseFiles() {
  try {
    const files = await api.pickFiles();
    if (files.length > 0) {
      selectedFiles.value = files;
      if (!targetName.value) {
        const parts = files[0].split(/[\\/]/).filter(Boolean);
        const parent = parts.length >= 2 ? parts[parts.length - 2] : "";
        const base = parts[parts.length - 1]?.replace(/\.[^.]+$/, "") ?? "";
        targetName.value = parent || base;
      }
    }
  } catch (err) {
    emit("notify", { kind: "error", text: String(err) });
  }
}

function fileBaseName(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

async function submit() {
  busy.value = true;
  try {
    if (mode.value === "create") {
      const detail = await api.createStack({
        name: name.value.trim(),
        kind: kind.value,
      });
      emit("created", detail.summary.name, detail.files.filter(f => !f.isDirectory).map(f => f.name));
      emit("close");
    } else if (mode.value === "upload") {
      const dir = props.source?.workingDir;
      if (props.source && (await api.listStacks()).some(s => s.name.toLowerCase() === targetName.value.trim().toLowerCase())) {
        throw new Error("同名项目已存在，请在项目树中打开或选择其他项目名");
      }
      const detail = await api.uploadStackFiles({
        stackName: targetName.value.trim(),
        filePaths: selectedFiles.value,
        createIfMissing: true,
        overwrite: overwrite.value,
      });
      if (keepWorkingDir.value && dir) {
        await api.setStackWorkingDir(detail.summary.name, dir);
      }
      emit("created", detail.summary.name);
      emit("close");
    } else {
      const detail = await api.importStack({
        sourceDir: sourceDir.value.trim(),
        targetName: targetName.value.trim() || undefined,
        overwrite: overwrite.value,
      });
      emit("created", detail.summary.name);
      emit("close");
    }
  } catch (err) {
    emit("notify", { kind: "error", text: String(err) });
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div v-if="open" class="modal-backdrop" @click.self="emit('close')">
    <div class="modal-card">
      <div class="modal-header">
        <span>添加项目</span>
        <button class="btn-ghost btn-sm" @click="emit('close')">关闭</button>
      </div>
      <div class="modal-body">
        <div v-if="!source" style="display: flex; gap: 6px">
          <button
            class="btn-sm"
            :class="{ 'btn-primary': mode === 'create' }"
            @click="mode = 'create'"
          >
            新建项目
          </button>
          <button
            class="btn-sm"
            :class="{ 'btn-primary': mode === 'upload' }"
            @click="mode = 'upload'"
          >
            上传文件
          </button>
          <button
            class="btn-sm"
            :class="{ 'btn-primary': mode === 'import' }"
            @click="mode = 'import'"
          >
            导入目录
          </button>
        </div>

        <template v-if="mode === 'create'">
          <div class="field">
            <label>项目名称</label>
            <input v-model="name" type="text" placeholder="例如 my-redis" />
          </div>
          <div class="field">
            <label>类型</label>
            <select v-model="kind">
              <option value="compose">Docker Compose</option>
              <option value="dockerfile">Dockerfile</option>
              <option value="hybrid">Hybrid (Compose + Dockerfile)</option>
            </select>
          </div>
        </template>

        <template v-else-if="mode === 'upload'">
          <div class="field">
            <label>选择本地文件（compose.yaml / Dockerfile / .env 等，可多选）</label>
            <div style="display: flex; align-items: center; gap: 8px">
              <button v-if="!source" @click="browseFiles">
                <Upload :size="14" /> 选择文件
              </button>
              <span style="color: var(--text-muted); font-size: 12px">
                已选 {{ selectedFiles.length }} 个文件
              </span>
            </div>
            <div
              v-if="selectedFiles.length > 0"
              class="log-box"
              style="min-height: 60px; max-height: 110px"
            >{{ source?.path ?? selectedFiles.map(fileBaseName).join("\n") }}</div>
          </div>
          <div class="field">
            <label>目标项目名</label>
            <input v-model="targetName" type="text" placeholder="例如 rustfs" />
          </div>
          <label v-if="source?.workingDir" class="checkbox-row" style="overflow-wrap:anywhere">
            <input v-model="keepWorkingDir" type="checkbox" />
            <span>保留原运行目录　{{ source.workingDir }}</span>
          </label>
          <label v-if="!source" class="checkbox-row">
            <input v-model="overwrite" type="checkbox" />
            <span>若目标项目已存在同名文件则覆盖</span>
          </label>
        </template>

        <template v-else>
          <div class="field">
            <label>本地目录</label>
            <div style="display: flex; gap: 6px">
              <input
                v-model="sourceDir"
                style="flex: 1"
                type="text"
                placeholder="C:\Users\...\Desktop\rustfs"
              />
              <button @click="browseDir">
                <FolderSearch :size="14" /> 选择
              </button>
            </div>
          </div>
          <div class="field">
            <label>导入后的项目名</label>
            <input v-model="targetName" type="text" placeholder="留空则沿用文件夹名" />
          </div>
          <label class="checkbox-row">
            <input v-model="overwrite" type="checkbox" />
            <span>覆盖已有的同名项目目录</span>
          </label>
        </template>
      </div>
      <div class="modal-footer">
        <button @click="emit('close')">取消</button>
        <button
          class="btn-primary"
          :disabled="
            busy ||
            (mode === 'create'
              ? !name.trim()
              : mode === 'upload'
                ? selectedFiles.length === 0 || !targetName.trim()
                : !sourceDir.trim())
          "
          @click="submit"
        >
          {{ source ? "加入项目" : mode === "create" ? "创建" : mode === "upload" ? "上传" : "导入" }}
        </button>
      </div>
    </div>
  </div>
</template>
