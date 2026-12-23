"""Verilume homepage texts in Simplified Chinese (see build-site.py)."""

T = {
    "title": "Verilume — 好用的可审计数据修复的超大文件与海量小文件编辑器",
    "description": "Verilume 是本地优先的桌面编辑器与可脚本化 CLI：好用地编辑 1–50 GB 超大文件、日常文本与海量小文件工作区，并内置可审计数据修复、审计台账、日志取证与面向 AI 代理的只读 MCP 网关。",
    "og_title": "Verilume — 好用的可审计数据修复的超大文件与海量小文件编辑器",
    "skip": "跳到正文",
    "nav": ["工作流", "引擎", "开始使用", "常见问题"],
    "h1": "好用的可审计数据修复的超大文件与海量小文件编辑器。",
    "sub": "Verilume 是一款好用的大文件、日常文本、Markdown、JSON、CSV、代码与海量小文件编辑器：提供持久化 Workspace / Corpus 清单、并行语料搜索、统计与多文件操作，并内置按记录键修复、审计台账、日志取证与受限 MCP 网关。免费开源，支持 Windows、Linux 和 macOS。",
    "lead": "Verilume 是一个面向本地文件的完整编辑器与可审计数据工作台：10–50 GB 大文件流畅打开，小文件即时响应，并提供持久工作区清单、受控并行语料搜索、递归查找/替换、文件夹比较、重复文件查找与批量重命名。内置按记录键可审计修复、追加式审计台账、结构漂移检查、日志调查案例，以及带脱敏的只读 MCP 网关。除非你主动发起，文件始终留在本机。",
    "cta": "开始使用",
    "cta2": "GitHub 上的源代码",
    "note": "MIT · Windows · Linux · macOS · Rust · 基于开源 BigText 基座并致谢",
    "demo_alt": "Verilume 立即打开 50 GB 日志，跳转到末尾和中间，用正则表达式搜索并跟随持续增长的日志。",
    "stats": [
        ("50 GB", "无需载入内存即可打开文件"),
        ("~4 GB/s", "缓存文件上的字面量与正则搜索"),
        ("~110 MB", "打开 50 GB 文件时的内存"),
        ("100% 本地", "无遥测；脱敏、只读的代理访问"),
    ],
    "audience_h2": "Verilume 适合谁",
    "audience": [
        [
            "AI 数据与评测团队",
            "校验并修复 JSONL 训练集或评测集，发现结构漂移，用可重放台账证明每一次修正。"
        ],
        [
            "数据服务与标注团队",
            "交付前审计成果，保留批次溯源信息，并导出可审阅的 Markdown 证据。"
        ],
        [
            "SRE、支持与事故响应",
            "在本地调查数 GB 日志，比较时间段，收集案例文件并只分享脱敏后的结论。"
        ],
        [
            "数据工程师、超大文件与语料库用户",
            "无需等待即可打开、搜索和编辑 10–50 GB 文件，也能为包含大量小文件的文件夹建立清单、并行搜索与统计，用免费开源编辑器替代 UltraEdit 或 EmEditor 工作流。"
        ],
        [
            "日常编辑器用户与海量小文件团队",
            "小文件同样顺手：多光标、正则替换、语法高亮、Markdown 预览、差异比较、十六进制视图、宏与工作区；还可批量比较、去重、重命名和替换大量小文件。"
        ]
    ],
    "features_h2": "Verilume 为工作台带来什么",
    "features_intro": "面向 1–50 GB 超大文件、海量小文件工作区与可审计数据修复的完整桌面编辑器与本地工作台——不只是改名的文本编辑器。",
    "features": [
        [
            "按记录键可审计修复",
            "validate、schema、shapediff 与 keydiff 找出坏记录、字段漂移和语料变化；repair 只修改目标记录，保持无关字节、空白、转义和键顺序原样。"
        ],
        [
            "台账校验、回滚与重放",
            "每次写入都把旧值记录到追加式台账。可校验修复是否落地、回滚或重放，用 ledger --merge 合并多轮战役，用 ledger --files 检测漂移或缺失文件。"
        ],
        [
            "面向 AI 时代的数据集检查",
            "直接处理 JSONL、CSV/TSV、Parquet、Arrow、SQLite、SQL 转储与日志：校验结构、查询字段、透视、连接、筛选并查看元数据，无需上传文件。"
        ],
        [
            "日志取证与调查案例",
            "跟随增长日志、按时间跳转、比较两个时间段、归组消息模式、解析追踪，并把证据收集到 .verilume-case，导出 Markdown 事故报告。"
        ],
        [
            "有边界的 AI 代理网关",
            "verilume-cli mcp 通过本地 stdio 提供只读工具，支持根目录限制、脱敏、结果上限；默认不暴露写工具，除非显式允许写入新文件。"
        ],
        [
            "超大文件与海量小文件的完整编辑器",
            "小文件即时打开，10–50 GB 大文件依然流畅：piece table 编辑、4 GB/s 搜索、正则全部替换、多光标、列模式、排序、语法高亮、差异比较、十六进制视图与宏；同时用 workspace index / search / stats 为海量小文件建立持久清单、执行并行语料搜索并汇总统计，配合批量替换、文件夹比较、重复查找与重命名。"
        ],
        [
            "安全保存与崩溃恢复",
            "保存时流式写入临时文件，执行 fsync 并原子替换原文件；可选 .bak 备份与恢复日志保护崩溃或断电前未保存的编辑。"
        ],
        [
            "结构化表格与 SQL 转储",
            "以表格打开 CSV/TSV，支持原地编辑、统计、透视与连接；无需恢复数据库即可从 mysqldump、pg_dump 或 SQLite 转储中提取表。"
        ],
        [
            "Markdown 审阅与报告",
            "在源码旁预览 Markdown、语法高亮，并把搜索结果、日志比较、表格和调查案例转为可审阅、可交接的 Markdown。"
        ],
        [
            "可选 AI，默认关闭",
            "Ctrl+K 把请求转换为本地 Verilume 步骤。模型只收到精简文件概况与少量步骤结果，绝不会获得整个文件。可用云端 API 或本地 Ollama、LM Studio、llama.cpp。"
        ],
        [
            "分享前先脱敏",
            "安全分享与 verilume-cli redact 隐藏令牌、密码、Cookie、API 密钥和电子邮件地址，并预览实际会离开本机的内容。"
        ]
    ],
    "gallery_h2": "工作台一览",
    "gallery": {
        "search": "在 10 GB 日志中用正则查找全部：4 秒找到 166 处匹配（2.5 GB/s）。",
        "compare": "比较两个 48 MB 日志：0.04 秒找出差异。",
        "hex": "10 GB 文件中间偏移 0x140000000 处的十六进制视图。",
        "json": "浅色主题下的 JSON 高亮、拆分视图和书签。",
    },
    "how_h2": "Verilume 的设计原则",
    "how_intro": "四条规则塑造产品：本地优先处理、可证明的修改、流式规模，以及人类对 AI 的控制。",
    "how": [
        ("本地优先，无遥测", "文件就地处理。只有在请求更新检查、打开远程文件或显式配置 AI 提供商时才会联网。"),
        ("可证明的修改，而非盲目替换", "修复按记录键定位，保留未触及字节，把旧值写入台账，并支持校验、回滚、"
         "重放和漂移检查。"),
        ("底层流式引擎", "稀疏行索引、内存映射或分块读取与原子保存，让 Verilume 以平稳内存打开、搜索、编辑和"
         "修复超大文件。"),
        ("有边界的代理", "MCP 是本地 stdio 进程，带根目录限制、脱敏与结果上限；默认隐藏写命令，只有显式允许时"
         "才能写入新文件。"),
    ],
    "perf_h2": "性能基线",
    "perf_intro": "Verilume 的流式引擎继承了 BigText 0.14.0 基座的测量基线（Windows 11、系统缓存中的 1–50 GB 文件）；Verilume 专属基准正在准备中。方法与原始报告：",
    "perf_cols": ("任务", "结果"),
    "perf": [
        ("打开 1–50 GB 文件 → 首屏", "22–26 ms 绘制完成，约 0.1 s 显示在屏幕上"),
        ("在 50 GB 文件中跳到某一行", "不到 2 ms"),
        ("构建行索引", "4.4–5.3 GB/s"),
        ("纯文本与简单正则搜索", "4.0–5.0 GB/s"),
        ("在 10 GB 文件中全部替换", "峰值内存 47–63 MB"),
        ("打开 50 GB 文件时的内存", "108 MB"),
    ],
    "dl_h2": "获取 Verilume",
    "dl_intro": "Verilume 采用 MIT 许可证，免费开源。无需账号，没有遥测。0.27.0 版本已在 GitHub "
    "Releases 提供 Windows、Linux 与 macOS 构建；下方按钮会从最新版本下载对应文件。",
    "dl_pending": "当前构建尚未代码签名或公证，因此 Windows SmartScreen 与 macOS Gatekeeper 可能在首次"
    "启动时要求确认。包管理器渠道（Scoop、Homebrew、AUR）与 VS Code 扩展尚未发布。",
    "dl": [
        ("Windows 10 / 11", "带资源管理器集成的安装程序与便携 ZIP。未签名构建，SmartScreen 可能提示选择"
         "“更多信息 → 仍要运行”。",
         [("安装程序 (.exe)", "verilume-setup-windows-x64.exe"), ("便携版 (.zip)", "verilume-windows-x64.zip")]),
        ("Linux x64", "AppImage 与 Debian/Ubuntu .deb 包；发布页还提供 .rpm 与 .tar.gz。",
         [("AppImage", "verilume-linux-x64.AppImage"), (".deb", "verilume-linux-x64.deb")]),
        ("macOS", "Apple Silicon 与 Intel 应用包。尚未公证；首次启动需按惯例在“隐私与安全性”中确认打开。",
         [("Apple Silicon", "verilume-macos-arm64.app.zip"), ("Intel", "verilume-macos-x64.app.zip")]),
    ],
    "dl_all": "所有版本及发行说明",
    "dl_pm": "包管理器（尚未发布）",
    "dl_pm_scoop": "Windows，使用 Scoop（计划中）：",
    "dl_pm_brew": "macOS 与 Linux，使用 Homebrew（计划中）：",
    "dl_pm_aur": "Arch Linux，从 AUR 安装（计划中）：",
    "dl_source": "从源代码构建",
    "dl_source_text": "从 rustup.rs 安装 Rust，然后运行：",
    "dl_source_text2": "从源代码构建：",
    "faq_h2": "常见问题",
    "faq": [
        ("Verilume 面向谁？",
         "AI 数据与评测团队、数据服务与标注团队、SRE 与事故响应人员、数据工程师、需要管理大量小文件语料的团队，"
         "以及任何需要完整、高速、可处理 10–50 GB 文件编辑器的人。"),
        ("可审计修复如何工作？",
         "validate、schema、shapediff 与 keydiff 找出问题并生成补丁；repair 只把补丁应用到目标记录，不重写"
         "无关字节；台账记录旧值，因此可以校验、回滚或重放修改，并检测后续漂移。"),
        ("Verilume 能替代 UltraEdit 或 EmEditor 吗？",
         "就超大文件编辑而言可以：4 GB/s 搜索、正则全部替换、多光标、列模式、排序、语法高亮、差异比较、"
         "十六进制视图、宏与安全保存，而且免费开源。它不提供插件市场，重点是超大文件、数据修复与本地调查。"),
        ("Verilume 会把我的数据发送给 AI 服务吗？",
         "默认不会。在你选择提供商之前 AI 保持关闭。请求会转换为本地 Verilume 步骤，只有精简文件概况与少量"
         "步骤结果会在经过安全分享脱敏后发往该提供商。本地模型让一切留在本机。MCP 服务器使用本地 stdio，"
         "默认只读并限制在选定根目录内。"),
        ("现在有二进制版本了吗？",
         "有。0.27.0 版本已在 GitHub Releases 发布 Windows、Linux 与 macOS 构建。构建尚未签名或公证，"
         "首次启动请按系统提示确认；包管理器渠道与 VS Code 扩展尚未发布。"),
        ("Verilume 与 BigText 是什么关系？",
         "Verilume 是拥有自身方向的独立产品：一套好用的大文件与海量小文件编辑器，加上面向 AI 时代产物的可审计数据修复与本地质量工作。它建立在 Erkin Pardayev 及其贡献者创建的开源 BigText 基座之上，我们真诚致谢。BigText 仍是 github.com/Erkinbek/bigtext 上的独立项目；Verilume 与其没有隶属或官方背书关系。"),
    ],
    "privacy": "隐私与本地边界",
    "privacy_items": [
        "无遥测、无需账号：Verilume 不收集使用统计或崩溃报告。",
        "更新检查只在你请求时进行，或在你启用自动检查后每天一次；只向 GitHub 发送版本号。",
        "只有在你配置或打开时才会使用远程文件与 AI 提供商。发往云端的 AI 文本会先脱敏，默认每个问题最多 "
        "16 KB，并在首次使用前展示；本地模型让内容留在本机，API 密钥保存在系统钥匙串中。",
        "MCP 网关使用本地 stdio，路径限制在选定根目录内，结果会脱敏，且默认不暴露写工具。",
    ],
    "made_by": "作者",
    "license": "MIT 许可证",
    "lang_label": "语言",
    "nf_title": "页面未找到",
    "nf_text": "此页面不存在。",
    "nf_home": "前往 Verilume 首页",
    "credit": "Verilume 是 Erkin Pardayev 创建的 BigText 的独立分叉；感谢 BigText 贡献者。MIT 许可证。",
}
