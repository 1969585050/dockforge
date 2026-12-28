# 用内置 AI、Codex 或 WorkBuddy 管理 DockForge

DockForge 内置 MCP 服务。通过顶栏的 **MCP** 按钮控制服务，客户端使用 Streamable HTTP 连接本机地址。默认端点为 `http://127.0.0.1:17836/mcp`。

项目查询可离线使用，查询和控制容器需要能访问本机 Docker，执行 Compose 操作还需要在 `PATH` 中安装带 Compose 插件的 Docker CLI。

## 开启服务与连接客户端

1. 点击 DockForge 顶栏右侧的 **MCP**。默认端口为 `17836`，服务仅监听 `127.0.0.1`。首次使用保持只读，点击 **启动服务**。
2. 点击 **复制 Codex 配置**，合并到 `~/.codex/config.toml`。也可以在 [Codex 的 MCP 服务器设置](https://learn.chatgpt.com/docs/extend/mcp?surface=app)中添加 Streamable HTTP 服务，填写地址及授权请求头。
3. 使用 WorkBuddy 时，点击 **复制 WorkBuddy 配置**，进入[插件 → MCP 服务器 → 配置 MCP](https://www.codebuddy.cn/docs/workbuddy/From-Beginner-to-Expert-Guide/Function-Description/MCP-Guide)，将返回的 `mcpServers.dockforge` 合并到已有配置中。该配置使用 [streamableHttp](https://open.workbuddy.cn/docs/connector)。
4. 重新加载客户端，发送「使用 dockforge 查看 Docker 版本和项目列表」。默认显示 8 个工具。其他客户端可使用 **复制地址** 和 **复制令牌**，请求头为 `Authorization: Bearer <令牌>`。

## 内置 AI

点击顶栏 **AI 助手**，在底部选择 DeepSeek 或支持工具调用的 OpenAI 兼容模型。MCP 运行时助手会自动接入，使用当前权限，无需粘贴配置。点击输入框上方的 **MCP** 可切换普通对话。可以先问「列出当前项目和容器，检查哪些服务没有正常运行」。对话中会显示每一步工具调用的状态。

同一窗口刷新后可继续最近的对话，最多保留 100 轮，较长时优先保留最近的内容。不会保存附件原文或自动重发中断的请求。新建对话、切换接口或关闭窗口会清空当前记录。需要确认时，可点选建议回复或「自己填写」，编辑后按 Enter 发送。选择建议不会直接批准工具调用。

工具结果会发给当前模型。项目列表、Docker 资源清单等元数据可自动查询。点击输入框上方的审批菜单，可为当前对话选择一种模式。

| 审批模式 | 内置 AI 的行为 |
| --- | --- |
| 请求批准（默认） | 修改、读取文件正文、日志和差异前显示目标与参数，可拒绝或仅允许本次 |
| 帮我批准 | 自动批准拉取镜像、界面导航、调整布局、列出项目目录和新建空文件或目录。删除、停机、读取正文或日志等仍会询问 |
| 完全访问权限 | 确认开启后，已授权范围内的工具调用不再逐项询问，包括删除数据、推送代码和发送文件内容给模型。仅在信任当前模型时使用 |

审批模式仅影响内置助手，不能开启未授权的工具。同一窗口刷新时，模型、接口和 MCP 权限相同则恢复本次对话选定的模式，包括已确认的「完全访问权限」。单次批准和本轮镜像授权不会恢复。新建对话、保存模型设置、切换 MCP 连接或重启应用后恢复「请求批准」。外部客户端沿用原来的权限和确认流程。

清理镜像时，如果当前目标属于无标签且未被任何容器引用的镜像，并且有多张符合条件，可选 **本轮允许清理无标签镜像**。授权只覆盖此刻已核实的镜像 ID，仅供助手完成本次提问。每次删除前重新核对标签和容器引用，包括已停止的容器。新增的镜像、数据卷和网络不在这次授权内。停止生成或本轮回复结束后授权失效。普通工具调用每轮上限为 12 次，已获批的批量镜像删除可另执行最多 128 次。

输入框在本地根据当前对话的提问、项目和常用指令提供补全。用 ↑↓ 选择，按 Tab 或点击填入，Esc 隐藏。未发送的输入不会用于调用模型。停止服务会断开工具连接，已经开始的操作请先核对实际状态。

## 权限与令牌

点击 **权限设置** 或顶栏 **MCP**，停止服务，按需调整开关，重新启动。新权限默认关闭。外部客户端更改权限或端口后需要重新复制配置。权限组合对应独立令牌，保存在系统凭据库。复制的配置包含令牌，请保存在客户端个人配置里，不要提交到 Git。

| 权限 | 新增能力 |
| --- | --- |
| 全部关闭 | 8 个只读工具，查看项目、Docker 资源和日志 |
| 项目和配置文件 | 5 个项目工具，支持新建、编辑、重命名和删除 |
| 容器和 Compose 服务 | 2 个工具，支持启停容器和部署项目 |
| 镜像、数据卷和网络 | 2 个工具，支持拉取镜像和删除指定资源 |
| Git 版本管理 | 开放操作目录中的 Git 功能，包括分支、差异、忽略规则、提交、远程仓库和推送 |
| 工作区和高级操作 | 开放界面、布局、应用设置等操作，并按已有的项目、容器、资源权限开放对应高级操作 |

Git 和工作区共用 `desktop_actions` 与 `desktop_action` 两个入口。全部开启时共 19 个 MCP 工具。外部客户端调用基础项目和容器工具时请使用客户端的审批设置。删除资源及操作目录中的写操作、敏感读取还会弹出本机确认。MCP 无权自行调整授权范围或读取访问令牌和模型密钥。

**自动启动**　开启「随 DockForge 自动启动」后，下次打开应用会沿用上次成功启动时的端口和各项权限。退出 DockForge 时内置服务会停止，现有容器不受影响。

服务使用当前 DockForge 项目库。更改项目库后，请停止并重新启动服务。

项目与 Compose 操作限定在当前项目库。容器、镜像、数据卷和网络查询覆盖本机 Docker，开启容器管理后也可以启停项目库之外的本机容器。

## 管理项目

开启「项目和配置文件」后，可直接让客户端新建、编辑、重命名或删除项目，无需启动 Docker。新建和修改配置不会自动部署服务。

| 工具 | 用途 |
| --- | --- |
| `create_project` | 指定 `project`，`kind` 可选 `compose`（默认）、`dockerfile` 或 `hybrid`。可传 `compose_content` 和 `dockerfile_content`，省略时使用桌面模板。不会覆盖同名项目 |
| `read_project_file` | 传入 `project`、`file`，返回正文 `content` 和版本 `revision` |
| `write_project_file` | 传入 `project`、`file` 和完整的 `content`。新文件不传 `revision`，编辑已有文件必须带上刚刚读取的版本。遇到版本冲突请重新读取并核对差异 |
| `rename_project` | 传入 `project` 与 `new_name`，保留项目目录内的文件。现有容器和卷不会自动改名 |
| `delete_project` | 先用 `get_project` 核对目录，确认后在 `project` 和 `confirm_project` 中填写相同的项目名。此操作会永久删除整个项目目录，包含 `.env` 和子目录，不会停止或移除 Docker 资源 |

支持项目根目录中的 Compose YAML、`Dockerfile`、`*.dockerfile`、`.dockerignore`、`README.md`、`.env.example` 和 `.env.sample`。单个文件限 128 KiB 的 UTF-8 文本。真实 `.env` 不开放读写。配置文件仍可能含有明文凭据，请只授权可信客户端。桌面编辑器有未保存内容时，先保存再通过 MCP 修改该项目。

## 工具与参数

| 工具 | 用途 |
| --- | --- |
| `list_projects` | 列出项目名称、路径、Compose 文件及 Dockerfile |
| `get_project` | 传入 `project`，查看文件名、大小和敏感标记，不返回文件正文 |
| `docker_status` | 查看本机 Docker 引擎版本、API 版本和管理开关 |
| `list_containers` | 默认包含已停止的容器。可传 `all: false` 仅查看运行中的容器，或用 `project` 精确匹配 Compose 项目标签 |
| `list_images` | 查看镜像标签、大小等信息 |
| `list_volumes` | 查看数据卷、挂载点和所属项目 |
| `list_networks` | 查看网络、驱动和所属项目 |
| `container_logs` | 传入 `container` 和可选的 `tail`。默认最近 50 行，允许 1 至 200 行，最多返回末尾 32 KiB |
| `container_action` | 仅容器管理。传入容器全名或完整 ID 作为 `container`，`action` 可选 `start`、`stop`、`restart` |
| `compose_action` | 仅容器管理。传入 `project` 和 `action`，操作可选 `up`、`pull`、`restart`、`stop`。可用 `service` 限定单个服务。有多个 Compose 文件时需用 `file` 指定其中一个 |
| `pull_image` | 需要资源管理权限。传入一个镜像引用 `image`，如 `nginx:alpine` |
| `remove_resource` | 需要资源管理权限。选择 `kind` 为 `image`、`volume` 或 `network`。在 `target` 和 `confirm_target` 中重复完整镜像 ID、卷名或完整网络 ID。需本机确认，默认不强制删除 |

内置 AI 删除网络时先在本轮调用 `list_networks`，然后每个网络分别调用一次 `remove_resource`。两个参数也可以重复填写列表中唯一的网络名。DockForge 按完整 ID 核对同一网络，审批时显示名称和 ID，删除前再次检查。短 ID、重名和不一致的目标会被拒绝。外部 MCP 客户端仍需重复填写完整网络 ID。

使用 `compose_action` 前，先用 `get_project` 核对项目和 `summary.composeFiles`。下例仅针对 `demo` 项目的 `api` 服务，省略 `service` 时操作整个项目。

```json
{"project": "demo", "file": "compose.yaml", "service": "api", "action": "restart"}
```

仅为可信项目开启管理。`up` 执行 `docker compose up -d`，可能构建镜像、挂载本机文件或重建容器。每个服务进程一次只执行一项管理操作，Compose 超时为 240 秒。超时或连接中断后，请先查询实际状态，避免重复执行。

项目详情不返回 `.env` 正文。容器日志、配置、差异和错误消息仍可能包含凭据或不可信文本，请按需读取。

## 操作目录

调用 `desktop_actions`，从返回的 `actions` 查找当前权限下可用的名称、参数和确认要求。参数类型末尾的 `?` 表示可省略，`|` 分隔可选值。再将操作名称和参数传给 `desktop_action`。例如，定位容器的日志面板时传入以下内容。

```json
{"action":"ui.service","params":{"kind":"container","target":"从 list_containers 获取的容器 ID","tab":"logs"}}
```

只开启 Git 权限时可用 `{"action":"git.status"}` 查看项目库的 Git 状态。需要推送时先查 `git.pushPreview`，核对目标后再传入 `git.push`。工作区权限可用 `ui.panel` 打开面板，用 `layout.set` 调整布局。启用相应业务权限后还能构建镜像、运行容器和管理项目文件。卸载项目需要同时开启工作区、项目、容器和资源权限。

使用 `git.integrate` 时，从 `git.status` 读取当前 `branch` 和 `head`。用 `sourceKind` 指定本地分支（`local`）、远程跟踪分支（`remote`）或拉取来源（`pull`），用 `name` 指定相应分支名或远程名。`method` 可选 `fastForward`、`merge`、`mergeCommit`、`rebase`。原有 `git.pull` 始终只做快进更新。

发生冲突后，用 `git.conflictFile` 获取非敏感文件的 `version`，再用 `git.resolve` 指定 `path`、`version` 和 `choice`（`mine`、`theirs` 或 `edited`）。手工合并需传完整的 `content`，敏感文件和删除操作需在桌面端处理。重新获取 `git.status` 后，将最新的 `operation.token` 和 `step` 传给 `git.sequence`，可继续（`continue`）、中止（`abort`）或跳过变基中的当前提交（`skip`）。每次解决文件或推进操作后都要重新读取状态。

桌面请求最长等待 180 秒，外部客户端的确认只对本次请求有效。后台任务返回任务 ID 后，可用 `app.state` 和 `ui.console` 查看进度和输出。`ai.ask` 向当前模型发送一次独立提问，不再递归调用工具。`mcp.restart` 沿用当前权限，`mcp.stop` 会断开连接，停止后需从软件内重新启动。

## 扩展操作

DockForge 采用模块化单体架构，MCP 随桌面程序启动和停止。内置 AI 在进程内请求同一套路由，外部客户端通过本机 HTTP 接入。模型只提出调用请求，授权和实际执行留在本机。

```mermaid
flowchart TD
    A[内置 AI] -->|进程内调用| R[内置 MCP 路由与权限检查]
    B[Codex · WorkBuddy] -->|本机 HTTP| R
    R --> T[基础工具]
    R --> D[按授权筛选的操作目录]
    D --> V[参数校验与按需确认]
    V --> H[桌面操作执行器]
    H --> U[编辑器、布局与面板]
    H --> C[Tauri 业务命令]
    U --> C
    T --> S[项目、Docker、Git 等业务模块]
    C --> S
```

已有界面功能优先通过操作目录接入，避免在模型、客户端与界面之间复制业务逻辑。独立于窗口状态、需要专用输入结构或版本校验的能力可以实现为 Rust 基础工具。例如 `write_project_file` 会校验文件版本，而 `editor.action` 使用当前编辑器的选择和撤销历史。

1. 在[操作目录](../frontend/src/mcp/actions.json)声明稳定的操作名、所属权限、说明、参数和确认要求。写操作和敏感读取使用 `confirm: true`。
2. 在[执行器](../frontend/src/mcp/registry.ts)注册同名处理函数，复用已有业务命令或界面操作。只有需要新的权限组合时才扩展 [Rust 授权检查](../src-tauri/src/mcp/desktop.rs)。工具调用方无法指定任意 IPC 命令。
3. 更新[目录测试](../frontend/src/tests/desktopActions.test.ts)和[权限测试](../src-tauri/src/mcp/tests.rs)。Rust 编译时嵌入同一份目录，修改后需要重新构建桌面端。内置 AI 和外部客户端通过工具发现获得新操作。

## 开发验证

在仓库根目录运行以下命令。

```powershell
pnpm --dir frontend build
cargo test --release --locked -p dockforge-app --lib --features custom-protocol
pnpm --dir frontend test
```

测试使用临时项目、本机临时端口和模拟模型，覆盖 HTTP 鉴权、跨站请求拦截、权限隔离、文件信息保护、模型工具往返和端口释放。测试不会启停本机容器。
