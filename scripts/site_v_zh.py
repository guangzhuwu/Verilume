"""Verilume homepage texts in Simplified Chinese (see build-site.py)."""

T = {
    "title": "Verilume — 更好用的超大文件与日常文件编辑器，兼具可审计数据修复",
    "description": "Verilume 基于 BigText 构建，是更好用的 1–50 GB 超大文件与日常文本、Markdown、JSON、CSV 和代码编辑器，并叠加按记录键可审计修复、审计台账、日志取证与面向 AI 代理的只读 MCP 网关。",
    "og_title": "Verilume — 更好用的超大文件与日常文件编辑器，兼具可审计数据修复",
    "skip": "跳到正文",
    "nav": ["工作流", "引擎", "开始使用", "常见问题"],
    "h1": "先做更好用的超大文件与日常文件编辑器，再做可审计数据修复。",
    "sub": "Verilume 从 BigText 编辑器基座出发，把 1–50 GB 超大文件以及日常文本、Markdown、JSON、CSV 和代码文件都编辑得更顺手，再叠加按记录键修复、审计台账、日志取证与受限 MCP 网关。免费开源，支持 Windows、Linux 和 macOS。",
    "lead": "Verilume 首先是一款基于 BigText 做得更好的桌面编辑器：10–50 GB 大文件流畅，小文件即时打开，并具备多光标、正则替换、Markdown 预览、表格、差异比较、十六进制视图与宏。然后才是 Verilume 自己的功能——按记录键可审计修复、追加式审计台账、结构漂移检查、日志调查案例，以及带脱敏的只读 MCP 网关。除非你主动发起，文件始终留在本机。",
    "cta": "开始使用",
    "cta2": "GitHub 上的源代码",
    "note": "社区版 · MIT · Windows · Linux · macOS · Rust · 基于 BigText 构建并致谢",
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
            "数据工程师与超大文件用户",
            "无需等待即可打开、搜索和编辑 10–50 GB 文件，用免费开源编辑器替代 UltraEdit 或 EmEditor 工作流。"
        ],
        [
            "日常编辑器升级用户",
            "小文件同样顺手：多光标、正则替换、语法高亮、Markdown 预览、差异比较、十六进制视图、宏与工作区，用免费开源编辑器替代系统记事本或轻量编辑器。"
        ]
    ],
    "features_h2": "Verilume 为工作台带来什么",
    "features_intro": "面向 1–50 GB 文件的完整桌面编辑器，并在其上叠加本地数据质量与修复流程——不只是改名的文本编辑器。",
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
            "跟随增长日志、按时间跳转、比较两个时间段、归组消息模式、解析追踪，并把证据收集到 .bigtext-case，导出 Markdown 事故报告。"
        ],
        [
            "有边界的 AI 代理网关",
            "verilume-cli mcp 通过本地 stdio 提供只读工具，支持根目录限制、脱敏、结果上限；默认不暴露写工具，除非显式允许写入新文件。"
        ],
        [
            "面向 50 GB 超大文件与日常小文件的完整编辑器",
            "小文件即时打开，10–50 GB 大文件依然流畅：piece table 编辑、4 GB/s 搜索、正则全部替换、多光标、列模式、排序、语法高亮、差异比较、十六进制视图与宏——真正的编辑器，而不是只读查看器。"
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
        ],
        [
            "社区版与 Pro 版",
            "本仓库中的社区版免费且采用 MIT 许可证。Pro 是私有 Quality & Repair Studio，提供仪表板、战役对账、CI 校验和 MCP 审批。"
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
    "perf_intro": "Verilume 继承的流式引擎在 Windows 11 上、系统缓存包含 1–50 GB 文件时基于 BigText 0.14.0 "
    "测得以下数据；Verilume 专属基准正在准备中。方法与原始报告见：",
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
    "dl_intro": "社区版采用 MIT 许可证，免费开源。无需账号，没有遥测。目前尚未发布 Verilume 二进制版本，请在"
    "下方从源码构建。",
    "dl_pending": "下方列出计划中的发布文件。上游 BigText 版本仍可在 Erkinbek/bigtext 项目获取；Verilume "
    "安装程序与包管理器链接将在首次 Verilume 发布时启用。",
    "dl": [
        ("Windows 10 / 11", "计划中的安装程序带资源管理器集成，另有便携 ZIP。未来 build 未签名，SmartScreen "
         "可能提示选择“更多信息 → 仍要运行”。",
         [("安装程序 (.exe)", "verilume-setup-windows-x64.exe"), ("便携版 (.zip)", "verilume-windows-x64.zip")]),
        ("Linux x64", "计划提供 AppImage 与 Debian/Ubuntu .deb 包，后续增加更多格式与包管理器渠道。",
         [("AppImage", "verilume-linux-x64.AppImage"), (".deb", "verilume-linux-x64.deb")]),
        ("macOS", "计划提供 Apple Silicon 与 Intel 应用包。尚未公证；未来首次打开时需要按惯例在“隐私与安全性”中"
         "确认。",
         [("Apple Silicon", "verilume-macos-arm64.app.zip"), ("Intel", "verilume-macos-x64.app.zip")]),
    ],
    "dl_all": "所有版本及发行说明",
    "dl_pm": "包管理器（计划中）",
    "dl_pm_scoop": "Windows，使用 Scoop（计划中）：",
    "dl_pm_brew": "macOS 与 Linux，使用 Homebrew（计划中）：",
    "dl_pm_aur": "Arch Linux，从 AUR 安装（计划中）：",
    "dl_source": "从源代码构建",
    "dl_source_text": "从 rustup.rs 安装 Rust，然后运行：",
    "dl_source_text2": "从源代码构建：",
    "faq_h2": "常见问题",
    "faq": [
        ("Verilume 是 BigText 的分叉吗？",
         "是的，并心存感谢。由 Erkin Pardayev 及其贡献者创建的 BigText 提供了超大文件引擎、GUI 框架、"
         "命令框架以及大量编辑器基础能力。Verilume 是拥有自身产品方向的独立分叉；BigText 仍是 "
         "github.com/Erkinbek/bigtext 上的独立项目。"),
        ("Verilume 与 BigText 有什么不同？",
         "Verilume 保留超大文件编辑器与日志查看器作为基础，并新增按记录键修复、支持校验/回滚/重放的追加式"
         "台账、结构与形状检查、只读 MCP 网关、调查案例、Markdown 报告，以及面向 AI 时代数据质量的路线图。"
         "它不是 BigText 改名后的翻版。"),
        ("Verilume 面向谁？",
         "AI 数据与评测团队、数据服务与标注团队、SRE 与事故响应人员、数据工程师，以及任何需要完整、高速、"
         "可处理 10–50 GB 文件编辑器的人。"),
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
        ("哪些免费，哪些属于 Pro？",
         "本仓库的社区版是 MIT 开源。Pro 是独立私有产品，提供仪表板、战役对账、CI 校验和 MCP 审批流程；它"
         "不会关闭或移除社区版代码。"),
        ("现在有二进制版本了吗？",
         "还没有。目前请使用 cargo 从源码构建。安装程序、包管理器渠道和首个 Verilume 版本将在下一步打包中"
         "发布；官方 BigText 二进制仍可从上游项目获取。"),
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
    "credit": "Verilume 社区版是 Erkin Pardayev 创建的 BigText 的独立分叉；感谢 BigText 贡献者。MIT 许可证。",
}
