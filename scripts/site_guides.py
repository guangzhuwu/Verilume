"""Guides on the website: step-by-step pages for the files people search for help with (a CSV
past Excel's row limit, a 10 GB log, one table out of a mysqldump). Used by build-site.py.

Text marked {{like this}} is shown as code.
"""

LABELS = {
    "en": {
        "guides_h2": "Guides",
        "guides_intro": "Step by step, for the files people ask about most.",
        "steps": "Step by step",
        "tips": "Good to know",
        "cta": "Get Verilume",
        "more": "More guides",
        "home": "Verilume home",
    },
    "ru": {
        "guides_h2": "Руководства",
        "guides_intro": "По шагам — для файлов, о которых спрашивают чаще всего.",
        "steps": "По шагам",
        "tips": "Полезно знать",
        "cta": "Получить Verilume",
        "more": "Другие руководства",
        "home": "Главная Verilume",
    },
    "uz": {
        "guides_h2": "Qo'llanmalar",
        "guides_intro": "Eng ko'p so'raladigan fayllar uchun qadamma-qadam.",
        "steps": "Qadamma-qadam",
        "tips": "Bilib qo'ying",
        "cta": "Verilume'ni olish",
        "more": "Boshqa qo'llanmalar",
        "home": "Verilume bosh sahifasi",
    },
}

