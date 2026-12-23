"""Website texts in Brazilian Portuguese (see build-site.py; the keys are those of T["en"])."""

CODE, NAME, LOCALE = "pt", "Português", "pt_BR"

T = {}

LABELS = {
    "guides_h2": "Guias",
    "guides_intro": "Passo a passo, para os arquivos sobre os quais mais se pergunta.",
    "steps": "Passo a passo",
    "tips": "Bom saber",
    "cta": "Obter o Verilume",
    "more": "Mais guias",
    "home": "Início do Verilume",
}

GUIDES = [
    {
        "slug": "open-csv-larger-than-excel",
        "title": "Abrir um CSV com mais de 1.048.576 linhas (o limite do Excel) — Verilume",
        "description": "O Excel para em 1.048.576 linhas. Abra o CSV inteiro, de qualquer tamanho, como tabela no "
                       "Verilume, grátis: ordene, filtre, agrupe ou divida em partes que o Excel consegue carregar.",
        "h1": "Abrir um arquivo CSV com mais linhas que as 1.048.576 do Excel",
        "card": "O Excel para em 1.048.576 linhas. Abra o arquivo inteiro como tabela, analise-o ou divida-o para o Excel.",
        "intro": [
            "A grade do Excel termina na linha 1.048.576. Com um CSV maior ele avisa que os dados são grandes demais, e "
            "as linhas além do limite se perdem se você salvar. Exportações de logs, pedidos ou tabelas de bancos de "
            "dados costumam ser maiores.",
            "O Verilume abre um CSV de qualquer tamanho como tabela na hora e nunca o carrega na memória: um arquivo de "
            "50 milhões de linhas rola tão rápido quanto um de cinquenta. É gratuito e roda no Windows, no Linux e no macOS.",
        ],
        "steps": [
            ("Abra o arquivo", "Obtenha o Verilume e abra o .csv ou .tsv com Arquivo → Abrir, ou arraste-o para a janela. "
             "Ele abre como tabela: o separador (vírgula, ponto e vírgula, tabulação ou barra vertical) é detectado nas "
             "primeiras linhas e a primeira linha vira um cabeçalho fixo. {{Ctrl+T}} alterna entre tabela e texto."),
            ("Navegue pelo arquivo", "Role, pressione {{Ctrl+G}} para ir a uma linha ou {{Ctrl+F}} para pesquisar no "
             "arquivo inteiro; “Localizar todos” lista cada resultado com sua linha. Nada espera o arquivo carregar, "
             "porque ele nunca é carregado."),
            ("Analise sem o Excel", "Clique com o botão direito no cabeçalho de uma coluna: “Estatísticas…” (linhas, "
             "valores vazios e distintos, soma, média, mínimo, máximo e os valores mais frequentes), filtrar linhas por "
             "essa coluna, “Agrupar linhas por esta coluna…” com somas de outra coluna e “Tabela dinâmica por esta "
             "coluna…”. Ordenar funciona em arquivos de até 1 GB."),
            ("Ou ajuste para o Excel", "Arquivo → Dividir arquivo… corta o CSV em {{name.part001.csv}}, {{name.part002.csv}}… com um número de linhas definido, como 1.000.000, sempre entre registros (um campo entre aspas com quebras de linha fica inteiro), e “Repetir a linha de cabeçalho em cada parte” põe os nomes das colunas no início de cada uma. Para ficar só com algumas linhas, filtre-as (“Filtrar linhas por condições…”) e salve o resultado como um CSV novo e menor."),
        ],
        "tips": [
            "Exibir → Verificar linhas da tabela… lista os registros com o número errado de campos, uma aspa solta ou "
            "texto numa coluna numérica, com seus números de linha.",
            "As mesmas ferramentas funcionam em scripts com o {{verilume-cli}}, por exemplo {{verilume-cli pivot}}.",
        ],
    },
    {
        "slug": "open-large-log-file",
        "title": "Abrir um log de 10 GB sem travar — Verilume",
        "description": "Abra na hora um log de qualquer tamanho e pesquise, filtre e acompanhe sem o editor travar: "
                       "pular para um horário, filtrar por nível, um filtro como o grep, tail -F. Grátis, para "
                       "Windows, Linux e macOS.",
        "h1": "Abrir um arquivo de log de 10 GB sem travar",
        "card": "Abra na hora, pule para um horário, filtre por nível, fique só com o que importa e acompanhe ao vivo.",
        "intro": [
            "O Notepad++ avisa que um arquivo com mais de 2 GB pode levar minutos para abrir, o VS Code mantém o arquivo "
            "inteiro na memória, e os dois podem travar com um log grande. O Verilume lê só o que está na tela, então um "
            "log de 10 ou 50 GB abre na hora e usa cerca de 100 MB de memória.",
        ],
        "steps": [
            ("Abra", "Use Arquivo → Abrir, arraste o arquivo para a janela ou execute {{verilume app.log}} num terminal "
             "({{verilume app.log:120}} abre na linha 120). Logs em .gz e .zst abrem diretamente."),
            ("Navegue", "{{Ctrl+End}} vai para a última linha na hora. Ir para a linha ({{Ctrl+G}}) funciona antes de o "
             "índice de linhas terminar; até lá os números de linha levam um {{~}}. Ir para o horário "
             "({{Ctrl+Shift+T}}) aceita {{14:32:05}} e leva à primeira linha com esse horário."),
            ("Encontre os erros", "A barra de níveis acima de um log filtra as linhas ERROR, WARN, INFO e DEBUG, e "
             "{{F8}} pula para o próximo erro. {{Ctrl+F}} pesquisa o arquivo inteiro, com expressões regulares se "
             "quiser, e “Localizar todos” lista os resultados."),
            ("Fique só com o que importa", "A visualização de filtro mostra só as linhas que correspondem, ou só as que "
             "não, como o grep sobre o arquivo inteiro, e as salva num arquivo novo."),
            ("Acompanhe ao vivo", "O modo acompanhar ({{verilume -f app.log}}, ou “Acompanhar alterações do arquivo (tail)” "
             "na paleta de comandos) adiciona as linhas novas como o {{tail -F}} e sobrevive à rotação de logs. Um log "
             "num servidor abre por SSH com suas chaves: {{verilume -f user@server:/var/log/syslog}}."),
        ],
        "tips": [
            "Vários logs podem ser mesclados por horário numa só visualização, ou dois logs rolados juntos pelo horário.",
            "Pesquisa, filtro e salvamento rodam em segundo plano com barra de progresso e Cancelar, então a janela "
            "continua respondendo.",
            "Com {} na barra de pesquisa, o filtro aceita uma consulta por campo em vez de texto: {{.status >= 500 and .method = POST}} num log do nginx, {{.level == \"error\" and .duration > 500}} em JSON Lines.",
            "Antes de colar linhas de log numa issue, Arquivo → Compartilhar com segurança… oculta os tokens, as senhas e os endereços de e-mail delas.",
        ],
    },
    {
        "slug": "extract-table-from-mysqldump",
        "title": "Extrair uma tabela de um arquivo mysqldump — Verilume",
        "description": "Liste as tabelas de um dump SQL de vários gigabytes e salve a que você precisa em um "
                       "arquivo que é restaurado sozinho, sem carregar o dump na memória. Grátis, para Windows, "
                       "Linux e macOS.",
        "h1": "Extrair uma tabela de um arquivo mysqldump",
        "card": "Liste as tabelas de um dump SQL enorme e salve a que você precisa em um arquivo que é restaurado "
                "sozinho.",
        "intro": [
            "Um mysqldump completo de um banco de dados pode ter dezenas de gigabytes, e muitas vezes você precisa "
            "de uma tabela só: para restaurá-la, conferir os dados ou enviá-la a alguém. O Verilume abre o dump na "
            "hora sem carregá-lo na memória, lista as tabelas em uma única passada e grava a que você precisa em "
            "um arquivo próprio, com o que ela precisa para ser restaurada.",
        ],
        "steps": [
            ("Abra o dump", "Abra o arquivo .sql com Arquivo → Abrir ou arrastando-o para a janela. Um dump "
             ".sql.gz também abre diretamente."),
            ("Liste as tabelas", "“Arquivo → Tabelas do dump SQL…” lê o dump uma vez, a cerca de um gigabyte por "
             "segundo, e lista as tabelas com suas linhas e tamanhos, na ordem do dump ou as maiores primeiro. "
             "Para achar uma tabela entre centenas, digite parte do nome no filtro."),
            ("Confira a tabela", "Clique em uma tabela para ir ao CREATE TABLE dela e ver as colunas."),
            ("Salve em um arquivo", "Clique com o botão direito na tabela e escolha “Salvar esta tabela como…”. O "
             "arquivo recebe os comandos DROP e CREATE da tabela, suas linhas, chaves, índices e gatilhos, e as "
             "configurações do início e do fim do dump, então é restaurado sozinho: {{mysql shop < orders.sql}}."),
        ],
        "tips": [
            "Várias tabelas: marque-as na lista e clique em “Salvar as tabelas marcadas em um arquivo…”. “Abrir "
            "esta tabela em uma nova aba” mostra uma tabela sem salvá-la.",
            "“Dividir em um arquivo por tabela…” grava um arquivo por tabela, um para o que vem antes das tabelas "
            "e outro para as views, rotinas e chaves estrangeiras que vêm depois. Na ordem dos nomes, eles "
            "restauram o dump inteiro: {{for f in shop.*.sql; do mysql shop < \"$f\"; done}}.",
            "Dumps do pg_dump em formato texto e arquivos {{.dump}} do SQLite funcionam do mesmo jeito. Em "
            "scripts: {{verilume-cli sqldump shop.sql extract orders -o orders.sql}}.",
            "Para ver os dados de uma tabela, clique nela com o botão direito e escolha “Mostrar suas linhas”. “Salvar suas linhas como CSV…” (ou como JSON Lines…) grava só as linhas, com os nomes das colunas, para uma planilha ou um script: {{verilume-cli sqldump shop.sql rows orders -o orders.csv}}.",
        ],
    },
]
