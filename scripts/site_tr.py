"""Website texts in Turkish (see build-site.py; the keys are those of T["en"])."""

CODE, NAME, LOCALE = "tr", "Türkçe", "tr_TR"

T = {}

LABELS = {
    "guides_h2": "Rehberler",
    "guides_intro": "En çok sorulan dosyalar için adım adım.",
    "steps": "Adım adım",
    "tips": "Bilmekte fayda var",
    "cta": "Verilume'u edinin",
    "more": "Diğer rehberler",
    "home": "Verilume ana sayfası",
}

GUIDES = [
    {
        "slug": "open-csv-larger-than-excel",
        "title": "1.048.576 satırdan büyük CSV açma (Excel sınırı) — Verilume",
        "description": "Excel 1.048.576 satırda durur. CSV'nin tamamını, boyutu ne olursa olsun, Verilume'te ücretsiz "
                       "olarak tablo şeklinde açın: sıralayın, filtreleyin, gruplayın veya Excel'in yükleyebileceği "
                       "parçalara bölün.",
        "h1": "Excel'in 1.048.576 satırından büyük bir CSV dosyasını açma",
        "card": "Excel 1.048.576 satırda durur. Dosyanın tamamını tablo olarak açın, analiz edin ya da Excel için bölün.",
        "intro": [
            "Excel'in ızgarası 1.048.576. satırda biter. Daha büyük bir CSV'de verinin fazla büyük olduğunu bildirir ve "
            "sınırı aşan satırlar kaydederseniz kaybolur. Log, sipariş veya veritabanı tablosu dışa aktarımları çoğu "
            "zaman bundan büyüktür.",
            "Verilume her boyutta CSV'yi anında tablo olarak açar ve asla belleğe yüklemez: 50 milyon satırlık bir dosya, "
            "elli satırlık bir dosya kadar hızlı kayar. Ücretsizdir ve Windows, Linux ve macOS'ta çalışır.",
        ],
        "steps": [
            ("Dosyayı açın", "Verilume'u edinin ve .csv veya .tsv dosyasını Dosya → Aç ile açın ya da pencereye sürükleyin. "
             "Tablo olarak açılır: ayırıcı (virgül, noktalı virgül, sekme veya dikey çizgi) ilk satırlardan bulunur ve ilk "
             "satır sabitlenmiş başlık olur. {{Ctrl+T}} tablo ile metin arasında geçiş yapar."),
            ("Dosyada gezinin", "Kaydırın, bir satıra gitmek için {{Ctrl+G}}'ye ya da tüm dosyada aramak için {{Ctrl+F}}'ye "
             "basın; “Tümünü bul” her eşleşmeyi satırıyla listeler. Hiçbir şey dosyanın yüklenmesini beklemez, çünkü dosya "
             "hiç yüklenmez."),
            ("Excel olmadan analiz edin", "Bir sütun başlığına sağ tıklayın: “İstatistikler…” (satırlar, boş ve farklı "
             "değerler, toplam, ortalama, en küçük, en büyük ve en sık değerler), bu sütuna göre satır filtresi, başka bir "
             "sütunun toplamlarıyla “Satırları bu sütuna göre grupla…” ve “Bu sütuna göre pivotla…”. Sıralama 1 GB'a kadar "
             "dosyalarda çalışır."),
            ("Ya da Excel'e uydurun", "Dosya → Dosyayı böl… CSV'yi {{name.part001.csv}}, {{name.part002.csv}}… gibi, örneğin 1.000.000'er satırlık parçalara, her zaman kayıtların arasından böler (satır sonu içeren tırnaklı alan bölünmez); “Başlık satırını her parçada tekrarla” sütun adlarını her parçanın başına koyar. Yalnızca bazı satırlar gerekiyorsa onları filtreleyin (“Satırları koşullara göre filtrele…”) ve sonucu yeni, daha küçük bir CSV olarak kaydedin."),
        ],
        "tips": [
            "Görünüm → Tablo satırlarını denetle…, alan sayısı yanlış, fazladan tırnaklı veya sayı sütununda metin olan "
            "kayıtları satır numaralarıyla listeler.",
            "Aynı araçlar betiklerde {{verilume-cli}} ile de çalışır, örneğin {{verilume-cli pivot}}.",
        ],
    },
    {
        "slug": "open-large-log-file",
        "title": "10 GB'lık log dosyasını donmadan açma — Verilume",
        "description": "Her boyutta logu anında açın; düzenleyici donmadan arayın, filtreleyin ve izleyin: bir zamana atlama, "
                       "seviyeye göre filtre, grep benzeri filtre, tail -F. Ücretsiz; Windows, Linux ve macOS için.",
        "h1": "10 GB'lık bir log dosyasını donmadan açma",
        "card": "Anında açın, bir zamana atlayın, seviyeye göre filtreleyin, önemli olanı tutun ve canlı izleyin.",
        "intro": [
            "Notepad++, 2 GB'tan büyük bir dosyanın açılmasının dakikalar sürebileceği uyarısını verir, VS Code dosyanın "
            "tamamını bellekte tutar ve ikisi de büyük bir logda donabilir. Verilume yalnızca ekrandakini okur; bu yüzden "
            "10 veya 50 GB'lık bir log anında açılır ve yaklaşık 100 MB bellek kullanır.",
        ],
        "steps": [
            ("Açın", "Dosya → Aç'ı kullanın, dosyayı pencereye sürükleyin ya da terminalde {{verilume app.log}} çalıştırın "
             "({{verilume app.log:120}} 120. satırda açar). .gz ve .zst ile sıkıştırılmış loglar doğrudan açılır."),
            ("Gezinin", "{{Ctrl+End}} anında son satıra gider. Satıra git ({{Ctrl+G}}) satır indeksi bitmeden çalışır; o "
             "zamana kadar satır numaraları {{~}} taşır. Zamana git ({{Ctrl+Shift+T}}) {{14:32:05}} alır ve o zamandaki ilk "
             "satıra götürür."),
            ("Hataları bulun", "Logun üstündeki seviye çubuğu ERROR, WARN, INFO ve DEBUG satırlarını filtreler; {{F8}} "
             "sonraki hataya atlar. {{Ctrl+F}} tüm dosyada, isterseniz düzenli ifadelerle arar; “Tümünü bul” eşleşmeleri "
             "listeler."),
            ("Yalnızca önemli olanı tutun", "Filtre görünümü yalnızca eşleşen satırları ya da yalnızca eşleşmeyenleri, tüm "
             "dosyada grep gibi gösterir ve yeni bir dosyaya kaydeder."),
            ("Canlı izleyin", "İzleme modu ({{verilume -f app.log}} ya da komut paletinde “Dosya değişikliklerini izle "
             "(tail)”) yeni satırları {{tail -F}} gibi ekler ve log döndürmeyi atlatır. Sunucudaki bir log, "
             "anahtarlarınızla SSH üzerinden açılır: {{verilume -f user@server:/var/log/syslog}}."),
        ],
        "tips": [
            "Birkaç log zamana göre tek bir görünümde birleştirilebilir ya da iki log zamana göre birlikte kaydırılabilir.",
            "Arama, filtre ve kaydetme arka planda ilerleme çubuğu ve İptal düğmesiyle çalışır; pencere yanıt vermeye devam eder.",
            "Arama çubuğunda {} açıkken filtre metin yerine bir alan sorgusu alır: bir nginx logunda {{.status >= 500 and .method = POST}}, JSON Lines'ta {{.level == \"error\" and .duration > 500}}.",
            "Log satırlarını bir issue'ya yapıştırmadan önce Dosya → Güvenli paylaş… içlerindeki token'ları, parolaları ve e-posta adreslerini gizler.",
        ],
    },
    {
        "slug": "extract-table-from-mysqldump",
        "title": "mysqldump dosyasından tek bir tabloyu çıkarma — Verilume",
        "description": "Birkaç gigabaytlık bir SQL dökümünün tablolarını listeleyin ve ihtiyacınız olanı, dökümü "
                       "belleğe yüklemeden, kendi başına geri yüklenen bir dosyaya kaydedin. Ücretsiz, Windows, "
                       "Linux ve macOS için.",
        "h1": "mysqldump dosyasından tek bir tabloyu çıkarma",
        "card": "Devasa bir SQL dökümünün tablolarını listeleyin ve ihtiyacınız olanı kendi başına geri yüklenen "
                "bir dosyaya kaydedin.",
        "intro": [
            "Bir veritabanının tam mysqldump'ı onlarca gigabayt olabilir ve çoğu zaman ondan tek bir tablo "
            "gerekir: geri yüklemek, verisine bakmak ya da birine göndermek için. Verilume dökümü belleğe "
            "yüklemeden anında açar, tablolarını tek geçişte listeler ve ihtiyacınız olanı geri yükleme için "
            "gereken her şeyiyle kendi dosyasına yazar.",
        ],
        "steps": [
            ("Dökümü açın", ".sql dosyasını Dosya → Aç ile ya da pencereye sürükleyerek açın. .sql.gz dökümü de "
             "doğrudan açılır."),
            ("Tabloları listeleyin", "“Dosya → SQL dökümü tabloları…” dökümü bir kez, saniyede yaklaşık bir "
             "gigabayt hızla okur ve tablolarını satır sayıları ve boyutlarıyla listeler: döküm sırasıyla ya da "
             "önce en büyükler. Yüzlerce tablo arasında birini bulmak için filtreye adının bir kısmını yazın."),
            ("Tabloyu kontrol edin", "Bir tabloya tıklayınca CREATE TABLE ifadesine gidip sütunlarını görürsünüz."),
            ("Bir dosyaya kaydedin", "Tabloya sağ tıklayıp “Bu tabloyu farklı kaydet…” seçeneğini seçin. Dosyaya "
             "tablonun DROP ve CREATE ifadeleri, satırları, anahtarları, dizinleri ve tetikleyicileri ile dökümün "
             "başındaki ve sonundaki ayarlar yazılır; bu yüzden kendi başına geri yüklenir: {{mysql shop < "
             "orders.sql}}."),
        ],
        "tips": [
            "Birkaç tablo: listede işaretleyip “İşaretli tabloları tek dosya olarak kaydet…” düğmesine basın. “Bu "
            "tabloyu yeni sekmede aç” bir tabloyu kaydetmeden gösterir.",
            "“Her tablo için bir dosyaya böl…” her tablo için bir dosya, tablolardan öncekiler için bir dosya ve "
            "sonraki görünümler, yordamlar ve yabancı anahtarlar için bir dosya yazar. Adlarının sırasıyla tüm "
            "dökümü geri yüklerler: {{for f in shop.*.sql; do mysql shop < \"$f\"; done}}.",
            "Metin biçimindeki pg_dump dosyaları ve SQLite {{.dump}} dosyaları da aynı şekilde çalışır. "
            "Betiklerde: {{verilume-cli sqldump shop.sql extract orders -o orders.sql}}.",
            "Bir tablonun verilerini görmek için ona sağ tıklayıp “Satırlarını göster”i seçin. “Satırlarını CSV olarak kaydet…” (ya da JSON Lines olarak…) yalnızca satırları sütun adlarıyla yazar; bir elektronik tablo ya da betik için: {{verilume-cli sqldump shop.sql rows orders -o orders.csv}}.",
        ],
    },
]