GUIDES = {
    "en": [
        {
            "slug": "open-csv-larger-than-excel",
            "title": "Open a CSV With More Than 1,048,576 Rows (Excel's Limit) — Verilume",
            "description": "Excel stops at 1,048,576 rows. Open the whole CSV, any size, as a table in Verilume, free: "
                           "sort, filter, group and pivot it, or split it into parts Excel can load.",
            "h1": "Open a CSV file bigger than Excel's 1,048,576 rows",
            "card": "Excel stops at 1,048,576 rows. Open the whole file as a table, analyse it, or split it for Excel.",
            "intro": [
                "Excel's grid ends at 1,048,576 rows. With a bigger CSV it warns that the data set is too large for "
                "the grid, and the rows past the limit are lost if you save. Exports of logs, orders or database "
                "tables are often bigger than that.",
                "Verilume opens a CSV of any size as a table at once and never loads it into memory, so a file with "
                "50 million rows scrolls as fast as one with fifty. It is free and runs on Windows, Linux and macOS.",
            ],
            "steps": [
                ("Open the file", "Get Verilume and open the .csv or .tsv with File → Open, or drag it onto the "
                 "window. It opens as a table: the delimiter (comma, semicolon, tab or pipe) is found from the first "
                 "lines and the first row becomes a pinned header. {{Ctrl+T}} switches between the table and the text."),
                ("Find your way around", "Scroll, press {{Ctrl+G}} to go to a row, or {{Ctrl+F}} to search the whole "
                 "file; Find All lists every match with its line. Nothing waits for the file to load, because it is "
                 "never loaded."),
                ("Analyse it without Excel", "Right-click a column header: Statistics… (rows, empty and distinct "
                 "values, sum, mean, min, max and the most frequent values), Filter rows by this column, Group rows by "
                 "this column… with sums of another column, and Pivot by this column…. Sorting works on files up to 1 GB."),
                ("Or make it fit Excel", "File → Export → Split file… cuts the CSV into {{name.part001.csv}}, {{name.part002.csv}}… of a given number of lines, say 1,000,000, always between records (a quoted field with line breaks stays whole), and Repeat the header row in every part puts the column names at the top of each one. To keep only some rows, filter them (Filter rows by conditions…) and save the result as a new, smaller CSV."),
            ],
            "tips": [
                "View → View mode → Check table rows… lists the records with the wrong number of fields, a stray quote or text in "
                "a number column, with their line numbers.",
                "The same tools work from scripts with {{verilume-cli}}, for example {{verilume-cli pivot}}.",
            ],
        },
        {
            "slug": "open-large-log-file",
            "title": "Open a 10 GB Log File Without Freezing — Verilume",
            "description": "Open a log of any size at once and search, filter and follow it without the editor "
                           "freezing: jump to a time, filter by level, a grep-like filter view, tail -F. Free, for "
                           "Windows, Linux and macOS.",
            "h1": "Open a 10 GB log file without freezing",
            "card": "Open it at once, jump to a time, filter by level, keep the matching lines and follow it live.",
            "intro": [
                "Notepad++ warns that a file over 2 GB may take minutes to open, VS Code keeps the whole file in "
                "memory, and both can freeze on a big log. Verilume reads only what is on screen, so a 10 GB or 50 GB "
                "log opens at once and uses about 100 MB of memory.",
            ],
            "steps": [
                ("Open it", "Use File → Open, drag the file onto the window, or run {{verilume app.log}} in a terminal "
                 "({{verilume app.log:120}} opens it at line 120). Logs compressed with .gz or .zst open directly."),
                ("Jump around", "{{Ctrl+End}} goes to the last line at once. Go to line ({{Ctrl+G}}) works before the "
                 "line index is finished; until then line numbers carry a {{~}}. Go to time ({{Ctrl+Shift+T}}) takes "
                 "{{14:32:05}} and lands on the first line at that time."),
                ("Find the errors", "The level bar above a log filters the ERROR, WARN, INFO and DEBUG lines, and "
                 "{{F8}} jumps to the next error. {{Ctrl+F}} searches the whole file, with regular expressions if you "
                 "like, and Find All lists the matches."),
                ("Keep only what matters", "The filter view shows only the lines that match, or only those that "
                 "don't, like grep over the whole file, and saves them to a new file."),
                ("Follow it live", "Follow mode ({{verilume -f app.log}}, or Follow (tail) file changes in the command palette) keeps "
                 "adding new lines like {{tail -F}} and survives log rotation. A log on a server opens over SSH with "
                 "your keys: {{verilume -f user@server:/var/log/syslog}}."),
            ],
            "tips": [
                "Several logs can be merged by time into one view, or two logs scrolled together by time.",
                "Search, the filter and saving run in the background with a progress bar and Cancel, so the window "
                "keeps answering.",
                "With {} in the search bar the filter takes a field query instead of text: {{.status >= 500 and .method = POST}} on an nginx log, {{.level == \"error\" and .duration > 500}} on JSON Lines.",
                "Before you paste log lines into an issue, File → Export → Share safely… hides the tokens, passwords and e-mail addresses in them.",
            ],
        },
        {
            "slug": "extract-table-from-mysqldump",
            "title": "Extract One Table From a mysqldump File — Verilume",
            "description": "List the tables of a multi-gigabyte SQL dump and save the one you need as a file that "
                           "restores on its own, without loading the dump into memory. Free, for Windows, Linux "
                           "and macOS.",
            "h1": "Extract one table from a mysqldump file",
            "card": "List the tables of a huge SQL dump and save the one you need as a file that restores on its "
                    "own.",
            "intro": [
                "A full mysqldump of a database can be tens of gigabytes, and often you need one table from it: to "
                "restore it, to check its data or to send it to someone. Verilume opens the dump at once without "
                "loading it into memory, lists its tables in one pass and writes the one you need to its own file, "
                "with what it needs to restore.",
            ],
            "steps": [
                ("Open the dump", "Open the .sql file with File → Open or by dragging it onto the window. A "
                 ".sql.gz dump opens directly too."),
                ("List the tables", "File → Convert data → SQL dump tables… reads the dump once, about a gigabyte a second, and "
                 "lists its tables with their rows and sizes, in the dump's order or largest first. Type part of a "
                 "name in the filter to find a table among hundreds."),
                ("Check the table", "Click a table to go to its CREATE TABLE statement and see its columns."),
                ("Save it to a file", "Right-click the table and choose Save this table as… The file gets the "
                 "table's DROP and CREATE statements, its rows, keys, indexes and triggers, and the dump's opening "
                 "and closing settings, so it restores on its own: {{mysql shop < orders.sql}}."),
            ],
            "tips": [
                "Several tables: check them in the list and press Save the checked tables as one file… To look at "
                "a table without saving it, use Open this table in a new tab.",
                "Split into a file per table… writes a file for each table, one for what comes before the tables "
                "and one for the views, routines and foreign keys after them. In the order of their names they "
                "restore the whole dump: {{for f in shop.*.sql; do mysql shop < \"$f\"; done}}.",
                "pg_dump files in plain format and SQLite {{.dump}} files work the same way. In scripts: "
                "{{verilume-cli sqldump shop.sql extract orders -o orders.sql}}.",
                "To see a table's data, right-click it and choose Show its rows. Save its rows as CSV… (or as JSON Lines…) writes only the rows, with the column names, for a spreadsheet or a script: {{verilume-cli sqldump shop.sql rows orders -o orders.csv}}.",
            ],
        },
        {
            "slug": "fix-garbled-gbk-big5-text",
            "title": "Fix Garbled GBK, Big5 or GB18030 Text in a File — Verilume",
            "description": "A file saved as GBK, GB18030 or Big5 shows as garbled text (mojibake). Reopen it with the "
                           "right encoding, search and edit it, then save a UTF-8 copy. Free, for Windows, Linux "
                           "and macOS.",
            "h1": "Fix garbled GBK, Big5 or GB18030 text in a file",
            "card": "Garbled Chinese text? Reopen the file with its real encoding, search and edit it, then save a "
                    "UTF-8 copy.",
            "intro": [
                "A file saved in GBK (which also covers GB2312), GB18030 or Big5 — a download from a Chinese site, "
                "a log from a Windows server, a CSV exported by an old tool — opens as garbled text (mojibake) in "
                "an editor that guesses UTF-8. The bytes are fine; only the encoding the file is read with is "
                "wrong.",
                "Verilume detects GBK, GB18030 and Big5 when a file opens and lets you choose the encoding "
                "yourself. It decodes only what is on screen, so a multi-gigabyte log in GBK opens and searches "
                "as fast as a UTF-8 one, and a clean UTF-8 copy is saved without loading the file into memory.",
            ],
            "steps": [
                ("Open the file", "Open the .log, .csv, .txt or .sql file with File → Open or drag it onto the "
                 "window. Look at the encoding name in the status bar at the bottom: when the text looks broken "
                 "and the bar says UTF-8 or ISO-8859-1, that guess is the problem. A count beside the name warns "
                 "that some byte sequences do not decode."),
                ("Choose the real encoding", "Click the encoding name in the status bar and pick GBK (also reads "
                 "GB2312), GB18030 or Big5 — the same list is under File → Reopen with encoding. The text is "
                 "decoded again in place, without changing the file. Shift-JIS, EUC-KR, KOI8-R, Windows-1251/1252 "
                 "and ISO-8859-1 are in the same menu, and Auto-detect (forget) returns to the guess."),
                ("Search, edit and save", "{{Ctrl+F}}, replace, editing and {{Ctrl+S}} work in the legacy "
                 "encoding: a search decodes each read window once and maps a match back to its exact source "
                 "bytes, so a Big5 character whose second byte is an ASCII letter is never matched inside another "
                 "character. Saving writes the file back in the encoding it was reopened with."),
                ("Make a UTF-8 copy", "File → Save with encoding → UTF-8 (or UTF-8 with BOM) always goes through "
                 "Save As and writes a new file in UTF-8, leaving the original as it was. The same menu writes "
                 "UTF-16 LE/BE or any legacy encoding (GBK, Big5, Shift-JIS…) for a tool that needs it. Characters "
                 "the target cannot represent become {{?}} and are counted in the message."),
            ],
            "tips": [
                "A file in GBK, GB18030 or Big5 opened over SSH is searched locally rather than asked of the "
                "server, so the answer matches the same file on disk.",
                "In a terminal, {{verilume-cli stats FILE}} reports the detected encoding ({{encoding: GBK}}) "
                "along with the line count and line breaks; {{verilume-cli replace -r DIR --in-place}} reads each "
                "file in its own encoding.",
                "Zip archives from a Chinese Windows computer open with their real file names: names stored in "
                "GBK without the UTF-8 flag are detected, and the unpacked tab takes the right name.",
            ],
        },
        {
            "slug": "replace-text-in-many-files",
            "title": "Find and Replace Text Across Many Files — Verilume",
            "description": "Replace text in many files at once: preview the matching files and counts, filter by "
                           "name, keep a .bak copy, then write each file through one atomic swap. Free, for "
                           "Windows, Linux and macOS.",
            "h1": "Find and replace text across many files",
            "card": "Preview which files and how many matches a replace reaches, then rewrite only the chosen ones "
                    "safely.",
            "intro": [
                "Fixing an old domain, a misheard name or a renamed package in hundreds of logs, configs or "
                "source files is tedious with a loop of sed commands: one wrong pattern overwrites every file, "
                "and nothing lists what will change before it does.",
                "Verilume's Replace in files window searches a folder with the same options as Find — case, "
                "regular expression, keep case — counts the matches in every file first, and rewrites only the "
                "files you leave checked. Each file goes through a temp file beside it and one atomic rename, so "
                "a run that stops halfway leaves every file either exactly as it was or exactly as written.",
            ],
            "steps": [
                ("Open Replace in files", "Press {{Ctrl+Alt+H}} or choose Search → Replace in files…. With a "
                 "folder open in the side bar its path is filled in for you; otherwise type it or use Browse…. "
                 "Type what to find and what to replace it with. Tick Case sensitive or Regular expression "
                 "(linear time), and Keep case to give the replacement the case its match stood in; in the "
                 "replacement {{$1}} stands for a group of your pattern."),
                ("Limit the files", "In File names put a mask ({{*.log *.txt}}, empty means all files), and in "
                 "Except put names or masks to leave out ({{node_modules; *.min.js}}). Leave Include sub-folders "
                 "ticked to walk the whole tree, and Keep a .bak copy ticked to leave {{file.bak}} beside each "
                 "rewritten file; a later run skips those copies."),
                ("Preview first", "Press Preview. The folder is searched on a worker and the window lists every "
                 "file with matches and how many each holds: {{12 matches in 3 files}}. Nothing has been written "
                 "yet. Untick a file to leave it exactly as it is; a file open in a tab with unsaved changes is "
                 "marked and held out, because saving it would overwrite the sweep."),
                ("Replace in these files", "Press Replace in these files. Each checked file is read in its own "
                 "encoding, written to a temp file beside it and swapped in with one rename, and the tabs showing "
                 "those files are read again. The result names the files written with their match counts, and "
                 "the files left alone with the reason: not text, an archive such as a rotated .gz, read-only, or "
                 "changed by another program while the run worked. Cancel stops a long run."),
            ],
            "tips": [
                "A correction kept as a list of pairs goes through Search → Replace with a list of pairs…: each "
                "line is {{FIND<TAB>WITH}} or {{FIND=>WITH}}, all pairs are found in one pass, and the list is "
                "read top down.",
                "For files already open, Search → Replace all in every tab does the same in each editable tab in "
                "turn, as an undo step of its own per tab.",
                "In scripts, {{verilume-cli grep -r DIR PATTERN}} finds and {{verilume-cli replace -r DIR "
                "--in-place --bak}} replaces over a folder with the same rules: masks, skip rules and one atomic "
                "swap per file.",
            ],
        },
        {
            "slug": "compare-two-large-files",
            "title": "Diff Two Large Files Without Loading Them Into Memory — Verilume",
            "description": "Compare two multi-gigabyte text files with a streaming diff: step through every "
                           "difference with F7, read them side by side, ignore timestamps, save a unified .diff and "
                           "apply a patch. Free, for Windows, Linux and macOS.",
            "h1": "Diff two large files without loading them into memory",
            "card": "Compare two huge files in seconds, step through every difference and save a standard unified "
                    "diff.",
            "intro": [
                "diff on two multi-gigabyte files can run for hours, and an editor that holds both in memory swaps "
                "the machine and freezes. Most of the two files is the same; the job is to find the few lines "
                "that changed.",
                "Verilume's Compare with… streams both files with bounded memory and skips identical stretches at "
                "memory speed — 1 GB against 1 GB with two changed lines takes about 0.6 s and 2 MB of memory. "
                "The differences are listed in a panel, marked on the scroll bar and shown side by side.",
            ],
            "steps": [
                ("Open both files", "Open one file, then choose File → Comparison → Compare with… and pick the "
                 "other. Compare with tab ▸ in the same menu uses another open tab, and Swap A↔B turns A and B "
                 "round. With no file open, Compare two texts… lets you paste two texts or choose a file on each "
                 "side."),
                ("Step through the differences", "The compare panel lists every difference: click one to jump "
                 "there, or press {{F7}} / {{Shift+F7}} for the next and previous. Differences are marked on the "
                 "vertical scroll bar, so you can see where they cluster in a 50 GB file. Turn on Compare side by "
                 "side (in the panel, or View → Window → Compare side by side) to read the other file beside the "
                 "document: removed lines red with −, added lines green with +, the changed part of a line "
                 "brighter, the two panes scrolling together."),
                ("Ignore noise", "In the panel's Ignore row tick white space, case or timestamps, or enter a mask "
                 "regular expression for ids and durations, then press Run again. {{verilume-cli diff}} takes the "
                 "same switches as -w, -i, -t and --mask. Unsaved edits are compared as they stand; Compare with "
                 "the saved file shows what changed since the last save, Compare with the backup (.bak) what the "
                 "save changed."),
                ("Save or apply the result", "Save as .diff… writes a standard unified diff (3 lines of context, "
                 "streamed, any size) for a review or a patch. To apply one, open the file and choose File → Audit "
                 "& Repair → Apply patch…: the patch is applied as one undo step, a hunk is found up to 4,096 "
                 "lines away when it matches only one place there, and hunks that could not be placed are "
                 "listed."),
            ],
            "tips": [
                "Binary files are compared byte by byte like cmp, side by side in the hex view with the differing "
                "bytes marked; File → Comparison → Compare binary files… starts it, or Compare with… switches to "
                "it when a file looks binary. {{verilume-cli diff-bytes A B -l}} lists the offsets.",
                "{{verilume-cli diff A B -q}} only says whether the files differ, --words marks the words that "
                "moved inside a changed line, -U N sets the context and -o OUT writes the diff to a file.",
                "For whole folders, File → Comparison → Compare folders… ({{Ctrl+Alt+D}}) lists the names two "
                "folders do not agree about, settling sizes before bytes; {{Ctrl+Alt+U}} finds duplicate files.",
            ],
        },
    ],
    "ru": [
        {
            "slug": "open-csv-larger-than-excel",
            "title": "Как открыть CSV больше 1 048 576 строк (лимит Excel) — Verilume",
            "description": "Excel останавливается на 1 048 576 строках. Откройте весь CSV любого размера как таблицу в "
                           "Verilume бесплатно: сортируйте, фильтруйте, группируйте или разделите его на части для Excel.",
            "h1": "Как открыть CSV-файл больше 1 048 576 строк Excel",
            "card": "Excel останавливается на 1 048 576 строках. Откройте весь файл как таблицу, проанализируйте его "
                    "или разделите для Excel.",
            "intro": [
                "Сетка Excel заканчивается на 1 048 576 строке. С CSV большего размера он предупреждает, что набор "
                "данных слишком велик, и строки за пределом пропадут при сохранении. Выгрузки логов, заказов или "
                "таблиц баз данных часто больше.",
                "Verilume сразу открывает CSV любого размера как таблицу и никогда не загружает его в память: файл на "
                "50 миллионов строк прокручивается так же быстро, как на пятьдесят. Он бесплатный и работает в "
                "Windows, Linux и macOS.",
            ],
            "steps": [
                ("Откройте файл", "Скачайте Verilume и откройте .csv или .tsv через «Файл → Открыть» или "
                 "перетащите его в окно. Он откроется как таблица: разделитель (запятая, точка с запятой, табуляция "
                 "или вертикальная черта) определяется по первым строкам, первая строка становится закреплённым "
                 "заголовком. {{Ctrl+T}} переключает между таблицей и текстом."),
                ("Перемещайтесь по файлу", "Прокручивайте, нажмите {{Ctrl+G}}, чтобы перейти к строке, или "
                 "{{Ctrl+F}} для поиска по всему файлу; «Найти все» покажет каждое совпадение с номером строки. Ждать "
                 "загрузки не нужно: файл не загружается вовсе."),
                ("Анализируйте без Excel", "Щёлкните правой кнопкой по заголовку столбца: «Статистика…» (строки, "
                 "пустые и различные значения, сумма, среднее, минимум, максимум и частые значения), фильтр строк по "
                 "столбцу, «Сгруппировать строки по этому столбцу…» с суммами другого столбца и сводная таблица. Сортировка "
                 "работает для файлов до 1 ГБ."),
                ("Или подгоните под Excel", "«Файл → Экспорт → Разделить файл…» режет CSV на {{name.part001.csv}}, {{name.part002.csv}}… по заданному числу строк, например 1 000 000, всегда между записями (поле в кавычках с переводами строк не разрывается), а «Повторять строку заголовка в каждой части» ставит названия столбцов в начало каждой. Чтобы оставить только часть строк, отфильтруйте их («Фильтр строк по условиям…») и сохраните результат как новый, меньший CSV."),
            ],
            "tips": [
                "«Вид → Режим просмотра → Проверить строки таблицы…» находит записи с неверным числом полей, лишней кавычкой или "
                "текстом в числовом столбце — с номерами строк.",
                "Те же инструменты есть для скриптов в {{verilume-cli}}, например {{verilume-cli pivot}}.",
            ],
        },
        {
            "slug": "open-large-log-file",
            "title": "Как открыть лог-файл на 10 ГБ без зависаний — Verilume",
            "description": "Откройте лог любого размера сразу, ищите, фильтруйте и следите за ним без зависаний: "
                           "переход ко времени, фильтр по уровням, фильтр как grep, tail -F. Бесплатно, для Windows, "
                           "Linux и macOS.",
            "h1": "Как открыть лог-файл на 10 ГБ без зависаний",
            "card": "Откройте сразу, перейдите ко времени, отфильтруйте по уровню, оставьте нужные строки и "
                    "следите вживую.",
            "intro": [
                "Notepad++ предупреждает, что файл больше 2 ГБ может открываться несколько минут, VS Code держит весь "
                "файл в памяти, и оба могут зависнуть на большом логе. Verilume читает только то, что на экране, "
                "поэтому лог на 10 или 50 ГБ открывается сразу и занимает около 100 МБ памяти.",
            ],
            "steps": [
                ("Откройте его", "Через «Файл → Открыть», перетаскиванием в окно или командой {{verilume app.log}} в "
                 "терминале ({{verilume app.log:120}} откроет на 120-й строке). Логи в .gz и .zst открываются напрямую."),
                ("Перемещайтесь", "{{Ctrl+End}} сразу переходит к последней строке. Переход к строке ({{Ctrl+G}}) "
                 "работает ещё до окончания индексации; до тех пор номера строк идут со знаком {{~}}. Переход ко "
                 "времени ({{Ctrl+Shift+T}}) принимает {{14:32:05}} и ставит на первую строку с этим временем."),
                ("Найдите ошибки", "Панель уровней над логом фильтрует строки ERROR, WARN, INFO и DEBUG, а {{F8}} "
                 "переходит к следующей ошибке. {{Ctrl+F}} ищет по всему файлу, в том числе по регулярным выражениям, "
                 "«Найти все» показывает список совпадений."),
                ("Оставьте только нужное", "Режим фильтра показывает только совпадающие строки или, наоборот, "
                 "только несовпадающие — как grep по всему файлу — и сохраняет их в новый файл."),
                ("Следите вживую", "Режим слежения ({{verilume -f app.log}} или «Следить за файлом (tail)» в палитре команд) добавляет "
                 "новые строки как {{tail -F}} и переживает ротацию логов. Лог на сервере открывается по SSH с вашими "
                 "ключами: {{verilume -f user@server:/var/log/syslog}}."),
            ],
            "tips": [
                "Несколько логов можно объединить по времени в одно окно или прокручивать два лога вместе по времени.",
                "Поиск, фильтр и сохранение идут в фоне с индикатором и кнопкой отмены, окно не перестаёт отвечать.",
                "Если включить {} в строке поиска, фильтр принимает запрос по полям вместо текста: {{.status >= 500 and .method = POST}} в логе nginx, {{.level == \"error\" and .duration > 500}} в JSON Lines.",
                "Прежде чем вставить строки лога в issue, откройте Файл → Экспорт → Поделиться безопасно…: он скроет в них токены, пароли и адреса e-mail.",
            ],
        },
        {
            "slug": "extract-table-from-mysqldump",
            "title": "Как извлечь одну таблицу из дампа mysqldump — Verilume",
            "description": "Получите список таблиц SQL-дампа на несколько гигабайт и сохраните нужную в файл, "
                           "который восстанавливается сам по себе, не загружая дамп в память. Бесплатно, для "
                           "Windows, Linux и macOS.",
            "h1": "Как извлечь одну таблицу из дампа mysqldump",
            "card": "Получите список таблиц огромного SQL-дампа и сохраните нужную в файл, который "
                    "восстанавливается сам по себе.",
            "intro": [
                "Полный mysqldump базы может весить десятки гигабайт, а нужна из него часто одна таблица: "
                "восстановить её, проверить данные или отправить коллеге. Verilume открывает дамп сразу, не "
                "загружая его в память, за один проход составляет список таблиц и записывает нужную в отдельный "
                "файл со всем, что нужно для восстановления.",
            ],
            "steps": [
                ("Откройте дамп", "Откройте .sql через «Файл → Открыть» или перетащите в окно. Дамп в .sql.gz тоже "
                 "открывается напрямую."),
                ("Получите список таблиц", "«Файл → Преобразование данных → Таблицы дампа SQL…» читает дамп один раз, примерно гигабайт в "
                 "секунду, и выводит его таблицы с числом строк и размером — в порядке дампа или по убыванию "
                 "размера. Чтобы найти таблицу среди сотен, введите часть имени в фильтр."),
                ("Проверьте таблицу", "Щёлкните таблицу, чтобы перейти к её CREATE TABLE и увидеть столбцы."),
                ("Сохраните её в файл", "Щёлкните таблицу правой кнопкой и выберите «Сохранить эту таблицу как…». "
                 "В файл попадут DROP и CREATE таблицы, её строки, ключи, индексы и триггеры, а также начальные и "
                 "конечные настройки дампа, поэтому он восстанавливается сам по себе: {{mysql shop < orders.sql}}."),
            ],
            "tips": [
                "Несколько таблиц: отметьте их в списке и нажмите «Сохранить отмеченные таблицы в один файл…». "
                "«Открыть эту таблицу в новой вкладке» показывает таблицу, не сохраняя её.",
                "«Разбить на файл для каждой таблицы…» записывает файл на каждую таблицу, один файл для того, что "
                "идёт до таблиц, и один для представлений, процедур и внешних ключей после них. В порядке имён они "
                "восстанавливают весь дамп: {{for f in shop.*.sql; do mysql shop < \"$f\"; done}}.",
                "Так же работают дампы pg_dump в текстовом формате и файлы {{.dump}} из SQLite. В скриптах: "
                "{{verilume-cli sqldump shop.sql extract orders -o orders.sql}}.",
                "Чтобы увидеть данные таблицы, щёлкните её правой кнопкой и выберите «Показать её строки». «Сохранить её строки как CSV…» (или как JSON Lines…) записывает только строки с именами столбцов — для электронной таблицы или скрипта: {{verilume-cli sqldump shop.sql rows orders -o orders.csv}}.",
            ],
        },
        {
            "slug": "fix-garbled-gbk-big5-text",
            "title": "Исправить кракозябры GBK, Big5 или GB18030 в файле — Verilume",
            "description": "Файл в GBK, GB18030 или Big5 открывается нечитаемыми символами. Откройте его заново в нужной "
                           "кодировке, ищите и редактируйте, затем сохраните копию в UTF-8. Бесплатно, для Windows, "
                           "Linux и macOS.",
            "h1": "Как исправить кракозябры GBK, Big5 или GB18030 в файле",
            "card": "Кракозябры вместо китайского текста? Откройте файл заново в его настоящей кодировке, ищите и "
                    "правьте, затем сохраните копию в UTF-8.",
            "intro": [
                "Файл, сохранённый в GBK (она же читает GB2312), GB18030 или Big5 — скачанный с китайского сайта, "
                "лог с Windows-сервера или CSV из старой программы, — открывается кракозябрами в редакторе, "
                "который угадывает UTF-8. Байты в порядке; неверна только кодировка, в которой файл читают.",
                "Verilume при открытии определяет GBK, GB18030 и Big5 и даёт выбрать кодировку вручную. Он "
                "декодирует только то, что на экране, поэтому многогигабайтный лог в GBK открывается и ищется "
                "так же быстро, как UTF-8, а чистая копия в UTF-8 сохраняется без загрузки файла в память.",
            ],
            "steps": [
                ("Откройте файл", "Откройте .log, .csv, .txt или .sql через «Файл → Открыть» или перетащите в "
                 "окно. Посмотрите на название кодировки в строке состояния внизу: если текст выглядит сломанным, "
                 "а строка говорит UTF-8 или ISO-8859-1, виновата именно эта догадка. Счётчик рядом с названием "
                 "предупреждает, что часть последовательностей байт не декодируется."),
                ("Выберите настоящую кодировку", "Щёлкните название кодировки в строке состояния и выберите GBK "
                 "(она же читает GB2312), GB18030 или Big5 — тот же список есть в «Файл → Открыть заново в "
                 "кодировке». Текст заново декодируется на месте, файл при этом не меняется. Shift-JIS, EUC-KR, "
                 "KOI8-R, Windows-1251/1252 и ISO-8859-1 есть в том же меню, а «Определить автоматически (забыть)» "
                 "возвращает к догадке."),
                ("Ищите, правьте и сохраняйте", "{{Ctrl+F}}, замена, правка и {{Ctrl+S}} работают в унаследованной "
                 "кодировке: поиск декодирует каждое прочитанное окно один раз и сопоставляет совпадение с точными "
                 "исходными байтами, поэтому символ Big5, чей второй байт — латинская буква, никогда не найдётся "
                 "внутри другого символа. Сохранение записывает файл обратно в той кодировке, в которой его "
                 "открыли заново."),
                ("Сделайте копию в UTF-8", "«Файл → Сохранить в кодировке → UTF-8» (или UTF-8 с BOM) всегда "
                 "открывает «Сохранить как» и пишет новый файл в UTF-8, оставляя исходный нетронутым. Тем же меню "
                 "можно записать UTF-16 LE/BE или любую унаследованную кодировку (GBK, Big5, Shift-JIS…), если "
                 "программе нужна она. Символы, которые целевая кодировка не представляет, записываются как {{?}} "
                 "и подсчитываются в сообщении."),
            ],
            "tips": [
                "Файл в GBK, GB18030 или Big5, открытый по SSH, ищется локально, а не спрашивается у сервера, "
                "поэтому ответ тот же, что и для файла на диске.",
                "В терминале {{verilume-cli stats FILE}} показывает определённую кодировку ({{encoding: GBK}}), "
                "число строк и концы строк; {{verilume-cli replace -r DIR --in-place}} читает каждый файл в его "
                "собственной кодировке.",
                "Zip-архивы с китайской Windows открываются с настоящими именами файлов: имена в GBK без флага "
                "UTF-8 определяются, и вкладка распакованного файла получает верное имя.",
            ],
        },
        {
            "slug": "replace-text-in-many-files",
            "title": "Поиск и замена текста сразу во многих файлах — Verilume",
            "description": "Замените текст во множестве файлов сразу: посмотрите файлы и число совпадений до "
                           "записи, отфильтруйте по имени, сохраните копию .bak и перепишите каждый файл одной "
                           "атомарной заменой. Бесплатно, для Windows, Linux и macOS.",
            "h1": "Как найти и заменить текст сразу во многих файлах",
            "card": "Посмотрите, какие файлы и сколько совпадений затронет замена, и безопасно перепишите только "
                    "выбранные.",
            "intro": [
                "Исправлять старый домен, ослышанное имя или переименованный пакет в сотнях логов, конфигов или "
                "исходников утомительно циклом команд sed: одна ошибка в шаблоне перепишет все файлы, а списка "
                "того, что изменится, до записи нет.",
                "Окно «Замена в файлах» ищет по папке с теми же возможностями, что и поиск — регистр, регулярное "
                "выражение, сохранение регистра, — сначала считает совпадения в каждом файле и переписывает только "
                "те файлы, которые вы оставили отмеченными. Каждый файл проходит через временный файл рядом и одно "
                "атомарное переименование, поэтому остановленный на полпути прогон оставляет каждый файл либо "
                "точно таким, как был, либо точно таким, как записан.",
            ],
            "steps": [
                ("Откройте замену в файлах", "Нажмите {{Ctrl+Alt+H}} или выберите «Поиск → Заменить в файлах…». "
                 "Если в боковой панели открыта папка, её путь подставится сам; иначе введите его или нажмите "
                 "«Обзор…». Введите, что найти и на что заменить. Отметьте «С учётом регистра» или «Регулярное "
                 "выражение (линейное время)», а «Сохранять регистр» придаст замене регистр найденного; в замене "
                 "{{$1}} обозначает группу вашего шаблона."),
                ("Ограничьте файлы", "В поле «Имена файлов» введите маску ({{*.log *.txt}}, пусто — все файлы), а "
                 "в «Кроме» — имена или маски, которые пропустить ({{node_modules; *.min.js}}). Оставьте отмеченным "
                 "«Включая вложенные папки» для обхода всего дерева и «Хранить копию .bak» — чтобы рядом с каждым "
                 "переписанным файлом остался {{file.bak}}; следующий прогон такие копии пропускает."),
                ("Сначала предпросмотр", "Нажмите «Предпросмотр». Папка ищется в фоне, и окно перечисляет каждый "
                 "файл с совпадениями и их числом: {{12 совпадений в 3 файлах}}. До этого момента ничего не "
                 "записано. Снимите отметку с файла, чтобы оставить его как есть; файл, открытый во вкладке с "
                 "несохранёнными правками, помечается и исключается, потому что его сохранение перебило бы замену."),
                ("Заменить в этих файлах", "Нажмите «Заменить в этих файлах». Каждый отмеченный файл читается в "
                 "своей кодировке, пишется во временный файл рядом и подменяется одним переименованием, а вкладки "
                 "с этими файлами читаются заново. Итог называет записанные файлы с числом совпадений и файлы, "
                 "оставленные в покое, с причиной: не текст, архив вроде ротированного .gz, только для чтения или "
                 "изменён другой программой во время прогона. «Отмена» останавливает долгий прогон."),
            ],
            "tips": [
                "Правка списком пар делается через «Поиск → Заменить списком пар…»: каждая строка — "
                "{{FIND<TAB>WITH}} или {{FIND=>WITH}}, все пары ищутся за один проход, а список читается сверху вниз.",
                "Для уже открытых файлов «Поиск → Заменить всё на всех вкладках» делает то же по очереди в каждой "
                "вкладке, доступной для правки, отдельным шагом отмены для каждой.",
                "В скриптах {{verilume-cli grep -r DIR PATTERN}} ищет, а {{verilume-cli replace -r DIR --in-place "
                "--bak}} заменяет по папке с теми же правилами: маски, правила пропуска и одна атомарная замена на "
                "файл.",
            ],
        },
        {
            "slug": "compare-two-large-files",
            "title": "Сравнить два больших файла, не загружая их в память — Verilume",
            "description": "Сравните два многогигабайтных текстовых файла потоковым diff: переходите по отличиям "
                           "клавишей F7, читайте их бок о бок, игнорируйте время, сохраните унифицированный .diff и "
                           "применяйте патч. Бесплатно, для Windows, Linux и macOS.",
            "h1": "Как сравнить два больших файла, не загружая их в память",
            "card": "Сравните два огромных файла за секунды, пройдите по каждому отличию и сохраните стандартный "
                    "унифицированный diff.",
            "intro": [
                "diff по двум многогигабайтным файлам может идти часами, а редактор, держащий оба в памяти, "
                "уходит в своп и замирает. Большая часть файлов одинакова; задача — найти те несколько строк, что "
                "изменились.",
                "«Сравнить с…» в Verilume читает оба файла потоком с ограниченной памятью и пропускает одинаковые "
                "участки со скоростью памяти: 1 ГБ против 1 ГБ с двумя изменёнными строками — около 0,6 с и 2 МБ "
                "памяти. Отличия перечислены на панели, отмечены на полосе прокрутки и показаны бок о бок.",
            ],
            "steps": [
                ("Откройте оба файла", "Откройте один файл, затем выберите «Файл → Сравнение → Сравнить с…» и "
                 "укажите второй. «Сравнить с вкладкой ▸» в том же меню берёт другую открытую вкладку, а «Поменять "
                 "A↔B» меняет их местами. Если файл не открыт, «Сравнить два текста…» позволяет вставить два "
                 "текста или выбрать файл для каждой стороны."),
                ("Пройдите по отличиям", "Панель сравнения перечисляет каждое отличие: щёлкните его, чтобы "
                 "перейти туда, или нажимайте {{F7}} / {{Shift+F7}} для следующего и предыдущего. Отличия "
                 "отмечены на вертикальной полосе прокрутки, поэтому видно, где они кучкуются в файле на 50 ГБ. "
                 "Включите «Сравнение бок о бок» (на панели или «Вид → Окно → Сравнение бок о бок»), чтобы читать "
                 "другой файл рядом с документом: удалённые строки красные с −, добавленные зелёные с +, изменённая "
                 "часть строки ярче, обе панели прокручиваются вместе."),
                ("Игнорируйте шум", "В строке «Не учитывать:» на панели отметьте пробелы, регистр или время либо "
                 "введите регулярное выражение-маску для идентификаторов и длительностей и нажмите «Запустить "
                 "снова». {{verilume-cli diff}} принимает те же ключи: -w, -i, -t и --mask. Несохранённые правки "
                 "сравниваются как есть; «Сравнить с сохранённым файлом» показывает изменения с последнего "
                 "сохранения, «Сравнить с резервной копией (.bak)» — что изменило последнее сохранение."),
                ("Сохраните или примените результат", "«Сохранить как .diff…» пишет стандартный унифицированный "
                 "diff (3 строки контекста, потоком, любого размера) для ревью или патча. Чтобы применить его, "
                 "откройте файл и выберите «Файл → Аудит и восстановление → Применить патч…»: патч применяется одним шагом отмены, блок "
                 "находится на расстоянии до 4 096 строк, если совпадает лишь в одном месте, а неразмещённые блоки "
                 "перечисляются."),
            ],
            "tips": [
                "Двоичные файлы сравниваются побайтно, как cmp, бок о бок в hex-виде с отметкой различающихся "
                "байтов; «Файл → Сравнение → Сравнить двоичные файлы…» запускает это сразу, а «Сравнить с…» "
                "переключается, когда файл выглядит двоичным. {{verilume-cli diff-bytes A B -l}} перечисляет "
                "смещения.",
                "{{verilume-cli diff A B -q}} только сообщает, различаются ли файлы, --words отмечает слова, "
                "переместившиеся внутри строки, -U N задаёт контекст, а -o OUT пишет diff в файл.",
                "Для целых папок «Файл → Сравнение → Сравнить папки…» ({{Ctrl+Alt+D}}) перечисляет имена, о "
                "которых папки не договорились, сначала сравнивая размеры, потом байты; {{Ctrl+Alt+U}} ищет "
                "файлы-дубликаты.",
            ],
        },
    ],
    "uz": [
        {
            "slug": "open-csv-larger-than-excel",
            "title": "Excel'ning 1 048 576 qatoridan katta CSV'ni ochish — Verilume",
            "description": "Excel 1 048 576 qatorda to'xtaydi. Har qanday hajmdagi CSV'ni Verilume'da jadval sifatida "
                           "bepul oching: saralang, filtrlang, guruhlang yoki Excel uchun bo'laklarga bo'ling.",
            "h1": "Excel'ning 1 048 576 qatoridan katta CSV faylni ochish",
            "card": "Excel 1 048 576 qatorda to'xtaydi. Butun faylni jadval sifatida oching, tahlil qiling yoki "
                    "Excel uchun bo'ling.",
            "intro": [
                "Excel jadvali 1 048 576-qatorda tugaydi. Undan katta CSV'da u ma'lumotlar juda kattaligini "
                "ogohlantiradi, chegaradan keyingi qatorlar esa saqlashda yo'qoladi. Log, buyurtma yoki ma'lumotlar "
                "bazasi jadvallarining eksportlari ko'pincha bundan katta bo'ladi.",
                "Verilume har qanday hajmdagi CSV'ni darhol jadval sifatida ochadi va uni hech qachon xotiraga "
                "yuklamaydi: 50 million qatorli fayl ham ellik qatorli fayldek tez aylanadi. U bepul va Windows, "
                "Linux, macOS'da ishlaydi.",
            ],
            "steps": [
                ("Faylni oching", "Verilume'ni oling va .csv yoki .tsv faylni «Fayl → Ochish» orqali yoki "
                 "oynaga tortib oching. U jadval bo'lib ochiladi: ajratuvchi (vergul, nuqtali vergul, tab yoki "
                 "vertikal chiziq) birinchi qatorlardan aniqlanadi, birinchi qator esa qotirilgan sarlavha bo'ladi. "
                 "{{Ctrl+T}} jadval va matn o'rtasida almashtiradi."),
                ("Fayl bo'ylab yuring", "Aylantiring, qatorga o'tish uchun {{Ctrl+G}}, butun fayl bo'yicha qidirish "
                 "uchun {{Ctrl+F}} bosing; «Hammasini topish» har bir moslikni qator raqami bilan ko'rsatadi. "
                 "Yuklanishini kutish shart emas: fayl umuman yuklanmaydi."),
                ("Excel'siz tahlil qiling", "Ustun sarlavhasini o'ng tugma bilan bosing: «Statistika…» (qatorlar, bo'sh "
                 "va turli qiymatlar, yig'indi, o'rtacha, eng kichik, eng katta va eng ko'p uchraydigan qiymatlar), "
                 "ustun bo'yicha filtr, boshqa ustun yig'indisi bilan guruhlash va pivot jadval. Saralash 1 GB "
                 "gacha bo'lgan fayllarda ishlaydi."),
                ("Yoki Excel'ga moslang", "«Fayl → Eksport → Faylni bo'lish…» CSV'ni {{name.part001.csv}}, {{name.part002.csv}}… bo'laklarga, masalan har biri 1 000 000 qatordan, doim yozuvlar orasida bo'ladi (ichida satr oxiri bor qo'shtirnoqli maydon bo'linmaydi), «Sarlavha qatorini har bir qismda takrorlash» esa ustun nomlarini har bir bo'lak boshiga qo'yadi. Faqat ayrim qatorlar kerak bo'lsa, ularni filtrlang («Qatorlarni shartlar bo'yicha filtrlash…») va natijani yangi, kichikroq CSV qilib saqlang."),
            ],
            "tips": [
                "«Ko'rinish → Ko'rish rejimi → Jadval qatorlarini tekshirish…» maydonlar soni noto'g'ri, ortiqcha qo'shtirnoqli yoki "
                "son ustunida matn bor yozuvlarni qator raqamlari bilan ko'rsatadi.",
                "Xuddi shu vositalar skriptlar uchun {{verilume-cli}} da bor, masalan {{verilume-cli pivot}}.",
            ],
        },
        {
            "slug": "open-large-log-file",
            "title": "10 GB log faylni qotmasdan ochish — Verilume",
            "description": "Har qanday hajmdagi logni darhol oching, muharrir qotmasdan qidiring, filtrlang va kuzating: "
                           "vaqtga o'tish, daraja bo'yicha filtr, grep kabi filtr, tail -F. Bepul, Windows, Linux va "
                           "macOS uchun.",
            "h1": "10 GB log faylni qotmasdan ochish",
            "card": "Darhol oching, vaqtga o'ting, darajasi bo'yicha filtrlang, keraklisini qoldiring va jonli kuzating.",
            "intro": [
                "Notepad++ 2 GB dan katta fayl ochilishi bir necha daqiqa olishi mumkinligini ogohlantiradi, VS Code "
                "butun faylni xotirada ushlaydi, ikkalasi ham katta logda qotib qolishi mumkin. Verilume faqat "
                "ekrandagini o'qiydi, shuning uchun 10 yoki 50 GB lik log darhol ochiladi va taxminan 100 MB xotira "
                "oladi.",
            ],
            "steps": [
                ("Oching", "«Fayl → Ochish», oynaga tortish yoki terminalda {{verilume app.log}} buyrug'i bilan "
                 "({{verilume app.log:120}} 120-qatorda ochadi). .gz va .zst dagi loglar to'g'ridan-to'g'ri ochiladi."),
                ("Fayl bo'ylab yuring", "{{Ctrl+End}} darhol oxirgi qatorga o'tadi. Qatorga o'tish ({{Ctrl+G}}) "
                 "indekslash tugamasdan ishlaydi; ungacha qator raqamlari oldida {{~}} turadi. Vaqtga o'tish "
                 "({{Ctrl+Shift+T}}) {{14:32:05}} ni qabul qiladi va o'sha vaqtdagi birinchi qatorga qo'yadi."),
                ("Xatolarni toping", "Log ustidagi darajalar paneli ERROR, WARN, INFO va DEBUG qatorlarini filtrlaydi, "
                 "{{F8}} esa keyingi xatoga o'tadi. {{Ctrl+F}} butun fayl bo'yicha qidiradi, xohlasangiz regex bilan, "
                 "«Hammasini topish» mosliklar ro'yxatini beradi."),
                ("Faqat keraklisini qoldiring", "Filtr rejimi faqat mos keladigan yoki aksincha, mos kelmaydigan "
                 "qatorlarni ko'rsatadi, xuddi butun faylda grep kabi, va ularni yangi faylga saqlaydi."),
                ("Jonli kuzating", "Kuzatish rejimi ({{verilume -f app.log}} yoki buyruqlar palitrasidagi «Faylni kuzatish (tail)») "
                 "yangi qatorlarni {{tail -F}} kabi qo'shib boradi va log almashtirilganda ham davom etadi. "
                 "Serverdagi log SSH orqali kalitlaringiz bilan ochiladi: {{verilume -f user@server:/var/log/syslog}}."),
            ],
            "tips": [
                "Bir nechta logni vaqt bo'yicha bitta oynaga birlashtirish yoki ikki logni vaqt bo'yicha birga "
                "aylantirish mumkin.",
                "Qidiruv, filtr va saqlash fonda, progress va bekor qilish tugmasi bilan ishlaydi, oyna javob berishdan "
                "to'xtamaydi.",
                "Qidiruv panelida {} yoqilsa, filtr matn o'rniga maydon so'rovini oladi: nginx logida {{.status >= 500 and .method = POST}}, JSON Lines'da {{.level == \"error\" and .duration > 500}}.",
                "Log qatorlarini issue'ga qo'yishdan oldin Fayl → Eksport → Xavfsiz ulashish… ulardagi tokenlar, parollar va e-mail manzillarini yashiradi.",
            ],
        },
        {
            "slug": "extract-table-from-mysqldump",
            "title": "mysqldump faylidan bitta jadvalni ajratib olish — Verilume",
            "description": "Bir necha gigabaytli SQL dampdagi jadvallar ro'yxatini oling va keraklisini o'zi "
                           "alohida tiklanadigan faylga saqlang, dampni xotiraga yuklamasdan. Bepul, Windows, "
                           "Linux va macOS uchun.",
            "h1": "mysqldump faylidan bitta jadvalni ajratib olish",
            "card": "Ulkan SQL dampdagi jadvallar ro'yxatini oling va keraklisini o'zi alohida tiklanadigan faylga "
                    "saqlang.",
            "intro": [
                "Ma'lumotlar bazasining to'liq mysqldump'i o'nlab gigabayt bo'lishi mumkin, undan esa ko'pincha "
                "bitta jadval kerak: tiklash, ma'lumotini tekshirish yoki hamkasbga yuborish uchun. Verilume dampni "
                "xotiraga yuklamasdan darhol ochadi, bir o'tishda jadvallar ro'yxatini tuzadi va keraklisini "
                "tiklash uchun zarur hamma narsasi bilan alohida faylga yozadi.",
            ],
            "steps": [
                ("Dampni oching", ".sql faylni «Fayl → Ochish» orqali yoki oynaga tortib oching. .sql.gz damp ham "
                 "to'g'ridan-to'g'ri ochiladi."),
                ("Jadvallar ro'yxatini oling", "«Fayl → Ma'lumotlarni o'zgartirish → SQL damp jadvallari…» dampni bir marta, soniyasiga "
                 "taxminan bir gigabayt tezlikda o'qiydi va jadvallarini qatorlar soni hamda hajmi bilan "
                 "ko'rsatadi: damp tartibida yoki avval eng kattalari. Yuzlab jadval orasidan keraklisini topish "
                 "uchun filtrga nomining bir qismini yozing."),
                ("Jadvalni tekshiring", "Jadvalni bossangiz, uning CREATE TABLE qatoriga o'tasiz va ustunlarini "
                 "ko'rasiz."),
                ("Uni faylga saqlang", "Jadvalni sichqonchaning o'ng tugmasi bilan bosing va «Bu jadvalni "
                 "saqlash…» ni tanlang. Faylga jadvalning DROP va CREATE buyruqlari, qatorlari, kalitlari, "
                 "indekslari va triggerlari hamda dampning boshidagi va oxiridagi sozlamalar yoziladi, shuning "
                 "uchun u o'zi alohida tiklanadi: {{mysql shop < orders.sql}}."),
            ],
            "tips": [
                "Bir nechta jadval: ularni ro'yxatda belgilang va «Belgilangan jadvallarni bitta faylga saqlash…» "
                "ni bosing. «Bu jadvalni yangi varaqda ochish» jadvalni saqlamasdan ko'rsatadi.",
                "«Har jadvalni alohida faylga bo'lish…» har bir jadval uchun bitta fayl, jadvallardan oldingi qism "
                "uchun bitta va ulardan keyingi view, protsedura va tashqi kalitlar uchun bitta fayl yozadi. "
                "Nomlari tartibida ular butun dampni tiklaydi: {{for f in shop.*.sql; do mysql shop < \"$f\"; "
                "done}}.",
                "Matn formatidagi pg_dump va SQLite'ning {{.dump}} fayllari ham xuddi shunday ishlaydi. "
                "Skriptlarda: {{verilume-cli sqldump shop.sql extract orders -o orders.sql}}.",
                "Jadval ma'lumotlarini ko'rish uchun uni o'ng tugma bilan bosib, «Qatorlarini ko'rsatish» ni tanlang. «Qatorlarini CSV sifatida saqlash…» (yoki JSON Lines sifatida…) faqat qatorlarni ustun nomlari bilan yozadi — elektron jadval yoki skript uchun: {{verilume-cli sqldump shop.sql rows orders -o orders.csv}}.",
            ],
        },
        {
            "slug": "fix-garbled-gbk-big5-text",
            "title": "GBK, Big5 yoki GB18030 buzuq matnni tuzatish — Verilume",
            "description": "GBK, GB18030 yoki Big5 bilan saqlangan fayl buzuq matn bo'lib ochiladi. Uni to'g'ri "
                           "kodirovkada qayta oching, qidiring, tahrirlang va UTF-8 nusxasini saqlang. Bepul, "
                           "Windows, Linux va macOS uchun.",
            "h1": "Fayldagi buzuq GBK, Big5 yoki GB18030 matnni tuzatish",
            "card": "Xitoycha matn buzuqmi? Faylni haqiqiy kodirovkasida qayta oching, qidiring va tahrirlang, "
                    "so'ng UTF-8 nusxasini saqlang.",
            "intro": [
                "GBK (GB2312 ni ham o'qiydi), GB18030 yoki Big5 da saqlangan fayl — xitoy saytidan yuklangan, "
                "Windows serveridagi log yoki eski vositadan eksport qilingan CSV — UTF-8 deb taxmin qiladigan "
                "muharrirda buzuq matn (mojibake) bo'lib ochiladi. Baytlar joyida; xato faqat fayl o'qilayotgan "
                "kodirovkada.",
                "Verilume fayl ochilganda GBK, GB18030 va Big5 ni aniqlaydi va kodirovkani o'zingiz tanlashga "
                "imkon beradi. U faqat ekrandagini dekodlaydi, shuning uchun GBK dagi bir necha gigabaytli log ham "
                "UTF-8 kabi tez ochiladi va qidiriladi, toza UTF-8 nusxasi esa faylni xotiraga yuklamasdan "
                "saqlanadi.",
            ],
            "steps": [
                ("Faylni oching", ".log, .csv, .txt yoki .sql faylni «Fayl → Ochish» bilan yoki oynaga tortib "
                 "oching. Pastdagi holat satridagi kodirovka nomiga qarang: matn buzilgan ko'rinsa, satr esa UTF-8 "
                 "yoki ISO-8859-1 desa, aynan shu taxmin aybdor. Nom yonidagi hisob ba'zi bayt ketma-ketliklari "
                 "dekodlanmasligini ogohlantiradi."),
                ("Haqiqiy kodirovkani tanlang", "Holat satridagi kodirovka nomini bosing va GBK (GB2312 ni ham "
                 "o'qiydi), GB18030 yoki Big5 ni tanlang — xuddi shu ro'yxat «Fayl → Boshqa kodirovkada qayta "
                 "ochish» ostida ham bor. Matn faylni o'zgartirmasdan, joyida qayta dekodlanadi. Shift-JIS, EUC-KR, "
                 "KOI8-R, Windows-1251/1252 va ISO-8859-1 ham shu menyuda, «Avtomatik aniqlash (unutish)» esa "
                 "taxminga qaytaradi."),
                ("Qidiring, tahrirlang va saqlang", "{{Ctrl+F}}, almashtirish, tahrirlash va {{Ctrl+S}} eski "
                 "kodirovkada ishlaydi: qidiruv har bir o'qilgan oynani bir marta dekodlaydi va moslikni aniq manba "
                 "baytlariga bog'laydi, shuning uchun ikkinchi bayti ASCII harf bo'lgan Big5 belgisi hech qachon "
                 "boshqa belgi ichida topilmaydi. Saqlash faylni qayta ochilgan kodirovkada yozadi."),
                ("UTF-8 nusxasini yarating", "«Fayl → Kodirovka bilan saqlash → UTF-8» (yoki UTF-8 with BOM) doim "
                 "«Boshqacha saqlash» oynasi orqali yangi UTF-8 fayl yozadi va asl nusxani o'zgartirmaydi. Xuddi "
                 "shu menyu UTF-16 LE/BE yoki kerakli har qanday eski kodirovkani (GBK, Big5, Shift-JIS…) ham "
                 "yozadi. Maqsad kodirovka ifodalay olmaydigan belgilar {{?}} bo'lib yoziladi va xabarda sanaladi."),
            ],
            "tips": [
                "SSH orqali ochilgan GBK, GB18030 yoki Big5 fayli serverdan so'ralmay, mahalliy qidiriladi; shuning "
                "uchun javob diskdagi fayl bilan bir xil.",
                "Terminalda {{verilume-cli stats FILE}} aniqlangan kodirovkani ({{encoding: GBK}}), qatorlar soni va "
                "qator oxirlarini ko'rsatadi; {{verilume-cli replace -r DIR --in-place}} har bir faylni o'z "
                "kodirovkasida o'qiydi.",
                "Xitoycha Windows'dan kelgan Zip arxivlari haqiqiy fayl nomlari bilan ochiladi: UTF-8 bayrog'isiz "
                "GBK da saqlangan nomlar aniqlanadi va ochilgan fayl varag'i to'g'ri nom oladi.",
            ],
        },
        {
            "slug": "replace-text-in-many-files",
            "title": "Ko'p faylda matnni topish va almashtirish — Verilume",
            "description": "Matnni bir vaqtda ko'p faylda almashtiring: mos fayllar va sonini oldindan ko'ring, nom "
                           "bo'yicha filtrlang, .bak nusxasini saqlang va har faylni bitta atom almashtirish bilan "
                           "yozing. Bepul, Windows, Linux va macOS uchun.",
            "h1": "Ko'p faylda matnni topish va almashtirish",
            "card": "Almashtirish qaysi fayllarga va qancha moslikka yetishini oldindan ko'ring, so'ng faqat "
                    "tanlanganlarini xavfsiz qayta yozing.",
            "intro": [
                "Yuzlab log, konfiguratsiya yoki manba faylida eski domenni, noto'g'ri eshitilgan nomni yoki "
                "o'zgartirilgan paketni tuzatish sed buyruqlari siklida zerikarli: bitta xato naqsh barcha fayllarni "
                "qayta yozadi va yozishdan oldin nima o'zgarishini ko'rsatadigan ro'yxat yo'q.",
                "Verilume'ning «Fayllarda almashtirish» oynasi papkani qidiruvdagi kabi variantlar bilan (harf "
                "kattaligi, muntazam ifoda, harf kattaligini saqlash) qidiradi, avval har bir fayldagi mosliklarni "
                "sanaydi va faqat belgilangan fayllarni qayta yozadi. Har bir fayl yonidagi vaqtinchalik fayl va "
                "bitta atom qayta nomlash orqali o'tadi, shuning uchun yarim yo'lda to'xtagan yurish har bir faylni "
                "yo avvalgidek, yo yozilgandek qoldiradi.",
            ],
            "steps": [
                ("Fayllarda almashtirishni oching", "{{Ctrl+Alt+H}} bosing yoki «Qidiruv → Fayllarda "
                 "almashtirish…» ni tanlang. Yon panelda papka ochiq bo'lsa, uning yo'li o'zi to'ldiriladi; aks "
                 "holda yozing yoki «Tanlash…» dan foydalaning. Nimani topish va nimaga almashtirishni yozing. "
                 "«Harf kattaligini hisobga olish» yoki «Muntazam ifoda (chiziqli vaqt)» ni belgilang, «Registrni "
                 "saqlash» esa almashtirishga topilganning harf kattaligini beradi; almashtirishda {{$1}} "
                 "naqshingizning guruhini bildiradi."),
                ("Fayllarni cheklang", "«Fayl nomlari» maydoniga niqob yozing ({{*.log *.txt}}, bo'sh — barcha "
                 "fayllar), «Tashqari» maydoniga esa tashlab ketiladigan nomlar yoki niqoblar ({{node_modules; "
                 "*.min.js}}). Butun daraxtni aylanib chiqish uchun «Ichki papkalar bilan» belgilangan qolsin, har "
                 "qayta yozilgan fayl yonida {{file.bak}} qolishi uchun esa «.bak nusxasini saqlash» belgilangan "
                 "qolsin; keyingi yurish bunday nusxalarni o'tkazib yuboradi."),
                ("Avval ko'rib chiqing", "«Oldindan ko'rish» ni bosing. Papka fonda qidiriladi va oyna har bir mos "
                 "faylni hamda undagi mosliklar sonini ko'rsatadi: {{3 ta faylda 12 ta moslik}}. Hali hech narsa "
                 "yozilmagan. Faylni o'zgartirmaslik uchun belgisini yechib qo'ying; saqlanmagan o'zgartirishlari "
                 "bor varaqda ochilgan fayl belgilanadi va chiqarib tashlanadi, chunki uni saqlash almashtirishni "
                 "bosib ketadi."),
                ("Shu fayllarda almashtiring", "«Shu fayllarda almashtirish» ni bosing. Har bir belgilangan fayl "
                 "o'z kodirovkasida o'qiladi, yonidagi vaqtinchalik faylga yoziladi va bitta qayta nomlash bilan "
                 "almashtiriladi, bu fayllarni ko'rsatayotgan varaqlar esa qaytadan o'qiladi. Natija yozilgan "
                 "fayllarni mosliklar soni bilan, qoldirilgan fayllarni esa sababi bilan nomlaydi: matn emas, "
                 "aylantirilgan .gz kabi arxiv, faqat o'qish uchun yoki yurish paytida boshqa dastur tomonidan "
                 "o'zgartirilgan. «Bekor qilish» uzoq yurishni to'xtatadi."),
            ],
            "tips": [
                "Juftliklar ro'yxati ko'rinishidagi tuzatish «Qidiruv → Juftliklar ro'yxati bilan almashtirish…» "
                "orqali ketadi: har bir qator {{FIND<TAB>WITH}} yoki {{FIND=>WITH}}, barcha juftliklar bir o'tishda "
                "topiladi va ro'yxat yuqoridan pastga o'qiladi.",
                "Allaqachon ochilgan fayllar uchun «Qidiruv → Barcha yorliqlarda almashtirish» har bir "
                "tahrirlanadigan varaqda navbatma-navbat shunday qiladi, har bir varaq uchun alohida bekor qilish "
                "qadamida.",
                "Skriptlarda {{verilume-cli grep -r DIR PATTERN}} topadi, {{verilume-cli replace -r DIR --in-place "
                "--bak}} esa xuddi shu qoidalar bilan papkada almashtiradi: niqoblar, o'tkazish qoidalari va har "
                "fayl uchun bitta atom almashtirish.",
            ],
        },
        {
            "slug": "compare-two-large-files",
            "title": "Ikki katta faylni xotiraga yuklamasdan taqqoslash — Verilume",
            "description": "Ikki bir necha gigabaytli matn faylini oqimli diff bilan taqqoslang: har bir farqni F7 "
                           "bilan aylanib chiqing, yonma-yon o'qing, vaqt belgilarini hisobga olmang, yagona .diff "
                           "saqlang va yamani qo'llang. Bepul, Windows, Linux va macOS uchun.",
            "h1": "Ikki katta faylni xotiraga yuklamasdan taqqoslash",
            "card": "Ikki ulkan faylni soniyalarda taqqoslang, har bir farqni aylanib chiqing va standart yagona "
                    "diffni saqlang.",
            "intro": [
                "Ikki bir necha gigabaytli faylda diff soatlab davom etishi mumkin, ikkalasini xotirada ushlaydigan "
                "muharrir esa svapga tushib qotadi. Fayllarning aksariyati bir xil; vazifa — o'zgargan bir necha "
                "qatorni topish.",
                "Verilume'ning «Taqqoslash…» oynasi ikkala faylni cheklangan xotira bilan oqimda o'qiydi va bir "
                "xil qismlarni xotira tezligida o'tkazadi — 1 GB ga 1 GB, ikki o'zgargan qator bilan taxminan 0,6 "
                "s va 2 MB xotira oladi. Farqlar panelda ro'yxatlanadi, aylantirish chizig'ida belgilanadi va "
                "yonma-yon ko'rsatiladi.",
            ],
            "steps": [
                ("Ikkala faylni oching", "Bitta faylni oching, so'ng «Fayl → Taqqoslash → Taqqoslash…» ni tanlab, "
                 "ikkinchisini ko'rsating. Xuddi shu menyudagi «Varaq bilan taqqoslash ▸» boshqa ochiq varaqni "
                 "oladi, «A↔B almashtirish» esa A va B ni almashtiradi. Fayl ochilmagan bo'lsa, «Ikki matnni "
                 "taqqoslash…» ikki matnni joylash yoki har tomonga fayl tanlash imkonini beradi."),
                ("Farqlar bo'ylab yuring", "Taqqoslash paneli har bir farqni ro'yxatlaydi: u yerga o'tish uchun "
                 "birini bosing yoki keyingi va oldingi uchun {{F7}} / {{Shift+F7}} bosing. Farqlar vertikal "
                 "aylantirish chizig'ida belgilanadi, shuning uchun 50 GB faylda ular qayerda to'planganini "
                 "ko'rasiz. Boshqa faylni hujjat yonida o'qish uchun «Yonma-yon taqqoslash» ni yoqing (panelda yoki "
                 "«Ko'rinish → Oyna → Yonma-yon taqqoslash»): o'chirilgan qatorlar − bilan qizil, qo'shilganlar + "
                 "bilan yashil, qatorning o'zgargan qismi yorqinroq, ikki panel birga aylanadi."),
                ("Shovqinni hisobga olmang", "Panelning «Hisobga olmaslik:» qatorida bo'shliqlar, harf kattaligi "
                 "yoki vaqt belgilarini belgilang yoki identifikator va davomiyliklar uchun maska muntazam ifodasini "
                 "kiriting va «Qayta ishga tushirish» ni bosing. {{verilume-cli diff}} ham xuddi shu kalitlarni "
                 "oladi: -w, -i, -t va --mask. Saqlanmagan o'zgartirishlar bor holda taqqoslanadi; «Saqlangan fayl "
                 "bilan taqqoslash» oxirgi saqlashdan buyon nima o'zgarganini, «Zaxira nusxa (.bak) bilan "
                 "taqqoslash» esa oxirgi saqlash nimani o'zgartirganini ko'rsatadi."),
                ("Natijani saqlang yoki qo'llang", "«.diff sifatida saqlash…» ko'rib chiqish yoki yama uchun "
                 "standart yagona diffni (3 qator kontekst, oqimda, har qanday hajm) yozadi. Uni qo'llash uchun "
                 "faylni oching va «Fayl → Audit va tiklash → Patchni qo'llash…» ni tanlang: yama bitta bekor "
                 "qilish qadami sifatida qo'llanadi, blok faqat bitta joyga mos kelsa 4 096 qatorgacha narida ham "
                 "topiladi, joylashtirilmagan bloklar esa ro'yxatlanadi."),
            ],
            "tips": [
                "Ikkili fayllar cmp kabi bayt-bayt taqqoslanadi, hex ko'rinishida yonma-yon, farq qilgan baytlar "
                "belgilanadi; «Fayl → Taqqoslash → Ikkili fayllarni taqqoslash…» buni to'g'ridan-to'g'ri boshlaydi, "
                "fayl ikkili ko'rinsa «Taqqoslash…» unga o'tadi. {{verilume-cli diff-bytes A B -l}} siljishlarni "
                "ro'yxatlaydi.",
                "{{verilume-cli diff A B -q}} faqat fayllar farq qiladimi yoki yo'qligini aytadi, --words o'zgargan "
                "qator ichida ko'chgan so'zlarni belgilaydi, -U N kontekstni beradi, -o OUT esa diffni faylga "
                "yozadi.",
                "Butun papkalar uchun «Fayl → Taqqoslash → Papkalarni taqqoslash…» ({{Ctrl+Alt+D}}) ikki papka "
                "kelishmagan nomlarni ro'yxatlaydi, avval hajmni, keyin baytlarni hal qiladi; {{Ctrl+Alt+U}} bir "
                "xil baytli fayllarni topadi.",
            ],
        },
    ],
}
