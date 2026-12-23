# Verilume — 超大文件编辑器、日志查看器与可审计数据工作台

**面向 AI 时代产物的本地优先数据质量、可审计修复与超大文件工作台。**

[![build](https://github.com/guangzhuwu/Verilume/actions/workflows/build.yml/badge.svg)](https://github.com/guangzhuwu/Verilume/actions/workflows/build.yml)
[![release](https://img.shields.io/github/v/release/guangzhuwu/Verilume?sort=semver)](https://github.com/guangzhuwu/Verilume/releases/latest)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![website](https://img.shields.io/badge/website-guangzhuwu.github.io%2FVerilume-2dd4bf)](https://guangzhuwu.github.io/Verilume/zh/)

**语言：** [English](README.md) · 简体中文

Verilume 是一个本地优先的桌面与命令行工作台，用于处理超大文本、日志、数据集以及 AI 时代的各类
数据产物。它可以在不把文件整体载入内存的情况下打开、搜索、**编辑**并比较从数 MB 到 50 GB 的文件，
既是 UltraEdit 与 EmEditor 的免费开源替代品，也为 JSONL、CSV、Parquet、Arrow、SQLite、SQL
转储和日志提供可审计的检查与修复流程。

本仓库中的**社区版（Community Edition）**以 MIT 许可证免费开源。它构建在 Erkin Pardayev 创建的
[BigText](https://github.com/Erkinbek/bigtext) 之上；流式超大文件引擎、GUI 框架、命令框架以及
大量编辑器基础能力均来自 BigText，没有它就没有 Verilume。

**[官网](https://guangzhuwu.github.io/Verilume/zh/) · [全部功能](FEATURES.md) · [用法](USAGE.md) · [Русский](https://guangzhuwu.github.io/Verilume/ru/) · [O'zbekcha](https://guangzhuwu.github.io/Verilume/uz/) · [English](https://guangzhuwu.github.io/Verilume/) · [Español](https://guangzhuwu.github.io/Verilume/es/) · [Português](https://guangzhuwu.github.io/Verilume/pt/) · [Deutsch](https://guangzhuwu.github.io/Verilume/de/) · [Türkçe](https://guangzhuwu.github.io/Verilume/tr/)**

![Verilume 立即打开 50 GB 日志，跳转到末尾和中间，用正则表达式搜索并持续接收匹配结果，同时跟随持续增长的日志](docs/img/demo.gif)

## 构建于 BigText 之上，但有自己的方向

Verilume 站在 [BigText](https://github.com/Erkinbek/bigtext) 的肩膀上；BigText 由 **Erkin
Pardayev** 及其贡献者创建。我们真诚感谢他们的开源工作：BigText 是本项目的基座，没有它就不会有
Verilume。BigText 始终是一个独立的项目，欢迎访问、使用并支持
[Erkinbek/bigtext](https://github.com/Erkinbek/bigtext)。Verilume 是独立分叉，与 BigText 项目
没有隶属或官方背书关系。原始版权声明与分叉归属分别保留在 [LICENSE](LICENSE) 与
[NOTICE](NOTICE) 中。

Verilume **不是 BigText 改名后的翻版**。它保留超大文件编辑器与日志查看器作为基础，并在此之上增加
新的目标：成为面向 AI 时代产物的**本地优先数据质量、可审计修复与超大文件工作台**。

| | |
|---|---|
| **继承自 BigText 的基座** | 流式超大文件引擎、内存映射 I/O、高速字面量与正则搜索、GUI 框架、命令框架、基础超大文件编辑器与查看器，以及大部分既有编辑功能 |
| **Verilume 发展的方向** | 数据质量检查与记录级修复（`validate`、`schema`、`shapediff`、`keydiff`、`repair`、`ledger`）、基于台账的可回滚可验证修改、漂移检测、面向 AI 代理的只读本地 MCP 网关、日志取证与调查案例、Markdown 审阅与报告、可选 AI 助手，以及持续改进的编辑器与日志查看体验 |

## 为什么选择 Verilume

- **数据太大，普通工具装不下。** 日志、导出文件、模型会话记录和评测集动辄达到 GB 级。Verilume
  只读取屏幕需要的内容，搜索速度约 4 GB/s，打开 50 GB 文件时内存占用约 110 MB。
- **每一次修改都必须可证明。** 修复记录不只是替换文本：应按记录键精准修改，保持未涉及字节原样，
  将旧值写入台账，并支持校验、回滚、重放、合并以及漂移检查。
- **AI 代理需要安全的本地边界。** Verilume 将只读检查命令通过标准输入输出作为 MCP 服务器暴露，
  并支持根目录限制与脱敏。文件留在本机，代理只拿到精简结果。

## 面向超大文件的完整编辑器

Verilume 是完整的文本编辑器，而不是只能查看的阅读器。如果你在寻找 UltraEdit 或 EmEditor
的开源替代品，它提供了这类用户需要的编辑、搜索、文本处理与代码编辑能力，同时即使面对远超内存
大小的文件也能保持流畅。

- **真正的编辑与安全保存。** 基于内存映射文件的 piece table 编辑、撤销/重做、剪切/复制/粘贴、
  复制/移动/删除行、自动缩进、全选与零拷贝多行选区。保存时流式写入临时文件、fsync 并原子替换
  原文件；可选 `.bak` 备份与恢复日志可在崩溃或断电后找回未保存内容。
- **高速查找与替换。** 字面量与正则搜索约 4 GB/s、全部查找、匹配计数器、替换当前/全部，支持
  捕获组（`$1`、`${name}`）、转义（`\n`、`\t`）与大小写标记（`\u`、`\l`、`\U`、`\L`）、
  保持大小写（Keep case）、在文件中替换以及按配对列表替换。最多 50,000 个匹配可作为一次可撤销
  编辑；更大规模会流式执行原子替换，并提供预览与取消。
- **强大的选区与多光标编辑。** 类似 Sublime Text 的多光标（`Ctrl+D`、`Alt+F3`、
  `Ctrl+Alt+↑/↓`、`Ctrl+click`）、列/块选择（`Alt+drag`、`Shift+Alt+arrows`）、列编辑器
  （填充数字序列或重复文本）、列标尺以及整行鼠标选择。
- **任意大小的批量文本处理。** 行排序（升序、降序、数值、自然顺序或按列）、删除或统计重复行、
  统计词频、每隔 N 行添加前缀/后缀、反转、重新编号、去除空白、空格与制表符互转、大小写转换、
  合并行，以及 JSON 美化或压缩。超过 64 MB 时，支持的操作会流式处理整个文件并原子替换磁盘文件。
- **代码编辑器能力。** 支持日志、JSON、XML/HTML、CSV/TSV、SQL、INI/TOML、YAML、CSS/SCSS/Less、
  Markdown、Dockerfile、Makefile，以及 Python、JavaScript、TypeScript、Java、Kotlin、Swift、
  Dart、C#、C/C++、Go、Rust、PHP、Ruby、Lua、PowerShell 和 shell 脚本的语法高亮。提供
  One Dark/Light、Monokai、GitHub、Solarized 与自定义代码配色；缩进参考线、括号处理、切换注释、
  单词补全（`Ctrl+Space`）、带文件操作的文件夹侧栏、`Ctrl+P` 查找文件、`Ctrl+R` 列出符号、
  命令面板（`Ctrl+Shift+P`）、可重新绑定的快捷键以及键盘宏（`F9` 录制、`F10` 播放）。
- **导航与审阅。** 带备注的书签、分栏视图（`Ctrl+\\`）、流式差异比较与应用补丁、十六进制视图、
  二进制与文件夹比较、行号、自动换行、外部变更检测，以及 **File → Properties…**（编码、换行类型、
  最长行、首末时间戳、SHA-256）。支持会话恢复、命名会话与注重隐私的 **Share safely** 导出。
- **编码、脚本与无障碍。** 支持 UTF-8、UTF-16 LE/BE、Windows-1251、Windows-1252 与
  ISO-8859-1，并检测与转换 LF/CRLF/CR；CJK/emoji 单元格精确布局、输入法候选框与从右到左文本；
  系统、深色/浅色、高对比度与色盲友好主题；九种界面语言；屏幕阅读器支持。
- **编辑器内置工具。** 复制为 Markdown/HTML、剪贴板历史、八个寄存器、插入日期/时间、
  Base64/URL/十六进制/HTML 实体/JSON 字符串解码与编码（带 JWT 预览）、对选区运行命令或外部工具、
  去除 ANSI 转义、Markdown 预览、CSV/TSV 表格视图及就地单元格编辑、筛选、排序、统计、透视、连接与
  导出，以及打印为 PDF/HTML/纯文本。

## 版本划分

| 版本 | 位置 | 定位 |
| --- | --- | --- |
| **社区版 Community** | 本仓库，MIT | 开源核心：超大文件引擎、查看/编辑器、CLI、数据集检查、修复与台账、脱敏、只读 MCP 服务器、日志取证、Markdown 预览 |
| **专业版 Pro** | 私有仓库 `guangzhuwu/verilume-pro` | Quality & Repair Studio：质量仪表盘、补丁预览与重放、战役对账、报告导出、CI 校验、MCP 审计与审批流程 |
| **团队 / 企业版** | 规划中 | 共享规则包、SSO 与权限、审批策略、审计导出、私有部署、MCP 网关、支持与定制连接器 |

Pro 仓库已初始化，继承了 MIT 基座并为新增 Pro 代码采用独立的专有许可条款，但目前尚未实现 Pro
工作台模块。社区版功能保持 MIT 开源；Pro 新功能在独立仓库开发，而不是把现有社区代码移出开源仓库。

## 当前状态

- Verilume 社区版当前版本为 **0.26.0**，在 Verilume 品牌下继承了 BigText 0.26.0 的功能集。
- Verilume **尚未发布二进制版本**，请按下文从源码构建。
- 当前产品主楔子是已经通过 CLI 和本地 MCP 服务器提供的 **AI 数据集修复流程**。更完整的 Pro
  工作台与团队网关将在后续阶段开发。

## 现已可用的能力

### 数据质量与可审计修复

现有命令覆盖了无需上传数据的核心“校验 → 修复 → 审计”闭环：

- **检查结构与一致性**：`validate` 查找格式错误的 CSV/TSV 行或 JSON/JSONL；`schema` 报告记录在
  字段上的分歧；`shapediff` 比较两个语料集的结构形态；`keydiff` 按记录键比较 JSON Lines
  记录并可输出补丁。
- **按记录键修复**：`repair` 应用补丁文件，不改写无关字节。它保留键顺序、空格、转义、数字和
  非记录行，支持压缩的 `.jsonl.gz`、`.zst`、`.xz` 与 `.bz2` 文件，拒绝有歧义或冲突的补丁，
  并保持幂等。
- **审计每次修改**：`--ledger FILE` 在写入前追加旧值。基于台账，`--revert` 恢复文件，`--replay`
  重放最新状态，`ledger --merge` 合并多轮战役记录，`ledger --files` 检测内容漂移或缺失文件，
  `--verify` 检查修正是否真正生效。
- **安全分享**：`redact` 与 GUI 的“Share safely”流程可隐藏密钥、令牌、密码、Cookie 和电子邮箱，
  可选择同时隐藏 IP 地址。
- **大规模数据检查**：CSV/TSV 表格支持筛选、排序、透视和连接；JSON 结构视图与 JSON Lines 查询；
  Parquet 与 Arrow 页脚统计和行读取；无需链接 SQLite 即可读取 SQLite 表；提取 mysqldump、
  pg_dump 与 SQLite 转储中的表。

```sh
verilume-cli validate train.jsonl --as jsonl
verilume-cli schema train.jsonl --top 20
verilume-cli keydiff before.jsonl after.jsonl --key id --patch changes.patch.jsonl
verilume-cli repair train.jsonl --patches changes.patch.jsonl --in-place --ledger repair.ledger.jsonl
verilume-cli ledger repair.ledger.jsonl --files
verilume-cli repair train.jsonl --revert repair.ledger.jsonl --in-place
```

### 本地 MCP 网关

`verilume-cli mcp`（或 `verilume --mcp`）通过进程的标准输入输出，将 Verilume 的只读命令作为
Model Context Protocol 工具提供给其他程序：

- 不开放网络端口；父级代理进程拥有管道，并在管道关闭时停止服务器。
- 每个只读命令对应一个工具，参数直接读取该命令的帮助信息，因此新增命令无需维护另一份工具清单。
- `--root DIR` 限制可访问目录，越界的路径或符号链接会被拒绝。
- 返回结果经过配置好的脱敏处理，默认最多 16 KB。
- 修改文件、消耗 AI 额度或再启动服务器的命令不会暴露。除非指定 `--allow-write`，否则拒绝写入；
  即使允许，也只能写入尚不存在的新文件名。

### 日志取证

- 跟随增长中的日志并触发告警，按级别或正则过滤，跳转到指定时间，绘制错误直方图，并将日志归组为
  消息模板。
- 比较两份日志或两个时间范围，找出新增/消失的模式、5xx 比例与 p95 延迟。
- 用 `gaps` 查找静默与突发，用 Web 访问日志报告汇总热门 URL、按分钟统计 5xx 与最慢请求，解析
  分布式追踪，并按时间合并日志。
- 将多个文件中的证据收集到调查案例（`.bigtext-case`），检查源文件是否移动或变化，并导出
  Markdown 事故报告。
- 打开本地或远程 Docker、Kubernetes、systemd 日志，通过 SSH、`https://` 或 `s3://` 打开文件，
  无需手工解压即可查看压缩归档。

### Markdown 与报告

- 支持在当前面板或源码旁预览 Markdown，并支持 Markdown 语法高亮。
- 可将搜索结果、日志比较、表格视图、调查案例等复制或保存为 Markdown，用于审阅、交接或事故记录。

### 可选 AI 助手

按 **Ctrl+K** 打开 Ask Verilume：请求会被转换为在本机执行的 Verilume 步骤，例如级别过滤、正则
搜索、字段查询或直方图。模型只接收简短的文件概况与步骤结果，而不是整个文件。AI 默认关闭，只有
你选择提供商后才会启用；可用云端 API 或本地模型（Ollama、LM Studio、llama.cpp），API 密钥保存
在系统钥匙串中。

全部功能详见 [FEATURES.md](FEATURES.md)，已知限制见
[FEATURES.md — Known limitations](FEATURES.md#known-limitations)。

## 快速开始

使用较新的 Rust 工具链从源码构建：

```sh
git clone https://github.com/guangzhuwu/Verilume.git
cd Verilume
cargo build --release
```

然后运行 GUI（`target/release/verilume`）或脚本化 CLI：

```sh
# 带可审计台账检查并修复 JSONL 数据集
verilume-cli validate data.jsonl --as jsonl
verilume-cli repair data.jsonl --patches fixes.patch.jsonl --in-place --ledger repair.ledger.jsonl
verilume-cli ledger repair.ledger.jsonl --files

# 为代理启动本地只读 MCP 服务器
verilume-cli mcp --root ./data

# 打开超大日志并收集事故案例
verilume app.log
verilume-cli gaps app.log --min 30s
verilume-cli case incident.bigtext-case add app.log:120 --note "timeout began"
```

完整命令行、所有 `verilume-cli` 命令与快捷键见 [USAGE.md](USAGE.md)，构建说明见
[CONTRIBUTING.md](CONTRIBUTING.md#building)。

## 下载

Verilume 目前**尚未发布二进制版本**。请使用 `cargo build --release` 从源码构建；当前首个社区版
分叉与 BigText 0.26.0 基座具有相同功能集。

上游 BigText 的版本仍可在
[Erkinbek/bigtext](https://github.com/Erkinbek/bigtext/releases/latest) 获取。本仓库发布自己的
文件时，将使用以下名称：

| 平台 | 未来发布文件 |
| --- | --- |
| Windows 10 / 11 | `verilume-setup-windows-x64.exe`, `verilume-windows-x64.zip` |
| Linux x64 | `verilume-linux-x64.AppImage`, `verilume-linux-x64.deb`, `verilume-linux-x64.rpm`, `verilume-linux-x64.tar.gz` |
| macOS | `verilume-macos-arm64.app.zip`, `verilume-macos-x64.app.zip`, `verilume-macos-arm64.tar.gz`, `verilume-macos-x64.tar.gz` |

包管理器渠道（Scoop、Homebrew、AUR、crates.io、winget）与 VS Code 扩展尚未面向 Verilume 发布。
在此之前，可安装上游 BigText 或从源码构建 Verilume。

由本仓库工作流构建的发布文件将携带签名构建来源证明：
`gh attestation verify FILE --repo guangzhuwu/Verilume`，同时 `verilume-sbom.cdx.json` 会列出
其中使用的 Rust 库（CycloneDX）。

## 产品路线图

| 阶段 | 重点 |
| --- | --- |
| **阶段 0 — 验证与包装** | 将现有 schema / validate / shape / keydiff / repair / ledger / redact / MCP 工作流包装为 “AI Dataset Repair Kit”，发布演示并寻找设计合作伙伴 |
| **阶段 1 — Pro Workbench MVP** | Quality & Repair Studio 仪表盘、异常与漂移列表、补丁预览、应用/回滚/重放、战役对账、报告导出、CI `--verify`、带审计的 MCP 审批 |
| **阶段 2 — 代理层与团队化** | 默认只读的 MCP 网关，支持补丁提案与人工审批，共享规则包、私有/远程网关、SSO 与审计导出 |
| **阶段 3 — 垂直化与企业化** | 日志/事故取证版、AI 生成的 Markdown 与报告审阅模块、私有部署与企业治理 |

## 与其他工具的比较

Notepad++ 与 VS Code 会把整个文件读入内存，因此 10 GB 日志至少需要 10 GB 可用内存。专为超大文件
设计的编辑器要么收费，要么只能查看：EmEditor Professional 为订阅制（免费版仅限家庭和学校使用，
且没有大文件控制器或过滤功能），UltraEdit 采用订阅或永久许可，klogg 只能查看与搜索、不能编辑。
Verilume 可在 Windows、Linux 与 macOS 上打开、搜索并**编辑**任意大小的文件，而且免费开源。关于
klogg、Notepad++、VS Code 与 Verilume 在一台电脑上打开 1 GB 和 10 GB 文件时的内存占用与耗时，
见 [BENCHMARKS.md](BENCHMARKS.md#comparing-with-other-editors)。

| 编辑器 | 价格 | 开源 | 平台 | 10 GB 文件 | 编辑超大文件 |
| --- | --- | --- | --- | --- | --- |
| **Verilume** | 免费 | ✅ MIT | Windows, Linux, macOS | ✅ 仅读取屏幕部分，约 100 MB 内存 | ✅ 流式替换、原子保存 |
| EmEditor | 付费订阅（免费版仅限家庭和学校使用） | ❌ | Windows；2026 年 11 月起有 macOS 预览版 | ✅ | ✅ |
| UltraEdit | 付费（订阅或永久许可） | ❌ | Windows, Linux, macOS | ✅ | ✅ |
| klogg | 免费 | ✅ GPL-3.0 | Windows, Linux, macOS | ✅ | ❌ 仅查看与搜索 |
| Notepad++ | 免费 | ✅ GPL | Windows | ⚠️ 整体载入内存；32 位版本拒绝超过 2 GB 的文件 | ⚠️ 仅限内存容纳的部分 |
| VS Code | 免费 | ✅ MIT (Code - OSS) | Windows, Linux, macOS | ⚠️ 整体载入内存；1.147 默认无法显示 1 GB 文件（会提示 “Open Anyway”） | ⚠️ 仅限内存容纳的部分 |

<sub>2026 年 11 月 23 日根据各项目官方页面核对：
[EmEditor](https://www.emeditor.com/)、[EmEditor Free](https://www.emeditor.com/text-editor-features/emeditor-free/)、
[EmEditor prices](https://www.emeditor.com/buy/)、
[EmEditor 26.4: editing in Fast View](https://www.emeditor.com/emeditor-core/emeditor-v26-4-released-edit-huge-files-in-fast-view-mode-faster-startup-and-31-smaller-files/)、
[EmEditor for Mac Preview 1](https://www.emeditor.com/emeditor-mac/emeditor-for-mac-preview-1-released/)、
[UltraEdit large files](https://www.ultraedit.com/support/tutorials-power-tips/ultraedit/large-file-handling/)、
[UltraEdit subscription](https://www.ultraedit.com/pricing/) 与 [perpetual](https://www.ultraedit.com/perpetual-pricing/) 价格、
[klogg](https://github.com/variar/klogg)、
[Notepad++ file loading](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/master/PowerEditor/src/ScintillaComponent/Buffer.cpp)、
[VS Code text buffer](https://code.visualstudio.com/blogs/2018/03/23/text-buffer-reimplementation)。
信息过期？请[提交 issue](https://github.com/guangzhuwu/Verilume/issues)。</sub>

## 截图

| 在 10 GB 日志上执行正则搜索（2.5 GB/s） | 比较两份日志 |
| --- | --- |
| ![在 10 GB 日志上用正则表达式全部查找：4 秒内 166 个匹配](docs/img/search.webp) | ![两份日志文件的流式差异比较，下方列出差异](docs/img/compare.webp) |
| **10 GB 文件中段的十六进制视图** | **浅色主题、JSON、分栏视图、书签** |
| ![10 GB 文件偏移 0x140000000 处的十六进制视图](docs/img/hex.webp) | ![带语法高亮、分栏视图和书签的 JSON 文件](docs/img/json.webp) |

这些截图由应用自身生成：`verilume --screenshots DIR testdata/random-lines-10g.txt`。

## 用法

```
verilume app.log:120                                     open a file at line 120
verilume --find ERROR app.log                            open it and search
journalctl -f | verilume -                               follow standard input
verilume-cli filter -i timeout app.log -o timeouts.log   save the matching lines
verilume-cli repair data.jsonl --patches p.jsonl --in-place --ledger repair.ledger.jsonl
verilume-cli mcp --root ./data                           serve read-only tools to an agent
```

完整命令列表见 [USAGE.md](USAGE.md)。

## 实测性能

数据来自 2026 年 11 月 24 日晚间（PC 空闲）在 Windows 11 Pro、Intel Core Ultra 9 285（24 核）、
191 GB 内存、NVMe SSD 上运行的 upstream BigText 0.14.0 release 构建；文件位于操作系统页缓存中，
每项为 3 次运行的范围。未测量冷磁盘、Linux 与 macOS。GUI 数据来自 upstream `bigtext --bench-ui`
（帧时间 = 包含我们布局的单个 egui 帧 CPU 时间），核心数据来自 upstream `bigtext-bench`。
Verilume 继承了这些代码，但尚未以新名称重新运行这些基准。方法、定义、测试文件生成器与复现方式见
**[BENCHMARKS.md](BENCHMARKS.md)**；原始报告位于 [`bench/2026-11-24-windows/`](bench/2026-11-24-windows/)。

### 目标

| 目标 | 要求 | 实测 | |
|---|---|---|---|
| 打开 → 首屏文本 | < 200 ms | GUI 绘出首屏 22.8–25.4 ms（1 GB … 50 GB）；在这台电脑上呈现首帧还需约 80 ms，因此约 0.1 s 显示到屏幕（[原因](BENCHMARKS.md#summary)）；worker 打开 + 检测 1.1–1.2 ms | ✅ |
| 跳转到行（已建立索引，1 / 10 / 50 GB） | < 50 ms | 包含跳转 + 布局的帧：平均 1.09–1.14 ms，最大 1.57 ms；核心查找 + 50 行布局平均 0.03–0.05 ms | ✅ |
| 建立索引前跳转到行（估算） | < 500 ms | 帧平均 1.33–1.48 ms，最大 1.93 ms（索引到达后自动修正） | ✅ |
| 建索引/滚动期间的 UI 帧时间 | < 16 ms | 50 GB 建索引时每帧 PageDown：平均 1.07–1.08 ms，p99 1.34–1.41 ms，最大 2.31 ms（600 帧）；2 GB 单行：最大 2.21 ms | ✅ |
| 字面量搜索吞吐 | ≥ 1 GB/s | 4.88–4.99 GB/s（10 GB），4.85–4.94 GB/s（50 GB），4.72–4.79 GB/s（2 GB 单行）；忽略大小写 4.14–4.62 GB/s | ✅ |
| 简单正则吞吐 | ≥ 200 MB/s | `id=99\d{4} ` 4.05–4.58 GB/s，`ERROR\] id=\d+ timeout` 4.03–4.58 GB/s；解码后的 UTF-16 / cp1251 正则 1.59–1.61 / 1.38–1.42 GB/s | ✅ |
| 10 GB 文件全部替换，私有内存 | < 300 MB | 2220 万次替换，峰值私有内存 46.6 MB；写入 10 GB 耗时 17.1–19.2 s，受当时磁盘写入速度限制（见 [BENCHMARKS.md](BENCHMARKS.md#summary)） | ✅ |
| 打开 50 GB 文件后的空闲私有内存 | < 200 MB | GUI 建索引后 107–108 MB（其中约 95 MB 是 GUI/GL 基线）；核心进程 13 MB | ✅ |
| 启动 → 首次绘制 | < 300 ms | 139–157 ms（进程启动 → 首帧结束） | ✅ |

### 详情

| 文件 | 索引时间（吞吐） | 索引内存 | 行数 |
|---|---|---|---|
| random-lines-1g.txt | 0.22 s (4.47–4.64 GB/s) | 130 KB | 9,069,553 |
| random-lines-10g.txt | 1.90–1.91 s (5.23–5.25 GB/s) | 2.0 MB | 90,713,192 |
| random-lines-50g.txt | 9.7–9.9 s (5.06–5.17 GB/s) | 8.1 MB (0.016 % of file) | 453,592,927 |
| single-line-2g.txt | 0.40–0.41 s (4.89–4.96 GB/s) | 260 KB | 1 |
| short-lines-100m.txt | 0.10 s (4.40–4.57 GB/s) | 65 KB | 100,000,001 |
| utf16le.txt (64 MB) | 0.01–0.02 s | 8 KB | 690,320 |
| cp1251.txt (64 MB) | 0.01 s | 8 KB | 1,091,711 |

- 强制使用分块回退（1 GB）：核心首屏 1.4 ms，单线程搜索 3.57–3.66 GB/s，私有内存 67 MB
  （64 MB 块缓存）。
- 2 GB 单行：建索引期间 PageDown 帧两次运行平均 1.84–1.87 ms（第三次 486 帧中超出 0.25 ms），
  建索引后跳转 0.39–0.41 ms。
- 在 10 GB 文件执行全部查找或全部替换期间关闭窗口会立即退出，文件保持不变，不留下临时文件。
- 自 0.1.0（2026 年 10 月 24 日）后未重新测量：保存编辑后的 1 GB 文件（在索引仍在进行时于顶部编辑）
  的写入 + fsync + 原子替换 + 重开耗时 0.9–1.1 s；不含字面量的正则 `[a-z]{9,} [a-z]{9,}` 速度为
  672 MB/s。
- 内存设计说明：在 Windows 上映射整个 50 GB 文件会预先提交约 100 MB（文件大小 / 512），因此 UI
  使用 288 MB 视图的小型 LRU 缓存，worker 用位置读取流式处理并复用缓冲区。这样内存保持平稳，
  索引速度也快于首次访问缺页（用 0.1.0 测量为 2.4 对 1.6 GB/s）；重复搜索约 4 GB/s，而不是已完全
  映射时约 10 GB/s。

## 文档

- [FEATURES.md](FEATURES.md)：完整功能与已知限制。
- [USAGE.md](USAGE.md)：命令行、`verilume-cli` 与快捷键。
- [CONTRIBUTING.md](CONTRIBUTING.md)：构建、架构、测试、网站与发布。
- [CHANGELOG.md](CHANGELOG.md)：每个版本的变更记录。
- [SECURITY.md](SECURITY.md)：私下报告安全问题。
- 官网指南：[超过 Excel 1,048,576 行的 CSV](https://guangzhuwu.github.io/Verilume/zh/guides/open-csv-larger-than-excel/)、
  [10 GB 日志文件](https://guangzhuwu.github.io/Verilume/zh/guides/open-large-log-file/)、
  [从 mysqldump 提取单表](https://guangzhuwu.github.io/Verilume/zh/guides/extract-table-from-mysqldump/)。

## 隐私

除非用户或安装、运行该程序的人明确要求，本程序不会向其他联网系统传输任何信息。

- **更新检查**：仅在你主动请求（**Help → Check for updates…**）或首次启动时同意自动检查后每天一次。
  请求发送到 GitHub API（`api.github.com`），仅包含 Verilume 版本信息，不涉及你或你的文件。
  **Update now** 会从 GitHub 下载新版本，适用 GitHub 的
  [隐私声明](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement)。
- **远程文件**：**Open remote file or URL…** 只连接你输入的服务器或地址，SSH 使用你自己的 `ssh`
  与密钥。
- **AI 助手**：默认关闭，只有你在 **AI → AI settings…** 选择提供商后才会发送数据。你在
  **Ask Verilume** 输入的问题会连同打开文件的简短概况（类型、大小、格式与前几行）以及 Verilume
  在本机执行的步骤结果（计数与最多 20 行）发送给该提供商，文件本身永不发送。发送到云端提供商的
  文本行会先经过与 **Share safely** 相同的脱敏（令牌、密钥、密码、Cookie、邮箱，以及可选的 IP
  地址）；单次问题最多发送 16 KB 文件文本（可调整）；首次向每个提供商请求前会展示将发送的内容。
  如果使用本机服务器（`localhost` 上的 Ollama、LM Studio、llama.cpp 或 vLLM），数据不会离开本机。
  API 密钥保存在系统钥匙串（便携模式为加密文件），不写入设置文件。你发送的内容适用提供商自身的
  隐私政策。
- Verilume 不收集任何遥测、使用统计或崩溃报告。

## 致谢与上游

Verilume 社区版由 Verilume contributors 维护。本项目分叉自
[BigText](https://github.com/Erkinbek/bigtext)，其基座属于 BigText 作者 **Erkin Pardayev** 与
BigText 贡献者；感谢你们的开源工作让这个项目成为可能。

- BigText 上游：[github.com/Erkinbek/bigtext](https://github.com/Erkinbek/bigtext)，作者
  Erkin Pardayev
- Verilume 仓库：[github.com/guangzhuwu/Verilume](https://github.com/guangzhuwu/Verilume)
- 维护者：[github.com/guangzhuwu](https://github.com/guangzhuwu)

本项目依据 [MIT 许可证](LICENSE) 授权。原始 BigText 版权声明保留在 [LICENSE](LICENSE) 中；
分叉归属见 [NOTICE](NOTICE)。工具栏图标来自 [Phosphor Icons](https://phosphoricons.com)
（[MIT 许可证](LICENSE-PHOSPHOR)）。
