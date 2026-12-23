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
]
