"""Verilume homepage texts in Portuguese (see build-site.py)."""

T = {
    "title": "Verilume — um editor fácil de usar para arquivos gigantes e coleções enormes de arquivos pequenos, com reparo auditável de dados",
    "description": "O Verilume é um editor de desktop local-first e CLI com scripts construído sobre o BigText: um editor fácil de usar para arquivos de 1–50 GB, texto do dia a dia e áreas de trabalho com muitos arquivos pequenos, com reparo auditável por chave de registro, livro de auditoria, perícia de logs e um gateway MCP somente leitura para agentes de IA.",
    "og_title": "Verilume — um editor fácil de usar para arquivos gigantes e coleções enormes de arquivos pequenos com reparo auditável",
    "skip": "Ir para o conteúdo",
    "nav": ["Fluxos de trabalho", "Motor", "Começar", "Perguntas"],
    "h1": "Um editor fácil de usar para arquivos gigantes e coleções enormes de arquivos pequenos, com reparo auditável de dados.",
    "sub": "O Verilume parte do motor de arquivos gigantes do BigText para arquivos de 1–50 GB, texto, Markdown, JSON, CSV e código do dia a dia, e adiciona o modo Workspace / Corpus para pastas com muitos arquivos pequenos: um manifesto persistente, busca paralela no corpus, estatísticas e operações em vários arquivos. Inclui reparo por chave de registro, livros de auditoria, perícia de logs e um gateway MCP limitado para agentes de IA. Gratuito e de código aberto, para Windows, Linux e macOS.",
    "lead": "O Verilume é um editor completo e uma bancada de reparo auditável para arquivos locais: arquivos de 10–50 GB continuam responsivos, arquivos pequenos abrem na hora e as ferramentas Workspace / Corpus indexam grandes pastas de arquivos pequenos, pesquisam em paralelo, comparam pastas, encontram duplicados e renomeiam em lote. Traz reparo auditável por chave de registro, um livro de auditoria somente adição, verificações de desvio de esquema, casos de investigação de logs e um gateway MCP somente leitura e redigido para agentes. Seus arquivos permanecem na sua máquina, a menos que você peça o contrário.",
    "cta": "Começar",
    "cta2": "Código-fonte no GitHub",
    "note": "Community Edition · MIT · Windows · Linux · macOS · Rust · Construído sobre o BigText com agradecimento",
    "demo_alt": "O Verilume abre imediatamente um log de 50 GB, salta para o final e o meio, pesquisa com expressão "
    "regular e acompanha um log em crescimento.",
    "stats": [
        ("50 GB", "arquivos abertos sem carregá-los na memória"),
        ("~4 GB/s", "busca literal e com expressão regular em arquivos em cache"),
        ("~110 MB", "memória com um arquivo de 50 GB aberto"),
        ("100% local", "sem telemetria; acesso de agente redigido e somente leitura"),
    ],
    "audience_h2": "Para quem é o Verilume",
    "audience": [
        [
            "Equipes de dados e avaliação de IA",
            "Valide e repare conjuntos JSONL de treino ou avaliação, detecte desvio de esquema e comprove cada correção com um livro reproduzível."
        ],
        [
            "Equipes de serviços de dados e anotação",
            "Audite entregas antes da entrega, preserve a procedência por lote e exporte evidências Markdown revisáveis."
        ],
        [
            "SRE, suporte e resposta a incidentes",
            "Investigue logs de vários GB localmente, compare intervalos de tempo, reúna arquivos de caso e compartilhe apenas achados redigidos."
        ],
        [
            "Engenheiros de dados, usuários de arquivos gigantes e corpus",
            "Abra, pesquise e edite arquivos de 10–50 GB sem esperar, ou indexe e pesquise pastas com muitos arquivos pequenos; substitua fluxos do UltraEdit ou EmEditor por um editor gratuito e de código aberto."
        ],
        [
            "Usuários de editor no dia a dia e equipes de arquivos pequenos",
            "Arquivos pequenos também ficam práticos: multicursor, Substituir tudo com regex, realce de sintaxe, pré-visualização de Markdown, diff, visão hexadecimal, macros e área de trabalho; além disso, comparação, busca de duplicados, renomeação e substituição em lote em muitos arquivos pequenos."
        ]
    ],
    "features_h2": "O que o Verilume traz para a bancada",
    "features_intro": "Um editor de desktop completo e uma bancada local para arquivos de 1–50 GB, áreas de trabalho com muitos arquivos pequenos e reparo auditável de dados — não apenas um editor de texto com outro nome.",
    "features": [
        [
            "Reparo auditável por chave de registro",
            "validate, schema, shapediff e keydiff encontram registros malformados, desvio de campos e mudanças do corpus. repair altera apenas os registros alvo e deixa intactos bytes não relacionados, espaços, escapes e ordem das chaves."
        ],
        [
            "Verificar, reverter e reproduzir com livro",
            "Cada gravação registra valores anteriores em um livro somente adição. Verifique se as correções foram aplicadas, reverta ou reproduza, combine rodadas de campanha e detecte desvio ou arquivos ausentes com ledger --files."
        ],
        [
            "Inspeção de dados da era da IA",
            "Trabalhe diretamente com JSONL, CSV/TSV, Parquet, Arrow, SQLite, dumps SQL e logs: valide a forma, consulte campos, faça pivot, join, filtre e inspecione metadados sem enviar arquivos."
        ],
        [
            "Perícia de logs e casos de investigação",
            "Acompanhe logs em crescimento, salte por tempo, compare dois intervalos, agrupe padrões de mensagem, analise traces e reúna evidências em um .bigtext-case com relatório de incidente em Markdown."
        ],
        [
            "Um gateway limitado para agentes de IA",
            "verilume-cli mcp oferece ferramentas somente leitura via stdio local com confinamento ao diretório raiz, redação, limites de resultados e sem ferramentas de escrita, a menos que um arquivo novo seja explicitamente permitido."
        ],
        [
            "Um editor completo para arquivos gigantes e coleções enormes de arquivos pequenos",
            "Arquivos pequenos abrem na hora e os de 10–50 GB continuam responsivos: edição com piece table, busca a 4 GB/s, Substituir tudo com regex, multicursor, modo coluna, ordenação, realce de sintaxe, diff, visão hexadecimal e macros. workspace index / search / stats adicionam um manifesto persistente, busca paralela limitada no corpus e estatísticas de resumo para pastas com muitos arquivos pequenos, junto com substituição em lote, comparação de pastas, busca de duplicados e renomeação."
        ],
        [
            "Salvamento seguro e recuperação de falhas",
            "Os salvamentos são gravados em streaming em um arquivo temporário, sincronizados com fsync e substituem o original atomicamente. Backups .bak opcionais e um diário de recuperação protegem edições não salvas após uma falha ou queda de energia."
        ],
        [
            "Tabelas estruturadas e dumps SQL",
            "Abra CSV/TSV como tabelas com edição no local, estatísticas, pivot e join. Extraia tabelas de dumps mysqldump, pg_dump ou SQLite sem restaurar um banco de dados."
        ],
        [
            "Revisão de Markdown e relatórios",
            "Visualize Markdown ao lado da origem, realce-o e transforme resultados de busca, comparações de logs, tabelas e casos de investigação em Markdown para revisão e entrega."
        ],
        [
            "IA opcional, desligada por padrão",
            "Ctrl+K transforma um pedido em passos locais do Verilume. O modelo recebe um perfil compacto do arquivo e resultados curtos dos passos, nunca o arquivo inteiro. Use uma API na nuvem ou Ollama, LM Studio ou llama.cpp locais."
        ],
        [
            "Redija antes de compartilhar",
            "Share safely e verilume-cli redact ocultam tokens, senhas, cookies, chaves de API e endereços de e-mail, com uma prévia exata do que sai da máquina."
        ],
        [
            "Edições Community e Pro",
            "A Community Edition deste repositório é gratuita e licenciada em MIT. Pro é um Quality & Repair Studio privado para painéis, reconciliação de campanhas, verificação em CI e aprovações MCP."
        ]
    ],
    "gallery_h2": "Um olhar sobre a bancada",
    "gallery": {
        "search": "Localizar tudo com regex em um log de 10 GB: 166 correspondências em 4 s (2,5 GB/s).",
        "compare": "Comparar dois logs de 48 MB: diferenças encontradas em 0,04 s.",
        "hex": "Visão hexadecimal no meio de um arquivo de 10 GB, no deslocamento 0x140000000.",
        "json": "Tema claro com realce JSON, visualização dividida e favoritos.",
    },
    "how_h2": "Como o Verilume é construído",
    "how_intro": "Quatro regras moldam o produto: processamento local, edições comprováveis, escala em streaming e "
    "controle humano sobre a IA.",
    "how": [
        ("Local em primeiro lugar, sem telemetria", "Os arquivos são processados no local. O acesso à rede só ocorre "
         "para verificações de atualização solicitadas, arquivos remotos que você abre ou um provedor de IA que você "
         "configura explicitamente."),
        ("Mudanças comprováveis, não substituições cegas", "O reparo aponta registros por chave, preserva bytes "
         "intocados, registra valores anteriores em um livro e permite verificar, reverter, reproduzir e checar "
         "desvios."),
        ("Motor em streaming por baixo", "Um índice de linhas esparso, leituras mapeadas em memória ou em blocos e "
         "salvamentos atômicos permitem abrir, buscar, editar e reparar arquivos gigantes com uso estável de memória."),
        ("Agentes com limites", "O MCP é um processo stdio local com confinamento ao diretório raiz, redação e "
         "limites de resultados. Escritas ficam ocultas a menos que permitidas explicitamente e limitadas a arquivos "
         "novos."),
    ],
    "perf_h2": "Base de desempenho",
    "perf_intro": "O Verilume herda o motor em streaming medido na base do BigText 0.14.0 com arquivos de 1–50 GB no "
    "cache do sistema no Windows 11; benchmarks específicos do Verilume estão sendo preparados. Método e relatórios:",
    "perf_cols": ("Tarefa", "Resultado"),
    "perf": [
        ("Abrir um arquivo de 1–50 GB → primeira tela", "22–26 ms para desenhar; na tela em cerca de 0,1 s"),
        ("Saltar para uma linha em um arquivo de 50 GB", "menos de 2 ms"),
        ("Construir o índice de linhas", "4,4–5,3 GB/s"),
        ("Busca de texto simples e regex simples", "4,0–5,0 GB/s"),
        ("Substituir tudo em um arquivo de 10 GB", "memória máxima de 47–63 MB"),
        ("Memória com um arquivo de 50 GB aberto", "108 MB"),
    ],
    "dl_h2": "Obter o Verilume",
    "dl_intro": "A Community Edition é gratuita e de código aberto sob MIT. Sem conta, sem telemetria. Ainda não há "
    "uma versão binária do Verilume; compile do código-fonte abaixo.",
    "dl_pending": "Os arquivos de versão planejados estão listados abaixo. As versões oficiais do BigText continuam "
    "disponíveis no projeto Erkinbek/bigtext; instaladores do Verilume e links de gerenciadores de pacotes serão "
    "ativados com a primeira versão do Verilume.",
    "dl": [
        ("Windows 10 / 11", "Instalador planejado com integração ao Explorer e um ZIP portátil. Futuras builds do "
         "Verilume não serão assinadas; o SmartScreen pode pedir Mais informações → Executar mesmo assim.",
         [("Instalador (.exe)", "verilume-setup-windows-x64.exe"), ("Portátil (.zip)", "verilume-windows-x64.zip")]),
        ("Linux x64", "AppImage e pacotes Debian/Ubuntu .deb planejados, com mais formatos e canais de pacotes em "
         "seguida.",
         [("AppImage", "verilume-linux-x64.AppImage"), (".deb", "verilume-linux-x64.deb")]),
        ("macOS", "Aplicativos Apple Silicon e Intel planejados. Ainda não notarizados; futuras builds precisam da "
         "confirmação usual em Privacidade e Segurança.",
         [("Apple Silicon", "verilume-macos-arm64.app.zip"), ("Intel", "verilume-macos-x64.app.zip")]),
    ],
    "dl_all": "Todas as versões e notas de lançamento",
    "dl_pm": "Gerenciadores de pacotes (planejados)",
    "dl_pm_scoop": "Windows, com Scoop (planejado):",
    "dl_pm_brew": "macOS e Linux, com Homebrew (planejado):",
    "dl_pm_aur": "Arch Linux, do AUR (planejado):",
    "dl_source": "Compilar do código-fonte",
    "dl_source_text": "Instale o Rust de rustup.rs e execute:",
    "dl_source_text2": "Compilar do código-fonte:",
    "faq_h2": "Perguntas frequentes",
    "faq": [
        ("O Verilume é um fork do BigText?",
         "Sim, com agradecimento. O BigText, criado por Erkin Pardayev e colaboradores, fornece o motor de arquivos "
         "gigantes, a interface, o framework de comandos e grande parte da base do editor. O Verilume é um fork "
         "independente com direção de produto própria; o BigText continua como projeto separado em "
         "github.com/Erkinbek/bigtext."),
        ("Como o Verilume difere do BigText?",
         "O Verilume mantém o editor de arquivos gigantes e o visualizador de logs como base e adiciona o modo "
         "Workspace / Corpus para muitos arquivos pequenos (manifesto persistente, busca paralela e estatísticas), "
         "reparo por chave de registro, um livro somente adição com verificar/reverter/reproduzir, verificações de "
         "esquema e forma, um gateway MCP somente leitura, casos de investigação, relatórios Markdown e um roteiro "
         "voltado à qualidade de dados da era da IA. Não é uma cópia renomeada do BigText."),
        ("Para quem é o Verilume?",
         "Equipes de dados e avaliação de IA, equipes de serviços de dados e anotação, SRE e resposta a incidentes, "
         "engenheiros de dados, equipes que gerenciam grandes coleções de arquivos pequenos e qualquer pessoa que "
         "precise de um editor completo e rápido para arquivos de 10–50 GB."),
        ("Como funciona o reparo auditável?",
         "validate, schema, shapediff e keydiff encontram problemas e produzem patches. repair os aplica aos "
         "registros alvo sem reescrever bytes não relacionados. O livro registra valores antigos para que você "
         "verifique, reverta ou reproduza mudanças e detecte desvios posteriores."),
        ("O Verilume é uma alternativa ao UltraEdit ou EmEditor?",
         "Para edição de arquivos gigantes, sim: busca a 4 GB/s, Substituir tudo com regex, multicursor, modo "
         "coluna, ordenação, realce de sintaxe, diff, visão hexadecimal, macros e salvamento seguro, gratuito e de "
         "código aberto. Não há loja de plugins; o foco são arquivos grandes, reparo de dados e investigação local."),
        ("O Verilume envia meus dados para serviços de IA?",
         "Não por padrão. A IA fica desligada até você escolher um provedor. Um pedido vira passos locais do "
         "Verilume; apenas um perfil compacto do arquivo e resultados curtos dos passos vão ao provedor após a "
         "redação do Share safely. Modelos locais mantêm tudo na sua máquina. O servidor MCP usa stdio local, é "
         "somente leitura por padrão e confinado ao diretório raiz escolhido."),
        ("O que é gratuito e o que é Pro?",
         "A Community Edition deste repositório é código aberto MIT. Pro é um produto privado separado para painéis, "
         "reconciliação de campanhas, verificação em CI e fluxos de aprovação MCP; não fecha nem remove código da "
         "Community."),
        ("Já existem binários disponíveis?",
         "Ainda não. Por enquanto, compile do código-fonte com cargo. Instaladores, canais de gerenciadores de "
         "pacotes e a primeira versão do Verilume serão publicados na próxima etapa de empacotamento; os binários "
         "oficiais do BigText continuam disponíveis no projeto original."),
    ],
    "privacy": "Privacidade e limites locais",
    "privacy_items": [
        "Sem telemetria nem contas: o Verilume não coleta estatísticas de uso ou relatórios de falhas.",
        "Verificações de atualização só ocorrem quando você pede, ou uma vez ao dia se ativou as automáticas; enviam "
        "apenas a versão ao GitHub.",
        "Arquivos remotos e provedores de IA só são usados quando você os configura ou abre. Texto de IA enviado à "
        "nuvem é redigido, limitado a 16 KB por pergunta por padrão e pré-visualizado antes do primeiro uso; modelos "
        "locais ficam na sua máquina e chaves de API no chaveiro do sistema.",
        "O gateway MCP usa stdio local, confina caminhos à raiz escolhida, redige resultados e não expõe ferramentas "
        "de escrita por padrão.",
    ],
    "made_by": "Criado por",
    "license": "Licença MIT",
    "lang_label": "Idioma",
    "nf_title": "Página não encontrada",
    "nf_text": "Esta página não existe.",
    "nf_home": "Ir para a página inicial do Verilume",
    "credit": "O Verilume Community Edition é um fork independente do BigText de Erkin Pardayev; obrigado aos "
    "colaboradores do BigText. Licenciado em MIT.",
}
