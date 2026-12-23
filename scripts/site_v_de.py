"""Verilume homepage texts in German (see build-site.py)."""

T = {
    "title": "Verilume — ein benutzerfreundlicher Editor für riesige Dateien und massenhafte Kleindateien, mit nachvollziehbarer Datenreparatur",
    "description": "Verilume ist ein lokal arbeitender Desktop-Editor und skriptfähiges CLI auf Basis von BigText: ein benutzerfreundlicher Editor für Dateien von 1–50 GB, alltägliche Texte und Arbeitsbereiche mit vielen kleinen Dateien, mit nachvollziehbarer Reparatur nach Datensatzschlüssel, Audit-Journal, Log-Forensik und einem schreibgeschützten MCP-Gateway für KI-Agenten.",
    "og_title": "Verilume — ein benutzerfreundlicher Editor für riesige Dateien und massenhafte Kleindateien mit nachvollziehbarer Reparatur",
    "skip": "Zum Inhalt springen",
    "nav": ["Arbeitsabläufe", "Engine", "Erste Schritte", "Fragen"],
    "h1": "Ein benutzerfreundlicher Editor für riesige Dateien und massenhafte Kleindateien, mit nachvollziehbarer Datenreparatur.",
    "sub": "Verilume baut auf der Engine für riesige Dateien von BigText für Dateien von 1–50 GB, alltägliche Texte, Markdown, JSON, CSV und Code auf und ergänzt den Workspace-/Corpus-Modus für Ordner mit vielen kleinen Dateien: ein persistentes Manifest, parallele Korpus-Suche, Statistiken und Operationen über viele Dateien. Enthalten sind Reparatur nach Datensatzschlüssel, Audit-Journale, Log-Forensik und ein begrenztes MCP-Gateway für KI-Agenten. Kostenlos und quelloffen, für Windows, Linux und macOS.",
    "lead": "Verilume ist ein vollständiger Editor und eine Werkbank für nachvollziehbare Datenreparatur lokaler Dateien: Dateien von 10–50 GB bleiben flüssig, kleine Dateien öffnen sofort, und die Workspace-/Corpus-Werkzeuge indexieren große Ordner mit kleinen Dateien, durchsuchen sie parallel, vergleichen Ordner, finden Duplikate und benennen stapelweise um. Enthalten sind nachvollziehbare Reparatur nach Datensatzschlüssel, ein nur anhängendes Audit-Journal, Schema-Drift-Prüfungen, Log-Untersuchungsfälle und ein redigiertes, schreibgeschütztes MCP-Gateway für Agenten. Ihre Dateien bleiben auf Ihrem Rechner, solange Sie nichts anderes veranlassen.",
    "cta": "Erste Schritte",
    "cta2": "Quellcode auf GitHub",
    "note": "Community Edition · MIT · Windows · Linux · macOS · Rust · Auf BigText aufgebaut, mit Dank",
    "demo_alt": "Verilume öffnet sofort eine 50-GB-Logdatei, springt ans Ende und in die Mitte, sucht mit einem "
    "regulären Ausdruck und folgt einem wachsenden Log.",
    "stats": [
        ("50 GB", "Dateien öffnen, ohne sie in den RAM zu laden"),
        ("~4 GB/s", "Literalsuche und Regex-Suche in Dateien im Cache"),
        ("~110 MB", "RAM bei geöffneter 50-GB-Datei"),
        ("100 % lokal", "keine Telemetrie; redigierter, schreibgeschützter Agentenzugriff"),
    ],
    "audience_h2": "Wofür Verilume gedacht ist",
    "audience": [
        [
            "KI-Daten- und Evaluierungsteams",
            "JSONL-Trainings- oder Evaluierungsdaten prüfen und reparieren, Schema-Drift erkennen und jede Korrektur mit einem wiederholbaren Journal belegen."
        ],
        [
            "Datendienst- und Annotationsteams",
            "Ergebnisse vor der Übergabe prüfen, Batch-Herkunft erhalten und prüfbare Markdown-Belege exportieren."
        ],
        [
            "SRE, Support und Incident Response",
            "Mehrere GB Logs lokal untersuchen, Zeiträume vergleichen, Fall-Dateien sammeln und nur redigierte Ergebnisse teilen."
        ],
        [
            "Data Engineers, Nutzer riesiger Dateien und Korpora",
            "Dateien von 10–50 GB ohne Warten öffnen, durchsuchen und bearbeiten oder Ordner mit vielen kleinen Dateien indexieren und durchsuchen; UltraEdit- oder EmEditor-Abläufe durch einen kostenlosen, quelloffenen Editor ersetzen."
        ],
        [
            "Nutzer alltäglicher Editoren und Kleindatei-Teams",
            "Kleine Dateien sind genauso angenehm: Mehrfachcursor, Regex Alles ersetzen, Syntaxhervorhebung, Markdown-Vorschau, Diff, Hex-Ansicht, Makros und Arbeitsbereich; dazu Stapelvergleich, Duplikatsuche, Umbenennen und Ersetzen über viele kleine Dateien."
        ]
    ],
    "features_h2": "Was Verilume in die Werkbank bringt",
    "features_intro": "Ein vollwertiger Desktop-Editor und eine lokale Werkbank für Dateien von 1–50 GB, Arbeitsbereiche mit vielen kleinen Dateien und nachvollziehbare Datenreparatur — kein bloß umbenannter Texteditor.",
    "features": [
        [
            "Nachvollziehbare Reparatur nach Datensatzschlüssel",
            "validate, schema, shapediff und keydiff finden fehlerhafte Datensätze, Feld-Drift und Korpus-Änderungen. repair ändert nur die Ziel-Datensätze und lässt unbeteiligte Bytes, Abstände, Escapes und Schlüsselreihenfolge unverändert."
        ],
        [
            "Prüfen, Zurücksetzen und Wiederholen mit Journal",
            "Jeder Schreibvorgang sichert frühere Werte in einem nur anhängenden Journal. Prüfen Sie, ob Korrekturen angekommen sind, setzen Sie zurück oder wiederholen Sie Änderungen, führen Sie Kampagnenrunden zusammen und erkennen Sie Drift oder fehlende Dateien mit ledger --files."
        ],
        [
            "Inspektion von Daten des KI-Zeitalters",
            "Arbeiten Sie direkt mit JSONL, CSV/TSV, Parquet, Arrow, SQLite, SQL-Dumps und Logs: Form prüfen, Felder abfragen, pivotieren, verbinden, filtern und Metadaten ansehen, ohne Dateien hochzuladen."
        ],
        [
            "Log-Forensik und Untersuchungsfälle",
            "Wachsende Logs verfolgen, nach Zeit springen, zwei Zeiträume vergleichen, Nachrichtenmuster gruppieren, Traces analysieren und Belege in einer .bigtext-case mit Markdown-Incident-Report sammeln."
        ],
        [
            "Ein begrenztes Gateway für KI-Agenten",
            "verilume-cli mcp bietet schreibgeschützte Werkzeuge über lokales stdio mit Wurzelverzeichnis-Beschränkung, Redaktion, Ergebnisgrenzen und ohne Schreibwerkzeuge, sofern eine neue Datei nicht ausdrücklich erlaubt ist."
        ],
        [
            "Ein vollwertiger Editor für riesige Dateien und massenhafte Kleindateien",
            "Kleine Dateien öffnen sofort, Dateien von 10–50 GB bleiben flüssig: Piece-Table-Bearbeitung, Suche mit 4 GB/s, Regex Alles ersetzen, Mehrfachcursor, Spaltenmodus, Sortieren, Syntaxhervorhebung, Diff, Hex-Ansicht und Makros. workspace index / search / stats ergänzen ein persistentes Manifest, begrenzte parallele Korpus-Suche und zusammenfassende Statistiken für Ordner mit vielen kleinen Dateien, zusammen mit Stapelersetzung, Ordnervergleich, Duplikatsuche und Umbenennen."
        ],
        [
            "Sicheres Speichern und Absturz-Wiederherstellung",
            "Speichern streamt in eine temporäre Datei, führt fsync aus und ersetzt das Original atomar. Optionale .bak-Sicherungen und ein Wiederherstellungsjournal schützen ungespeicherte Änderungen nach Absturz oder Stromausfall."
        ],
        [
            "Strukturierte Tabellen und SQL-Dumps",
            "CSV/TSV als Tabellen öffnen mit Bearbeitung an Ort und Stelle, Statistiken, Pivot und Join. Tabellen aus mysqldump-, pg_dump- oder SQLite-Dumps extrahieren, ohne eine Datenbank wiederherzustellen."
        ],
        [
            "Markdown-Prüfung und Berichte",
            "Markdown neben der Quelle anzeigen, hervorheben und Suchergebnisse, Log-Vergleiche, Tabellen und Untersuchungsfälle in Markdown für Prüfung und Übergabe umwandeln."
        ],
        [
            "Optionale KI, standardmäßig aus",
            "Ctrl+K verwandelt eine Anfrage in lokale Verilume-Schritte. Das Modell erhält ein kompaktes Dateiprofil und kurze Schrittergebnisse, niemals die ganze Datei. Nutzen Sie eine Cloud-API oder lokales Ollama, LM Studio oder llama.cpp."
        ],
        [
            "Vor dem Teilen redigieren",
            "Share safely und verilume-cli redact verbergen Tokens, Passwörter, Cookies, API-Schlüssel und E-Mail-Adressen, mit einer Vorschau dessen, was den Rechner tatsächlich verlässt."
        ],
        [
            "Community- und Pro-Editionen",
            "Die Community Edition in diesem Repository ist kostenlos und MIT-lizenziert. Pro ist ein privates Quality & Repair Studio für Dashboards, Kampagnen-Abgleich, CI-Prüfung und MCP-Freigaben."
        ]
    ],
    "gallery_h2": "Ein Blick in die Werkbank",
    "gallery": {
        "search": "Alles per Regex in einem 10-GB-Log finden: 166 Treffer in 4 s (2,5 GB/s).",
        "compare": "Zwei 48-MB-Logs vergleichen: Unterschiede in 0,04 s gefunden.",
        "hex": "Hex-Ansicht in der Mitte einer 10-GB-Datei bei Offset 0x140000000.",
        "json": "Helles Thema mit JSON-Hervorhebung, geteilter Ansicht und Lesezeichen.",
    },
    "how_h2": "Wie Verilume aufgebaut ist",
    "how_intro": "Vier Regeln prägen das Produkt: lokale Verarbeitung, belegbare Änderungen, Streaming-Maßstab und "
    "menschliche Kontrolle über KI.",
    "how": [
        ("Lokal zuerst, keine Telemetrie", "Dateien werden an Ort und Stelle verarbeitet. Netzwerkzugriff geschieht "
         "nur für angeforderte Update-Prüfungen, geöffnete Remote-Dateien oder einen ausdrücklich konfigurierten "
         "KI-Anbieter."),
        ("Belegbare Änderungen, keine blinden Ersetzungen", "Reparatur zielt nach Schlüssel auf Datensätze, erhält "
         "unberührte Bytes, schreibt frühere Werte ins Journal und unterstützt Prüfung, Zurücksetzen, Wiederholung "
         "und Drift-Erkennung."),
        ("Streaming-Engine darunter", "Ein dünner Zeilenindex, speichergemappte oder blockweise Lesezugriffe und "
         "atomares Speichern ermöglichen Öffnen, Suchen, Bearbeiten und Reparieren riesiger Dateien bei stabilem "
         "Speicherbedarf."),
        ("Agenten mit Grenzen", "MCP ist ein lokaler stdio-Prozess mit Wurzelbeschränkung, Redaktion und "
         "Ergebnisgrenzen. Schreibzugriffe sind verborgen, sofern nicht ausdrücklich erlaubt, und auf neue Dateien "
         "beschränkt."),
    ],
    "perf_h2": "Leistungsbasis",
    "perf_intro": "Verilume erbt die Streaming-Engine, gemessen auf der Basis von BigText 0.14.0 mit Dateien von "
    "1–50 GB im OS-Cache unter Windows 11; Verilume-spezifische Benchmarks werden vorbereitet. Methode und Berichte:",
    "perf_cols": ("Aufgabe", "Ergebnis"),
    "perf": [
        ("Eine Datei von 1–50 GB öffnen → erster Bildschirm", "22–26 ms zum Zeichnen; in etwa 0,1 s am Bildschirm"),
        ("In einer 50-GB-Datei zu einer Zeile springen", "unter 2 ms"),
        ("Zeilenindex aufbauen", "4,4–5,3 GB/s"),
        ("Klartext- und einfache Regex-Suche", "4,0–5,0 GB/s"),
        ("Alles ersetzen in einer 10-GB-Datei", "Spitzenspeicher 47–63 MB"),
        ("Speicher bei geöffneter 50-GB-Datei", "108 MB"),
    ],
    "dl_h2": "Verilume erhalten",
    "dl_intro": "Die Community Edition ist kostenlos und quelloffen unter MIT. Kein Konto, keine Telemetrie. Es gibt "
    "noch keine binäre Verilume-Version; bauen Sie unten aus dem Quellcode.",
    "dl_pending": "Unten sind geplante Release-Dateien aufgeführt. Offizielle BigText-Versionen bleiben im Projekt "
    "Erkinbek/bigtext verfügbar; Verilume-Installer und Paketmanager-Links werden mit der ersten "
    "Verilume-Veröffentlichung freigeschaltet.",
    "dl": [
        ("Windows 10 / 11", "Geplanter Installer mit Explorer-Integration und portablem ZIP. Künftige "
         "Verilume-Builds sind unsigniert; SmartScreen kann Weitere Informationen → Trotzdem ausführen verlangen.",
         [("Installer (.exe)", "verilume-setup-windows-x64.exe"), ("Portabel (.zip)", "verilume-windows-x64.zip")]),
        ("Linux x64", "Geplante AppImage- und Debian/Ubuntu-.deb-Pakete, weitere Formate und Paketkanäle folgen.",
         [("AppImage", "verilume-linux-x64.AppImage"), (".deb", "verilume-linux-x64.deb")]),
        ("macOS", "Geplante Apps für Apple Silicon und Intel. Noch nicht notarisiert; künftige Builds benötigen die "
         "übliche Bestätigung unter Datenschutz & Sicherheit.",
         [("Apple Silicon", "verilume-macos-arm64.app.zip"), ("Intel", "verilume-macos-x64.app.zip")]),
    ],
    "dl_all": "Alle Releases und Versionshinweise",
    "dl_pm": "Paketmanager (geplant)",
    "dl_pm_scoop": "Windows, mit Scoop (geplant):",
    "dl_pm_brew": "macOS und Linux, mit Homebrew (geplant):",
    "dl_pm_aur": "Arch Linux, aus dem AUR (geplant):",
    "dl_source": "Aus dem Quellcode bauen",
    "dl_source_text": "Rust von rustup.rs installieren und dann ausführen:",
    "dl_source_text2": "Aus dem Quellcode bauen:",
    "faq_h2": "Häufig gestellte Fragen",
    "faq": [
        ("Ist Verilume ein Fork von BigText?",
         "Ja, mit Dank. BigText, geschaffen von Erkin Pardayev und Mitwirkenden, liefert die Engine für riesige "
         "Dateien, die GUI-Hülle, das Befehlsframework und viel der Editor-Grundlage. Verilume ist ein unabhängiger "
         "Fork mit eigener Produktrichtung; BigText bleibt ein separates Projekt unter github.com/Erkinbek/bigtext."),
        ("Wie unterscheidet sich Verilume von BigText?",
         "Verilume behält den Editor für riesige Dateien und den Log-Betrachter als Basis und ergänzt den Workspace-/Corpus-Modus für viele kleine Dateien (persistentes Manifest, parallele Suche und Statistiken), Reparatur nach Datensatzschlüssel, ein nur anhängendes Journal mit Prüfen/Zurücksetzen/Wiederholen, Schema- und Formprüfungen, ein schreibgeschütztes MCP-Gateway, Untersuchungsfälle, Markdown-Berichte und eine Roadmap für Datenqualität im KI-Zeitalter. Es ist keine umbenannte Kopie von BigText."),
        ("Für wen ist Verilume gedacht?",
         "KI-Daten- und Evaluierungsteams, Datendienst- und Annotationsteams, SRE und Incident Responder, Data Engineers, Teams mit großen Sammlungen kleiner Dateien und alle, die einen vollwertigen, schnellen Editor für Dateien von 10–50 GB brauchen."),
        ("Wie funktioniert die nachvollziehbare Reparatur?",
         "validate, schema, shapediff und keydiff finden Probleme und erzeugen Patches. repair wendet sie auf "
         "Ziel-Datensätze an, ohne unbeteiligte Bytes neu zu schreiben. Das Journal speichert frühere Werte, sodass "
         "Sie Änderungen prüfen, zurücksetzen oder wiederholen und späteren Drift erkennen können."),
        ("Ist Verilume eine Alternative zu UltraEdit oder EmEditor?",
         "Für die Bearbeitung riesiger Dateien ja: Suche mit 4 GB/s, Regex Alles ersetzen, Mehrfachcursor, "
         "Spaltenmodus, Sortieren, Syntaxhervorhebung, Diff, Hex-Ansicht, Makros und sicheres Speichern, kostenlos "
         "und quelloffen. Es gibt keinen Plugin-Marktplatz; der Fokus liegt auf großen Dateien, Datenreparatur und "
         "lokaler Untersuchung."),
        ("Sendet Verilume meine Daten an KI-Dienste?",
         "Standardmäßig nicht. KI ist aus, bis Sie einen Anbieter wählen. Eine Anfrage wird zu lokalen "
         "Verilume-Schritten; nur ein kompaktes Dateiprofil und kurze Schrittergebnisse gehen nach der "
         "Share-safely-Redaktion an den Anbieter. Lokale Modelle behalten alles auf Ihrem Rechner. Der MCP-Server "
         "nutzt lokales stdio, ist standardmäßig schreibgeschützt und auf das gewählte Wurzelverzeichnis beschränkt."),
        ("Was ist kostenlos und was ist Pro?",
         "Die Community Edition in diesem Repository ist MIT-Quelloffen. Pro ist ein separates privates Produkt für "
         "Dashboards, Kampagnen-Abgleich, CI-Prüfung und MCP-Freigabeprozesse; es schließt Community-Code nicht und "
         "entfernt ihn nicht."),
        ("Gibt es schon Binärdateien?",
         "Noch nicht. Bauen Sie vorerst mit cargo aus dem Quellcode. Installer, Paketmanager-Kanäle und die erste "
         "Verilume-Version erscheinen im nächsten Paketierungsschritt; offizielle BigText-Binärdateien bleiben im "
         "Upstream-Projekt verfügbar."),
    ],
    "privacy": "Datenschutz und lokale Grenzen",
    "privacy_items": [
        "Keine Telemetrie und keine Konten: Verilume sammelt keine Nutzungsstatistiken oder Absturzberichte.",
        "Update-Prüfungen erfolgen nur auf Anfrage oder einmal täglich, wenn Sie automatische Prüfungen aktiviert "
        "haben; sie senden nur die Version an GitHub.",
        "Remote-Dateien und KI-Anbieter werden nur genutzt, wenn Sie sie konfigurieren oder öffnen. KI-Text für die "
        "Cloud wird redigiert, standardmäßig auf 16 KB pro Frage begrenzt und vor der ersten Nutzung angezeigt; "
        "lokale Modelle bleiben auf Ihrem Rechner und API-Schlüssel im Systemschlüsselbund.",
        "Das MCP-Gateway nutzt lokales stdio, beschränkt Pfade auf die gewählte Wurzel, redigiert Ergebnisse und "
        "zeigt standardmäßig keine Schreibwerkzeuge.",
    ],
    "made_by": "Erstellt von",
    "license": "MIT-Lizenz",
    "lang_label": "Sprache",
    "nf_title": "Seite nicht gefunden",
    "nf_text": "Diese Seite existiert nicht.",
    "nf_home": "Zur Verilume-Startseite",
    "credit": "Die Verilume Community Edition ist ein unabhängiger Fork von BigText von Erkin Pardayev; danke an "
    "die BigText-Mitwirkenden. MIT-lizenziert.",
}
