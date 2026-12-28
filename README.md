# DockForge

轻量级桌面工具，用于集中管理 `docker-compose` 与 `Dockerfile`，提供类似 IntelliJ IDEA Docker 插件的树形资源视图、直接执行、实时日志和清理卸载能力。所有 Docker 应用共用项目根目录下的 Git 仓库，可关联多个远程仓库。

**[下载 Windows x64 版](https://github.com/1969585050/dockforge/releases/latest)**　选择发行附件中的 `DockForge-*-windows-x64.zip`，解压后双击 `DockForge.exe`。启动 Docker Desktop，点击顶栏 **+** 导入项目。按 `Ctrl+P` 可按名称、路径或端口查找配置。

从桌面版顶栏的 **MCP** 按钮启动[内置服务](docs/mcp.md)，内置 AI、Codex 和 WorkBuddy 即可使用同一套工具。默认只读，可分别授权项目、容器和 Compose、镜像与卷及网络、Git、工作区和高级操作。

## 项目导航与更新

- 点击项目栏标题，可在「项目」「项目文件」「Compose 文件」间切换。后两种视图平铺文件，右侧显示来源，支持按项目名或相对路径筛选。切回树形视图时会定位到当前文件。
- 点击左侧项目、提交、服务或 Git 按钮打开对应面板，再次点击收起。底部路径中的每一段都能点击，目录可继续展开或返回上级，点击文件名可选择同一目录中的文件。
- 从 v1.0.0 开始，Windows x64 便携版启动时会检查 [GitHub 最新发布](https://github.com/1969585050/dockforge/releases/latest)，也可以打开「更多 → 检查更新」。保存编辑内容后确认下载，应用验证 ZIP 签名和签名中的版本号，再原地替换主程序并重启。请解压到有写权限的目录。更早的版本需要先手动下载一次。

## AI 助手

点击顶栏的 **AI 助手** 打开右侧对话面板。点击底部模型名进入设置。可使用 [DeepSeek](https://api-docs.deepseek.com/zh-cn/) 或自定义兼容 [Chat Completions](https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create) 的接口。自定义接口填写基础地址（如 `http://127.0.0.1:11434/v1`）或完整的 `/chat/completions` 地址及模型 ID。远程地址需使用 HTTPS。密钥按接口地址存入系统凭据库。内置 DeepSeek 未保存密钥时会读取 `DEEPSEEK_API_KEY`。

按 Enter 发送，Shift + Enter 换行。可选择当前 YAML、Dockerfile 或最近的日志，检查并编辑预览后随问题发送。自动遮盖只覆盖常见凭据格式，发送前仍需检查。对话和附件仅保留在内存中，后续问题会附带最近的对话。切换接口、点击「新对话」或退出应用即可清空。

服务运行时，助手可用支持工具调用的模型查询资源和执行已授权的操作。点击输入框上方的 **MCP** 可切换普通对话，点击 **权限设置** 可管理服务。查询结果会随对话发给所选模型。助手修改项目、操作 Docker、读取日志或文件正文前，DockForge 会在本机显示目标与参数，供你逐次确认。

## 架构概览

```text
dockforge/
├── crates/
│   ├── dockforge-core/     # 领域模型、项目管理、.env 脱敏、配置与抽象接口
│   ├── dockforge-docker/   # Docker 引擎直连查询 (Bollard) + Compose/Build 流式执行
│   └── dockforge-sync/     # Git 版本控制、远程仓库与系统凭据管理
├── src-tauri/              # Tauri v2 桌面外壳、IPC 命令与流式日志事件
├── frontend/               # Vue 3 + TypeScript + Vite 桌面界面
└── docs/design.md          # 架构设计与安全说明
```

## 核心特性

- **项目**支持新建或导入本机目录，自动识别 Compose、Dockerfile 和混合项目。使用 `Ctrl+P` 按名称、路径或端口查找 Compose。
- **直接执行与实时日志**：一键执行 `up`、`up --build`、`build`、`pull`、`restart`、`stop`、`down`，底部输出台实时流式滚动 stdout/stderr。
- **清理与卸载**：支持 Compose 级卸载（`down --remove-orphans`，可选删除数据卷、本地镜像和模板目录）以及 Docker 系统级 Prune。
- **服务树**按 Compose 项目展示容器。右击项目可部署、重启、停止或下线，也可以按容器或服务打开标签页，或在独立窗口查看日志和仪表盘。运行中的容器可通过「创建终端」进入容器内的 `sh`。
- 聚焦服务树中的 Compose 项目，按 `F4` 跳转到配置文件，按 `Ctrl+F2` 停止项目。多份配置可在右键子菜单选择。库外项目先通过「加入项目」导入配置。
- 拖动服务树和日志之间的分隔线可独立调整宽度。宽度随布局保存，双击分隔线恢复默认。

## 项目的 Git 操作

点击顶栏的分支名，输入分支名、远程名称或操作名即可筛选。按方向键选择，回车执行，Esc 返回。点击分支右侧的箭头可查看签出、合并和变基等操作。右上角齿轮可管理远程、提取分支或设置新文件跟踪策略。

- `Ctrl+Alt+N` 从当前版本创建分支并切换。选择「新建工作树」时，请选项目库以外的空目录。Git 会在该目录检出新分支，主工作区保持原样。
- 「签出标记或修订」支持已有标记和至少 7 位的提交哈希，检出后 HEAD 处于分离状态。要继续开发可先新建分支，也可通过本地分支菜单切回原分支。

在底部 Git 日志中，按住 Shift 或 Ctrl 选择当前分支上连续的多条提交，右键选择「压缩提交」，编辑提交信息后确认。可以包含首次提交。压缩范围及后续历史必须是线性的。操作会重写这些提交的哈希，丢弃原签名，并保留暂存区与工作区的内容。已推送的历史会与远程分叉，请先与协作者协调。

项目树中，红色表示未跟踪，绿色表示已添加，浅蓝色表示已修改，橙色表示已忽略。默认忽略 `.env`。

- `Ctrl+K` 打开提交面板。未跟踪文件默认不勾选。勾选只决定本次提交的范围，用 `Ctrl+Enter` 确认时才会添加所选新文件。也可以先用 `Ctrl+Alt+A` 将文件添加到 Git。
- 右击文件，在「Git」菜单里选择「添加到忽略列表」。共享规则写入 `.gitignore`，仅本地规则写入 `.git/info/exclude`。已跟踪文件需要先取消跟踪，磁盘上的文件会保留，提交时从仓库中移除。
- 在项目树或提交面板的「显示已忽略的文件」中可以预览并取消忽略。只放行选中的路径，文件会回到未跟踪状态。「强制添加到 Git」会保留原规则，只暂存选中的文件。敏感文件须单独确认，默认不参与批量添加和提交。
- `Ctrl+Alt+Z` 打开回滚确认。新增文件会保留在本地并恢复为未跟踪。回滚已修改的文件会丢弃所选文件的本地修改。
- 勾选「修正」可以修改最新一次提交。已推送的提交经修正后会与远程历史分叉。
- 在提交面板用 `Ctrl+Alt+K` 先完成本地提交，再打开推送预览。取消推送会保留本地提交。用 `Ctrl+Shift+K` 再次预览并选择远程仓库。如果中间提交含有敏感文件，即使后续已删除，推送前仍会提示确认。
- 从分支菜单「提取」远程更新，只刷新远程跟踪分支。选择远程分支可创建本地跟踪分支。蓝色箭头及数字表示已知的待拉取提交，绿色箭头表示有待推送提交。推送到备用远程会保留现有上游。
- `Ctrl+T` 选择拉取来源和更新方式。默认「仅快进」，分支已分叉时可以改选「合并」或「变基」。首次拉取只允许快进。
- 在顶栏分支菜单选择「合并到当前分支」或「变基当前分支」，也可以用本地分支和远程跟踪分支右侧的快捷按钮。合并可选「总是创建合并提交」。变基会重写当前分支独有提交的编号，避免对已经共享的提交使用。开始前请先保存编辑器内容并处理已跟踪文件的改动。
- 有冲突时，选择整份文件版本，或打开「合并…」逐段处理。左栏是你的版本，右栏是对方版本，变基时左栏对应正在重放的本地提交。可直接编辑中间结果、撤销、查看共同祖先。点「应用并暂存」只会暂存当前文件。
- 所有冲突解决后点「继续合并」或「继续变基」。可点「稍后处理」，再从顶栏的进度按钮返回。中止会恢复操作前的分支，变基中的「跳过提交」会丢弃当前提交，两者都需要确认。
- 三栏编辑适用于各版本不超过 1 MiB 的普通 UTF-8 文本。敏感文件、二进制文件、超限或工作区已删除的文件仅提供整份版本选择。符号链接和子模块的冲突请用外部 Git 处理。
- 底部「Git → 日志」显示本地分支、远程分支和标签的提交图。单击左侧分支筛选历史，再点一次取消筛选。右击分支可以检出、合并或变基。浏览历史不会切换工作区。
- 日志支持按提交说明、哈希、作者、日期和仓库相对路径搜索。选中提交后，右侧列出文件和提交详情，双击普通文件可查看差异。合并提交按第一父提交对比。「控制台」记录本次会话的 Git 操作结果。
- 右击当前分支历史中的提交，可以将当前分支重置到该处。默认的混合重置会保留工作区文件并重置暂存区。

## 环境要求

- Windows 10/11（已安装 WebView2）
- Docker Desktop / Docker Engine
- Git CLI
- 开发构建需要：Rust stable、`Node.js >= 20`、`pnpm`

## 开发与构建

Windows 用户可直接双击或在 IDEA 中运行根目录的 `start.cmd` 幂等启动（启动前自动清理残留旧实例并前台运行，点击停止按钮即可关闭；传入 `start.cmd --rebuild` 可强制重新构建）。

```powershell
# 1. 运行核心 Rust 模块测试与检查
cargo fmt --all -- --check
cargo clippy -p dockforge-core -p dockforge-docker -p dockforge-sync --all-targets -- -D warnings
cargo test -p dockforge-core -p dockforge-docker -p dockforge-sync

# 2. 安装前端依赖并检查
cd frontend
pnpm install
pnpm typecheck
pnpm test
pnpm build

# 3. 编译自包含正式版桌面应用（内嵌前端资源、无控制台黑框）
cd ..
cargo build --release -p dockforge-app --features custom-protocol
```

编译后的正式版程序位于 `target/release/dockforge-app.exe`，可直接双击运行（也可直接双击根目录 `start.cmd`）。

如需减小分发包体积，完成第 2 步后可在仓库根目录运行以下命令，生成 `target/compact/dockforge-app.exe`。该配置保留正式版的功能，启用全程序链接时优化（LTO），编译耗时更长。

```powershell
cargo build --locked --profile compact -p dockforge-app --features custom-protocol
```

### 签名 Windows 便携版

打包使用 PowerShell 7、7-Zip 和前端依赖中的 [Tauri 签名工具](https://v2.tauri.app/plugin/updater/)。发布前对齐工作区、前端和 Tauri 的版本号并完成上述 compact 构建。发布者将签名私钥及对应的 `.pub` 文件放在仓库外，公钥必须与 `src-tauri/tauri.conf.json` 一致。

```powershell
pwsh -File scripts/package-windows.ps1 -Notes "本次更新说明"
```

脚本在 `target/distribution/<版本号>` 中生成并校验 ZIP、同名 `.sig`、`latest.json` 和 `SHA256SUMS.txt`。只将这四个文件上传到对应版本的 GitHub Release，然后设为最新正式版。更新签名用于校验应用内下载的包，与 Windows 可执行文件的 Authenticode 签名分开。

## 安全说明

- HTTPS Token 通过每次 `git` 调用时的临时 `http.extraheader` 动态传入，不持久化到 `.git/config`。
- 新建仓库默认忽略 `.env`、`.env.*` 和常见密钥、证书文件，保留 `.env.example` 与 `.env.sample`。按文件名识别敏感文件，提交前仍需检查配置内容。
- 项目文件读写严格校验路径边界，防止目录穿越。
