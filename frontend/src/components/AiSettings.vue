<script setup lang="ts">
import { computed, ref, shallowRef, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { ArrowLeft, KeyRound, Trash2, Undo2 } from "lucide-vue-next";
import { aiSettingsKey, aiTarget, deepseekModels, type AiSettings, type KeySource } from "../utils/ai";

const props = defineProps<{ settings: AiSettings }>();
const emit = defineEmits<{ close: []; saved: [settings: AiSettings] }>();
const form = ref({ ...props.settings });
const target = computed(() => aiTarget(form.value));
const custom = computed(() => form.value.provider === "custom");
const apiKey = shallowRef("");
const keySource = shallowRef<KeySource>("none");
const remove = shallowRef(false);
const saving = shallowRef(false);
const error = shallowRef("");

watch(() => target.value.baseUrl, (baseUrl, _, onCleanup) => {
  keySource.value = "none";
  remove.value = false;
  apiKey.value = error.value = "";
  if (!baseUrl) return;
  let active = true;
  const timer = window.setTimeout(async () => {
    try {
      const source = await invoke<KeySource>("ai_key_status", { baseUrl });
      if (active) keySource.value = source;
    } catch { /* Address validation runs on save. */ }
  }, 200);
  onCleanup(() => { active = false; clearTimeout(timer); });
}, { immediate: true, flush: "sync" });

async function save() {
  if (saving.value) return;
  saving.value = true;
  error.value = "";
  try {
    const { baseUrl, model } = target.value;
    if (!baseUrl || !model) throw new Error("请填写接口地址和模型名称");
    const key = remove.value ? "" : apiKey.value.trim() || undefined;
    await invoke<KeySource>("ai_key_status", { baseUrl, apiKey: key });
    // Save only validated fields from the selected provider.
    const next = custom.value
      ? { ...form.value, deepseekModel: props.settings.deepseekModel }
      : { ...props.settings, provider: form.value.provider, deepseekModel: model };
    localStorage.setItem(aiSettingsKey, JSON.stringify(next));
    apiKey.value = "";
    emit("saved", next);
  } catch (e) {
    error.value = String(e);
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <form class="ai-settings" @submit.prevent="save">
    <div class="settings-heading">
      <button type="button" class="btn-ghost btn-icon" aria-label="返回对话" :disabled="saving" @click="emit('close')">
        <ArrowLeft :size="15" />
      </button>
      模型设置
    </div>
    <fieldset :disabled="saving">
      <label>服务商
        <select v-model="form.provider">
          <option value="deepseek">DeepSeek</option>
          <option value="custom">自定义 OpenAI 兼容接口</option>
        </select>
      </label>
      <label v-if="custom">API 地址
        <input v-model.trim="form.customUrl" type="text" placeholder="https://api.example.com/v1"
          autocomplete="off" spellcheck="false" required />
        <small>支持基础地址或完整的 /chat/completions 路径。本机服务可使用 HTTP。</small>
      </label>
      <label>模型
        <input v-if="custom" v-model.trim="form.customModel" type="text" placeholder="输入模型 ID" spellcheck="false" required />
        <select v-else v-model="form.deepseekModel">
          <option v-for="model in deepseekModels" :key="model">{{ model }}</option>
        </select>
      </label>
      <div class="key">
        <label for="ai-key">API Key</label>
        <button v-if="keySource === 'saved'" type="button" class="btn-ghost btn-sm"
          @click="remove = !remove; apiKey = ''">
          <Undo2 v-if="remove" :size="13" /><Trash2 v-else :size="13" />
          {{ remove ? "撤销移除" : "移除密钥" }}
        </button>
      </div>
      <input id="ai-key" v-model="apiKey" type="password" autocomplete="new-password" :disabled="remove"
        :placeholder="remove ? '保存后移除密钥' : keySource === 'saved' ? '已保存，留空保持不变'
          : keySource === 'environment' ? '使用环境变量 DEEPSEEK_API_KEY' : custom ? '无需鉴权时可留空' : '输入 DeepSeek API Key'" />
      <small class="key-note"><KeyRound :size="13" />密钥按接口地址存入系统凭据库。</small>
      <small v-if="!custom">未保存密钥时使用 DEEPSEEK_API_KEY 环境变量。</small>
      <p v-if="error" role="alert">{{ error }}</p>
      <p v-else-if="target.baseUrl !== aiTarget(settings).baseUrl" class="warning">切换接口后将开启新对话。</p>
      <div class="actions">
        <button type="button" @click="emit('close')">取消</button>
        <button class="btn-primary" type="submit">保存设置</button>
      </div>
    </fieldset>
  </form>
</template>

<style scoped>
.ai-settings { min-height: 0; overflow: auto; padding: 12px 16px; }
.settings-heading, .key, .actions, .key-note { display: flex; align-items: center; gap: 6px; }
.settings-heading { font-weight: 600; color: #e0e2e7; margin: 0 0 14px -6px; }
fieldset { display: grid; min-width: 0; margin: 0; border: 0; padding: 0; gap: 7px; }
fieldset > label { display: grid; gap: 6px; margin-bottom: 9px; }
input, select { width: 100%; min-width: 0; height: 33px; background: var(--bg-panel); }
small { font-size: 12px; color: #9ca2ad; line-height: 1.6; overflow-wrap: anywhere; }
.key { justify-content: space-between; }
.key button { font-size: 12px; color: #eab2a8; height: 20px; }
.actions { justify-content: flex-end; margin-top: 12px; }
p { margin: 6px 0 0; color: #fc9898; overflow-wrap: anywhere; }
.warning { color: #e6bf86; }
</style>
