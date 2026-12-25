"""Website texts in Spanish (see build-site.py; the keys are those of T["en"])."""

CODE, NAME, LOCALE = "es", "Español", "es_ES"

T = {}

LABELS = {
    "guides_h2": "Guías",
    "guides_intro": "Paso a paso, para los archivos por los que más se pregunta.",
    "steps": "Paso a paso",
    "tips": "Conviene saber",
    "cta": "Obtener Verilume",
    "more": "Más guías",
    "home": "Inicio de Verilume",
}

GUIDES = [
    {
        "slug": "open-csv-larger-than-excel",
        "title": "Abrir un CSV de más de 1.048.576 filas (el límite de Excel) — Verilume",
        "description": "Excel se detiene en 1.048.576 filas. Abre el CSV completo, de cualquier tamaño, como tabla en "
                       "Verilume, gratis: ordénalo, fíltralo, agrúpalo o divídelo en partes que Excel pueda cargar.",
        "h1": "Abrir un archivo CSV con más filas que las 1.048.576 de Excel",
        "card": "Excel se detiene en 1.048.576 filas. Abre el archivo entero como tabla, analízalo o divídelo para Excel.",
        "intro": [
            "La cuadrícula de Excel termina en la fila 1.048.576. Con un CSV mayor avisa de que los datos son demasiado "
            "grandes, y las filas que pasan del límite se pierden si guardas. Las exportaciones de logs, pedidos o "
            "tablas de bases de datos suelen ser mayores.",
            "Verilume abre un CSV de cualquier tamaño como tabla al instante y nunca lo carga en memoria: un archivo de 50 "
            "millones de filas se desplaza tan rápido como uno de cincuenta. Es gratuito y funciona en Windows, Linux y macOS.",
        ],
        "steps": [
            ("Abre el archivo", "Obtén Verilume y abre el .csv o .tsv con Archivo → Abrir, o arrástralo a la ventana. "
             "Se abre como tabla: el separador (coma, punto y coma, tabulador o barra vertical) se detecta en las "
             "primeras líneas y la primera fila queda como encabezado fijo. {{Ctrl+T}} cambia entre tabla y texto."),
            ("Muévete por el archivo", "Desplázate, pulsa {{Ctrl+G}} para ir a una fila o {{Ctrl+F}} para buscar en todo "
             "el archivo; «Buscar todo» lista cada coincidencia con su línea. Nada espera a que el archivo cargue, porque "
             "nunca se carga."),
            ("Analízalo sin Excel", "Haz clic derecho en un encabezado de columna: «Estadísticas…» (filas, valores vacíos "
             "y distintos, suma, media, mínimo, máximo y los valores más frecuentes), filtrar filas por esa columna, "
             "«Agrupar filas por esta columna…» con sumas de otra columna y «Tabla dinámica por esta columna…». Ordenar "
             "funciona en archivos de hasta 1 GB."),
            ("O ajústalo a Excel", "Archivo → Dividir archivo… corta el CSV en {{name.part001.csv}}, {{name.part002.csv}}… con un número de líneas dado, por ejemplo 1.000.000, siempre entre registros (un campo entre comillas con saltos de línea queda entero), y «Repetir la fila de encabezado en cada parte» pone los nombres de columna al principio de cada una. Para quedarte solo con algunas filas, fíltralas («Filtrar filas por condiciones…») y guarda el resultado como un CSV nuevo y más pequeño."),
        ],
        "tips": [
            "Ver → Comprobar filas de la tabla… lista los registros con un número de campos incorrecto, una comilla "
            "suelta o texto en una columna numérica, con sus números de línea.",
            "Las mismas herramientas funcionan en scripts con {{verilume-cli}}, por ejemplo {{verilume-cli pivot}}.",
        ],
    },
    {
        "slug": "open-large-log-file",
        "title": "Abrir un log de 10 GB sin que se congele — Verilume",
        "description": "Abre al instante un log de cualquier tamaño y búscalo, fíltralo y síguelo sin que el editor se "
                       "congele: saltar a una hora, filtrar por nivel, un filtro como grep, tail -F. Gratis, para "
                       "Windows, Linux y macOS.",
        "h1": "Abrir un archivo de log de 10 GB sin que se congele",
        "card": "Ábrelo al instante, salta a una hora, filtra por nivel, quédate con lo importante y síguelo en vivo.",
        "intro": [
            "Notepad++ avisa de que un archivo de más de 2 GB puede tardar minutos en abrirse, VS Code mantiene el "
            "archivo entero en memoria, y ambos pueden congelarse con un log grande. Verilume lee solo lo que hay en "
            "pantalla, así que un log de 10 o 50 GB se abre al instante y usa unos 100 MB de memoria.",
        ],
        "steps": [
            ("Ábrelo", "Usa Archivo → Abrir, arrastra el archivo a la ventana o ejecuta {{verilume app.log}} en una "
             "terminal ({{verilume app.log:120}} lo abre en la línea 120). Los logs en .gz y .zst se abren directamente."),
            ("Muévete por él", "{{Ctrl+Fin}} va a la última línea al instante. Ir a la línea ({{Ctrl+G}}) funciona antes "
             "de que termine el índice de líneas; hasta entonces los números de línea llevan {{~}}. Ir a la hora "
             "({{Ctrl+Mayús+T}}) acepta {{14:32:05}} y te lleva a la primera línea con esa hora."),
            ("Encuentra los errores", "La barra de niveles sobre un log filtra las líneas ERROR, WARN, INFO y DEBUG, y "
             "{{F8}} salta al siguiente error. {{Ctrl+F}} busca en todo el archivo, con expresiones regulares si quieres, "
             "y «Buscar todo» lista las coincidencias."),
            ("Quédate con lo importante", "La vista de filtro muestra solo las líneas que coinciden, o solo las que no, "
             "como grep sobre todo el archivo, y las guarda en un archivo nuevo."),
            ("Síguelo en vivo", "El modo seguimiento ({{verilume -f app.log}}, o «Seguir los cambios del archivo (tail)» en "
             "la paleta de comandos) añade las líneas nuevas como {{tail -F}} y sobrevive a la rotación de logs. Un log en "
             "un servidor se abre por SSH con tus claves: {{verilume -f user@server:/var/log/syslog}}."),
        ],
        "tips": [
            "Se pueden combinar varios logs por tiempo en una sola vista, o desplazar dos logs juntos por tiempo.",
            "La búsqueda, el filtro y el guardado van en segundo plano con barra de progreso y Cancelar, así que la "
            "ventana sigue respondiendo.",
            "Con {} en la barra de búsqueda, el filtro acepta una consulta por campo en vez de texto: {{.status >= 500 and .method = POST}} en un log de nginx, {{.level == \"error\" and .duration > 500}} en JSON Lines.",
            "Antes de pegar líneas de un log en una issue, Archivo → Compartir de forma segura… oculta sus tokens, contraseñas y direcciones de correo.",
        ],
    },
    {
        "slug": "extract-table-from-mysqldump",
        "title": "Extraer una tabla de un archivo mysqldump — Verilume",
        "description": "Lista las tablas de un volcado SQL de varios gigabytes y guarda la que necesitas en un "
                       "archivo que se restaura por sí solo, sin cargar el volcado en memoria. Gratis, para "
                       "Windows, Linux y macOS.",
        "h1": "Extraer una tabla de un archivo mysqldump",
        "card": "Lista las tablas de un volcado SQL enorme y guarda la que necesitas en un archivo que se restaura "
                "por sí solo.",
        "intro": [
            "Un mysqldump completo de una base de datos puede ocupar decenas de gigabytes, y a menudo solo "
            "necesitas una tabla: para restaurarla, revisar sus datos o enviársela a alguien. Verilume abre el "
            "volcado al instante sin cargarlo en memoria, lista sus tablas en una sola pasada y escribe la que "
            "necesitas en su propio archivo, con lo que hace falta para restaurarla.",
        ],
        "steps": [
            ("Abre el volcado", "Abre el archivo .sql con Archivo → Abrir o arrastrándolo a la ventana. Un volcado "
             ".sql.gz también se abre directamente."),
            ("Lista las tablas", "«Archivo → Tablas del volcado SQL…» lee el volcado una vez, a cerca de un "
             "gigabyte por segundo, y lista sus tablas con sus filas y tamaños, en el orden del volcado o las "
             "mayores primero. Para encontrar una tabla entre cientos, escribe parte del nombre en el filtro."),
            ("Revisa la tabla", "Haz clic en una tabla para ir a su CREATE TABLE y ver sus columnas."),
            ("Guárdala en un archivo", "Haz clic derecho en la tabla y elige «Guardar esta tabla como…». El "
             "archivo recibe las sentencias DROP y CREATE de la tabla, sus filas, claves, índices y disparadores, "
             "y la configuración del principio y del final del volcado, así que se restaura por sí solo: {{mysql "
             "shop < orders.sql}}."),
        ],
        "tips": [
            "Varias tablas: márcalas en la lista y pulsa «Guardar las tablas marcadas en un archivo…». «Abrir esta "
            "tabla en una pestaña nueva» muestra una tabla sin guardarla.",
            "«Dividir en un archivo por tabla…» escribe un archivo por tabla, uno para lo que va antes de las "
            "tablas y otro para las vistas, rutinas y claves foráneas que van después. En el orden de sus nombres "
            "restauran todo el volcado: {{for f in shop.*.sql; do mysql shop < \"$f\"; done}}.",
            "Los volcados de pg_dump en formato de texto y los archivos {{.dump}} de SQLite funcionan igual. En "
            "scripts: {{verilume-cli sqldump shop.sql extract orders -o orders.sql}}.",
            "Para ver los datos de una tabla, haz clic derecho en ella y elige «Mostrar sus filas». «Guardar sus filas como CSV…» (o como JSON Lines…) escribe solo las filas, con los nombres de las columnas, para una hoja de cálculo o un script: {{verilume-cli sqldump shop.sql rows orders -o orders.csv}}.",
        ],
    },
    {
        "slug": "fix-garbled-gbk-big5-text",
        "title": "Arreglar texto ilegible en GBK, Big5 o GB18030 de un archivo — Verilume",
        "description": "Un archivo guardado en GBK, GB18030 o Big5 se abre como texto ilegible (mojibake). Reábrelo con la "
                       "codificación correcta, búscalo y edítalo, y guarda una copia en UTF-8. Gratis, para Windows, Linux "
                       "y macOS.",
        "h1": "Arreglar texto ilegible en GBK, Big5 o GB18030 de un archivo",
        "card": "¿Texto chino ilegible? Reabre el archivo con su codificación real, búscalo y edítalo, y guarda una copia "
                "en UTF-8.",
        "intro": [
            "Un archivo guardado en GBK (que también cubre GB2312), GB18030 o Big5 —una descarga de un sitio chino, un "
            "log de un servidor Windows, un CSV exportado por una herramienta antigua— se abre como texto ilegible "
            "(mojibake) en un editor que adivina UTF-8. Los bytes están bien; solo falla la codificación con la que se "
            "lee el archivo.",
            "Verilume detecta GBK, GB18030 y Big5 al abrir un archivo y te deja elegir la codificación a mano. Solo "
            "decodifica lo que hay en pantalla, así que un log de varios gigabytes en GBK se abre y se busca tan rápido "
            "como uno UTF-8, y la copia limpia en UTF-8 se guarda sin cargar el archivo en memoria.",
        ],
        "steps": [
            ("Abre el archivo", "Abre el .log, .csv, .txt o .sql con Archivo → Abrir o arrástralo a la ventana. Mira "
             "el nombre de la codificación en la barra de estado inferior: si el texto se ve roto y la barra dice UTF-8 "
             "o ISO-8859-1, esa suposición es el problema. Un contador junto al nombre avisa de que algunas secuencias "
             "de bytes no se decodifican."),
            ("Elige la codificación real", "Haz clic en el nombre de la codificación en la barra de estado y elige GBK "
             "(también lee GB2312), GB18030 o Big5 — la misma lista está en Archivo → Reabrir con codificación. El texto "
             "se vuelve a decodificar en su sitio, sin cambiar el archivo. Shift-JIS, EUC-KR, KOI8-R, Windows-1251/1252 "
             "e ISO-8859-1 están en el mismo menú, y «Detectar automáticamente (olvidar)» vuelve a la suposición."),
            ("Busca, edita y guarda", "{{Ctrl+F}}, reemplazar, editar y {{Ctrl+S}} funcionan en la codificación "
             "antigua: la búsqueda decodifica cada ventana leída una vez y asigna cada coincidencia a sus bytes exactos, "
             "así que un carácter Big5 cuyo segundo byte es una letra ASCII nunca se busca dentro de otro carácter. Al "
             "guardar, el archivo se escribe en la codificación con la que se reabrió."),
            ("Haz una copia en UTF-8", "Archivo → Guardar con codificación → UTF-8 (o UTF-8 with BOM) siempre pasa por "
             "Guardar como y escribe un archivo nuevo en UTF-8, dejando el original intacto. El mismo menú escribe "
             "UTF-16 LE/BE o cualquier codificación antigua (GBK, Big5, Shift-JIS…) para una herramienta que la "
             "necesite. Los caracteres que el destino no puede representar se escriben como {{?}} y se cuentan en el "
             "mensaje."),
        ],
        "tips": [
            "Un archivo en GBK, GB18030 o Big5 abierto por SSH se busca en local en vez de pedirlo al servidor, así que "
            "la respuesta coincide con la del mismo archivo en disco.",
            "En una terminal, {{verilume-cli stats FILE}} informa de la codificación detectada ({{encoding: GBK}}) junto "
            "con las líneas y los saltos de línea; {{verilume-cli replace -r DIR --in-place}} lee cada archivo en su "
            "propia codificación.",
            "Los archivos zip de un Windows chino se abren con sus nombres reales: los nombres guardados en GBK sin la "
            "marca UTF-8 se detectan y la pestaña desempaquetada toma el nombre correcto.",
        ],
    },
    {
        "slug": "replace-text-in-many-files",
        "title": "Buscar y reemplazar texto en muchos archivos — Verilume",
        "description": "Reemplaza texto en muchos archivos a la vez: previsualiza qué archivos y cuántas coincidencias "
                       "toca, filtra por nombre, conserva una copia .bak y escribe cada archivo con un reemplazo atómico. "
                       "Gratis, para Windows, Linux y macOS.",
        "h1": "Buscar y reemplazar texto en muchos archivos",
        "card": "Previsualiza a qué archivos y cuántas coincidencias llega un reemplazo y reescribe solo los elegidos "
                "con seguridad.",
        "intro": [
            "Corregir un dominio viejo, un nombre mal oído o un paquete renombrado en cientos de logs, configuraciones "
            "o fuentes es pesado con un bucle de comandos sed: un patrón mal escrito sobrescribe todos los archivos, y "
            "nada lista lo que cambiará antes de hacerlo.",
            "La ventana Reemplazar en archivos de Verilume busca en una carpeta con las mismas opciones que Buscar —"
            "mayúsculas, expresión regular, conservar mayúsculas—, cuenta primero las coincidencias de cada archivo y "
            "reescribe solo los que dejas marcados. Cada archivo pasa por un archivo temporal a su lado y un solo "
            "cambio de nombre atómico, así que una ejecución que se detiene a medias deja cada archivo o exactamente "
            "como estaba o exactamente como quedó escrito.",
        ],
        "steps": [
            ("Abre Reemplazar en archivos", "Pulsa {{Ctrl+Alt+H}} o elige Buscar → Reemplazar en archivos…. Si hay "
             "una carpeta abierta en la barra lateral, su ruta se rellena sola; si no, escríbela o usa Examinar…. "
             "Escribe qué buscar y con qué reemplazarlo. Marca Distinguir mayúsculas y minúsculas o Expresión regular "
             "(tiempo lineal), y Conservar las mayúsculas para que el reemplazo tenga el mismo estilo de mayúsculas que "
             "la coincidencia; en el reemplazo, {{$1}} representa un grupo de tu patrón."),
            ("Limita los archivos", "En Nombres de archivo pon una máscara ({{*.log *.txt}}, vacío significa todos los "
             "archivos), y en Excluir pon nombres o máscaras que omitir ({{node_modules; *.min.js}}). Deja marcado "
             "Incluir subcarpetas para recorrer todo el árbol y Conservar copia .bak para dejar {{file.bak}} junto a "
             "cada archivo reescrito; una ejecución posterior salta esas copias."),
            ("Previsualiza primero", "Pulsa Vista previa. La carpeta se busca en segundo plano y la ventana lista cada "
             "archivo con coincidencias y cuántas tiene cada uno: {{12 coincidencias en 3 archivos}}. Todavía no se ha "
             "escrito nada. Desmarca un archivo para dejarlo tal cual; un archivo abierto en una pestaña con cambios sin "
             "guardar se marca y se queda fuera, porque guardarlo sobrescribiría el reemplazo."),
            ("Reemplazar en estos archivos", "Pulsa Reemplazar en estos archivos. Cada archivo marcado se lee en su "
             "propia codificación, se escribe en un temporal a su lado y se sustituye con un solo cambio de nombre, y "
             "las pestañas que muestran esos archivos se vuelven a leer. El resultado nombra los archivos escritos con "
             "sus coincidencias y los que se dejaron igual con el motivo: no es texto, es un archivo como un .gz "
             "rotado, solo lectura, o cambió otro programa durante la ejecución. Cancelar detiene una ejecución larga."),
        ],
        "tips": [
            "Una corrección guardada como lista de pares va por Buscar → Reemplazar con una lista de pares…: cada línea "
            "es {{FIND<TAB>WITH}} o {{FIND=>WITH}}, todos los pares se buscan en una sola pasada y la lista se lee de "
            "arriba abajo.",
            "Para archivos ya abiertos, Buscar → Reemplazar todo en todas las pestañas hace lo mismo en cada pestaña "
            "editable por turno, como un paso de deshacer propio por pestaña.",
            "En scripts, {{verilume-cli grep -r DIR PATTERN}} busca y {{verilume-cli replace -r DIR --in-place --bak}} "
            "reemplaza en una carpeta con las mismas reglas: máscaras, reglas de exclusión y un reemplazo atómico por "
            "archivo.",
        ],
    },
    {
        "slug": "compare-two-large-files",
        "title": "Comparar dos archivos grandes sin cargarlos en memoria — Verilume",
        "description": "Compara dos archivos de texto de varios gigabytes con un diff en streaming: recorre cada "
                       "diferencia con F7, léelas en paralelo, ignora marcas de tiempo, guarda un .diff unificado y "
                       "aplica un parche. Gratis, para Windows, Linux y macOS.",
        "h1": "Comparar dos archivos grandes sin cargarlos en memoria",
        "card": "Compara dos archivos enormes en segundos, recorre las diferencias y guarda un diff unificado estándar.",
        "intro": [
            "diff sobre dos archivos de varios gigabytes puede tardar horas, y un editor que guarda ambos en memoria "
            "lleva la máquina a swap y se congela. La mayor parte de los dos archivos es igual; la tarea es encontrar "
            "las pocas líneas que cambiaron.",
            "Comparar con… de Verilume lee ambos archivos en streaming con memoria acotada y salta los tramos idénticos "
            "a velocidad de memoria: 1 GB contra 1 GB con dos líneas cambiadas tarda unos 0,6 s y usa 2 MB de memoria. "
            "Las diferencias se listan en un panel, se marcan en la barra de desplazamiento y se muestran en paralelo.",
        ],
        "steps": [
            ("Abre los dos archivos", "Abre un archivo y luego elige Archivo → Comparación → Comparar con… y elige el "
             "otro. Comparar con pestaña ▸ en el mismo menú usa otra pestaña abierta, e Intercambiar A↔B invierte A y B. "
             "Sin ningún archivo abierto, Comparar dos textos… permite pegar dos textos o elegir un archivo en cada "
             "lado."),
            ("Recorre las diferencias", "El panel de comparación lista cada diferencia: haz clic en una para saltar "
             "allí, o pulsa {{F7}} / {{Shift+F7}} para la siguiente y la anterior. Las diferencias se marcan en la barra "
             "de desplazamiento vertical, así que ves dónde se agrupan en un archivo de 50 GB. Activa Comparar en "
             "paralelo (en el panel, o Ver → Ventana → Comparar en paralelo) para leer el otro archivo junto al "
             "documento: líneas eliminadas en rojo con −, añadidas en verde con +, la parte cambiada de una línea más "
             "brillante y los dos paneles desplazándose juntos."),
            ("Ignora el ruido", "En la fila Ignorar: del panel marca espacios en blanco, mayúsculas/minúsculas o marcas "
             "de tiempo, o escribe una expresión regular de máscara para ids y duraciones, y pulsa Volver a ejecutar. "
             "{{verilume-cli diff}} acepta los mismos interruptores como -w, -i, -t y --mask. Los cambios sin guardar se "
             "comparan tal como están; Comparar con el archivo guardado muestra lo cambiado desde el último guardado, y "
             "Comparar con la copia de seguridad (.bak) lo que cambió el último guardado."),
            ("Guarda o aplica el resultado", "Guardar como .diff… escribe un diff unificado estándar (3 líneas de "
             "contexto, en streaming, de cualquier tamaño) para una revisión o un parche. Para aplicar uno, abre el "
             "archivo y elige Archivo → Auditoría y reparación → Aplicar parche…: el parche se aplica como un solo paso "
             "de deshacer, un bloque se encuentra hasta 4.096 líneas de distancia cuando coincide en un único sitio, y "
             "los bloques que no se pudieron colocar se listan."),
        ],
        "tips": [
            "Los archivos binarios se comparan byte a byte como cmp, en paralelo en la vista hexadecimal con los bytes "
            "distintos marcados; Archivo → Comparación → Comparar archivos binarios… lo inicia, o Comparar con… cambia "
            "a él cuando un archivo parece binario. {{verilume-cli diff-bytes A B -l}} lista los desplazamientos.",
            "{{verilume-cli diff A B -q}} solo dice si los archivos difieren, --words marca las palabras que se movieron "
            "dentro de una línea cambiada, -U N fija el contexto y -o OUT escribe el diff en un archivo.",
            "Para carpetas enteras, Archivo → Comparación → Comparar carpetas… ({{Ctrl+Alt+D}}) lista los nombres en que "
            "dos carpetas no coinciden, resolviendo tamaños antes que bytes; {{Ctrl+Alt+U}} busca archivos duplicados.",
        ],
    },
]
