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
    {
        "slug": "fix-garbled-gbk-big5-text",
        "title": "Corrigir texto ilegível em GBK, Big5 ou GB18030 de um arquivo — Verilume",
        "description": "Um arquivo salvo em GBK, GB18030 ou Big5 abre como texto ilegível (mojibake). Reabra-o com a "
                       "codificação certa, pesquise e edite nele, e salve uma cópia em UTF-8. Grátis, para Windows, Linux "
                       "e macOS.",
        "h1": "Corrigir texto ilegível em GBK, Big5 ou GB18030 de um arquivo",
        "card": "Texto chinês ilegível? Reabra o arquivo com a codificação real, pesquise e edite, e salve uma cópia em "
                "UTF-8.",
        "intro": [
            "Um arquivo salvo em GBK (que também cobre GB2312), GB18030 ou Big5 — um download de um site chinês, um log "
            "de um servidor Windows, um CSV exportado por uma ferramenta antiga — abre como texto ilegível (mojibake) "
            "num editor que adivinha UTF-8. Os bytes estão certos; só falha a codificação com que o arquivo é lido.",
            "O Verilume detecta GBK, GB18030 e Big5 ao abrir um arquivo e deixa você escolher a codificação à mão. Ele "
            "decodifica só o que está na tela, então um log de vários gigabytes em GBK abre e é pesquisado tão rápido "
            "quanto um em UTF-8, e a cópia limpa em UTF-8 é salva sem carregar o arquivo na memória.",
        ],
        "steps": [
            ("Abra o arquivo", "Abra o .log, .csv, .txt ou .sql com Arquivo → Abrir ou arraste-o para a janela. Veja o "
             "nome da codificação na barra de status inferior: se o texto aparece quebrado e a barra diz UTF-8 ou "
             "ISO-8859-1, essa suposição é o problema. Um contador ao lado do nome avisa que algumas sequências de "
             "bytes não decodificam."),
            ("Escolha a codificação real", "Clique no nome da codificação na barra de status e escolha GBK (também lê "
             "GB2312), GB18030 ou Big5 — a mesma lista está em Arquivo → Reabrir com codificação. O texto é decodificado "
             "de novo no lugar, sem alterar o arquivo. Shift-JIS, EUC-KR, KOI8-R, Windows-1251/1252 e ISO-8859-1 estão "
             "no mesmo menu, e “Detectar automaticamente (esquecer)” volta à suposição."),
            ("Pesquise, edite e salve", "{{Ctrl+F}}, substituir, editar e {{Ctrl+S}} funcionam na codificação antiga: a "
             "busca decodifica cada janela lida uma vez e mapeia cada correspondência de volta aos bytes exatos, então "
             "um caractere Big5 cujo segundo byte é uma letra ASCII nunca é procurado dentro de outro caractere. Ao "
             "salvar, o arquivo é gravado na codificação com que foi reaberto."),
            ("Faça uma cópia em UTF-8", "Arquivo → Salvar com codificação → UTF-8 (ou UTF-8 with BOM) sempre passa por "
             "Salvar como e grava um arquivo novo em UTF-8, deixando o original intacto. O mesmo menu grava UTF-16 LE/BE "
             "ou qualquer codificação antiga (GBK, Big5, Shift-JIS…) para uma ferramenta que precise dela. Caracteres "
             "que o destino não representa são escritos como {{?}} e contados na mensagem."),
        ],
        "tips": [
            "Um arquivo em GBK, GB18030 ou Big5 aberto por SSH é pesquisado localmente em vez de pedido ao servidor, "
            "então a resposta é a mesma do arquivo no disco.",
            "No terminal, {{verilume-cli stats FILE}} informa a codificação detectada ({{encoding: GBK}}) junto com as "
            "linhas e os quebras de linha; {{verilume-cli replace -r DIR --in-place}} lê cada arquivo na sua própria "
            "codificação.",
            "Arquivos zip de um Windows chinês abrem com os nomes reais: nomes gravados em GBK sem a marca UTF-8 são "
            "detectados e a aba descompactada recebe o nome correto.",
        ],
    },
    {
        "slug": "replace-text-in-many-files",
        "title": "Pesquisar e substituir texto em muitos arquivos — Verilume",
        "description": "Substitua texto em muitos arquivos de uma vez: veja antes quais arquivos e quantas "
                       "correspondências serão tocados, filtre por nome, mantenha uma cópia .bak e grave cada arquivo "
                       "com uma troca atômica. Grátis, para Windows, Linux e macOS.",
        "h1": "Pesquisar e substituir texto em muitos arquivos",
        "card": "Veja antes a quais arquivos e quantas correspondências uma substituição chega e reescreva só os "
                "escolhidos com segurança.",
        "intro": [
            "Corrigir um domínio antigo, um nome escrito errado ou um pacote renomeado em centenas de logs, "
            "configurações ou fontes é trabalhoso com um laço de sed: um padrão mal escrito sobrescreve todos os "
            "arquivos, e nada lista o que vai mudar antes de acontecer.",
            "A janela Substituir em arquivos do Verilume pesquisa numa pasta com as mesmas opções de Pesquisar — "
            "maiúsculas/minúsculas, expressão regular, manter as maiúsculas —, conta primeiro as correspondências de "
            "cada arquivo e reescreve só os que você deixar marcados. Cada arquivo passa por um arquivo temporário ao "
            "lado e uma única troca de nome atômica, então uma execução interrompida no meio deixa cada arquivo ou "
            "exatamente como estava ou exatamente como foi gravado.",
        ],
        "steps": [
            ("Abra Substituir em arquivos", "Pressione {{Ctrl+Alt+H}} ou escolha Pesquisar → Substituir em arquivos…. "
             "Se uma pasta está aberta na barra lateral, o caminho dela é preenchido automaticamente; se não, digite-o "
             "ou use Procurar…. Digite o que procurar e o que colocar no lugar. Marque Diferenciar maiúsculas e "
             "minúsculas ou Expressão regular (tempo linear), e Manter as maiúsculas para o texto novo seguir o estilo "
             "de maiúsculas da correspondência; na substituição, {{$1}} representa um grupo do seu padrão."),
            ("Limite os arquivos", "Em Nomes de arquivo ponha uma máscara ({{*.log *.txt}}, vazio significa todos os "
             "arquivos), e em Excluir ponha nomes ou máscaras a pular ({{node_modules; *.min.js}}). Deixe Incluir "
             "subpastas marcado para percorrer a árvore inteira e Manter cópia .bak para deixar {{file.bak}} ao lado de "
             "cada arquivo reescrito; uma execução posterior pula essas cópias."),
            ("Faça a prévia primeiro", "Pressione Prévia. A pasta é pesquisada em segundo plano e a janela lista cada "
             "arquivo com correspondências e quantas cada um tem: {{12 correspondências em 3 arquivos}}. Nada foi "
             "gravado ainda. Desmarque um arquivo para deixá-lo como está; um arquivo aberto numa aba com mudanças não "
             "salvas é marcado e fica de fora, porque salvá-lo sobrescreveria a substituição."),
            ("Substituir nesses arquivos", "Pressione Substituir nesses arquivos. Cada arquivo marcado é lido na sua "
             "própria codificação, gravado num temporário ao lado e trocado por um único rename, e as abas que mostram "
             "esses arquivos são recarregadas. O resultado nomeia os arquivos gravados com suas correspondências e os "
             "que ficaram iguais com o motivo: não é texto, é um arquivo como um .gz rotacionado, é somente leitura, ou "
             "outro programa o alterou durante a execução. Cancelar interrompe uma execução longa."),
        ],
        "tips": [
            "Uma correção guardada como lista de pares vai por Pesquisar → Substituir com uma lista de pares…: cada "
            "linha é {{FIND<TAB>WITH}} ou {{FIND=>WITH}}, todos os pares são procurados numa única passada e a lista é "
            "lida de cima para baixo.",
            "Para arquivos já abertos, Pesquisar → Substituir tudo em todas as abas faz o mesmo em cada aba editável, "
            "por vez, como um passo de desfazer próprio por aba.",
            "Em scripts, {{verilume-cli grep -r DIR PATTERN}} pesquisa e {{verilume-cli replace -r DIR --in-place --bak}} "
            "substitui numa pasta com as mesmas regras: máscaras, regras de exclusão e uma troca atômica por arquivo.",
        ],
    },
    {
        "slug": "compare-two-large-files",
        "title": "Comparar dois arquivos grandes sem carregá-los na memória — Verilume",
        "description": "Compare dois arquivos de texto de vários gigabytes com um diff em streaming: percorra cada "
                       "diferença com F7, leia-os lado a lado, ignore carimbos de data/hora, salve um .diff unificado e "
                       "aplique um patch. Grátis, para Windows, Linux e macOS.",
        "h1": "Comparar dois arquivos grandes sem carregá-los na memória",
        "card": "Compare dois arquivos enormes em segundos, percorra as diferenças e salve um diff unificado padrão.",
        "intro": [
            "Um diff sobre dois arquivos de vários gigabytes pode levar horas, e um editor que guarda ambos na memória "
            "joga a máquina em swap e trava. A maior parte dos dois arquivos é igual; a tarefa é achar as poucas linhas "
            "que mudaram.",
            "O Comparar com… do Verilume lê os dois arquivos em streaming com memória limitada e pula os trechos "
            "idênticos na velocidade da memória: 1 GB contra 1 GB com duas linhas alteradas leva cerca de 0,6 s e usa "
            "2 MB de memória. As diferenças aparecem num painel, são marcadas na barra de rolagem e são mostradas lado a "
            "lado.",
        ],
        "steps": [
            ("Abra os dois arquivos", "Abra um arquivo e depois escolha Arquivo → Comparação → Comparar com… e escolha o "
             "outro. Comparar com aba ▸ no mesmo menu usa outra aba aberta, e Trocar A↔B inverte A e B. Sem nenhum "
             "arquivo aberto, Comparar dois textos… permite colar dois textos ou escolher um arquivo de cada lado."),
            ("Percorra as diferenças", "O painel de comparação lista cada diferença: clique nela para saltar até ali, "
             "ou pressione {{F7}} / {{Shift+F7}} para a próxima e a anterior. As diferenças são marcadas na barra de "
             "rolagem vertical, então você vê onde se agrupam num arquivo de 50 GB. Ligue Comparar lado a lado (no "
             "painel, ou Exibir → Janela → Comparar lado a lado) para ler o outro arquivo junto ao documento: linhas "
             "removidas em vermelho com −, adicionadas em verde com +, a parte alterada de uma linha mais clara, e os "
             "dois painéis rolando juntos."),
            ("Ignore o ruído", "Na linha Ignorar: do painel marque espaços em branco, maiúsculas/minúsculas ou carimbos "
             "de data/hora, ou digite uma expressão regular de máscara para ids e durações, e pressione Executar de "
             "novo. {{verilume-cli diff}} aceita os mesmos interruptores como -w, -i, -t e --mask. Mudanças não salvas "
             "são comparadas como estão; Comparar com o arquivo salvo mostra o que mudou desde o último salvamento, e "
             "Comparar com a cópia de segurança (.bak) o que o último salvamento mudou."),
            ("Salve ou aplique o resultado", "Salvar como .diff… grava um diff unificado padrão (3 linhas de contexto, "
             "em streaming, de qualquer tamanho) para uma revisão ou um patch. Para aplicar um, abra o arquivo e "
             "escolha Arquivo → Auditoria e reparo → Aplicar patch…: o patch é aplicado como um único passo de "
             "desfazer, um bloco é encontrado até 4.096 linhas de distância quando combina num único lugar, e os blocos "
             "que não puderam ser colocados são listados."),
        ],
        "tips": [
            "Arquivos binários são comparados byte a byte como o cmp, lado a lado na visão hexadecimal com os bytes "
            "diferentes marcados; Arquivo → Comparação → Comparar arquivos binários… inicia isso, ou Comparar com… "
            "muda para ele quando um arquivo parece binário. {{verilume-cli diff-bytes A B -l}} lista os deslocamentos.",
            "{{verilume-cli diff A B -q}} só diz se os arquivos diferem, --words marca as palavras que se moveram "
            "dentro de uma linha alterada, -U N define o contexto e -o OUT grava o diff num arquivo.",
            "Para pastas inteiras, Arquivo → Comparação → Comparar pastas… ({{Ctrl+Alt+D}}) lista os nomes em que duas "
            "pastas discordam, resolvendo tamanhos antes de bytes; {{Ctrl+Alt+U}} acha arquivos duplicados.",
        ],
    },
]
