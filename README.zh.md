# Verilume — 好用的可审计数据修复的超大文件与海量小文件编辑器

**在 BigText 基座上打造的好用、快速的海量小文件与超大文件编辑器，兼具可审计数据修复、日志取证与
面向 AI 代理的有边界 MCP 网关。**

[![build](https://github.com/guangzhuwu/Verilume/actions/workflows/build.yml/badge.svg)](https://github.com/guangzhuwu/Verilume/actions/workflows/build.yml)
[![release](https://img.shields.io/github/v/release/guangzhuwu/Verilume?sort=semver)](https://github.com/guangzhuwu/Verilume/releases/latest)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![website](https://img.shields.io/badge/website-guangzhuwu.github.io%2FVerilume-2dd4bf)](https://guangzhuwu.github.io/Verilume/)

**语言：** [English](README.md) · 简体中文

Verilume 是一款用 Rust 编写的原生桌面应用与可脚本化 CLI，面向从几 KB 到 50 GB 的本地文件，也面向
包含数十万个小文件的文件夹。它是一套好用的大文件与海量小文件编辑器：小文件即时打开，多 GB 文件无需
整体载入内存也能保持响应，编辑、搜索、格式处理和代码工作所需工具一应俱全。在编辑器基座之上，它叠
加了 Verilume 自己的工作台，面向 AI 时代的数据质量检查、按记录键修复、追加式审计台账、结构化数据与
日志调查、Markdown 报告，以及面向 AI 代理的有边界本地 MCP 网关。一切都在你的机器上运行，无需上传
数据。

> **一套完整的大文件与海量小文件编辑器，加上有证据的数据工作台。**

Verilume 是一个独立分叉，基座来自 Erkin Pardayev 及其贡献者创建的
[BigText](https://github.com/Erkinbek/bigtext)。本仓库中的**社区版（Community Edition）**采用 MIT
许可证开源。关于继承基座与 Verilume 自身方向的精确边界，见[基座、致谢与许可](#基座致谢与许可)。

**[官网](https://guangzhuwu.github.io/Verilume/zh/) · [全部功能](FEATURES.md) · [用法](USAGE.md) ·
[Русский](https://guangzhuwu.github.io/Verilume/ru/) · [O'zbekcha](https://guangzhuwu.github.io/Verilume/uz/) ·
[English](https://guangzhuwu.github.io/Verilume/) · [Español](https://guangzhuwu.github.io/Verilume/es/) ·
[Português](https://guangzhuwu.github.io/Verilume/pt/) · [Deutsch](https://guangzhuwu.github.io/Verilume/de/) ·
[Türkçe](https://guangzhuwu.github.io/Verilume/tr/)**

![Verilume 立即打开 50 GB 日志，跳转到末尾和中间，用正则表达式搜索并持续接收匹配结果，同时跟随持续增长的日志](docs/img/demo.gif)

## 目录

- [为什么需要 Verilume](#为什么需要-verilume)
- [产品模型：两层能力，一个引擎](#产品模型两层能力一个引擎)
- [适合谁](#适合谁)
- [编辑器基座](#编辑器基座)
- [海量小文件（Workspace / Corpus）](#海量小文件workspace--corpus)
- [Verilume 工作台](#verilume-工作台)
- [五步完成可审计修复](#五步完成可审计修复)
- [产品规划、版本划分与发布状态](#产品规划版本划分与发布状态)
- [从源码构建并运行](#从源码构建并运行)
- [性能背景](#性能背景)
- [界面一览](#界面一览)
- [数据处理与隐私](#数据处理与隐私)
- [常见问题](#常见问题)
- [基座、致谢与许可](#基座致谢与许可)
- [延伸阅读](#延伸阅读)

## 为什么需要 Verilume

AI 时代催生了一类新的本地工件：数 GB 的日志、训练与评测 JSONL 语料、模型会话记录、Parquet 与 CSV
导出、SQLite 数据库、SQL 转储、Markdown 规范与事故报告。它们往往大到无法上传，私密到不能送往云端，
形态不规则到难以靠一次性脚本处理。现有工具把这项工作割裂成互不相通的几条赛道：

| 人们真正要做的事 | 现有工具的不足 |
| --- | --- |
| 打开并编辑从几 KB 到 50 GB 的文件 | 桌面编辑器遇到多 GB 文件常卡顿或整文件读入内存；查看器不能编辑；云工具要求先上传 |
| 带着证据清理和修复数据集 | 临时脚本难复现、难审计；云端数据质量平台从数仓而非本地文件出发；本地工具往往只检查单一格式，也没有可回滚台账 |
| 在本地调查日志 | `tail`/`grep` 与终端查看器能力有限；云日志平台昂贵且数据离开本机；备份或归档文件也不方便分析 |
| 让 AI 代理安全读取本地数据 | 直接交出文件系统或原始文件权限范围过大且风险高；通用 MCP 服务器很少同时具备超大文件分析、根目录限制、脱敏和默认只读 |
| 日常小文件也要好用 | 一些数据工具不是完整编辑器；一些编辑器对小文件又过于笨重；常用工具分散在多个应用里 |
| 索引、搜索和修复大量小文件文件夹 | 通用编辑器一次只开一个文件；Shell 循环慢且不一致；脚本需要自己的清单、并行搜索和批量审计工作流 |

Verilume 在一个原生安装包里把这些缝隙连起来。它的底座是一套好用的大文件与海量小文件编辑器；在此
之上，它构建本地数据工作台，让检查结果可解释、修复可回滚、证据可以安全分享或交给有明确边界的代理
使用。

## 产品模型：两层能力，一个引擎

| 层级 | 产品承诺 | 主要能力 | 使用入口 |
| --- | --- | --- | --- |
| **1. 编辑器基座** | 更好用、更完整的超大文件、日常文件与海量小文件编辑器 | 1–50 GB 编辑与查看、4 GB/s 搜索、正则与批量编辑、安全原子保存、Markdown 预览、表格、差异比较、十六进制视图、宏、格式与无障碍工作区；Workspace / Corpus 清单、并行语料搜索与统计 | `verilume` GUI、`verilume-cli` |
| **2. Verilume 工作台** | 有证据的本地数据质量、调查与代理接入 | 数据集检查、按记录键修复、追加式审计台账、漂移检测、日志取证与案例、Markdown 报告、脱敏、可选 AI 与有边界的 MCP | `verilume` GUI、`verilume-cli`、`verilume-cli mcp`、可选 AI |

**核心闭环：** 打开或建立索引 → 编辑、搜索或查询 → 检查 → 对比 → 按键修复 → 写入台账审计 →
校验、回滚或重放 → 分享或安全提供给代理。

四条原则塑造产品：

- **本地优先，无遥测。** 文件在原位处理。网络访问只用于你主动发起的更新检查、你打开的远程文件或你
  明确配置的 AI 提供商。
- **可证明的修改，而非盲目覆盖。** 修复按记录键定位，保持未触及字节不变，并把旧值写入只追加的审计
  台账，支持校验、回滚、重放与漂移检查。
- **底层流式规模。** 稀疏行索引、内存映射或分块读取以及原子保存，让超大文件的打开、搜索、编辑和修复
  保持在稳定的内存范围内。
- **人类掌控 AI。** 可选 AI 会把请求转换为本地 Verilume 步骤，只发送精简文件概况与短结果。MCP 是
  本地 stdio 进程，具备根目录限制、脱敏、结果上限，并默认隐藏写工具。

## 适合谁

| 用户 | 主要任务 | Verilume 提供什么 |
| --- | --- | --- |
| **日常编辑器用户** | 顺手编辑文本、Markdown、JSON、CSV 和代码文件 | 小文件即时打开，具备多光标、正则替换、语法高亮、Markdown 预览、差异比较、十六进制视图、宏、工作区和九种界面语言 |
| **UltraEdit、EmEditor 用户** | 每天打开、搜索和编辑远超内存的文件 | 免费 MIT 超大文件编辑器：4 GB/s 搜索、列模式、排序、流式替换、原子保存与崩溃恢复 |
| **拥有海量小文件集合的团队** | 索引、搜索、比较并批量处理 10 万至 100 万个小文件文件夹 | 持久化 JSON Lines 清单、有界并行搜索、工作区统计、文件夹比较、重复文件检测、批量重命名与替换 |
| **AI 数据与评测团队** | 校验并修复 JSONL 训练或评测语料 | 结构形状检查、按键差异与补丁、保留无关字节的选择性修复，以及可重复的审计台账 |
| **数据服务与标注团队** | 交付前审计结果并保留批次来源 | 文件级检查、批次化修复战役、脱敏以及可审阅的 Markdown 证据 |
| **数据工程师与分析人员** | 不依赖数仓直接查看 CSV、Parquet、Arrow、SQLite 和 SQL 转储 | 本地表格支持编辑、筛选、排序、统计、透视、连接与导出；无需上传或恢复数据库 |
| **SRE、支持与事故响应** | 调查多 GB 日志并安全分享发现 | 时间跳转、静默与突发检测、消息模式、时间段对比、追踪分析、`.bigtext-case` 证据包与 Markdown 事故报告 |
| **AI 与代理用户** | 让代理安全查看大型本地数据 | 本地只读 stdio MCP、根目录限制、脱敏、结果上限，默认不倾倒整个文件也不提供写工具 |

## 编辑器基座

Verilume 是一个完整的文本编辑器，而不是只读查看器，也不是单一的修复工具。小文件即时打开，享有
同样完整的工具集；1–50 GB 文件依然流畅。

### 规模、编辑与安全保存

- **无需整文件载入。** 内存映射窗口缓存、稀疏行索引、piece-table 编辑与分块回退，让超大文件的内存
  占用基本恒定：打开 50 GB 文件约 108 MB。
- **真正的编辑能力。** 撤销/重做、剪切/复制/粘贴、复制/移动/删除行、自动缩进与零拷贝多行选择，在
  普通文件和超大日志上同样可用。
- **原子保存与恢复。** 保存时先流式写入临时文件，执行 `fsync`，再原子替换原文件。可选的 `.bak`
  备份与恢复日志保护崩溃或断电前尚未保存的工作。
- **快速导航。** 在 50 GB 文件中跳到指定行不到 2 ms，支持多标签、命名会话恢复、拆分视图与带备注
  书签。

### 搜索、选择与批量操作

- **高速搜索。** 字面量与正则搜索约 4–5 GB/s，支持查找全部、匹配计数与边搜索边展示结果。
- **强大的替换。** 使用捕获组（`$1`、`${name}`）、转义（`\n`、`\t`）和大小写标记（`\u`、`\l`、
  `\U`、`\L`）的替换当前/全部、保留大小写、在文件中替换以及按成对列表替换。5 万处以内的匹配是一
  次可撤销编辑；更大任务流式写入原子交换文件，并提供预览与取消。
- **多光标与列编辑。** `Ctrl+D`、`Alt+F3`、`Ctrl+Alt+↑/↓`、`Ctrl+click`，列/块选择
  （`Alt+drag`、`Shift+Alt+arrows`），以及用于数字序列或重复文本的列编辑器。
- **批量文本工具。** 行排序（升序、降序、数值、自然或按列）、去重/计数、统计词数、添加前缀/后缀、
  反转、重新编号、去除空白、制表符与空格互换、大小写转换、合并行、JSON 美化与压缩，均支持任意
  大小的文件。

### 代码、Markdown、表格、差异与十六进制

- **语法与代码工作。** 为日志、JSON、XML/HTML、CSV/TSV、SQL、INI/TOML、YAML、CSS/SCSS/Less、
  Markdown、Dockerfile、Makefile 以及 Python、JavaScript、TypeScript、Java、Kotlin、Swift、Dart、
  C#、C/C++、Go、Rust、PHP、Ruby、Lua、PowerShell 和 Shell 提供高亮；缩进参考线、括号处理、切换
  注释、补全单词、文件查找、符号列表、命令面板与可重绑按键。
- **Markdown。** 在当前面板或源码旁预览 Markdown，高亮 Markdown 语法，并把审阅结果复制或保存为
  Markdown。
- **表格。** 以表格方式打开 CSV/TSV，支持原地单元格编辑、筛选、排序、统计、透视、连接与导出；无需
  恢复数据库即可从 `mysqldump`、`pg_dump` 和 SQLite 转储中提取表。
- **差异、十六进制与比较。** 流式差异与补丁应用、十六进制视图、二进制与文件夹比较、行号、自动换行、
  外部变更检测以及**文件 → 属性…**（编码、换行符、最长行、首末时间戳、SHA-256）。

### 格式、工作区与无障碍

- **编码与换行。** UTF-8、UTF-16 LE/BE、Windows-1251、Windows-1252 和 ISO-8859-1，支持 LF/CRLF/CR
  检测与转换。
- **国际文本与主题。** CJK/emoji 单元格精确布局、输入法与从右到左文本；系统、深色/浅色、高对比度
  和色盲友好主题；九种界面语言与屏幕阅读器支持。
- **工作区与工具。** 带文件操作的文件夹侧栏、键盘宏（`F9` 录制、`F10` 播放）、剪贴板历史、八个
  寄存器、插入日期/时间、Base64/URL/十六进制/HTML 实体/JSON 字符串编解码（含 JWT 预览）、移除
  ANSI 转义、对选区运行命令或外部工具、打印为 PDF/HTML/文本，以及**安全分享**。

完整快捷键与功能清单见 [FEATURES.md](FEATURES.md) 与 [USAGE.md](USAGE.md)。

## 海量小文件（Workspace / Corpus）

Verilume 把包含 10 万至 100 万个小文件的文件夹当作一等工作区，而不只是一个打开的缓冲区。目前
Workspace / Corpus 模式以 CLI 为先落地，并延续编辑器的本地、原子和可脚本化原则。

- **持久化清单：** `verilume-cli workspace index DIR --out corpus.workspace.jsonl` 按确定顺序遍历
  文件夹，记录每个文件的相对路径、大小和修改时间。默认跳过隐藏文件夹（`--hidden` 可包含）；
  `--names` 与 `--except` 过滤遍历；默认上限 100 万个文件（可用 `--max` 调整）。清单以原子方式
  写入，且永远不会索引 `.bigtext.tmp` 文件和目标清单自身。
- **有界并行搜索：** `verilume-cli workspace search corpus.workspace.jsonl PATTERN --jobs 8
  --limit 1000` 使用固定工作线程池搜索清单中的文件，并按清单顺序输出 `file:line:text` 或 JSON
  记录。缺失、二进制、不可读、超限和索引后发生变化的文件会在 stderr 报告。退出码：`0` 表示有匹配，
  `1` 表示无匹配，`2` 表示错误。
- **语料统计：** `verilume-cli workspace stats corpus.workspace.jsonl` 报告文件数、总字节数和扩展名
  分布；加 `--json` 便于脚本处理。
- **跨多文件批量操作：** 现有多个文件工具作用于同一批文件夹：`grep -r`、`replace -r`、`diff-dir`、
  `dupes`、`rename -r`，以及 MCP 中受根目录限制的文件夹工具。
- **当前边界：** 清单、并行搜索和统计命令是 Workspace / Corpus 模式已落地的 CLI MVP。统一的 GUI
  工作区视图以及基于同一清单的批量审计工作流属于路线图；GUI 目前仍按原样编辑单文件与文件夹侧栏。

## Verilume 工作台

Verilume 自身的能力围绕四条工作流组织：修复数据集、检查结构化数据、调查日志，以及给代理一个有边界的
视图。Markdown 审阅与安全分享把它们串联起来。

### 数据集质量与可审计修复

- **格式：** JSONL 与 JSON、CSV/TSV、Parquet、Arrow、SQLite、SQL 转储、日志，以及打包的
  `.jsonl.gz`、`.zst`、`.xz` 和 `.bz2` 文件。
- **检查：** `validate`、`schema`、`shapediff` 和 `keydiff` 发现畸形记录、字段覆盖率与类型漂移、
  语料之间的结构变化，以及版本之间的按键差异。
- **修复：** `repair` 应用按记录键定向的补丁，不重写无关字节。它保留键顺序、空白、转义与非记录行，
  拒绝含糊或冲突的补丁，是幂等的，并支持 dry-run、校验、回滚、重放与批量战役。
- **审计：** 每次写入都把旧值存入只追加台账。`ledger --files` 检测漂移或缺失文件；`ledger --merge`
  合并多轮战役台账；校验/回滚/重放流程让你能证明、撤销或复现改动。同一套修复与对账引擎也出现在 GUI
  修复窗口与 CLI 中。
- **脱敏：** `redact` 与**安全分享**在数据离开本机前隐藏令牌、密码、Cookie、API 密钥和电子邮件地址，
  并预览将要分享的确切内容。

### 文件级结构化数据

无需导入数据库或上传，直接处理结构化文件：JSON 结构与 JSON Lines 查询、CSV/TSV 表格视图、Parquet
与 Arrow 尾部统计信息及行读取、无需链接 SQLite 即可读取 SQLite 表，以及从 SQL 转储中提取表。字段
检查、筛选、排序、透视与连接全部在本地完成，也能处理不便常驻内存的文件。

### 日志取证与调查案例

跟随增长日志、按时间戳跳转、按级别或正则筛选、绘制错误直方图、检测静默与突发（`gaps`）、把消息归组
为模式、比较两个时间段、汇总 Web 访问日志、解析追踪、按时间合并日志，并把带备注和摘录的证据收集到
`.bigtext-case`，再导出为 Markdown 事故报告。通过 SSH、`https://`、`s3://`、压缩归档、容器、
Kubernetes 和 systemd 访问的文件，在你决定分享脱敏发现之前都保持在本地工作流中。

### Markdown 审阅、报告与安全分享

在源码旁预览 Markdown、高亮语法，并把搜索结果、日志比较、表格视图与调查案例转换为 Markdown，用于
审阅与交接。内置脱敏让报告或日志摘录在分享时不会泄露敏感信息。

### 可选 AI 与有边界的 MCP 网关

- **Ask Verilume（`Ctrl+K`）** 把请求转换为本地 Verilume 步骤，例如级别筛选、正则搜索、字段查询和
  直方图。模型只收到简短文件概况与精简步骤结果，绝不会拿到整个文件。在你选择云端 API 或本地模型
  （Ollama、LM Studio、llama.cpp）之前 AI 保持关闭；API 密钥保存在系统钥匙串中。
- **MCP 网关：** `verilume-cli mcp --root ./data` 通过本地 stdio 暴露只读检查工具，带有根目录限制、
  脱敏、结果大小上限，并且除非显式允许写入新文件，否则不提供写工具。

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

`shapediff` 在打补丁前比较两个语料的结构形状。`repair` 也处理打包压缩的 JSONL 文件，支持在一次
战役中传入多个 `--patches`，以及用 `--all-files` 或多台账回滚做战役级撤销，并返回可供 CI 门禁使用
的退出码。GUI 中的修复窗口与战役对账视图使用同一套引擎。

## 产品规划、版本划分与发布状态

### 版本划分

| 版本 | 位置 | 定位 |
| --- | --- | --- |
| **社区版** | 本仓库，MIT | 开放核心：超大文件引擎、查看器/编辑器、CLI、数据集检查、修复与台账流程、脱敏、只读 MCP 服务器、日志取证与 Markdown 预览 |
| **Pro** | 私有 `guangzhuwu/verilume-pro` | Quality & Repair Studio：仪表板、补丁预览与重放、战役对账、报告导出、CI 校验、MCP 审计与审批流程 |
| **Team / Enterprise** | 规划中 | 共享规则包、SSO 与权限、审批策略、审计导出、私有部署、远程 MCP 网关、支持与自定义连接器 |

Pro 仓库已用继承的 MIT 基座和针对新增 Pro 代码的独立专有条款初始化；目前尚未实现 Pro 工作台模块。
社区版新增功能仍保持 MIT；Pro 功能独立开发，而不是把现有社区代码从开源仓库中移走。

### 路线图

| 阶段 | 重点 |
| --- | --- |
| **Phase 0 — 验证与打包** | 将 `schema` / `validate` / `shape` / `keydiff` / `repair` / `ledger` / `redact` / MCP 流程打包为「AI Dataset Repair Kit」，连同 Workspace / Corpus CLI 一起发布演示并寻找设计合作伙伴 |
| **Phase 1 — Pro Workbench MVP** | Quality & Repair Studio 仪表板、异常与漂移列表、补丁预览、应用/撤销/重放、战役对账、报告导出、CI `--verify`、受审计的 MCP 审批，以及基于 Workspace / Corpus 清单的统一 GUI 工作区视图与批量审计 |
| **Phase 2 — 代理层与团队** | 以只读为先的 MCP 网关，支持补丁提案与人工审批、共享规则包、私有/远程网关、SSO 与审计导出 |
| **Phase 3 — 垂直行业与企业** | 日志/事故取证版本、AI 生成 Markdown 与报告的工件审阅、私有部署与企业治理 |

长期方向是**本地优先、面向 AI 时代产物的数据质量与可审计修复工作台**：编辑器是日常入口，Workspace /
Corpus 面向海量小文件集合，MCP 是代理信任层。日志取证是第二垂直方向；Markdown 审阅与报告保留在完整
工作流中，而不是作为单独的写作工具赌注。

### 发布状态

Verilume 社区版源码为 **0.26.0**，包含 BigText 0.26.0 基座。**尚未发布 Verilume 二进制版本。**
上游 BigText 版本仍可在 [Erkinbek/bigtext releases](https://github.com/Erkinbek/bigtext/releases/latest)
获取。未来 Verilume 文件将使用以下名称；软件包渠道（Scoop、Homebrew、AUR、crates.io、winget）与
VS Code 扩展尚未发布：

| 平台 | 计划发布文件 |
| --- | --- |
| Windows 10 / 11 | `verilume-setup-windows-x64.exe`、`verilume-windows-x64.zip` |
| Linux x64 | `verilume-linux-x64.AppImage`、`verilume-linux-x64.deb`、`verilume-linux-x64.rpm`、`verilume-linux-x64.tar.gz` |
| macOS | `verilume-macos-arm64.app.zip`、`verilume-macos-x64.app.zip`、`verilume-macos-arm64.tar.gz`、`verilume-macos-x64.tar.gz` |

本仓库工作流构建的发布文件将带有签名的构建来源证明
（`gh attestation verify FILE --repo guangzhuwu/Verilume`），`verilume-sbom.cdx.json` 会列出其中
使用的 Rust 库（CycloneDX）。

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

# 打开大日志、发现时间静默并收集事故案例
verilume app.log
verilume-cli gaps app.log --min 30s
verilume-cli case incident.bigtext-case add app.log:120 --note "timeout began"

# 为小文件语料建立清单、并行搜索并查看统计
verilume-cli workspace index ./corpus --out corpus.workspace.jsonl
verilume-cli workspace search corpus.workspace.jsonl "error" -i --jobs 8
verilume-cli workspace stats corpus.workspace.jsonl --json
```

更多命令、快捷键和脚本示例见 [USAGE.md](USAGE.md)；构建说明与架构笔记见
[CONTRIBUTING.md](CONTRIBUTING.md#building)。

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

## 常见问题

**Verilume 只是 BigText 改了个名字吗？** 不是。Verilume 是独立分叉，拥有自己的目标：一套好用的大文件
与海量小文件编辑器，加上面向 AI 时代产物的可审计数据修复与本地质量工作。它保留 BigText 的超大文件
引擎与编辑器基座，改进超大文件与日常文件编辑，新增面向大量小文件文件夹的 Workspace / Corpus 模式、
按记录键修复、台账、漂移检查、MCP 网关、日志取证、Markdown 审阅以及独立的产品路线图。

**BigText 扮演什么角色，应该感谢谁？** 由 **Erkin Pardayev** 及其贡献者创建的 BigText 是本项目的
基座：流式引擎、GUI 框架、命令框架以及大量编辑器基础能力来自它。我们真诚感谢他们；BigText 仍是
[Erkinbek/bigtext](https://github.com/Erkinbek/bigtext) 上的独立项目，Verilume 与其没有隶属或官方
背书关系。详见[基座、致谢与许可](#基座致谢与许可)。

**Verilume 如何处理包含大量小文件的文件夹？** Workspace / Corpus 模式可用 `workspace index` 建立
持久化 JSON Lines 清单，用 `workspace search` 并行搜索清单中的文件，用 `workspace stats` 报告文件数、
字节数和扩展名分布；现有批量工具覆盖文件夹比较、重复文件检测、批量替换和批量重命名。清单、搜索和
统计命令目前已在 CLI 中可用；统一的 GUI 工作区视图在路线图中。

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
多种工具，而且免费开源。它有意不提供插件市场，重点放在超大文件、数据修复与本地调查上。

**现在有安装程序了吗？** 还没有。目前请按上面的方式从源码构建；发布构建是下一步打包工作。BigText
上游的官方下载仍可访问
[Erkinbek/bigtext releases](https://github.com/Erkinbek/bigtext/releases/latest)。

## 基座、致谢与许可

Verilume 站在 [BigText](https://github.com/Erkinbek/bigtext) 的肩膀上；BigText 由 **Erkin
Pardayev** 及其贡献者创建。我们真诚感谢他们的开源工作：BigText 是本项目的基座，没有它就不会有
Verilume。BigText 始终是独立项目，欢迎访问、使用并支持
[Erkinbek/bigtext](https://github.com/Erkinbek/bigtext)。Verilume 是独立分叉，与 BigText 项目
没有隶属或官方背书关系。原始版权声明与分叉归属分别保留在 [LICENSE](LICENSE) 与
[NOTICE](NOTICE) 中。

| | |
| --- | --- |
| **继承自 BigText 的基座** | 流式超大文件引擎、内存映射 I/O、高速字面量与正则搜索、GUI 框架、命令框架、基础超大文件编辑器与查看器，以及大部分既有编辑功能 |
| **Verilume 发展的方向** | 好用的大文件与海量小文件编辑器（Workspace / Corpus 清单、并行搜索与统计）、数据质量检查与记录级修复（`validate`、`schema`、`shapediff`、`keydiff`、`repair`、`ledger`）、基于台账的可回滚可验证修改、漂移检测、面向 AI 代理的只读本地 MCP 网关、日志取证与调查案例、Markdown 审阅与报告、可选 AI 助手，以及持续改进的编辑器与日志查看体验 |

Verilume 社区版由 Verilume contributors 维护：

- BigText 上游：[github.com/Erkinbek/bigtext](https://github.com/Erkinbek/bigtext)，作者
  Erkin Pardayev
- Verilume 仓库：[github.com/guangzhuwu/Verilume](https://github.com/guangzhuwu/Verilume)
- 维护者：[github.com/guangzhuwu](https://github.com/guangzhuwu)

本项目依据 [MIT 许可证](LICENSE) 授权。原始 BigText 版权声明保留在 [LICENSE](LICENSE) 中；
分叉归属见 [NOTICE](NOTICE)。工具栏图标来自 [Phosphor Icons](https://phosphoricons.com)
（[MIT 许可证](LICENSE-PHOSPHOR)）。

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
