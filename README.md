# Agent Toolbox

Agent Toolbox 是一个本地优先的 AI 工具管理桌面应用，用于统一管理 AI 应用、Agent Skills、MCP Server 配置和 Agent 产物。项目基于 Tauri 2、React、TypeScript、Rust 和 SQLite 构建。

> 当前版本：`v0.2.0`。现阶段以 Windows 为主要支持平台，macOS 与 Linux 支持仍在完善中。

## 界面预览

### 控制台

![Agent Toolbox 控制台](docs/控制台.png)

### 工具管理与内置预设

![工具管理与内置预设](docs/工具管理.png)

### Skill 工作区

![Skill 工作区](docs/skills工作区.png)

### MCP 搜索结果预览

![MCP 搜索结果预览](docs/mcp管理.png)

### Agent 产物库

![Agent 产物库](docs/产物库.png)

## 主要功能

- **工具管理**：添加、编辑、分组、检测、启动和管理常用 AI 工具。
- **内置预设**：通过预设快速导入常用软件，并自动查找对应的可执行文件。
- **自定义安装位置检测**：在 Windows 磁盘中按可执行文件名搜索软件，支持发现安装在非常规目录中的应用。
- **Skills 管理**：搜索本地 `SKILL.md`、导入和导出 Skills，并同步 Git 仓库中的 Skill；每个 Skill 以目录包管理，可浏览文件树并编辑包内文本文件，支持健康状态检查。
- **Skill 工作区**：配置项目来源与 AI 工具适配器，以资源管理器视图统一浏览项目级与全局 Skills，默认覆盖 Claude、Codex、Cursor、通义灵码和 OpenCode 的已知 Skill 目录。
- **MCP 管理**：搜索本地客户端配置（JSON、Claude Desktop、Codex `config.toml`），管理 stdio、HTTP 和 SSE 类型的 MCP Server。
- **MCP 连接测试**：对受信任的 MCP 执行完整协议握手，展示传输方式、协议版本、服务器身份与延迟诊断。
- **MCP 客户端部署**：先预览再写入，把 MCP 配置部署到 Codex 或 Claude Desktop，并按客户端校验传输类型。
- **Agent 产物库**：扫描本机 Agent 产物文件，支持分类筛选、标签备注、收藏、项目关联、健康状态刷新和受控的图片预览。
- **导入预览**：扫描和导入前先展示检测结果，由用户选择确认后再写入数据。
- **进度与取消**：长时间扫描会展示进度，并支持主动取消。
- **安全导入**：批量导入失败时自动回滚，避免只写入一部分数据。
- **MCP 信任机制**：导入的 MCP 默认不受信任，连接测试需要用户明确授权。
- **敏感信息保护**：导出 MCP 配置时默认隐藏环境变量和 HTTP 请求头中的敏感值。
- **多语言界面**：支持中文和英文界面切换。
- **主题切换**：支持浅色、深色和跟随系统主题，可通过侧边栏快捷切换。

## 环境要求

- Windows 10 或更高版本
- Node.js 20 或更高版本
- pnpm 9 或更高版本
- Rust 1.88 或更高版本
- Microsoft Edge WebView2 Runtime

## 从源码运行

```powershell
pnpm install --frozen-lockfile
pnpm tauri dev
```

如果只需要运行浏览器界面：

```powershell
pnpm dev
```

本地扫描、软件检测、SQLite 数据存储等 Tauri 功能必须在桌面运行环境中使用，浏览器模式无法调用这些能力。

## 构建安装包

```powershell
pnpm tauri build
```

当前默认生成 Windows NSIS 安装包，构建结果位于：

```text
src-tauri/target/release/bundle/
```

## 验证项目

提交代码前建议运行：

```powershell
pnpm build
pnpm lint
pnpm test:web
cd src-tauri
cargo test --locked
```

GitHub Actions 会在提交和拉取请求中自动执行相同的基础检查。

## 数据与安全

Agent Toolbox 会读取本机的软件目录和客户端配置，请在导入前认真检查扫描结果。

- 扫描采用“先预览、后确认”的方式，未经确认不会保存新条目。
- MCP 自动发现只读取已有配置文件，不会自动下载或执行 MCP 软件包。
- 新导入的 MCP 默认标记为不受信任。
- Git Skill 同步仅写入应用管理的 Skill 目录，并对已有目录执行边界检查。
- 产物扫描只读取白名单类别的文件路径和元数据，不读取文件内容；直接打开仅限重新校验通过的非代码文件。
- 直接下载要求使用 HTTPS 和匹配的 SHA-256 校验值，单次下载限制为 512 MiB。
- MCP 配置导出默认对环境变量和 HTTP 请求头进行脱敏。

SQLite 数据库、同步的 Skills 和应用配置保存在 Tauri 对应的平台应用数据目录中。本地数据库、密钥、日志、机器专属配置和构建产物不应提交到本仓库。

## 当前限制

- 当前仅完整支持 Windows 桌面发行版本。
- 暂未提供应用自动更新、数据备份恢复和操作历史。
- MCP 客户端部署目前逐个进行，暂未提供一次向多个客户端批量部署。
- 大容量磁盘的可执行文件扫描可能需要较长时间，可通过进度窗口取消。

## 项目来源与致谢

本项目的 Skills 与 MCP 搜索、发现逻辑参考了 [AI Toolbox](https://github.com/coulsontl/ai-toolbox) 的设计思路，并在 Agent Toolbox 中进行了实现和扩展。

感谢 AI Toolbox 作者 coulsontl 及相关开源贡献者。原项目采用 MIT License，完整版权与许可证声明保存在 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。Agent Toolbox 是独立项目，与上游项目及其作者不存在隶属或官方合作关系。

## 参与贡献

欢迎提交问题反馈和范围明确的 Pull Request。提交前请完成[项目验证](#验证项目)，并确保内容中不包含 API Key、访问令牌、私人配置、个人路径、本地数据库或生成的构建文件。

安全问题请参考 [SECURITY.md](SECURITY.md)，不要在公开 Issue 中提交漏洞细节或敏感信息。

## 开源许可证

Agent Toolbox 使用 [MIT License](LICENSE) 开源。参考或来源于第三方项目的内容同时遵循 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) 中的声明。
