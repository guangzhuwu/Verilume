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
    {
        "slug": "fix-garbled-gbk-big5-text",
        "title": "Verstümmelten Text in GBK, Big5 oder GB18030 einer Datei reparieren — Verilume",
        "description": "Eine in GBK, GB18030 oder Big5 gespeicherte Datei öffnet sich als verstümmelter Text (Mojibake). Öffnen Sie "
                       "sie mit der richtigen Kodierung neu, suchen und bearbeiten Sie darin und speichern Sie eine Kopie in "
                       "UTF-8. Kostenlos, für Windows, Linux und macOS.",
        "h1": "Verstümmelten Text in GBK, Big5 oder GB18030 einer Datei reparieren",
        "card": "Chinesischer Text unlesbar? Öffnen Sie die Datei mit ihrer echten Kodierung neu, suchen und bearbeiten Sie "
                "darin und speichern Sie eine Kopie in UTF-8.",
        "intro": [
            "Eine in GBK (das auch GB2312 abdeckt), GB18030 oder Big5 gespeicherte Datei — ein Download von einer "
            "chinesischen Website, ein Log von einem Windows-Server, eine CSV aus einem alten Werkzeug — öffnet sich in "
            "einem Editor, der UTF-8 errät, als verstümmelter Text (Mojibake). Die Bytes sind in Ordnung; es ist nur die "
            "Kodierung falsch, mit der die Datei gelesen wird.",
            "Verilume erkennt GBK, GB18030 und Big5 beim Öffnen und lässt Sie die Kodierung von Hand wählen. Es "
            "dekodiert nur, was auf dem Bildschirm steht, deshalb öffnet und durchsucht sich ein Multi-Gigabyte-Log in "
            "GBK so schnell wie eines in UTF-8, und die saubere UTF-8-Kopie wird gespeichert, ohne die Datei in den "
            "Speicher zu laden.",
        ],
        "steps": [
            ("Die Datei öffnen", "Öffnen Sie die .log-, .csv-, .txt- oder .sql-Datei mit Datei → Öffnen oder ziehen Sie "
             "sie auf das Fenster. Sehen Sie den Namen der Kodierung in der unteren Statusleiste an: Sieht der Text "
             "zerbrochen aus und die Leiste sagt UTF-8 oder ISO-8859-1, ist diese Annahme das Problem. Ein Zähler neben "
             "dem Namen warnt, dass einige Bytesequenzen nicht dekodieren."),
            ("Die echte Kodierung wählen", "Klicken Sie in der Statusleiste auf den Namen der Kodierung und wählen Sie "
             "GBK (liest auch GB2312), GB18030 oder Big5 — dieselbe Liste steht unter Datei → Mit Kodierung neu öffnen. "
             "Der Text wird an Ort und Stelle neu dekodiert, ohne die Datei zu ändern. Shift-JIS, EUC-KR, KOI8-R, "
             "Windows-1251/1252 und ISO-8859-1 stehen im selben Menü, und „Automatisch erkennen (vergessen)“ geht zur "
             "Annahme zurück."),
            ("Suchen, bearbeiten und speichern", "{{Strg+F}}, Ersetzen, Bearbeiten und {{Strg+S}} funktionieren in der "
             "alten Kodierung: Die Suche dekodiert jedes gelesene Fenster einmal und ordnet jeden Treffer seinen genauen "
             "Bytes zu, sodass ein Big5-Zeichen, dessen zweites Byte ein ASCII-Buchstabe ist, nie innerhalb eines "
             "anderen Zeichens gesucht wird. Beim Speichern wird die Datei in der Kodierung geschrieben, mit der sie neu "
             "geöffnet wurde."),
            ("Eine Kopie in UTF-8 anlegen", "Datei → Mit Kodierung speichern → UTF-8 (oder UTF-8 mit BOM) geht immer "
             "über Speichern unter und schreibt eine neue Datei in UTF-8, während das Original unberührt bleibt. "
             "Dasselbe Menü schreibt UTF-16 LE/BE oder eine beliebige alte Kodierung (GBK, Big5, Shift-JIS…) für ein "
             "Werkzeug, das sie braucht. Zeichen, die das Ziel nicht darstellen kann, werden als {{?}} geschrieben und "
             "in der Meldung gezählt."),
        ],
        "tips": [
            "Eine per SSH geöffnete Datei in GBK, GB18030 oder Big5 wird lokal durchsucht, statt sie beim Server "
            "anzufragen, sodass die Antwort dieselbe ist wie für die Datei auf der Festplatte.",
            "Im Terminal meldet {{verilume-cli stats FILE}} die erkannte Kodierung ({{encoding: GBK}}) zusammen mit "
            "Zeilen und Zeilenumbrüchen; {{verilume-cli replace -r DIR --in-place}} liest jede Datei in ihrer eigenen "
            "Kodierung.",
            "Zip-Dateien von einem chinesischen Windows öffnen sich mit ihren echten Namen: In GBK ohne UTF-8-Kennzeichnung "
            "gespeicherte Namen werden erkannt, und der entpackte Reiter bekommt den richtigen Namen.",
        ],
    },
    {
        "slug": "replace-text-in-many-files",
        "title": "Text in vielen Dateien suchen und ersetzen — Verilume",
        "description": "Ersetzen Sie Text in vielen Dateien auf einmal: sehen Sie vorher, welche Dateien und wie viele "
                       "Treffer berührt werden, filtern Sie nach Namen, behalten Sie eine .bak-Kopie und schreiben Sie jede "
                       "Datei mit einem atomaren Umbenennen. Kostenlos, für Windows, Linux und macOS.",
        "h1": "Text in vielen Dateien suchen und ersetzen",
        "card": "Sehen Sie vorher, welche Dateien und wie viele Treffer ein Ersetzen erreicht, und schreiben Sie nur die "
                "gewählten sicher neu.",
        "intro": [
            "Eine alte Domain, einen falsch gehörten Namen oder ein umbenanntes Paket in Hunderten Logs, Konfigurationen "
            "oder Quellen zu korrigieren ist mit einer sed-Schleife mühsam: Ein falsch geschriebenes Muster überschreibt "
            "alle Dateien, und nichts listet vorher, was sich ändern wird.",
            "Das Fenster In Dateien ersetzen von Verilume sucht in einem Ordner mit denselben Optionen wie Suchen — "
            "Groß-/Kleinschreibung, regulärer Ausdruck, Großschreibung beibehalten —, zählt zuerst die Treffer jeder "
            "Datei und schreibt nur die neu, die Sie markiert lassen. Jede Datei läuft über eine temporäre Datei "
            "daneben und ein einziges atomares Umbenennen, sodass ein mittendrin gestoppter Lauf jede Datei entweder "
            "genau wie vorher oder genau wie geschrieben hinterlässt.",
        ],
        "steps": [
            ("In Dateien ersetzen öffnen", "Drücken Sie {{Strg+Alt+H}} oder wählen Sie Suchen → In Dateien ersetzen…. Ist "
             "in der Seitenleiste ein Ordner geöffnet, wird sein Pfad von selbst eingetragen; sonst tippen Sie ihn ein "
             "oder nutzen Durchsuchen…. Geben Sie ein, was gesucht und wodurch es ersetzt wird. Markieren Sie "
             "Groß-/Kleinschreibung beachten oder Regulärer Ausdruck (lineare Zeit), und Großschreibung beibehalten, "
             "damit der Ersatz die Schreibweise des Treffers übernimmt; im Ersatz steht {{$1}} für eine Gruppe Ihres "
             "Musters."),
            ("Die Dateien eingrenzen", "In Dateinamen steht eine Maske ({{*.log *.txt}}, leer bedeutet alle Dateien), in "
             "Außer Namen oder Masken zum Auslassen ({{node_modules; *.min.js}}). Lassen Sie Unterordner einbeziehen "
             "markiert, um den ganzen Baum zu durchlaufen, und .bak-Kopie behalten, um {{file.bak}} neben jeder neu "
             "geschriebenen Datei zu lassen; ein späterer Lauf überspringt diese Kopien."),
            ("Zuerst die Vorschau", "Drücken Sie Vorschau. Der Ordner wird im Hintergrund durchsucht und das Fenster "
             "listet jede Datei mit Treffern und deren Anzahl: {{12 Treffer in 3 Dateien}}. Geschrieben wurde noch "
             "nichts. Nehmen Sie eine Datei aus der Liste, um sie unverändert zu lassen; eine hier mit ungespeicherten "
             "Änderungen offene Datei wird markiert und bleibt außen vor, weil ihr Speichern das Ersetzen überschreiben "
             "würde."),
            ("In diesen Dateien ersetzen", "Drücken Sie In diesen Dateien ersetzen. Jede markierte Datei wird in ihrer "
             "eigenen Kodierung gelesen, in eine temporäre Datei daneben geschrieben und mit einem einzigen Umbenennen "
             "ersetzt, und Reiter, die diese Dateien zeigen, werden neu geladen. Das Ergebnis nennt die geschriebenen "
             "Dateien mit ihren Treffern und die unangetasteten mit dem Grund: kein Text, eine Datei wie ein rotiertes "
             ".gz, schreibgeschützt, oder ein anderes Programm hat sie während des Laufs geändert. Abbrechen stoppt "
             "einen langen Lauf."),
        ],
        "tips": [
            "Eine Korrektur als Paarliste läuft über Suchen → Ersetzen mit einer Paarliste…: Jede Zeile ist "
            "{{FIND<TAB>WITH}} oder {{FIND=>WITH}}, alle Paare werden in einer einzigen Passage gesucht, und die Liste "
            "wird von oben nach unten gelesen.",
            "Für schon geöffnete Dateien macht Suchen → Alle in allen Reitern ersetzen dasselbe nacheinander in jedem "
            "bearbeitbaren Reiter, als eigener Rückgängig-Schritt je Reiter.",
            "In Skripten sucht {{verilume-cli grep -r DIR PATTERN}} und {{verilume-cli replace -r DIR --in-place --bak}} "
            "ersetzt in einem Ordner nach denselben Regeln: Masken, Ausschlussregeln und ein atomares Umbenennen je "
            "Datei.",
        ],
    },
    {
        "slug": "compare-two-large-files",
        "title": "Zwei große Dateien vergleichen, ohne sie in den Speicher zu laden — Verilume",
        "description": "Vergleichen Sie zwei Textdateien von mehreren Gigabyte mit einem Streaming-Diff: springen Sie mit "
                       "F7 durch jeden Unterschied, lesen Sie sie nebeneinander, ignorieren Sie Zeitstempel, speichern Sie "
                       "ein Unified-Diff und wenden Sie einen Patch an. Kostenlos, für Windows, Linux und macOS.",
        "h1": "Zwei große Dateien vergleichen, ohne sie in den Speicher zu laden",
        "card": "Vergleichen Sie zwei riesige Dateien in Sekunden, springen Sie durch die Unterschiede und speichern Sie "
                "ein Standard-Unified-Diff.",
        "intro": [
            "Ein diff über zwei Dateien von mehreren Gigabyte kann Stunden dauern, und ein Editor, der beide in den "
            "Speicher lädt, bringt die Maschine zum Swappen und friert ein. Der größte Teil beider Dateien ist gleich; "
            "die Aufgabe ist, die wenigen geänderten Zeilen zu finden.",
            "Vergleichen mit… in Verilume liest beide Dateien mit begrenztem Speicher im Stream und überspringt gleiche "
            "Strecken mit Speichergeschwindigkeit: 1 GB gegen 1 GB mit zwei geänderten Zeilen braucht etwa 0,6 s und "
            "2 MB Speicher. Die Unterschiede stehen in einem Bereich, sind an der Bildlaufleiste markiert und werden "
            "nebeneinander gezeigt.",
        ],
        "steps": [
            ("Beide Dateien öffnen", "Öffnen Sie eine Datei und wählen Sie dann Datei → Vergleich → Vergleichen mit… und "
             "die andere. Mit Tab vergleichen ▸ im selben Menü nimmt einen anderen offenen Reiter, und A↔B tauschen "
             "vertauscht A und B. Ohne geöffnete Datei erlaubt Zwei Texte vergleichen…, zwei Texte einzufügen oder je "
             "Seite eine Datei zu wählen."),
            ("Durch die Unterschiede springen", "Der Vergleichsbereich listet jeden Unterschied: Klicken Sie einen an, um "
             "dorthin zu springen, oder drücken Sie {{F7}} / {{Umschalt+F7}} für den nächsten und vorherigen. Die "
             "Unterschiede sind an der senkrechten Bildlaufleiste markiert, sodass Sie sehen, wo sie sich in einer "
             "50-GB-Datei häufen. Schalten Sie Nebeneinander vergleichen ein (im Bereich oder Ansicht → Fenster → "
             "Nebeneinander vergleichen), um die andere Datei neben dem Dokument zu lesen: entfernte Zeilen rot mit −, "
             "hinzugefügte grün mit +, der geänderte Teil einer Zeile heller, und beide Bereiche scrollen gemeinsam."),
            ("Rauschen ignorieren", "In der Zeile Ignorieren: des Bereichs markieren Sie Leerraum, Groß-/Kleinschreibung "
             "oder Zeitstempel oder tippen einen regulären Maskenausdruck für IDs und Dauern, und drücken Erneut "
             "ausführen. {{verilume-cli diff}} nimmt dieselben Schalter als -w, -i, -t und --mask. Ungespeicherte "
             "Änderungen werden so verglichen, wie sie sind; Mit der gespeicherten Datei vergleichen zeigt, was sich "
             "seit dem letzten Speichern änderte, und Mit der Sicherung (.bak) vergleichen, was das letzte Speichern "
             "änderte."),
            ("Ergebnis speichern oder anwenden", "Als .diff speichern… schreibt ein Standard-Unified-Diff (3 "
             "Kontextzeilen, im Stream, in beliebiger Größe) für eine Prüfung oder einen Patch. Zum Anwenden öffnen Sie "
             "die Datei und wählen Datei → Prüfung und Reparatur → Patch anwenden…: Der Patch wird als ein einziger "
             "Rückgängig-Schritt angewandt, ein Block wird bis zu 4.096 Zeilen entfernt gefunden, wenn er eindeutig "
             "passt, und nicht platzierte Blöcke werden aufgelistet."),
        ],
        "tips": [
            "Binärdateien werden Byte für Byte wie mit cmp verglichen, nebeneinander in der Hex-Ansicht mit markierten "
            "abweichenden Bytes; Datei → Vergleich → Binärdateien vergleichen… startet das, oder Vergleichen mit… "
            "wechselt dazu, wenn eine Datei binär aussieht. {{verilume-cli diff-bytes A B -l}} listet die Offsets.",
            "{{verilume-cli diff A B -q}} sagt nur, ob sich die Dateien unterscheiden, --words markiert die verschobenen "
            "Wörter in einer geänderten Zeile, -U N setzt den Kontext und -o OUT schreibt den Diff in eine Datei.",
            "Für ganze Ordner listet Datei → Vergleich → Ordner vergleichen… ({{Strg+Alt+D}}) die Namen, in denen zwei "
            "Ordner auseinandergehen, und klärt Größen vor Bytes; {{Strg+Alt+U}} findet doppelte Dateien.",
        ],
    },
]
