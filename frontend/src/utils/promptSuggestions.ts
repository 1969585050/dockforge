import { previewText, type Turn } from "./ai";

function insideFence(text: string) {
  let fence = "";
  for (const match of text.matchAll(/^ {0,3}(\x60{3,}|~{3,})(.*)$/gm)) {
    if (!fence) fence = match[1];
    else if (match[1].startsWith(fence) && !match[2].trim()) fence = "";
  }
  return !!fence;
}

// 只在回复结束后提取最后一行，选项只能填入输入框，不能触发发送或工具审批。
export function replyChoices(answer: string) {
  const text = answer.trimEnd();
  const index = text.lastIndexOf("\n");
  const last = text.slice(index + 1).trim();
  if (index > 0 && /^可选回复[：:]/.test(last)) {
    const body = text.slice(0, index).trimEnd();
    if (!body.trim() || last.length > 420 || insideFence(body)) return { answer, options: [] };
    const options = [...new Set(last.slice(5).split(/[|｜]/).map(item => item.trim()))];
    if (options.length >= 2 && options.length <= 4 &&
      options.every(item => item && item.length <= 100 && previewText(item, false) === item)) {
      return { answer: body, options };
    }
    return { answer, options: [] };
  }
  // 兼容没有返回选项行的模型，避免把示例代码中的确认语句当成问题。
  const tail = text.split(/\n\s*\n/).at(-1)?.slice(-200) ?? "";
  const confirm = /请(?:你)?确认.{0,90}[?？]|回复.{0,4}确认|是否(?:继续|确认|删除|执行|重启|停止|启动|允许|需要我).{0,70}[?？]/.test(tail);
  return { answer, options: confirm && !insideFence(text) && !/(\x60{3}|~{3})/.test(tail) ? ["确认", "取消"] : [] };
}

export interface ReplyQuestion {
  title: string;
  body: string;
  options: string[];
}

// 只在展示时移动末尾问句，复制、对话上下文及历史仍使用完整回复。
export function replyQuestion(turn?: Turn): ReplyQuestion | undefined {
  if (!turn?.options?.length || turn.error || turn.stopped || turn.skipped) return;
  const answer = turn.answer.trimEnd();
  const start = answer.lastIndexOf("\n") + 1;
  const last = answer.slice(start).trim();
  const isQuestion = last.length <= 240 && /[？?]|^请(?:你)?确认/.test(last) &&
    !/^(?:[#>]|[-*+]\s|\d+[.、])|\|/.test(last);
  return {
    title: isQuestion ? last : "你希望接下来怎么做？",
    body: isQuestion ? answer.slice(0, start).trimEnd() : turn.answer,
    options: turn.options,
  };
}

// 只使用当前对话中用户主动发过的短句。附件、模型回复和工具输出不参与补全。
export function promptSuggestions(input: string, turns: Turn[], project?: string | null, file?: string) {
  const prefix = input.trimStart();
  if (!prefix || /[\r\n]/.test(input) || input.length > 120) return [];
  const lower = prefix.toLowerCase();
  const items = new Set<string>();
  const add = (text: string) => {
    if (items.size >= 3 || text.length <= prefix.length || !text.toLowerCase().startsWith(lower)) return;
    items.add(input + text.slice(prefix.length));
  };
  for (let i = turns.length - 1; i >= Math.max(0, turns.length - 40) && items.size < 3; i--) {
    const { question, stopped, error } = turns[i];
    if (stopped || error || question.length > 150 || /[\r\n]/.test(question) || previewText(question, false) !== question) continue;
    add(question);
  }
  const scope = project ? "项目 " + project + " " : "当前项目";
  const config = file && /\.ya?ml$/i.test(file) ? file : "当前 Compose 配置";
  for (const text of [
    "查看" + scope + "的容器状态", "检查" + scope + "中异常退出的容器", "分析" + scope + "最近的报错日志",
    "检查" + config + " 是否有配置错误", "帮我检查当前项目和容器的运行状态", "帮我分析最近的容器日志",
    "列出当前项目和容器，帮我检查哪些服务没有正常运行。", "列出所有未使用的镜像和可释放空间",
    "查看容器日志，分析启动失败的原因", "查看所有容器的网络连接", "检查 Docker 磁盘占用情况",
    "清理未被容器引用的无标签镜像，保留带标签镜像和数据卷", "清理前先列出可安全移除的镜像及其大小",
    "帮我清理未使用的无标签镜像，保留其他资源", "分析最近日志，找出报错原因并给出修复建议",
    "生成一份 Docker Compose 配置", "优化当前 Compose 配置并说明改动", "重启" + scope + "的异常容器",
    "查询所有容器的运行状态和端口映射", "查询镜像占用空间，按大小排序", "帮我查看哪些容器反复重启",
    "Docker 容器启动失败，帮我分析原因", "Docker Compose 配置有哪些可以优化的地方？",
    "排查" + scope + "的网络连通性问题", "找出未被使用的 Docker 网络和数据卷", "清空前先列出受影响的资源",
    "检查当前 Git 更改并生成提交说明", "总结本次修改", "继续上次未完成的任务",
  ]) add(text);
  return [...items];
}
