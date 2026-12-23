"""Verilume homepage texts in Turkish (see build-site.py)."""

T = {
    "title": "Verilume — dev dosyalar ve çok sayıda küçük dosya koleksiyonları için kullanımı kolay bir düzenleyici, denetlenebilir veri onarımıyla",
    "description": "Verilume, BigText üzerine kurulmuş yerel öncelikli bir masaüstü düzenleyici ve betiklenebilir CLI'dır: 1–50 GB dosyalar, günlük metinler ve çok sayıda küçük dosya içeren çalışma alanları için kullanımı kolay bir düzenleyici; kayıt anahtarıyla denetlenebilir onarım, denetim defteri, günlük adli incelemesi ve yapay zekâ aracıları için salt okunur MCP geçidi eklidir.",
    "og_title": "Verilume — dev dosyalar ve çok sayıda küçük dosya koleksiyonları için kullanımı kolay bir düzenleyici ve denetlenebilir onarım",
    "skip": "İçeriğe geç",
    "nav": ["İş akışları", "Motor", "Başlangıç", "Sorular"],
    "h1": "Dev dosyalar ve çok sayıda küçük dosya koleksiyonları için kullanımı kolay, denetlenebilir veri onarımlı bir düzenleyici.",
    "sub": "Verilume, BigText'in dev dosya motorunu 1–50 GB dosyalar, günlük metin, Markdown, JSON, CSV ve kod için geliştirir ve çok sayıda küçük dosya içeren klasörler için Workspace / Corpus modunu ekler: kalıcı bir manifest, paralel derlem araması, istatistikler ve çok dosyalı işlemler. Kayıt anahtarıyla onarım, denetim defterleri, günlük adli incelemesi ve yapay zekâ aracıları için sınırlı MCP geçidi içerir. Windows, Linux ve macOS için ücretsiz ve açık kaynak.",
    "lead": "Verilume yerel dosyalar için eksiksiz bir düzenleyici ve denetlenebilir veri onarımı tezgâhıdır: 10–50 GB dosyalar akıcı kalır, küçük dosyalar anında açılır ve Workspace / Corpus araçları çok sayıda küçük dosya içeren büyük klasörleri dizinler, paralel arar, klasörleri karşılaştırır, yinelenenleri bulur ve toplu adlandırır. Kayıt anahtarıyla denetlenebilir onarım, yalnızca ekleme yapan denetim defteri, şema kayması kontrolleri, günlük inceleme vakaları ve aracılar için redakte edilmiş salt okunur MCP geçidi içerir. Siz istemedikçe dosyalarınız makinenizde kalır.",
    "cta": "Başlayın",
    "cta2": "GitHub'da kaynak kodu",
    "note": "Community Edition · MIT · Windows · Linux · macOS · Rust · BigText üzerine teşekkürle kuruldu",
    "demo_alt": "Verilume 50 GB'lık bir günlük dosyasını anında açar, sonuna ve ortasına atlar, düzenli ifadeyle "
    "arar ve büyüyen bir günlüğü izler.",
    "stats": [
        ("50 GB", "dosyaları RAM'e yüklemeden açma"),
        ("~4 GB/s", "önbellekteki dosyalarda düz metin ve düzenli ifade araması"),
        ("~110 MB", "50 GB'lık dosya açıkken bellek"),
        ("%100 yerel", "telemetri yok; redakte edilmiş, salt okunur aracı erişimi"),
    ],
    "audience_h2": "Verilume kimler için",
    "audience": [
        [
            "YZ veri ve değerlendirme ekipleri",
            "JSONL eğitim veya değerlendirme kümelerini doğrulayıp onarın, şema kaymasını yakalayın ve her düzeltmeyi yeniden oynatılabilir bir defterle kanıtlayın."
        ],
        [
            "Veri hizmetleri ve etiketleme ekipleri",
            "Teslimden önce çıktıları denetleyin, toplu kaynak bilgisini koruyun ve incelenebilir Markdown kanıtları dışa aktarın."
        ],
        [
            "SRE, destek ve olay müdahalesi",
            "Birkaç GB'lık günlükleri yerelde inceleyin, zaman aralıklarını karşılaştırın, vaka dosyalarını toplayın ve yalnızca redakte edilmiş bulguları paylaşın."
        ],
        [
            "Veri mühendisleri, dev dosya ve derlem kullanıcıları",
            "10–50 GB dosyaları beklemeden açın, arayın ve düzenleyin ya da çok sayıda küçük dosya içeren klasörleri dizinleyip arayın; UltraEdit veya EmEditor iş akışlarını ücretsiz, açık kaynak bir düzenleyiciyle değiştirin."
        ],
        [
            "Günlük düzenleyici kullanıcıları ve küçük dosya ekipleri",
            "Küçük dosyalar da rahat: çoklu imleç, düzenli ifadeyle Tümünü Değiştir, sözdizimi renklendirme, Markdown önizlemesi, diff, hex görünümü, makrolar ve çalışma alanı; ayrıca çok sayıda küçük dosyada toplu karşılaştırma, yinelenen arama, adlandırma ve değiştirme."
        ]
    ],
    "features_h2": "Verilume tezgâha ne getiriyor",
    "features_intro": "1–50 GB dosyalar, çok sayıda küçük dosya içeren çalışma alanları ve denetlenebilir veri onarımı için eksiksiz bir masaüstü düzenleyici ve yerel tezgâh — yalnızca adı değiştirilmiş bir metin düzenleyici değil.",
    "features": [
        [
            "Kayıt anahtarıyla denetlenebilir onarım",
            "validate, schema, shapediff ve keydiff hatalı kayıtları, alan kaymasını ve derlem değişimlerini bulur. repair yalnızca hedef kayıtları değiştirir; ilgisiz baytları, boşlukları, kaçışları ve anahtar sırasını dokunmadan bırakır."
        ],
        [
            "Defterle doğrulama, geri alma ve yeniden oynatma",
            "Her yazma önceki değerleri yalnızca ekleme yapan bir deftere kaydeder. Düzeltmelerin indiğini doğrulayın, geri alın veya yeniden oynatın, kampanya turlarını birleştirin ve ledger --files ile kayma ya da eksik dosyaları saptayın."
        ],
        [
            "YZ çağı veri incelemesi",
            "JSONL, CSV/TSV, Parquet, Arrow, SQLite, SQL dökümleri ve günlüklerle doğrudan çalışın: biçimi doğrulayın, alan sorgulayın, pivot yapın, birleştirin, filtreleyin ve üst verilere bakın — dosya yüklemeden."
        ],
        [
            "Günlük adli incelemesi ve araştırma vakaları",
            "Büyüyen günlükleri izleyin, zamana göre atlayın, iki aralığı karşılaştırın, ileti kalıplarını gruplayın, izleri çözümleyin ve kanıtları bir .bigtext-case içinde toplayıp Markdown olay raporu dışa aktarın."
        ],
        [
            "YZ aracıları için sınırlı bir geçit",
            "verilume-cli mcp yerel stdio üzerinden salt okunur araçlar sunar: kök dizin sınırı, redaksiyon, sonuç sınırları ve yeni bir dosyaya açıkça izin verilmedikçe yazma aracı yok."
        ],
        [
            "Dev dosyalar ve çok sayıda küçük dosya koleksiyonları için eksiksiz düzenleyici",
            "Küçük dosyalar anında açılır, 10–50 GB dosyalar akıcı kalır: piece-table düzenleme, 4 GB/s arama, düzenli ifadeyle Tümünü Değiştir, çoklu imleç, sütun modu, sıralama, sözdizimi renklendirme, diff, hex görünümü ve makrolar. workspace index / search / stats; çok sayıda küçük dosya içeren klasörler için kalıcı manifest, sınırlı paralel derlem araması ve özet istatistikleri ekler; yanında toplu değiştirme, klasör karşılaştırma, yinelenen arama ve adlandırma bulunur."
        ],
        [
            "Güvenli kayıt ve çökme kurtarma",
            "Kayıtlar geçici bir dosyaya akıtılır, fsync yapılır ve özgün dosya atomik olarak değiştirilir. İsteğe bağlı .bak yedekleri ve kurtarma günlüğü, çökme veya elektrik kesintisinden sonra kaydedilmemiş düzenlemeleri korur."
        ],
        [
            "Yapılandırılmış tablolar ve SQL dökümleri",
            "CSV/TSV dosyalarını tablo olarak açın: yerinde düzenleme, istatistik, pivot ve birleştirme. Bir veritabanını geri yüklemeden mysqldump, pg_dump veya SQLite dökümlerinden tabloları çıkarın."
        ],
        [
            "Markdown incelemesi ve raporlar",
            "Markdown'ı kaynağın yanında önizleyin, vurgulayın; arama sonuçlarını, günlük karşılaştırmalarını, tabloları ve inceleme vakalarını inceleme ve devir için Markdown'a dönüştürün."
        ],
        [
            "İsteğe bağlı YZ, varsayılan olarak kapalı",
            "Ctrl+K bir isteği yerel Verilume adımlarına dönüştürür. Model kısa bir dosya profili ve kısa adım sonuçları alır, asla tüm dosyayı almaz. Bulut API'si ya da yerel Ollama, LM Studio veya llama.cpp kullanın."
        ],
        [
            "Paylaşmadan önce redakte edin",
            "Share safely ve verilume-cli redact belirteçleri, parolaları, çerezleri, API anahtarlarını ve e-posta adreslerini gizler; makineden çıkanı tam olarak önizler."
        ],
        [
            "Community ve Pro sürümleri",
            "Bu depodaki Community Edition ücretsizdir ve MIT lisanslıdır. Pro; panolar, kampanya mutabakatı, CI doğrulaması ve MCP onayları için özel bir Quality & Repair Studio'dur."
        ]
    ],
    "gallery_h2": "Tezgâha bir bakış",
    "gallery": {
        "search": "10 GB'lık günlükte düzenli ifadeyle tümünü bulma: 4 sn'de 166 eşleşme (2,5 GB/s).",
        "compare": "İki 48 MB günlüğü karşılaştırma: farklar 0,04 sn'de bulundu.",
        "hex": "10 GB'lık dosyanın ortasında, 0x140000000 konumunda hex görünümü.",
        "json": "Açık tema: JSON renklendirme, bölünmüş görünüm ve yer imleri.",
    },
    "how_h2": "Verilume nasıl kuruldu",
    "how_intro": "Ürünü dört kural şekillendirir: yerel işleme, kanıtlanabilir değişiklikler, akış ölçeği ve YZ "
    "üzerinde insan denetimi.",
    "how": [
        ("Yerel önce, telemetri yok", "Dosyalar yerinde işlenir. Ağ yalnızca istediğiniz güncelleme denetimleri, "
         "açtığınız uzak dosyalar veya açıkça yapılandırdığınız bir YZ sağlayıcısı için kullanılır."),
        ("Kör değiştirme değil, kanıtlanabilir değişiklikler", "Onarım kayıtları anahtarla hedefler, dokunulmayan "
         "baytları korur, önceki değerleri deftere yazar ve doğrulama, geri alma, yeniden oynatma ve kayma "
         "denetimlerini destekler."),
        ("Altta akışlı motor", "Seyrek satır dizini, belleğe eşlenmiş veya blok blok okumalar ve atomik kayıtlar; "
         "dev dosyaları sabit bellek kullanımıyla açma, arama, düzenleme ve onarmaya olanak verir."),
        ("Sınırları olan aracılar", "MCP; kök sınırı, redaksiyon ve sonuç sınırları olan yerel bir stdio sürecidir. "
         "Yazma işlemleri açıkça izin verilmedikçe gizlenir ve yeni dosyalarla sınırlıdır."),
    ],
    "perf_h2": "Performans temeli",
    "perf_intro": "Verilume, BigText 0.14.0 temelinde Windows 11'de işletim sistemi önbelleğindeki 1–50 GB "
    "dosyalarla ölçülen akış motorunu devralır; Verilume'a özel kıyaslamalar hazırlanmaktadır. Yöntem ve raporlar:",
    "perf_cols": ("Görev", "Sonuç"),
    "perf": [
        ("1–50 GB dosya açma → ilk ekran", "çizim 22–26 ms; yaklaşık 0,1 sn'de ekranda"),
        ("50 GB dosyada bir satıra atlama", "2 ms'nin altında"),
        ("Satır dizinini kurma", "4,4–5,3 GB/s"),
        ("Düz metin ve basit düzenli ifade araması", "4,0–5,0 GB/s"),
        ("10 GB dosyada tümünü değiştirme", "en yüksek bellek 47–63 MB"),
        ("50 GB dosya açıkken bellek", "108 MB"),
    ],
    "dl_h2": "Verilume'u edinin",
    "dl_intro": "Community Edition ücretsizdir ve MIT açık kaynaklıdır. Hesap yok, telemetri yok. Henüz bir Verilume "
    "ikili sürümü yok; aşağıdan kaynak koddan derleyin.",
    "dl_pending": "Aşağıda planlanan sürüm dosyaları listelenmiştir. BigText'in resmî sürümleri Erkinbek/bigtext "
    "projesinde mevcuttur; Verilume kurulum dosyaları ve paket yöneticisi bağlantıları ilk Verilume sürümüyle "
    "açılacaktır.",
    "dl": [
        ("Windows 10 / 11", "Explorer entegrasyonlu planlanan kurulum dosyası ve taşınabilir ZIP. Gelecekteki "
         "Verilume derlemeleri imzasız olacak; SmartScreen Daha fazla bilgi → Yine de çalıştır isteyebilir.",
         [("Kurulum (.exe)", "verilume-setup-windows-x64.exe"), ("Taşınabilir (.zip)", "verilume-windows-x64.zip")]),
        ("Linux x64", "Planlanan AppImage ve Debian/Ubuntu .deb paketleri; ileride daha fazla biçim ve paket kanalı "
         "gelecek.",
         [("AppImage", "verilume-linux-x64.AppImage"), (".deb", "verilume-linux-x64.deb")]),
        ("macOS", "Apple Silicon ve Intel uygulamaları planlanıyor. Henüz noter onaylı değil; gelecekteki "
         "derlemeler Gizlilik ve Güvenlik bölümünde olağan onayı gerektirir.",
         [("Apple Silicon", "verilume-macos-arm64.app.zip"), ("Intel", "verilume-macos-x64.app.zip")]),
    ],
    "dl_all": "Tüm sürümler ve sürüm notları",
    "dl_pm": "Paket yöneticileri (planlanıyor)",
    "dl_pm_scoop": "Windows, Scoop ile (planlanıyor):",
    "dl_pm_brew": "macOS ve Linux, Homebrew ile (planlanıyor):",
    "dl_pm_aur": "Arch Linux, AUR üzerinden (planlanıyor):",
    "dl_source": "Kaynak koddan derleme",
    "dl_source_text": "rustup.rs'den Rust'ı kurun, ardından çalıştırın:",
    "dl_source_text2": "Kaynak koddan derleme:",
    "faq_h2": "Sık sorulan sorular",
    "faq": [
        ("Verilume BigText'in bir çatalı mı?",
         "Evet, teşekkürle. Erkin Pardayev ve katkıcıların yarattığı BigText; dev dosya motorunu, GUI kabuğunu, komut "
         "çerçevesini ve düzenleyici temelinin büyük kısmını sağlar. Verilume kendi ürün yönüne sahip bağımsız bir "
         "çataldır; BigText github.com/Erkinbek/bigtext altında ayrı bir proje olarak kalır."),
        ("Verilume BigText'ten nasıl farklı?",
         "Verilume dev dosya düzenleyicisini ve günlük görüntüleyicisini temel olarak korur; çok sayıda küçük dosya "
         "için Workspace / Corpus modu (kalıcı manifest, paralel arama ve istatistikler), kayıt anahtarıyla onarım, "
         "doğrula/geri al/yeniden oynat destekli yalnızca ekleme defteri, şema ve biçim kontrolleri, salt okunur MCP "
         "geçidi, inceleme vakaları, Markdown raporları ve YZ çağı veri kalitesine yönelik bir yol haritası ekler. "
         "BigText'in adı değiştirilmiş bir kopyası değildir."),
        ("Verilume kimler için?",
         "YZ veri ve değerlendirme ekipleri, veri hizmetleri ve etiketleme ekipleri, SRE ve olay müdahale uzmanları, "
         "veri mühendisleri, büyük küçük dosya koleksiyonlarını yöneten ekipler ve 10–50 GB dosyalar için tam ve hızlı "
         "bir düzenleyiciye ihtiyaç duyan herkes için."),
        ("Denetlenebilir onarım nasıl çalışır?",
         "validate, schema, shapediff ve keydiff sorunları bulur ve yamalar üretir. repair bunları hedef kayıtlara "
         "uygular, ilgisiz baytları yeniden yazmaz. Defter önceki değerleri saklar; böylece değişiklikleri doğrulayıp "
         "geri alabilir veya yeniden oynatabilir ve sonraki kaymayı saptayabilirsiniz."),
        ("Verilume UltraEdit veya EmEditor'un yerini tutar mı?",
         "Dev dosya düzenlemede evet: 4 GB/s arama, düzenli ifadeyle tümünü değiştirme, çoklu imleç, sütun modu, "
         "sıralama, sözdizimi renklendirme, diff, hex görünümü, makrolar ve güvenli kayıt; ücretsiz ve açık kaynak. "
         "Eklenti pazarı yoktur; odak büyük dosyalar, veri onarımı ve yerel incelemedir."),
        ("Verilume verilerimi YZ hizmetlerine gönderir mi?",
         "Varsayılan olarak hayır. Bir sağlayıcı seçene kadar YZ kapalıdır. İstek yerel Verilume adımlarına dönüşür; "
         "sağlayıcıya Share safely redaksiyonundan sonra yalnızca kısa bir dosya profili ve kısa adım sonuçları gider. "
         "Yerel modeller her şeyi makinenizde tutar. MCP sunucusu yerel stdio kullanır, varsayılan olarak salt "
         "okunurdur ve seçilen kök dizinle sınırlıdır."),
        ("Neyi ücretsiz, neyi Pro?",
         "Bu depodaki Community Edition MIT açık kaynaklıdır. Pro; panolar, kampanya mutabakatı, CI doğrulaması ve "
         "MCP onay iş akışları için ayrı özel bir üründür; Community kodunu kapatmaz veya kaldırmaz."),
        ("İkili dosyalar çıktı mı?",
         "Henüz değil. Şimdilik cargo ile kaynak koddan derleyin. Kurulum dosyaları, paket yöneticisi kanalları ve ilk "
         "Verilume sürümü sonraki paketleme adımında yayımlanacak; BigText'in resmî ikili dosyaları üst projede "
         "mevcut."),
    ],
    "privacy": "Gizlilik ve yerel sınırlar",
    "privacy_items": [
        "Telemetri ve hesap yok: Verilume kullanım istatistiği veya çökme raporu toplamaz.",
        "Güncelleme denetimleri yalnızca siz istediğinizde ya da otomatik denetimi açtıysanız günde bir kez olur; "
        "GitHub'a yalnızca sürüm gönderilir.",
        "Uzak dosyalar ve YZ sağlayıcıları yalnızca yapılandırdığınızda veya açtığınızda kullanılır. Buluta giden YZ "
        "metni redakte edilir, varsayılan olarak soru başına 16 KB ile sınırlanır ve ilk kullanımdan önce önizlenir; "
        "yerel modeller makinenizde, API anahtarları sistem anahtarlığında kalır.",
        "MCP geçidi yerel stdio kullanır, yolları seçilen kökle sınırlar, sonuçları redakte eder ve varsayılan olarak "
        "yazma araçlarını göstermez.",
    ],
    "made_by": "Yapan",
    "license": "MIT lisansı",
    "lang_label": "Dil",
    "nf_title": "Sayfa bulunamadı",
    "nf_text": "Bu sayfa mevcut değil.",
    "nf_home": "Verilume ana sayfasına git",
    "credit": "Verilume Community Edition, Erkin Pardayev'in BigText'inin bağımsız bir çatalıdır; BigText "
    "katkıcılarına teşekkürler. MIT lisanslıdır.",
}
