"""Website texts in German (see build-site.py; the keys are those of T["en"])."""

CODE, NAME, LOCALE = "de", "Deutsch", "de_DE"

T = {}

LABELS = {
    "guides_h2": "Anleitungen",
    "guides_intro": "Schritt für Schritt, für die Dateien, nach denen am häufigsten gefragt wird.",
    "steps": "Schritt für Schritt",
    "tips": "Gut zu wissen",
    "cta": "Verilume erhalten",
    "more": "Weitere Anleitungen",
    "home": "Verilume-Startseite",
}

GUIDES = [
    {
        "slug": "open-csv-larger-than-excel",
        "title": "CSV mit mehr als 1.048.576 Zeilen öffnen (Excel-Grenze) — Verilume",
        "description": "Excel hört bei 1.048.576 Zeilen auf. Öffnen Sie die ganze CSV-Datei, egal wie groß, kostenlos "
                       "als Tabelle in Verilume: sortieren, filtern, gruppieren, pivotieren oder in Teile für Excel aufteilen.",
        "h1": "Eine CSV-Datei mit mehr als 1.048.576 Excel-Zeilen öffnen",
        "card": "Excel hört bei 1.048.576 Zeilen auf. Öffnen Sie die ganze Datei als Tabelle, werten Sie sie aus oder "
                "teilen Sie sie für Excel auf.",
        "intro": [
            "Das Raster von Excel endet bei Zeile 1.048.576. Bei einer größeren CSV-Datei warnt Excel, dass die Daten zu "
            "groß sind, und die Zeilen jenseits der Grenze gehen beim Speichern verloren. Exporte von Logs, Bestellungen "
            "oder Datenbanktabellen sind oft größer.",
            "Verilume öffnet eine CSV-Datei jeder Größe sofort als Tabelle und lädt sie nie in den Speicher: Eine Datei mit "
            "50 Millionen Zeilen scrollt so schnell wie eine mit fünfzig. Es ist kostenlos und läuft unter Windows, Linux "
            "und macOS.",
        ],
        "steps": [
            ("Datei öffnen", "Hol dir Verilume und öffne die .csv- oder .tsv-Datei mit Datei → Öffnen "
             "oder ziehen Sie sie auf das Fenster. Sie öffnet sich als Tabelle: Das Trennzeichen (Komma, Semikolon, "
             "Tabulator oder senkrechter Strich) wird aus den ersten Zeilen erkannt, die erste Zeile wird zur fixierten "
             "Kopfzeile. {{Strg+T}} wechselt zwischen Tabelle und Text."),
            ("Sich zurechtfinden", "Scrollen Sie, drücken Sie {{Strg+G}} für eine Zeile oder {{Strg+F}} für die Suche "
             "in der ganzen Datei; „Alle suchen“ listet jeden Treffer mit seiner Zeile. Auf das Laden muss nichts warten, "
             "denn die Datei wird nie geladen."),
            ("Ohne Excel auswerten", "Rechtsklick auf eine Spaltenüberschrift: „Statistik…“ (Zeilen, leere und "
             "verschiedene Werte, Summe, Mittelwert, Minimum, Maximum und die häufigsten Werte), Filter nach dieser "
             "Spalte, „Zeilen nach dieser Spalte gruppieren…“ mit Summen einer anderen Spalte und „Pivot nach dieser "
             "Spalte…“. Sortieren funktioniert bei Dateien bis 1 GB."),
            ("Oder passend für Excel machen", "Datei → Datei aufteilen… schneidet die CSV-Datei in {{name.part001.csv}}, {{name.part002.csv}}… mit einer festen Zeilenzahl, etwa 1.000.000, immer zwischen Datensätzen (ein Feld in Anführungszeichen mit Zeilenumbrüchen bleibt ganz), und „Kopfzeile in jedem Teil wiederholen“ setzt die Spaltennamen an den Anfang jedes Teils. Für nur einige Zeilen filtern Sie sie („Zeilen nach Bedingungen filtern…“) und speichern das Ergebnis als neue, kleinere CSV-Datei."),
        ],
        "tips": [
            "Ansicht → Tabellenzeilen prüfen… listet Datensätze mit falscher Feldanzahl, einem verirrten "
            "Anführungszeichen oder Text in einer Zahlenspalte, mit ihren Zeilennummern.",
            "Dieselben Werkzeuge gibt es für Skripte in {{verilume-cli}}, zum Beispiel {{verilume-cli pivot}}.",
        ],
    },
    {
        "slug": "open-large-log-file",
        "title": "Eine 10-GB-Logdatei ohne Einfrieren öffnen — Verilume",
        "description": "Ein Log jeder Größe sofort öffnen, durchsuchen, filtern und verfolgen, ohne dass der Editor "
                       "einfriert: zu einer Uhrzeit springen, nach Level filtern, Filter wie grep, tail -F. Kostenlos, "
                       "für Windows, Linux und macOS.",
        "h1": "Eine 10-GB-Logdatei ohne Einfrieren öffnen",
        "card": "Sofort öffnen, zu einer Uhrzeit springen, nach Level filtern, das Wichtige behalten und live verfolgen.",
        "intro": [
            "Notepad++ warnt, dass das Öffnen einer Datei über 2 GB Minuten dauern kann, VS Code hält die ganze Datei "
            "im Speicher, und beide können bei einem großen Log einfrieren. Verilume liest nur, was auf dem Bildschirm ist, "
            "darum öffnet sich ein 10- oder 50-GB-Log sofort und braucht etwa 100 MB Speicher.",
        ],
        "steps": [
            ("Öffnen", "Mit Datei → Öffnen, per Ziehen auf das Fenster oder mit {{verilume app.log}} im Terminal "
             "({{verilume app.log:120}} öffnet bei Zeile 120). Logs in .gz und .zst öffnen sich direkt."),
            ("Herumspringen", "{{Strg+Ende}} geht sofort zur letzten Zeile. Gehe zu Zeile ({{Strg+G}}) funktioniert, "
             "bevor der Zeilenindex fertig ist; bis dahin tragen die Zeilennummern ein {{~}}. Gehe zu Zeit "
             "({{Strg+Umschalt+T}}) nimmt {{14:32:05}} und landet auf der ersten Zeile mit dieser Zeit."),
            ("Die Fehler finden", "Die Level-Leiste über einem Log filtert die Zeilen ERROR, WARN, INFO und DEBUG, und "
             "{{F8}} springt zum nächsten Fehler. {{Strg+F}} durchsucht die ganze Datei, auf Wunsch mit regulären "
             "Ausdrücken, und „Alle suchen“ listet die Treffer."),
            ("Nur das Wichtige behalten", "Die Filteransicht zeigt nur die passenden Zeilen oder nur die nicht "
             "passenden, wie grep über die ganze Datei, und speichert sie in eine neue Datei."),
            ("Live verfolgen", "Der Verfolgen-Modus ({{verilume -f app.log}} oder „Dateiänderungen verfolgen (tail)“ in "
             "der Befehlspalette) fügt neue Zeilen wie {{tail -F}} hinzu und übersteht die Log-Rotation. Ein Log auf "
             "einem Server öffnet sich über SSH mit Ihren Schlüsseln: {{verilume -f user@server:/var/log/syslog}}."),
        ],
        "tips": [
            "Mehrere Logs lassen sich nach Zeit zu einer Ansicht zusammenführen oder zwei Logs gemeinsam nach Zeit scrollen.",
            "Suche, Filter und Speichern laufen im Hintergrund mit Fortschrittsanzeige und Abbrechen, das Fenster "
            "reagiert weiter.",
            "Mit {} in der Suchleiste nimmt der Filter statt Text eine Feldabfrage: {{.status >= 500 and .method = POST}} in einem nginx-Log, {{.level == \"error\" and .duration > 500}} in JSON Lines.",
            "Bevor Sie Logzeilen in ein Issue einfügen, verbirgt Datei → Sicher teilen… die Token, Passwörter und E-Mail-Adressen darin.",
        ],
    },
    {
        "slug": "extract-table-from-mysqldump",
        "title": "Eine Tabelle aus einer mysqldump-Datei herauslösen — Verilume",
        "description": "Die Tabellen eines SQL-Dumps mit mehreren Gigabyte auflisten und die gesuchte als Datei "
                       "speichern, die sich für sich wiederherstellen lässt, ohne den Dump in den Speicher zu "
                       "laden. Kostenlos, für Windows, Linux und macOS.",
        "h1": "Eine Tabelle aus einer mysqldump-Datei herauslösen",
        "card": "Die Tabellen eines riesigen SQL-Dumps auflisten und die gesuchte als Datei speichern, die sich "
                "für sich wiederherstellen lässt.",
        "intro": [
            "Ein vollständiger mysqldump einer Datenbank kann Dutzende Gigabyte groß sein, und oft brauchen Sie "
            "nur eine Tabelle daraus: um sie wiederherzustellen, ihre Daten zu prüfen oder sie weiterzugeben. "
            "Verilume öffnet den Dump sofort, ohne ihn in den Speicher zu laden, listet seine Tabellen in einem "
            "Durchgang auf und schreibt die gesuchte in eine eigene Datei, mit allem, was sie zur "
            "Wiederherstellung braucht.",
        ],
        "steps": [
            ("Den Dump öffnen", "Öffnen Sie die .sql-Datei mit Datei → Öffnen oder ziehen Sie sie auf das Fenster. "
             "Ein .sql.gz-Dump öffnet sich ebenfalls direkt."),
            ("Die Tabellen auflisten", "„Datei → Tabellen des SQL-Dumps…“ liest den Dump einmal, etwa ein Gigabyte "
             "pro Sekunde, und listet seine Tabellen mit ihren Zeilen und Größen auf, in der Reihenfolge des Dumps "
             "oder die größten zuerst. Um eine Tabelle unter Hunderten zu finden, tippen Sie einen Teil des Namens "
             "in den Filter."),
            ("Die Tabelle prüfen", "Ein Klick auf eine Tabelle springt zu ihrer CREATE-TABLE-Anweisung und zeigt "
             "ihre Spalten."),
            ("In eine Datei speichern", "Klicken Sie mit der rechten Maustaste auf die Tabelle und wählen Sie "
             "„Diese Tabelle speichern unter…“. Die Datei erhält die DROP- und CREATE-Anweisungen der Tabelle, "
             "ihre Zeilen, Schlüssel, Indizes und Trigger sowie die Einstellungen vom Anfang und Ende des Dumps, "
             "darum lässt sie sich für sich wiederherstellen: {{mysql shop < orders.sql}}."),
        ],
        "tips": [
            "Mehrere Tabellen: Markieren Sie sie in der Liste und drücken Sie „Die markierten Tabellen als eine "
            "Datei speichern…“. „Diese Tabelle in einem neuen Tab öffnen“ zeigt eine Tabelle, ohne sie zu "
            "speichern.",
            "„In eine Datei je Tabelle aufteilen…“ schreibt eine Datei je Tabelle, eine für das, was vor den "
            "Tabellen steht, und eine für Views, Routinen und Fremdschlüssel danach. In der Reihenfolge ihrer "
            "Namen stellen sie den ganzen Dump wieder her: {{for f in shop.*.sql; do mysql shop < \"$f\"; done}}.",
            "pg_dump-Dateien im Textformat und {{.dump}}-Dateien von SQLite funktionieren genauso. In Skripten: "
            "{{verilume-cli sqldump shop.sql extract orders -o orders.sql}}.",
            "Um die Daten einer Tabelle zu sehen, klicken Sie sie mit der rechten Maustaste an und wählen „Ihre Zeilen zeigen“. „Ihre Zeilen als CSV speichern…“ (oder als JSON Lines…) schreibt nur die Zeilen mit den Spaltennamen, für eine Tabellenkalkulation oder ein Skript: {{verilume-cli sqldump shop.sql rows orders -o orders.csv}}.",
        ],
    },
]
