"""Verilume homepage texts in Spanish (see build-site.py)."""

T = {
    "title": "Verilume — un editor fácil de usar para archivos gigantes y colecciones masivas de archivos pequeños, con reparación auditable de datos",
    "description": "Verilume es un editor de escritorio local primero y CLI con scripts construido sobre BigText: un editor fácil de usar para archivos de 1–50 GB, texto cotidiano y espacios de trabajo con muchos archivos pequeños, con reparación auditable por clave de registro, libro de auditoría, forense de registros y una pasarela MCP de solo lectura para agentes de IA.",
    "og_title": "Verilume — un editor fácil de usar para archivos gigantes y colecciones masivas de archivos pequeños con reparación auditable",
    "skip": "Ir al contenido",
    "nav": ["Flujos de trabajo", "Motor", "Empezar", "Preguntas"],
    "h1": "Un editor fácil de usar para archivos gigantes y colecciones masivas de archivos pequeños, con reparación auditable de datos.",
    "sub": "Verilume parte del motor de archivos gigantes de BigText para archivos de 1–50 GB, texto, Markdown, JSON, CSV y código del día a día, y añade el modo Workspace / Corpus para carpetas con muchos archivos pequeños: un manifiesto persistente, búsqueda paralela de corpus, estadísticas y operaciones con varios archivos. Incluye reparación por clave de registro, libros de auditoría, forense de registros y una pasarela MCP acotada para agentes de IA. Gratis y de código abierto, para Windows, Linux y macOS.",
    "lead": "Verilume es un editor completo y un banco de trabajo de reparación auditable para archivos locales: los archivos de 10–50 GB siguen respondiendo, los pequeños abren al instante y las herramientas Workspace / Corpus indexan carpetas grandes de archivos pequeños, buscan en paralelo, comparan carpetas, encuentran duplicados y renombran por lotes. Integra reparación auditable por clave de registro, un libro de auditoría solo de adición, comprobaciones de deriva de esquema, casos de investigación de registros y una pasarela MCP de solo lectura redactada para agentes. Tus archivos permanecen en tu equipo salvo que indiques lo contrario.",
    "cta": "Empezar",
    "cta2": "Código fuente en GitHub",
    "note": "Community Edition · MIT · Windows · Linux · macOS · Rust · Creado sobre BigText con agradecimiento",
    "demo_alt": "Verilume abre al instante un archivo de registro de 50 GB, salta al final y al medio, lo busca con "
    "una expresión regular y sigue un registro que crece.",
    "stats": [
        ("50 GB", "archivos abiertos sin cargarlos en memoria"),
        ("~4 GB/s", "búsqueda literal y con expresiones regulares en archivos en caché"),
        ("~110 MB", "memoria con un archivo de 50 GB abierto"),
        ("100 % local", "sin telemetría; acceso de agente redactado y de solo lectura"),
    ],
    "audience_h2": "Para quién es Verilume",
    "audience": [
        [
            "Equipos de datos y evaluación de IA",
            "Valida y repara conjuntos JSONL de entrenamiento o evaluación, detecta deriva de esquema y demuestra cada corrección con un libro reproducible."
        ],
        [
            "Equipos de servicios de datos y anotación",
            "Audita entregables antes de la entrega, conserva la procedencia por lotes y exporta evidencias Markdown revisables."
        ],
        [
            "SRE, soporte y respuesta a incidentes",
            "Investiga registros de varios GB en local, compara intervalos de tiempo, reúne archivos de caso y comparte solo hallazgos redactados."
        ],
        [
            "Ingenieros de datos, usuarios de archivos gigantes y corpus",
            "Abre, busca y edita archivos de 10–50 GB sin esperar, o indexa y busca carpetas con muchos archivos pequeños; sustituye flujos de UltraEdit o EmEditor con un editor gratuito y de código abierto."
        ],
        [
            "Usuarios de un editor diario y equipos con archivos pequeños",
            "Los archivos pequeños también resultan cómodos: multicursor, Reemplazar todo con regex, resaltado de sintaxis, vista previa de Markdown, diff, vista hexadecimal, macros y espacio de trabajo; además, comparación, búsqueda de duplicados, renombrado y reemplazo por lotes en muchos archivos pequeños."
        ]
    ],
    "features_h2": "Qué aporta Verilume al banco de trabajo",
    "features_intro": "Un editor de escritorio completo y un banco de trabajo local para archivos de 1–50 GB, espacios de trabajo con muchos archivos pequeños y reparación auditable de datos — no solo un editor de texto con otro nombre.",
    "features": [
        [
            "Reparación auditable por clave de registro",
            "validate, schema, shapediff y keydiff encuentran registros defectuosos, deriva de campos y cambios del corpus. repair solo modifica los registros objetivo y deja intactos los bytes no relacionados, espacios, escapes y orden de claves."
        ],
        [
            "Verificar, revertir y reproducir con libro",
            "Cada escritura guarda los valores anteriores en un libro solo de adición. Comprueba que las correcciones se aplicaron, revierte o reproduce, combina rondas de campaña y detecta deriva o archivos ausentes con ledger --files."
        ],
        [
            "Inspección de datos de la era de la IA",
            "Trabaja directamente con JSONL, CSV/TSV, Parquet, Arrow, SQLite, volcados SQL y registros: valida la forma, consulta campos, pivota, une, filtra e inspecciona metadatos sin subir archivos."
        ],
        [
            "Forense de registros y casos de investigación",
            "Sigue registros en crecimiento, salta por tiempo, compara dos intervalos, agrupa patrones de mensajes, analiza trazas y reúne evidencias en un .bigtext-case con un informe de incidente en Markdown."
        ],
        [
            "Una pasarela acotada para agentes de IA",
            "verilume-cli mcp ofrece herramientas de solo lectura por stdio local con confinamiento al directorio raíz, redacción, límites de resultados y sin herramientas de escritura salvo que se permita explícitamente un archivo nuevo."
        ],
        [
            "Un editor completo para archivos gigantes y colecciones masivas de archivos pequeños",
            "Los archivos pequeños abren al instante y los de 10–50 GB siguen respondiendo: edición con piece table, búsqueda a 4 GB/s, Reemplazar todo con regex, multicursor, modo columna, ordenación, resaltado de sintaxis, diff, vista hexadecimal y macros. workspace index / search / stats añaden un manifiesto persistente, búsqueda paralela acotada de corpus y estadísticas de resumen para carpetas con muchos archivos pequeños, junto a reemplazo por lotes, comparación de carpetas, búsqueda de duplicados y renombrado."
        ],
        [
            "Guardado seguro y recuperación tras fallos",
            "Los guardados se escriben en streaming a un archivo temporal, hacen fsync y reemplazan atómicamente el original. Copias .bak opcionales y un diario de recuperación protegen ediciones no guardadas tras un fallo o corte eléctrico."
        ],
        [
            "Tablas estructuradas y volcados SQL",
            "Abre CSV/TSV como tablas con edición in situ, estadísticas, pivot y join. Extrae tablas de volcados mysqldump, pg_dump o SQLite sin restaurar una base de datos."
        ],
        [
            "Revisión de Markdown e informes",
            "Previsualiza Markdown junto al origen, resáltalo y convierte resultados de búsqueda, comparaciones de registros, tablas y casos de investigación en Markdown para revisión y entrega."
        ],
        [
            "IA opcional, apagada por defecto",
            "Ctrl+K convierte una petición en pasos locales de Verilume. El modelo recibe un perfil compacto del archivo y resultados breves de los pasos, nunca el archivo completo. Usa una API en la nube u Ollama, LM Studio o llama.cpp locales."
        ],
        [
            "Redacta antes de compartir",
            "Share safely y verilume-cli redact ocultan tokens, contraseñas, cookies, claves de API y direcciones de correo, con una vista previa exacta de lo que sale del equipo."
        ],
        [
            "Ediciones Community y Pro",
            "La Community Edition de este repositorio es gratuita y tiene licencia MIT. Pro es un Quality & Repair Studio privado para paneles, reconciliación de campañas, verificación en CI y aprobaciones MCP."
        ]
    ],
    "gallery_h2": "Un vistazo al banco de trabajo",
    "gallery": {
        "search": "Buscar todo con regex en un registro de 10 GB: 166 coincidencias en 4 s (2,5 GB/s).",
        "compare": "Comparar dos registros de 48 MB: diferencias encontradas en 0,04 s.",
        "hex": "Vista hexadecimal en el centro de un archivo de 10 GB, en el desplazamiento 0x140000000.",
        "json": "Tema claro con resaltado JSON, vista dividida y marcadores.",
    },
    "how_h2": "Cómo está construido Verilume",
    "how_intro": "Cuatro reglas dan forma al producto: procesamiento local, ediciones demostrables, escala en "
    "streaming y control humano sobre la IA.",
    "how": [
        ("Local primero, sin telemetría", "Los archivos se procesan in situ. Solo hay acceso a la red para "
         "comprobaciones de actualización que solicites, archivos remotos que abras o un proveedor de IA que "
         "configures explícitamente."),
        ("Cambios demostrables, no reemplazos ciegos", "La reparación apunta a registros por clave, conserva los "
         "bytes intactos, anota los valores anteriores en un libro y admite verificación, reversión, reproducción y "
         "comprobaciones de deriva."),
        ("Motor en streaming por debajo", "Un índice de líneas disperso, lecturas mapeadas en memoria o por bloques "
         "y guardados atómicos permiten abrir, buscar, editar y reparar archivos gigantes con memoria estable."),
        ("Agentes con límites", "MCP es un proceso stdio local con confinamiento a la raíz, redacción y límites de "
         "resultados. Las escrituras se ocultan salvo permiso explícito y se limitan a archivos nuevos."),
    ],
    "perf_h2": "Base de rendimiento",
    "perf_intro": "Verilume hereda el motor en streaming medido sobre la base de BigText 0.14.0 con archivos de "
    "1–50 GB en la caché del sistema en Windows 11; los benchmarks específicos de Verilume están en preparación. "
    "Método e informes originales:",
    "perf_cols": ("Tarea", "Resultado"),
    "perf": [
        ("Abrir un archivo de 1–50 GB → primera pantalla", "22–26 ms para dibujar; en pantalla en unos 0,1 s"),
        ("Saltar a una línea en un archivo de 50 GB", "menos de 2 ms"),
        ("Construir el índice de líneas", "4,4–5,3 GB/s"),
        ("Búsqueda de texto plano y regex simple", "4,0–5,0 GB/s"),
        ("Reemplazar todo en un archivo de 10 GB", "memoria máxima de 47–63 MB"),
        ("Memoria con un archivo de 50 GB abierto", "108 MB"),
    ],
    "dl_h2": "Obtener Verilume",
    "dl_intro": "La Community Edition es gratuita y de código abierto bajo MIT. Sin cuenta, sin telemetría. Aún no "
    "hay una versión binaria de Verilume; compílalo desde el código fuente abajo.",
    "dl_pending": "Abajo se listan los archivos de versión previstos. Las versiones oficiales de BigText siguen "
    "disponibles en el proyecto Erkinbek/bigtext; los instaladores de Verilume y los enlaces de gestores de paquetes "
    "se habilitarán con la primera versión de Verilume.",
    "dl": [
        ("Windows 10 / 11", "Instalador previsto con integración en Explorer y un ZIP portátil. Las futuras "
         "compilaciones de Verilume no estarán firmadas; SmartScreen puede pedir Más información → Ejecutar de todas "
         "formas.",
         [("Instalador (.exe)", "verilume-setup-windows-x64.exe"), ("Portátil (.zip)", "verilume-windows-x64.zip")]),
        ("Linux x64", "Se prevén AppImage y paquetes Debian/Ubuntu .deb, con más formatos y canales de paquetes "
         "más adelante.",
         [("AppImage", "verilume-linux-x64.AppImage"), (".deb", "verilume-linux-x64.deb")]),
        ("macOS", "Se prevén aplicaciones para Apple Silicon e Intel. Aún sin notarizar; las futuras compilaciones "
         "necesitan la confirmación habitual en Privacidad y seguridad.",
         [("Apple Silicon", "verilume-macos-arm64.app.zip"), ("Intel", "verilume-macos-x64.app.zip")]),
    ],
    "dl_all": "Todas las versiones y notas de publicación",
    "dl_pm": "Gestores de paquetes (previstos)",
    "dl_pm_scoop": "Windows, con Scoop (previsto):",
    "dl_pm_brew": "macOS y Linux, con Homebrew (previsto):",
    "dl_pm_aur": "Arch Linux, desde AUR (previsto):",
    "dl_source": "Compilar desde el código fuente",
    "dl_source_text": "Instala Rust desde rustup.rs y ejecuta:",
    "dl_source_text2": "Compilar desde el código fuente:",
    "faq_h2": "Preguntas frecuentes",
    "faq": [
        ("¿Verilume es un fork de BigText?",
         "Sí, con agradecimiento. BigText, creado por Erkin Pardayev y colaboradores, aporta el motor de archivos "
         "gigantes, la interfaz, el marco de comandos y gran parte de la base del editor. Verilume es un fork "
         "independiente con su propia dirección de producto; BigText sigue siendo un proyecto separado en "
         "github.com/Erkinbek/bigtext."),
        ("¿En qué se diferencia Verilume de BigText?",
         "Verilume conserva el editor de archivos gigantes y el visor de registros como base y añade el modo "
         "Workspace / Corpus para muchos archivos pequeños (manifiesto persistente, búsqueda paralela y "
         "estadísticas), reparación por clave de registro, un libro solo de adición con verificar/revertir/reproducir, "
         "comprobaciones de esquema y forma, una pasarela MCP de solo lectura, casos de investigación, informes "
         "Markdown y una hoja de ruta centrada en la calidad de datos de la era de la IA. No es una copia "
         "renombrada de BigText."),
        ("¿Para quién es Verilume?",
         "Equipos de datos y evaluación de IA, equipos de servicios de datos y anotación, SRE y respuesta a "
         "incidentes, ingenieros de datos, equipos que gestionan grandes colecciones de archivos pequeños y "
         "cualquiera que necesite un editor completo y rápido para archivos de 10–50 GB."),
        ("¿Cómo funciona la reparación auditable?",
         "validate, schema, shapediff y keydiff encuentran problemas y producen parches. repair los aplica a los "
         "registros objetivo sin reescribir bytes no relacionados. El libro guarda los valores anteriores para que "
         "puedas verificar, revertir o reproducir cambios y detectar deriva posterior."),
        ("¿Es Verilume una alternativa a UltraEdit o EmEditor?",
         "Para editar archivos gigantes, sí: búsqueda a 4 GB/s, Reemplazar todo con regex, multicursor, modo "
         "columna, ordenación, resaltado de sintaxis, diff, vista hexadecimal, macros y guardado seguro, gratis y de "
         "código abierto. No hay mercado de complementos; el foco está en archivos grandes, reparación de datos e "
         "investigación local."),
        ("¿Verilume envía mis datos a servicios de IA?",
         "No por defecto. La IA está apagada hasta que elijas un proveedor. Una petición se convierte en pasos "
         "locales de Verilume; al proveedor solo van un perfil compacto del archivo y resultados breves de los pasos, "
         "tras la redacción de Share safely. Los modelos locales mantienen todo en tu equipo. El servidor MCP usa "
         "stdio local, es de solo lectura por defecto y está confinado al directorio raíz elegido."),
        ("¿Qué es gratis y qué es Pro?",
         "La Community Edition de este repositorio es de código abierto MIT. Pro es un producto privado separado "
         "para paneles, reconciliación de campañas, verificación en CI y flujos de aprobación MCP; no cierra ni "
         "elimina código de Community."),
        ("¿Hay binarios disponibles ya?",
         "Todavía no. Compila desde el código fuente con cargo por ahora. Los instaladores, canales de gestores de "
         "paquetes y la primera versión de Verilume se publicarán en el siguiente paso de empaquetado; los binarios "
         "oficiales de BigText siguen disponibles en el proyecto original."),
    ],
    "privacy": "Privacidad y límites locales",
    "privacy_items": [
        "Sin telemetría ni cuentas: Verilume no recopila estadísticas de uso ni informes de fallos.",
        "Las comprobaciones de actualización solo ocurren cuando las pides, o una vez al día si activaste las "
        "automáticas; solo envían la versión a GitHub.",
        "Los archivos remotos y proveedores de IA solo se usan cuando los configuras o abres. El texto de IA enviado "
        "a la nube se redacta, se limita a 16 KB por pregunta por defecto y se previsualiza antes del primer uso; los "
        "modelos locales permanecen en tu equipo y las claves de API en el llavero del sistema.",
        "La pasarela MCP usa stdio local, confina las rutas a la raíz elegida, redacta resultados y no expone "
        "herramientas de escritura por defecto.",
    ],
    "made_by": "Creado por",
    "license": "Licencia MIT",
    "lang_label": "Idioma",
    "nf_title": "Página no encontrada",
    "nf_text": "Esta página no existe.",
    "nf_home": "Ir a la página principal de Verilume",
    "credit": "Verilume Community Edition es un fork independiente de BigText de Erkin Pardayev; gracias a los "
    "colaboradores de BigText. Licencia MIT.",
}
