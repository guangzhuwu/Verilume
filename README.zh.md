# Verilume — 更好用的超大文件与日常文件编辑器，兼具可审计数据修复

**首先是从 BigText 基座继续改进的超大文件与日常文件编辑器，然后才是可审计数据修复、日志取证与本地 MCP 工作台。**

[![build](https://github.com/guangzhuwu/Verilume/actions/workflows/build.yml/badge.svg)](https://github.com/guangzhuwu/Verilume/actions/workflows/build.yml)
[![release](https://img.shields.io/github/v/release/guangzhuwu/Verilume?sort=semver)](https://github.com/guangzhuwu/Verilume/releases/latest)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![website](https://img.shields.io/badge/website-guangzhuwu.github.io%2FVerilume-2dd4bf)](https://guangzhuwu.github.io/Verilume/)

**语言：** [English](README.md) · 简体中文

Verilume 首先是一款在 BigText 超大文件基座上继续改进的桌面与命令行编辑器，面向从数 MB 到 50 GB 的
文件，也让日常文本、Markdown、JSON、CSV 和代码文件更好用。在编辑器之上，它叠加按记录键修复、追加式
审计台账、日志调查工具和面向 AI 代理的只读 MCP 网关。一切都在你的机器上运行，无需上传数据。

本仓库中的**社区版（Community Edition）**基于 Erkin Pardayev 创建的
[BigText](https://github.com/Erkinbek/bigtext) 构建，采用 MIT 许可证开源。关于继承基座与 Verilume
自身方向的精确边界，见[基座、致谢与许可](#基座致谢与许可)。

**[官网](https://guangzhuwu.github.io/Verilume/zh/) · [全部功能](FEATURES.md) · [用法](USAGE.md) · [Русский](https://guangzhuwu.github.io/Verilume/ru/) · [O'zbekcha](https://guangzhuwu.github.io/Verilume/uz/) · [English](https://guangzhuwu.github.io/Verilume/) · [Español](https://guangzhuwu.github.io/Verilume/es/) · [Português](https://guangzhuwu.github.io/Verilume/pt/) · [Deutsch](https://guangzhuwu.github.io/Verilume/de/) · [Türkçe](https://guangzhuwu.github.io/Verilume/tr/)**

![Verilume 立即打开 50 GB 日志，跳转到末尾和中间，用正则表达式搜索并持续接收匹配结果，同时跟随持续增长的日志](docs/img/demo.gif)

## 产品概览

| | |
|---|---|
| **它是什么** | 在 BigText 基座上继续改进的本地桌面编辑器，覆盖 1–50 GB 超大文件与日常文件，同时用于检查、修复并审计超大结构化数据、日志与报告 |
| **核心闭环** | 打开与编辑 → 检查 → 对比 → 按键修复 → 写入台账审计 → 校验、回滚或重放 → 分享或安全提供给代理 |
| **基座** | 由 Erkin Pardayev 及贡献者创建的 [BigText](https://github.com/Erkinbek/bigtext)（MIT） |
| **版本划分** | 社区版（本仓库，MIT）、Pro（私有 `guangzhuwu/verilume-pro`）、Team / Enterprise（规划中） |
| **当前状态** | 0.26.0 源码阶段；尚未发布 Verilume 二进制版本 |

## Verilume 旨在解决的四个任务

### 1. 像桌面编辑器那样编辑超大文件

Verilume 首先是一个完整的文本编辑器，而不是只能查看的阅读器。它提供 UltraEdit 与 EmEditor
用户所需的编辑、搜索、文本处理与代码能力，无论小文件还是远超内存的文件都能流畅使用。安全原子保存、多光标、
正则替换、批量文本操作、语法高亮、差异比较、十六进制视图、表格与脚本都内置其中。

### 2. 不把巨型日志发出去，也能完成调查

直接打开 10 GB 或 50 GB 日志，跳到指定时间，按级别或正则过滤，比较两个时间段，发现静默与突发，
把日志归组为消息模板，按时间合并日志，检查分布式追踪，并把带备注和摘录的证据收集为调查案例。通过
SSH、`https://`、`s3://`、压缩归档、容器、Kubernetes 和 systemd 访问的远程内容，都可以在本地完成
分析，无需先上传。

### 3. 带着证据清理并修复 AI 时代数据集

训练集、评测语料、模型会话记录和数据导出往往体积巨大、形态不一且涉及隐私。Verilume
检查其结构、发现漂移、按记录键选择性修复，并为每次改动留下凭据。未触及的字节保持原样，每次写入都可
校验、回滚、重放，或与后续文件版本对比。

### 4. 给 AI 代理一个有边界的本地视图

本地 MCP 服务器通过标准输入输出暴露只读检查工具：不开放网络端口，支持根目录限制、密钥脱敏与精简
结果。代理可以从本地数据中获得所需答案，默认既拿不到整个文件，也没有写入权限。

## 五步完成可审计修复

```sh
# 1. 检查结构并查看记录在哪些字段上不一致
verilume-cli validate train.jsonl --as jsonl
verilume-cli schema train.jsonl --top 20

# 2. 按记录键比较两个语料并生成补丁
verilume-cli keydiff before.jsonl after.jsonl --key id --patch changes.patch.jsonl

# 3. 应用补丁且不重写无关字节；记录旧值
verilume-cli repair train.jsonl --patches changes.patch.jsonl \
  --in-place --ledger repair.ledger.jsonl

# 4. 检查漂移或缺失文件，然后校验修复结果
verilume-cli ledger repair.ledger.jsonl --files
verilume-cli repair train.jsonl --verify repair.ledger.jsonl

# 5. 当审计链需要时回滚或重放
verilume-cli repair train.jsonl --revert repair.ledger.jsonl --in-place
```

`shapediff` 比较两个语料的结构形状；`repair` 也处理打包的 `.jsonl.gz`、`.zst`、`.xz` 和 `.bz2`
文件，保留键顺序、空白、转义与非记录行，拒绝含糊或冲突的补丁，并且是幂等的。`ledger --merge`
合并多轮战役台账；`redact` 与**安全分享**在分享前隐藏令牌、密码、Cookie、API 密钥和电子邮件地址。

## 面向 UltraEdit、EmEditor 与日常编辑器用户

Verilume 不只是修复工具，也是超大文件和日常小文件都能安心使用的桌面编辑器。小文件即时打开，同样享有完整的编辑、搜索、Markdown、表格、差异比较、十六进制视图与宏；10–50 GB 大文件依然流畅。

**编辑与安全保存。** 基于内存映射文件的 piece table 编辑、撤销/重做、剪切/复制/粘贴、复制/移动/
删除行、自动缩进与零拷贝多行选择。保存时先流式写入临时文件，执行 fsync，再原子替换原文件；可选的
`.bak` 备份与恢复日志保护崩溃或断电前尚未保存的工作。

**搜索、选择与批量操作。** 字面量与正则搜索约 4 GB/s，查找全部、匹配计数、使用捕获组（`$1`、
`${name}`）、转义（`\n`、`\t`）和大小写标记（`\u`、`\l`、`\U`、`\L`）的替换当前/全部、保留大小写、
在文件中替换以及按成对列表替换。5 万处以内的匹配是一次可撤销的编辑；更大任务流式写入原子交换文件，
并提供预览与取消。多光标（`Ctrl+D`、`Alt+F3`、`Ctrl+Alt+↑/↓`、`Ctrl+click`）、列/块选择
（`Alt+drag`、`Shift+Alt+arrows`）、用于数字序列或重复文本的列编辑器，以及行排序（升序、降序、
数值、自然或按列）、去重/计数、统计词数、添加前缀/后缀、反转、重新编号、去除空白、制表符与空格互换、
大小写转换、合并行、JSON 美化与压缩，均可在任意大小的文件上使用。

**代码工作与导航。** 为日志、JSON、XML/HTML、CSV/TSV、SQL、INI/TOML、YAML、CSS/SCSS/Less、
Markdown、Dockerfile、Makefile 以及 Python、JavaScript、TypeScript、Java、Kotlin、Swift、Dart、
C#、C/C++、Go、Rust、PHP、Ruby、Lua、PowerShell 和 Shell 脚本提供语法高亮。内置 One
Dark/Light、Monokai、GitHub、Solarized 与自定义代码配色；缩进参考线、括号处理、切换注释、补全单词
（`Ctrl+Space`）、带文件操作的文件夹侧栏、`Ctrl+P` 文件查找、`Ctrl+R` 符号列表、命令面板
（`Ctrl+Shift+P`）、可重绑快捷键与键盘宏（`F9` 录制、`F10` 播放）。支持带备注的书签、拆分视图
（`Ctrl+\\`）、流式差异与补丁应用、十六进制视图、二进制与文件夹比较、行号、自动换行、外部变更检测
以及**文件 → 属性…**（编码、换行符、最长行、首末时间戳、SHA-256）。包含会话恢复、命名会话与
**安全分享**。

**格式、舒适性与工具。** UTF-8、UTF-16 LE/BE、Windows-1251、Windows-1252 和 ISO-8859-1，支持
LF/CRLF/CR 检测与转换；CJK/emoji 单元格精确布局、输入法与从右到左文本；系统、深色/浅色、高对比度
和色盲友好主题；九种界面语言；屏幕阅读器支持。工具包括复制为 Markdown/HTML、剪贴板历史、八个
寄存器、插入日期/时间、Base64/URL/十六进制/HTML 实体/JSON 字符串编解码（含 JWT 预览）、对选区
运行命令或外部工具、移除 ANSI 转义、Markdown 预览、CSV/TSV 表格视图（原地单元格编辑、筛选、
排序、统计、透视、连接与导出），以及打印为 PDF/HTML/文本。

## 工作台还包括什么

- **大规模结构化数据。** CSV/TSV 表格支持筛选、排序、透视与连接；JSON 结构与 JSON Lines 查询；
  Parquet 与 Arrow 尾部统计信息及行读取；无需链接 SQLite 即可读取 SQLite 表；从 mysqldump、
  pg_dump 和 SQLite 转储中提取表。
- **日志取证。** 跟随增长日志并告警、按级别或正则筛选、按时间跳转、绘制错误直方图、将日志归组为
  模式、比较时间段、汇总 Web 访问日志、解析追踪、按时间合并日志、把证据收集到 `.bigtext-case`
  并导出 Markdown 事故报告。
- **Markdown 与报告。** 在当前面板或源码旁预览 Markdown，支持 Markdown 语法高亮，并可将搜索结果、
  日志比较、表格视图与调查案例复制或保存为 Markdown，用于审阅与交接。
- **可选 AI 助手。** 按 **Ctrl+K** 打开 Ask Verilume。请求会被转换为本地 Verilume 步骤（级别筛选、
  正则搜索、字段查询、直方图等）；模型只接收简短文件概况与精简结果，绝不会获得整个文件。在你选择
  云端 API 或本地模型（Ollama、LM Studio、llama.cpp）之前，AI 一直关闭；API 密钥保存在系统钥匙串中。
- **只读 MCP 网关。** `verilume-cli mcp --root ./data` 通过 stdio 将只读命令暴露为 MCP 工具，
  带有根目录限制、脱敏、结果大小上限，并默认不暴露写命令；只有显式允许时才能写入新文件。

完整细节与已知限制见 [FEATURES.md](FEATURES.md) 与
[FEATURES.md — Known limitations](FEATURES.md#known-limitations)。

## 版本、状态与路线图

| 版本 | 位置 | 定位 |
| --- | --- | --- |
| **社区版** | 本仓库，MIT | 开放核心：超大文件引擎、查看器/编辑器、CLI、数据集检查、修复与台账流程、脱敏、只读 MCP 服务器、日志取证、Markdown 预览 |
| **Pro** | 私有 `guangzhuwu/verilume-pro` | Quality & Repair Studio：仪表板、补丁预览与重放、战役对账、报告导出、CI 校验、MCP 审计与审批流程 |
| **Team / Enterprise** | 规划中 | 共享规则包、SSO 与权限、审批策略、审计导出、私有部署、MCP 网关、支持与自定义连接器 |

Pro 仓库已用继承的 MIT 基座和针对新增 Pro 代码的独立专有条款初始化；目前尚未实现 Pro 工作台模块。
社区版新增功能仍保持 MIT；Pro 功能独立开发，而不是把现有社区代码从开源仓库中移走。

| 阶段 | 重点 |
| --- | --- |
| **Phase 0 — 验证与打包** | 将 schema / validate / shape / keydiff / repair / ledger / redact / MCP 流程打包为「AI Dataset Repair Kit」，发布演示并寻找设计合作伙伴 |
| **Phase 1 — Pro Workbench MVP** | Quality & Repair Studio 仪表板、异常与漂移列表、补丁预览、应用/撤销/重放、战役对账、报告导出、CI `--verify`、受审计的 MCP 审批 |
| **Phase 2 — 代理层与团队** | 以只读为先的 MCP 网关，支持补丁提案与人工审批、共享规则包、私有/远程网关、SSO、审计导出 |
| **Phase 3 — 垂直行业与企业** | 日志/事故取证版本、AI 生成 Markdown 与报告的工件审阅、私有部署与企业治理 |

**发布状态：** Verilume 社区版源码为 **0.26.0**，包含 BigText 0.26.0 基座。**尚未发布 Verilume
二进制版本。** 上游 BigText 版本仍可在 [Erkinbek/bigtext releases](https://github.com/Erkinbek/bigtext/releases/latest)
获取。未来 Verilume 文件将使用以下名称；软件包渠道（Scoop、Homebrew、AUR、crates.io、winget）与
VS Code 扩展尚未发布：

| 平台 | 计划发布文件 |
| --- | --- |
| Windows 10 / 11 | `verilume-setup-windows-x64.exe`、`verilume-windows-x64.zip` |
| Linux x64 | `verilume-linux-x64.AppImage`、`verilume-linux-x64.deb`、`verilume-linux-x64.rpm`、`verilume-linux-x64.tar.gz` |
| macOS | `verilume-macos-arm64.app.zip`、`verilume-macos-x64.app.zip`、`verilume-macos-arm64.tar.gz`、`verilume-macos-x64.tar.gz` |

本仓库工作流构建的发布文件将带有签名的构建来源证明
（`gh attestation verify FILE --repo guangzhuwu/Verilume`），`verilume-sbom.cdx.json` 会列出
其中使用的 Rust 库（CycloneDX）。

## 从源码构建并运行

安装较新的 Rust 工具链，然后执行：

```sh
git clone https://github.com/guangzhuwu/Verilume.git
cd Verilume
cargo build --release
```

通过 `target/release/verilume` 运行 GUI。可脚本化的命令行是 `verilume-cli`（或按
[USAGE.md](USAGE.md) 所述使用同一二进制文件的 `--cli` 入口）。

```sh
# 带可审计台账检查并修复 JSONL 数据集
verilume-cli validate data.jsonl --as jsonl
verilume-cli repair data.jsonl --patches fixes.patch.jsonl \
  --in-place --ledger repair.ledger.jsonl
verilume-cli ledger repair.ledger.jsonl --files

# 为代理启动本地只读 MCP 服务器
verilume-cli mcp --root ./data

# 打开大日志并收集事故案例
verilume app.log
verilume-cli gaps app.log --min 30s
verilume-cli case incident.bigtext-case add app.log:120 --note "timeout began"
```

更多命令、快捷键和脚本示例见 [USAGE.md](USAGE.md)；构建说明见
[CONTRIBUTING.md](CONTRIBUTING.md#building)。

## 常见问题

**Verilume 只是 BigText 改了个名字吗？** 不是。Verilume 是独立分叉，拥有自己的目标：面向 AI 时代
产物的可审计数据修复与本地质量工作。它保留 BigText 的超大文件引擎与编辑器基座，并新增按记录键修复、
台账、漂移检查、MCP 网关、日志取证、Markdown 审阅以及独立的产品路线图。

**BigText 扮演什么角色，应该感谢谁？** 由 **Erkin Pardayev** 及其贡献者创建的 BigText 是本项目的
基座：流式引擎、GUI 框架、命令框架以及大量编辑器基础能力来自它。我们真诚感谢他们；BigText 仍是
[Erkinbek/bigtext](https://github.com/Erkinbek/bigtext) 上的独立项目，Verilume 与其没有隶属或官方
背书关系。详见[基座、致谢与许可](#基座致谢与许可)。

**哪些免费，哪些属于 Pro？** 本仓库的社区版在 MIT 许可证下免费开源。Pro 是面向工作室流程、团队与
治理的独立私有产品，不会关闭或移除社区版代码。

**修复为什么可审计？** 补丁按记录键定位，并保持无关字节不变。台账在每次写入前记录旧值；你可以校验
修复是否存在、回滚、重放、合并多轮战役台账，并检测后续文件漂移。完整流程见
[五步完成可审计修复](#五步完成可审计修复)。

**Verilume 会把我的数据发送到别处吗？** 默认不会。没有遥测。远程文件只连接你输入的服务器或地址。
AI 助手在你选择提供商之前保持关闭，只发送精简文件概况和少量步骤结果，而不是整个文件；发往云端的
文本会先经过与**安全分享**相同的脱敏处理。MCP 服务器是本地 stdio 进程，带有根目录限制与脱敏。
详情见[数据处理与隐私](#数据处理与隐私)。

**它能作为 UltraEdit 或 EmEditor 的实用替代品吗？** 可以。它无需把多 GB 文件载入内存即可打开、
搜索、编辑和保存，并内置多光标、列编辑、正则替换全部、排序、语法高亮、差异比较、十六进制视图、宏与
多种工具，而且免费开源。它有意不提供插件生态，重点放在超大文件、数据修复与本地调查上。

**现在有安装程序了吗？** 还没有。目前请按上面的方式从源码构建；发布构建是下一步打包工作。BigText
上游的官方下载仍可访问
[Erkinbek/bigtext releases](https://github.com/Erkinbek/bigtext/releases/latest)。

## 性能背景

Verilume 继承 BigText 的流式引擎，因此在准备 Verilume 专属基准测试期间，继承的测量数据可作为有用
参考。在 Windows 11 上、系统缓存中包含 1–50 GB 测试文件时，BigText 基座测得：

| 任务 | 结果 |
| --- | --- |
| 打开 → 显示首屏文本（1–50 GB） | 22–26 ms 绘制完成，约 0.1 s 显示在屏幕上 |
| 在 50 GB 文件中跳到某一行 | 不到 2 ms |
| 构建行索引 | 4.4–5.3 GB/s（50 GB 约 10 s） |
| 纯文本搜索 | 4.4–5.0 GB/s |
| 正则搜索 | 含字面部分时 4.0–4.6 GB/s |
| 在 10 GB 文件中全部替换 | 峰值内存 47–63 MB；耗时取决于磁盘 |
| 打开 50 GB 文件时的内存 | 108 MB |
| 启动 → 第一帧 | 139–157 ms |

这些数据测于 BigText 0.14.0，尚未以 Verilume 名义重新测试。测量方法、目标、原始报告以及与 klogg、
Notepad++、VS Code 等工具的对比见 [BENCHMARKS.md](BENCHMARKS.md)。

## 界面一览

| 在 10 GB 日志中用正则搜索（2.5 GB/s） | 比较两个日志 |
| --- | --- |
| ![在 10 GB 日志中用正则查找全部：4 秒找到 166 处匹配](docs/img/search.webp) | ![两个日志文件的流式差异，差异列在文本下方](docs/img/compare.webp) |
| **10 GB 文件中间的十六进制视图** | **浅色主题、JSON、拆分视图与书签** |
| ![10 GB 文件偏移 0x140000000 处的十六进制视图](docs/img/hex.webp) | ![浅色主题下带语法高亮的 JSON 文件、拆分视图和书签](docs/img/json.webp) |

截图由应用自身生成：
`verilume --screenshots DIR testdata/random-lines-10g.txt`。

## 延伸阅读

- [FEATURES.md](FEATURES.md)：全部功能细节与已知限制。
- [USAGE.md](USAGE.md)：命令行、`verilume-cli` 与键盘快捷键。
- [BENCHMARKS.md](BENCHMARKS.md)：性能测量方法与复现方式。
- [CONTRIBUTING.md](CONTRIBUTING.md)：构建、架构、测试、网站与发布流程。
- [CHANGELOG.md](CHANGELOG.md)：各版本变更。
- [SECURITY.md](SECURITY.md)：私下报告安全问题。
- 网站指南：[打开超过 Excel 1,048,576 行的 CSV](https://guangzhuwu.github.io/Verilume/guides/open-csv-larger-than-excel/)、
  [打开 10 GB 日志](https://guangzhuwu.github.io/Verilume/guides/open-large-log-file/)、
  [从 mysqldump 提取单个表](https://guangzhuwu.github.io/Verilume/guides/extract-table-from-mysqldump/)。

## 数据处理与隐私

除非你主动请求，Verilume 不会向其他联网系统传输信息。

- **更新检查：** 仅在你选择**帮助 → 检查更新…**时进行，或在你首次启动允许自动检查后每天一次。
  请求发往 GitHub API，只携带 Verilume 版本号，不包含关于你或文件的信息。**立即更新**会从 GitHub
  下载新版本。
- **远程文件：** **打开远程文件或 URL…**只连接你输入的服务器或地址，SSH 使用你自己的 `ssh` 密钥。
- **AI 助手：** 在你于 **AI → AI 设置…**选择提供商之前保持关闭且不发送内容。之后请求会携带简短
  文件概况与精简步骤结果发往该提供商，绝不会发送整个文件；发往云端的行会经过**安全分享**脱敏，
  单个问题默认最多发送 16 KB 文件文本，且首次请求每个提供商前会展示将要发送的内容。`localhost`
  本地模型让一切留在这台机器上。API 密钥保存在系统钥匙串（便携模式为加密文件），不写入设置。
- **MCP 服务器：** 仅本地 stdio，带根目录限制、脱敏、结果大小上限，默认不提供写工具。
- Verilume 不收集任何遥测、使用统计或崩溃报告。

## 基座、致谢与许可

Verilume 站在 [BigText](https://github.com/Erkinbek/bigtext) 的肩膀上；BigText 由 **Erkin
Pardayev** 及其贡献者创建。我们真诚感谢他们的开源工作：BigText 是本项目的基座，没有它就不会有
Verilume。BigText 始终是独立项目，欢迎访问、使用并支持
[Erkinbek/bigtext](https://github.com/Erkinbek/bigtext)。Verilume 是独立分叉，与 BigText 项目
没有隶属或官方背书关系。原始版权声明与分叉归属分别保留在 [LICENSE](LICENSE) 与
[NOTICE](NOTICE) 中。

| | |
|---|---|
| **继承自 BigText 的基座** | 流式超大文件引擎、内存映射 I/O、高速字面量与正则搜索、GUI 框架、命令框架、基础超大文件编辑器与查看器，以及大部分既有编辑功能 |
| **Verilume 发展的方向** | 数据质量检查与记录级修复（`validate`、`schema`、`shapediff`、`keydiff`、`repair`、`ledger`）、基于台账的可回滚可验证修改、漂移检测、面向 AI 代理的只读本地 MCP 网关、日志取证与调查案例、Markdown 审阅与报告、可选 AI 助手，以及持续改进的编辑器与日志查看体验 |

Verilume 社区版由 Verilume contributors 维护：

- BigText 上游：[github.com/Erkinbek/bigtext](https://github.com/Erkinbek/bigtext)，作者
  Erkin Pardayev
- Verilume 仓库：[github.com/guangzhuwu/Verilume](https://github.com/guangzhuwu/Verilume)
- 维护者：[github.com/guangzhuwu](https://github.com/guangzhuwu)

本项目依据 [MIT 许可证](LICENSE) 授权。原始 BigText 版权声明保留在 [LICENSE](LICENSE) 中；
分叉归属见 [NOTICE](NOTICE)。工具栏图标来自 [Phosphor Icons](https://phosphoricons.com)
（[MIT 许可证](LICENSE-PHOSPHOR)）。
