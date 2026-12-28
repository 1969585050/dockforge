# DockForge 架构设计

## 1. 目标与边界

DockForge 是一个轻量、工程化的桌面端 Docker 编排与模板管理工具，定位类似 IntelliJ IDEA 的 Docker Services 插件：

- 集中管理 `docker-compose` 与 `Dockerfile` 模板（统一模板库目录，支持导入本机已有目录）。
- 直接执行构建、拉取、启停、重启、日志查看、清理与卸载。
- 所有 Docker 应用共用项目根目录下的 Git 仓库，支持关联多个远程、独立提交和推送预览。
- 第一版专注本机 Docker Engine，同时通过 `DockerHostConfig` 抽象预留后续多主机/SSH/TCP 扩展点。

## 2. 模块划分（Cargo Workspace）

| 模块 | 职责 | 关键依赖 |
| --- | --- | --- |
| `dockforge-core` | 共享 DTO、应用配置持久化、模板库 CRUD/导入/路径防穿越、`.env` 脱敏与 `.gitignore` 管理、抽象 trait | `serde`, `serde_json`, `thiserror`, `chrono`, `uuid`, `dirs` |
| `dockforge-docker` | 混合驱动：`bollard` 直连查询与单资源控制；`tokio::process::Command` 执行官方 `docker compose` / `docker build` / `docker run` 并流式回传日志 | `bollard`, `tokio`, `futures-util`, `dockforge-core` |
| `dockforge-sync` | Git 同步引擎、平台 URL 预设、OS 系统凭据库（`keyring` v3）、动态 HTTP Basic Auth header、状态解析/拉取/提交推送/冲突检测 | `keyring`, `base64`, `tokio`, `dockforge-core` |
| `dockforge-app` (`src-tauri`) | Tauri v2 薄外壳、`AppState`、IPC 命令注册、事件推送（`dockforge://task-log`、`dockforge://task-done`） | `tauri`, `tauri-plugin-dialog`, `tauri-plugin-opener` |
| `frontend` | 项目与提交面板、编辑器、底部服务与 Git 日志、分支和远程管理 | `vue`, `@tauri-apps/api`, `lucide-vue-next` |

## 3. 核心数据流

1. **资源查询**：前端定期或手动触发 `get_docker_overview` -> `dockforge-docker::DockerEngine` 通过本机 Docker Socket / Windows Named Pipe 读取容器、镜像、卷、网络 -> 按 `com.docker.compose.project` 标签在前端归组展示。
2. **流式任务执行**：前端调用 `run_compose_action` / `uninstall_stack` / `build_dockerfile` / `run_dockerfile_container` -> 后台生成唯一 `taskId` -> `DockerCliRunner` 异步拉起子进程（Windows 设置 `CREATE_NO_WINDOW` 避免弹黑窗）-> stdout/stderr 逐行通过 Tauri Event `dockforge://task-log` 推送 -> 结束时发送 `dockforge://task-done` 并触发前端刷新状态。
3. **项目版本控制**
   - `git_overview` 读取 Git 的工作区、索引、忽略路径和上游状态。文件颜色、提交选择和工具栏计数共用这份结果。拉取先提取选中远程的上游分支，再执行仅快进（默认）、合并或变基。开始前校验当前分支及 HEAD，提取后复查。
   - 通过 Git 原生的 `MERGE_HEAD`、变基进度目录及未合并索引恢复操作。继续、跳过和中止前核对步骤和索引，避免旧弹窗影响下一次操作。变基时交换索引的第 2、3 阶段，让左栏始终表示用户的版本。
   - 读取冲突文件时对工作区内容、路径和当前步骤生成版本标识。写回之前复核，手工合并结果不可保留冲突标记。每次只暂存单个路径。敏感文件不返回预览文本，选择删除或采用敏感文件版本需要在桌面端确认。
   - `git_ignore_plan` 预览目标路径、匹配来源和新规则。执行时重新校验规则文件与工作区状态。项目共享规则写入 `.gitignore`，本机规则写入 `.git/info/exclude`。取消忽略与加入索引分开执行。
   - `git_action` 提交时重新比对所选路径状态。只有用户选中的未跟踪文件才会加入这次提交。取消跟踪保留本地文件，提交移除记录时保留其他文件原有的暂存状态。
   - `git_push_preview` 检查目标分支的远程提交，列出待推送提交和敏感路径。推送前再次校验目标与历史。只在没有上游时设置跟踪关系，备用远程沿用本地分支名。
   - 按远程地址匹配已有凭据配置，匹配的 HTTPS 请求通过单次 Git 调用传递凭据。远程地址中禁止嵌入令牌。

## 4. 安全与稳定性约束

- **禁止路径穿越**：`TemplateLibraryManager` 对所有相对文件名执行规范化校验，拒绝 `..`、绝对路径及越界符号链接目标。
- **危险操作二次确认**：卸载 Compose（尤其是勾选删除数据卷 `--volumes`、删除本地镜像 `--rmi local` 或删除模板目录）以及系统级 Prune 均要求弹窗确认。
- **UI 布局稳定**：刷新 Docker 状态与模板列表时原地更新状态数据，保留用户当前选中项与滚动位置；按钮操作态保持固定宽度。

## 5. 测试策略

- `dockforge-core`：模板识别、CRUD、外部导入、路径穿越拦截、`.env` 脱敏、`.gitignore` 策略、配置序列化单元测试。
- `dockforge-docker`：Compose / Dockerfile CLI 参数构造单元测试 + 本机真实 Docker Engine 探活集成测试。
- `dockforge-sync` 使用临时 Git 仓库验证跟踪与忽略、选择性提交、修正、回滚、重置、多远程推送、异名上游、拉取策略、合并和多提交变基，覆盖冲突解决、继续、跳过、中止及本地文件保护。
- `frontend`：Vitest 单元测试覆盖容器分组与格式化纯函数，`vue-tsc` 严格类型校验与 `vite build` 验证。
