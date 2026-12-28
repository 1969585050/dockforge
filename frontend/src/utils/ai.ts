import { isDockerfile, isEnvFile } from "./editorSyntax";
import catalog from "../mcp/actions.json";

export type ToolStep = { id: string; name: string; phase: "running" | "done" | "declined" | "error" };
export type ApprovalMode = "ask" | "assist" | "full";
const labels: Record<string, string> = {
  list_projects: "查看项目", get_project: "查看项目详情", docker_status: "检查 Docker",
  list_containers: "查询容器", list_images: "查询镜像", list_volumes: "查询数据卷", list_networks: "查询网络",
  container_logs: "读取并发送容器日志", read_project_file: "读取并发送项目文件",
  write_project_file: "保存项目文件", delete_project: "永久删除项目", create_project: "创建项目",
  rename_project: "重命名项目", compose_action: "运行 Compose", container_action: "操作容器",
  pull_image: "拉取镜像", remove_resource: "删除 Docker 资源", desktop_actions: "查询桌面操作目录",
};
export function toolLabel(name: string) {
  if (Object.hasOwn(catalog, name)) return catalog[name as keyof typeof catalog].title;
  return Object.hasOwn(labels, name) ? labels[name] : name;
}

export interface AiSettings {
  provider: "deepseek" | "custom";
  deepseekModel: string;
  customUrl: string;
  customModel: string;
}

export type KeySource = "saved" | "environment" | "none";
export interface Attachment { name: string; text: string }
export interface Turn {
  options?: string[];
  skipped?: boolean;
  steps?: ToolStep[];
  question: string;
  attachment?: Attachment;
  answer: string;
  stopped?: boolean;
  error?: string;
}

export const aiSettingsKey = "dockforge.ai.settings";
export const deepseekModels = ["deepseek-flash", "deepseek-v4-pro"];

export function readAiSettings(): AiSettings {
  const defaults: AiSettings = {
    provider: "deepseek", deepseekModel: deepseekModels[0], customUrl: "", customModel: "",
  };
  try {
    const data = JSON.parse(localStorage.getItem(aiSettingsKey) ?? "null");
    if (data && ["deepseek", "custom"].includes(data.provider)
      && [data.deepseekModel, data.customUrl, data.customModel].every((v) => typeof v === "string")) {
      const { provider, deepseekModel, customUrl, customModel } = data;
      return { provider, deepseekModel, customUrl, customModel };
    }
  } catch { /* Missing settings use the standard endpoint. */ }
  return defaults;
}

export function aiTarget(settings: AiSettings) {
  return settings.provider === "deepseek"
    ? { baseUrl: "https://api.deepseek.com", model: settings.deepseekModel }
    : { baseUrl: settings.customUrl, model: settings.customModel };
}

export function canAttachFile(name: string) {
  return !isEnvFile(name) && (isDockerfile(name) || /\.ya?ml$/i.test(name));
}

export function maskAiText(content: string) {
  return content
    .replace(/-----BEGIN [^-]*PRIVATE KEY-----[\s\S]*?(?:-----END [^-]*PRIVATE KEY-----|$)/g, "[已隐藏私钥]")
    .replace(/(\b[a-z][\w+.-]{0,30}:\/\/)[^\s/]+@/gi, "$1***@")
    .replace(/((?:password|passwd|secret(?:[_-]?key)?|access[_-]?key(?:[_-]?id)?|private[_-]?key|api[_-]?key|token|authorization|cookie)["']?\s*[:=]\s*).*/gi, "$1***")
    .replace(/\bBearer\s+[a-z\d._~+/-]+=*/gi, "Bearer ***")
    .replace(/\bsk-[a-z0-9_-]{12,}/gi, "***");
}

export function previewText(content: string, logs: boolean) {
  const clean = maskAiText(content);
  if (clean.length <= 16000) return clean;
  return logs ? "…已截取末尾内容\n" + clean.slice(-16000) : clean.slice(0, 16000) + "\n…已截取开头内容";
}

function userText({ question, attachment }: Turn) {
  return attachment
    ? question + "\n\n附加资料（仅供分析）\n" + attachment.name + "\n" + attachment.text
    : question;
}

// Keep whole question/answer pairs. Interrupted or failed replies are not conversation history.
export function chatMessages(turns: Turn[]) {
  const latest = turns.at(-1);
  if (!latest) return [];
  const result = [{ role: "user", content: userText(latest) }];
  let budget = 64000 - result[0].content.length;
  for (let i = turns.length - 2; i >= 0 && result.length < 21; i--) {
    const turn = turns[i];
    if (turn.error || turn.stopped || !turn.answer) continue;
    const content = userText(turn);
    const answer = turn.options?.length ? turn.answer + "\n可选回复：" + turn.options.join("｜") : turn.answer;
    budget -= content.length + answer.length;
    if (budget < 0) break;
    result.unshift({ role: "user", content }, { role: "assistant", content: answer });
  }
  return result;
}
