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
    {
        "slug": "fix-garbled-gbk-big5-text",
        "title": "Bir dosyadaki GBK, Big5 veya GB18030 bozuk metni düzeltme — Verilume",
        "description": "GBK, GB18030 veya Big5 ile kaydedilmiş bir dosya bozuk metin (mojibake) olarak açılır. Dosyayı doğru "
                       "kodlamayla yeniden açın, içinde arayın ve düzenleyin, UTF-8 bir kopya kaydedin. Ücretsiz; Windows, "
                       "Linux ve macOS için.",
        "h1": "Bir dosyadaki GBK, Big5 veya GB18030 bozuk metni düzeltme",
        "card": "Çince metin mi bozuk görünüyor? Dosyayı gerçek kodlamasıyla yeniden açın, içinde arayıp düzenleyin ve "
                "UTF-8 bir kopya kaydedin.",
        "intro": [
            "GBK (GB2312'yi de kapsar), GB18030 veya Big5 ile kaydedilmiş bir dosya — Çin sitesinden bir indirme, bir "
            "Windows sunucusunun logu, eski bir araçtan çıkmış bir CSV — UTF-8 tahmin eden bir düzenleyicide bozuk metin "
            "(mojibake) olarak açılır. Baytlar sağlamdır; yalnızca dosyanın okunduğu kodlama yanlıştır.",
            "Verilume bir dosyayı açarken GBK, GB18030 ve Big5 kodlamalarını algılar ve kodlamayı elle seçmenize izin "
            "verir. Yalnızca ekranda görüneni çözer; bu yüzden GBK kodlamalı birkaç gigabaytlık log, UTF-8 olan kadar "
            "hızlı açılır ve aranır, temiz UTF-8 kopya ise dosya belleğe yüklenmeden kaydedilir.",
        ],
        "steps": [
            ("Dosyayı açın", ".log, .csv, .txt veya .sql dosyasını Dosya → Aç ile açın ya da pencereye sürükleyin. Alt "
             "durum çubuğundaki kodlama adına bakın: metin bozuk görünüyorsa ve çubuk UTF-8 ya da ISO-8859-1 diyorsa, "
             "sorun bu varsayımdır. Adın yanındaki sayaç, bazı bayt dizilerinin çözülemediğini bildirir."),
            ("Gerçek kodlamayı seçin", "Durum çubuğundaki kodlama adına tıklayın ve GBK (GB2312'yi de okur), GB18030 ya "
             "da Big5 seçin — aynı liste Dosya → Kodlamayla yeniden aç içindedir. Metin, dosyaya dokunulmadan yerinde "
             "yeniden çözülür. Shift-JIS, EUC-KR, KOI8-R, Windows-1251/1252 ve ISO-8859-1 aynı menüdedir; “Otomatik "
             "algıla (unut)” varsayıma geri döner."),
            ("Arayın, düzenleyin ve kaydedin", "{{Ctrl+F}}, değiştirme, düzenleme ve {{Ctrl+S}} eski kodlamada çalışır: "
             "arama, okunan her pencereyi bir kez çözer ve her eşleşmeyi tam baytlarına geri eşler; böylece ikinci "
             "baytı ASCII harfi olan bir Big5 karakteri asla başka bir karakterin içinde aranmaz. Kaydederken dosya, "
             "yeniden açıldığı kodlamayla yazılır."),
            ("UTF-8 bir kopya çıkarın", "Dosya → Kodlamayla kaydet → UTF-8 (ya da BOM'lu UTF-8) her zaman Başka Kaydet "
             "üzerinden geçer ve aslı bozulmadan UTF-8 yeni bir dosya yazar. Aynı menü, bir aracın ihtiyaç duyduğu "
             "UTF-16 LE/BE ya da herhangi bir eski kodlamayı (GBK, Big5, Shift-JIS…) da yazar. Hedefin gösteremediği "
             "karakterler {{?}} olarak yazılır ve iletide sayılır."),
        ],
        "tips": [
            "SSH üzerinden açılan GBK, GB18030 veya Big5 bir dosya sunucudan istenmek yerine yerelde aranır; yanıt "
            "diskteki dosyanınkiyle aynıdır.",
            "Terminalde {{verilume-cli stats FILE}} algılanan kodlamayı ({{encoding: GBK}}) satırlarla ve satır "
            "sonlarıyla birlikte bildirir; {{verilume-cli replace -r DIR --in-place}} her dosyayı kendi kodlamasında "
            "okur.",
            "Çince bir Windows'tan gelen zip dosyaları gerçek adlarıyla açılır: UTF-8 işareti olmadan GBK ile yazılmış "
            "adlar algılanır ve açılan sekme doğru adı alır.",
        ],
    },
    {
        "slug": "replace-text-in-many-files",
        "title": "Birçok dosyada metin arama ve değiştirme — Verilume",
        "description": "Metni birçok dosyada tek seferde değiştirin: hangi dosyalara ve kaç eşleşmeye dokunulacağını önce "
                       "görün, adla süzün, bir .bak kopyası tutun ve her dosyayı atomik bir yeniden adlandırmayla yazın. "
                       "Ücretsiz; Windows, Linux ve macOS için.",
        "h1": "Birçok dosyada metin arama ve değiştirme",
        "card": "Bir değiştirmenin hangi dosyalara ve kaç eşleşmeye ulaşacağını önce görün ve yalnızca seçtiklerinizi "
                "güvenle yeniden yazın.",
        "intro": [
            "Eski bir alan adını, yanlış duyulmuş bir adı ya da adı değişen bir paketi yüzlerce log, yapılandırma veya "
            "kaynak dosyasında düzeltmek bir sed döngüsüyle zahmetlidir: yanlış yazılmış bir desen tüm dosyaların üzerine "
            "yazar ve hiçbir şey önce neyin değişeceğini listelemez.",
            "Verilume'un Dosyalarda değiştir penceresi bir klasörde, Ara ile aynı seçeneklerle — büyük/küçük harf, "
            "düzenli ifade, harf durumunu koru — arar, önce her dosyanın eşleşmelerini sayar ve yalnızca işaretli "
            "bıraktığınız dosyaları yeniden yazar. Her dosya yanında bir geçici dosyadan geçer ve tek bir atomik yeniden "
            "adlandırmayla yerine konur; yarıda duran bir çalıştırma her dosyayı ya tam eski haliyle ya da tam yazıldığı "
            "haliyle bırakır.",
        ],
        "steps": [
            ("Dosyalarda değiştir'i açın", "{{Ctrl+Alt+H}} tuşuna basın ya da Arama → Dosyalarda değiştir… seçin. Kenar "
             "çubuğunda bir klasör açıksa yolu kendiliğinden dolar; değilse yazın ya da Gözat… kullanın. Neyin aranacağını "
             "ve yerine ne yazılacağını girin. Büyük/küçük harf duyarlı ya da Düzenli ifade (doğrusal zaman) seçin; "
             "yeni metnin eşleşmenin büyük/küçük harf düzenini izlemesi için Harf durumunu koru'yu işaretleyin; yeni "
             "metinde {{$1}} deseninizdeki bir grubu temsil eder."),
            ("Dosyaları sınırlayın", "Dosya adları alanına bir maske yazın ({{*.log *.txt}}, boş her dosya demektir), "
             "Hariç alanına atlanacak adları ya da maskeleri yazın ({{node_modules; *.min.js}}). Tüm ağacı dolaşmak için "
             "Alt klasörleri dahil et'i, yeniden yazılan her dosyanın yanında {{file.bak}} bırakmak için .bak kopyası "
             "tut'u işaretli bırakın; sonraki bir çalıştırma o kopyaları atlar."),
            ("Önce önizleyin", "Önizleme tuşuna basın. Klasör arka planda aranır ve pencere her dosyayı eşleşmeleriyle "
             "ve kaç eşleşmesi olduğuyla listeler: {{3 dosyada 12 eşleşme}}. Henüz hiçbir şey yazılmadı. Bir dosyayı "
             "olduğu gibi bırakmak için işaretini kaldırın; burada kaydedilmemiş değişikliklerle açık olan bir dosya "
             "işaretlenir ve dışarıda kalır, çünkü kaydedilmesi değiştirmenin üzerine yazar."),
            ("Bu dosyalarda değiştir", "Bu dosyalarda değiştir tuşuna basın. İşaretli her dosya kendi kodlamasında "
             "okunur, yanında geçici bir dosyaya yazılır ve tek bir yeniden adlandırmayla değiştirilir; o dosyaları "
             "gösteren sekmeler yeniden yüklenir. Sonuç, yazılan dosyaları eşleşmeleriyle ve değişmeden bırakılanları "
             "nedeniyle adlandırır: metin değil, döndürülmüş bir .gz gibi bir arşiv, salt okunur, ya da çalıştırma "
             "sırasında başka bir program değiştirdi. İptal, uzun bir çalıştırmayı durdurur."),
        ],
        "tips": [
            "Çift listesi olarak saklanan bir düzeltme Arama → Çift listesiyle değiştir… üzerinden gider: her satır "
            "{{FIND<TAB>WITH}} ya da {{FIND=>WITH}} biçimindedir, tüm çiftler tek geçişte aranır ve liste yukarıdan "
            "aşağıya okunur.",
            "Zaten açık dosyalar için Arama → Tümünü her sekmede değiştir, düzenlemeye açık her sekmede sırayla aynısını "
            "yapar; her sekmede kendi geri alma adımı olur.",
            "Betiklerde {{verilume-cli grep -r DIR PATTERN}} arar, {{verilume-cli replace -r DIR --in-place --bak}} bir "
            "klasörde aynı kurallarla değiştirir: maskeler, dışlama kuralları ve dosya başına atomik bir yeniden "
            "adlandırma.",
        ],
    },
    {
        "slug": "compare-two-large-files",
        "title": "İki büyük dosyayı belleğe yüklemeden karşılaştırma — Verilume",
        "description": "Birkaç gigabaytlık iki metin dosyasını akışlı bir diff ile karşılaştırın: F7 ile her farkta "
                       "gezinin, yan yana okuyun, zaman damgalarını yoksayın, unified diff kaydedin ve yama uygulayın. "
                       "Ücretsiz; Windows, Linux ve macOS için.",
        "h1": "İki büyük dosyayı belleğe yüklemeden karşılaştırma",
        "card": "İki dev dosyayı saniyeler içinde karşılaştırın, farklar arasında gezinin ve standart bir unified diff "
                "kaydedin.",
        "intro": [
            "Birkaç gigabaytlık iki dosyada diff saatler sürebilir; ikisini de bellekte tutan bir düzenleyici ise "
            "makineyi takasa sürükleyip dondurur. İki dosyanın büyük kısmı aynıdır; iş, değişen o birkaç satırı "
            "bulmaktır.",
            "Verilume'un Şununla karşılaştır… özelliği iki dosyayı sınırlı bellekle akış halinde okur ve aynı bölümleri "
            "bellek hızında atlar: iki satırı değişmiş 1 GB ile 1 GB yaklaşık 0,6 s sürer ve 2 MB bellek kullanır. "
            "Farklar bir panelde listelenir, kaydırma çubuğunda işaretlenir ve yan yana gösterilir.",
        ],
        "steps": [
            ("İki dosyayı açın", "Bir dosyayı açın, sonra Dosya → Karşılaştırma → Şununla karşılaştır… seçip diğerini "
             "seçin. Aynı menüdeki Sekmeyle karşılaştır ▸ başka bir açık sekmeyi kullanır, A↔B değiştir ise A ile B'yi "
             "takas eder. Hiç dosya açık değilse İki metni karşılaştır… iki metin yapıştırmanıza ya da her tarafa bir "
             "dosya seçmenize izin verir."),
            ("Farklar arasında gezinin", "Karşılaştırma paneli her farkı listeler: oraya atlamak için birine tıklayın ya "
             "da sonraki ve önceki için {{F7}} / {{Shift+F7}} tuşlarına basın. Farklar dikey kaydırma çubuğunda "
             "işaretlenir; böylece 50 GB'lık bir dosyada nerede yığıldıklarını görürsünüz. Diğer dosyayı belgenin yanında "
             "okumak için Yan yana karşılaştır'ı açın (panelde ya da Görünüm → Pencere → Yan yana karşılaştır): silinen "
             "satırlar − ile kırmızı, eklenenler + ile yeşil, bir satırın değişen kısmı daha parlak olur ve iki panel "
             "birlikte kayar."),
            ("Gürültüyü yoksayın", "Panelin Yoksay: satırında boşluklar, büyük/küçük harf ya da zaman damgalarını "
             "işaretleyin veya kimlikler ve süreler için bir maske düzenli ifadesi yazın, sonra Yeniden çalıştır'a "
             "basın. {{verilume-cli diff}} aynı anahtarları -w, -i, -t ve --mask olarak alır. Kaydedilmemiş değişiklikler "
             "olduğu gibi karşılaştırılır; Kaydedilmiş dosyayla karşılaştır son kaydetmeden beri neyin değiştiğini, "
             "Yedekle (.bak) karşılaştır ise son kaydetmenin neyi değiştirdiğini gösterir."),
            ("Sonucu kaydedin ya da uygulayın", ".diff olarak kaydet… bir inceleme ya da yama için standart bir unified "
             "diff yazar (3 satır bağlam, akış halinde, her boyutta). Birini uygulamak için dosyayı açın ve Dosya → "
             "Denetim ve onarım → Yama uygula… seçin: yama tek bir geri alma adımı olarak uygulanır, bir blok yalnızca "
             "tek bir yerde eşleşiyorsa 4.096 satıra kadar uzakta bulunur ve yerleştirilemeyen bloklar listelenir."),
        ],
        "tips": [
            "İkili dosyalar cmp gibi bayt bayt karşılaştırılır, hex görünümünde yan yana ve farklı baytlar işaretli "
            "olarak; Dosya → Karşılaştırma → İkili dosyaları karşılaştır… bunu başlatır ya da bir dosya ikili "
            "göründüğünde Şununla karşılaştır… buna geçer. {{verilume-cli diff-bytes A B -l}} konumları listeler.",
            "{{verilume-cli diff A B -q}} yalnızca dosyaların farklı olup olmadığını söyler, --words değişen bir satırda "
            "yer değiştiren sözcükleri işaretler, -U N bağlamı belirler ve -o OUT diff'i bir dosyaya yazar.",
            "Bütün klasörler için Dosya → Karşılaştırma → Klasörleri karşılaştır… ({{Ctrl+Alt+D}}) iki klasörün "
            "ayrıştığı adları listeler, boyutları baytlardan önce netleştirir; {{Ctrl+Alt+U}} yinelenen dosyaları bulur.",
        ],
    },
]
