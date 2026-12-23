"""Verilume homepage texts in Uzbek (see build-site.py)."""

T = {
    "title": "Verilume — ulkan fayllar va ko'p sonli kichik fayllar uchun qulay muharrir, isbotlanadigan ma'lumot tuzatish bilan",
    "description": "Verilume — BigText asosida qurilgan mahalliy ish stoli muharriri va skript CLI: 1–50 GB fayllar, kundalik matn va ko'p sonli kichik fayllar ish maydonlari uchun qulay muharrir; kalit bo'yicha isbotlanadigan tuzatish, audit jurnali, log forensikasi va AI agentlari uchun faqat o'qish MCP shlyuzi bilan.",
    "og_title": "Verilume — ulkan fayllar va ko'p sonli kichik fayllar uchun qulay muharrir, isbotlanadigan tuzatish bilan",
    "skip": "Asosiy mazmunga o'tish",
    "nav": ["Ish jarayonlari", "Dvigatel", "Boshlash", "Savollar"],
    "h1": "Ulkan fayllar va ko'p sonli kichik fayllar uchun qulay, isbotlanadigan ma'lumot tuzatishli muharrir.",
    "sub": "Verilume BigText'ning ulkan fayl dvigatelini 1–50 GB fayllar, kundalik matn, Markdown, JSON, CSV va kod uchun rivojlantiradi va ko'p sonli kichik fayllar papkalari uchun Workspace / Corpus rejimini qo'shadi: doimiy manifest, parallel korpus qidiruvi, statistika va ko'p faylli amallar. Kalit bo'yicha tuzatish, audit jurnallari, log forensikasi va AI agentlari uchun chegaralangan MCP shlyuzi o'z ichiga oladi. Bepul va ochiq kodli, Windows, Linux va macOS uchun.",
    "lead": "Verilume mahalliy fayllar uchun to'liq muharrir va isbotlanadigan ma'lumot tuzatish ish stolidir: 10–50 GB fayllar silliq qoladi, kichik fayllar darhol ochiladi, Workspace / Corpus vositalari esa kichik fayllar solingan katta papkalarni indekslaydi, parallel qidiradi, papkalarni solishtiradi, dublikatlarni topadi va to'plamda nomlaydi. Ichida kalit bo'yicha isbotlanadigan tuzatish, faqat qo'shiladigan audit jurnali, sxema siljishi tekshiruvlari, log tekshiruv ishlari va agentlar uchun tozalangan faqat o'qish MCP shlyuzi bor. Siz aytmasangiz, fayllar kompyuteringizda qoladi.",
    "cta": "Boshlash",
    "cta2": "GitHub'da manba kodi",
    "note": "Community Edition · MIT · Windows · Linux · macOS · Rust · BigText asosida, minnatdorchilik bilan",
    "demo_alt": "Verilume 50 GB log faylini darhol ochadi, oxiri va o'rtasiga sakraydi, muntazam ifoda bilan "
    "qidiradi va o'sib borayotgan logni kuzatib boradi.",
    "stats": [
        ("50 GB", "fayllarni xotiraga yuklamasdan ochish"),
        ("~4 GB/s", "keshdagi fayllarda oddiy va regex qidiruv"),
        ("~110 MB", "50 GB fayl ochiq turganda xotira"),
        ("100% mahalliy", "telemetriya yo'q; tozalangan, faqat o'qish agent ruxsati"),
    ],
    "audience_h2": "Verilume kimlar uchun",
    "audience": [
        [
            "AI ma'lumot va baholash jamoalari",
            "JSONL o'quv va baholash to'plamlarini tekshiring va tuzating, sxema siljishini toping, har bir tuzatishni qayta ijro etiladigan jurnal bilan isbotlang."
        ],
        [
            "Ma'lumot xizmatlari va belgilash jamoalari",
            "Topshirishdan oldin natijalarni tekshiring, partiya kelib chiqishini saqlang va ko'rib chiqish mumkin bo'lgan Markdown dalillarini eksport qiling."
        ],
        [
            "SRE, qo'llab-quvvatlash va hodisa javobi",
            "Bir necha GB loglarni mahalliy tekshiring, vaqt oralig'larini solishtiring, ish fayllarini yig'ing va faqat tozalangan xulosalarni ulashing."
        ],
        [
            "Ma'lumot muhandislari, ulkan fayl va korpus foydalanuvchilari",
            "10–50 GB fayllarni kutmasdan oching, qidiring va tahrirlang yoki ko'p sonli kichik fayllar papkalarini indekslab qidiring; UltraEdit yoki EmEditor ish jarayonlarini bepul ochiq kodli muharrir bilan almashtiring."
        ],
        [
            "Kundalik muharrir foydalanuvchilari va kichik fayl jamoalari",
            "Oddiy matn, Markdown, JSON, CSV va kod fayllari ham qulay: ko'p kursor, regex almashtirish, sintaksis ajratish, Markdown ko'rinishi, diff, hex ko'rinish, makrolar va ish maydoni; qo'shimcha ravishda ko'p kichik fayllarda to'plamli solishtirish, dublikat topish, nomlash va almashtirish."
        ]
    ],
    "features_h2": "Verilume ish stoliga nima qo'shadi",
    "features_intro": "1–50 GB fayllar, ko'p sonli kichik fayllar ish maydonlari va isbotlanadigan ma'lumot tuzatish uchun to'liq ish stoli muharriri va mahalliy ish stoli — shunchaki nomi o'zgartirilgan matn muharriri emas.",
    "features": [
        [
            "Kalit bo'yicha isbotlanadigan tuzatish",
            "validate, schema, shapediff va keydiff xato yozuvlar, maydon siljishi va korpus o'zgarishlarini topadi. repair faqat maqsadli yozuvlarni tuzatadi, boshqa baytlar, bo'shliqlar, ekranlash va kalit tartibini o'zgartirmaydi."
        ],
        [
            "Jurnal bilan tekshirish, qaytarish va qayta ijro",
            "Har bir yozuv eski qiymatlarni faqat qo'shiladigan jurnalga saqlaydi. Tuzatishlar joylashganini tekshiring, qaytaring yoki qayta ijro eting, kampaniya bosqichlarini birlashtiring va ledger --files bilan siljish yoki yo'qolgan fayllarni toping."
        ],
        [
            "AI davri ma'lumotlarini tekshirish",
            "JSONL, CSV/TSV, Parquet, Arrow, SQLite, SQL dump va loglar bilan bevosita ishlang: tuzilmani tekshirish, maydon bo'yicha so'rov, pivot, join, filtr va metama'lumot — fayllarni yuklamasdan."
        ],
        [
            "Log forensikasi va tekshiruv ishlari",
            "O'sayotgan loglarni kuzating, vaqt bo'yicha sakrang, oraliqlarni solishtiring, xabar andozalarini guruhlang, izlarni tahlil qiling va dalillarni .bigtext-case fayliga yig'ib, Markdown hodisa hisobotini eksport qiling."
        ],
        [
            "AI agentlari uchun chegaralangan shlyuz",
            "verilume-cli mcp mahalliy stdio orqali faqat o'qish vositalarini taqdim etadi: ildiz papkasi chegarasi, tozalash, natija limiti va yangi faylga yozishga aniq ruxsat berilmaguncha yozish vositalari yo'q."
        ],
        [
            "Ulkan fayllar va ko'p sonli kichik fayllar uchun to'liq muharrir",
            "Kichik fayllar darhol ochiladi, 10–50 GB fayllar esa silliq qoladi: piece-table tahrirlash, 4 GB/s qidiruv, regex bilan hammasini almashtirish, ko'p kursor, ustun rejimi, saralash, sintaksis ajratish, diff, hex ko'rinish va makrolar. workspace index / search / stats ko'p sonli kichik fayllar papkalariga doimiy manifest, chegaralangan parallel korpus qidiruvi va xulosa statistikasini qo'shadi; yonida to'plamli almashtirish, papka solishtiruvi, dublikat topish va nomlash."
        ],
        [
            "Xavfsiz saqlash va qulashdan tiklanish",
            "Saqlash vaqtinchalik faylga oqadi, fsync bajaradi va asl faylni atomik almashtiradi. Ixtiyoriy .bak zaxira va tiklash jurnali qulash yoki elektr uzilishidan keyin saqlanmagan tahrirlarni himoya qiladi."
        ],
        [
            "Strukturaviy jadvallar va SQL dumplari",
            "CSV/TSV fayllarni jadval sifatida oching: joyida tahrirlash, statistika, pivot va join. Ma'lumotlar bazasini tiklamasdan mysqldump, pg_dump yoki SQLite dumpidan jadvallarni ajratib oling."
        ],
        [
            "Markdown ko'rib chiqish va hisobotlar",
            "Markdown'ni manba yonida ko'rib chiqing, ajratib ko'rsating, qidiruv natijalari, log solishtiruvlari, jadvallar va tekshiruv ishlarini ko'rib chiqish va topshirish uchun Markdown'ga aylantiring."
        ],
        [
            "Ixtiyoriy AI, standart holatda o'chiq",
            "Ctrl+K so'rovni mahalliy Verilume qadamlariga aylantiradi. Model qisqa fayl profili va qadamlar natijalarini oladi, butun faylni emas. Bulut API yoki mahalliy Ollama, LM Studio yoki llama.cpp'dan foydalaning."
        ],
        [
            "Ulashishdan oldin tozalash",
            "Share safely va verilume-cli redact tokenlar, parollar, cookie, API kalitlari va elektron pochta manzillarini yashiradi va kompyuterdan chiqadigan aniq narsani ko'rsatadi."
        ],
        [
            "Community va Pro nashrlari",
            "Ushbu repozitoriydagi Community Edition bepul va MIT litsenziyali. Pro — boshqaruv panellari, kampaniya solishtiruvi, CI tekshiruvi va MCP tasdig'i uchun xususiy Quality & Repair Studio."
        ]
    ],
    "gallery_h2": "Ish stoliga bir nazar",
    "gallery": {
        "search": "10 GB logda regex bo'yicha hammasini topish: 4 s ichida 166 moslik (2.5 GB/s).",
        "compare": "Ikki 48 MB logni solishtirish: farqlar 0.04 s ichida topildi.",
        "hex": "10 GB fayl o'rtasida 0x140000000 ofsetdagi hex ko'rinish.",
        "json": "Yorug' mavzu: JSON ajratilishi, bo'lingan ko'rinish va xatcho'plar.",
    },
    "how_h2": "Verilume qanday qurilgan",
    "how_intro": "Mahsulotni to'rtta qoida shakllantiradi: mahalliy ishlov, isbotlanadigan tahrirlar, oqimli "
    "masshtab va AI ustidan inson nazorati.",
    "how": [
        ("Mahalliy birinchi, telemetriya yo'q", "Fayllar joyida qayta ishlanadi. Tarmoq faqat siz so'ragan "
         "yangilanish tekshiruvi, siz ochgan masofaviy fayllar yoki aniq sozlagan AI provayderingiz uchun "
         "ishlatiladi."),
        ("Ko'r-ko'rona almashtirish emas, isbotlanadigan o'zgarishlar", "Tuzatish yozuvlarni kalit bo'yicha "
         "nishonlaydi, tegilgan baytlarni saqlaydi, eski qiymatlarni jurnalga yozadi va tekshirish, qaytarish, "
         "qayta ijro va siljish tekshiruvini qo'llab-quvvatlaydi."),
        ("Asosda oqimli dvigatel", "Siyrak qator indeksi, xotiraga xaritalash yoki bo'lib o'qish va atomik saqlash "
         "ulkan fayllarni barqaror xotira bilan ochish, qidirish, tahrirlash va tuzatish imkonini beradi."),
        ("Chegaralangan agentlar", "MCP mahalliy stdio jarayoni bo'lib, ildiz chegarasi, tozalash va natija "
         "limitiga ega. Yozish aniq ruxsat berilmaguncha yashirin va yangi fayllar bilan cheklangan."),
    ],
    "perf_h2": "Samaradorlik bazasi",
    "perf_intro": "Verilume BigText 0.14.0 asosida Windows 11'da OS keshidagi 1–50 GB fayllar bilan o'lchangan "
    "oqimli dvigatelni meros qilib oladi; Verilume uchun maxsus benchmarklar tayyorlanmoqda. Usul va hisobotlar:",
    "perf_cols": ("Vazifa", "Natija"),
    "perf": [
        ("1–50 GB faylni ochish → birinchi ekran", "chizish 22–26 ms; ekranda taxminan 0.1 s"),
        ("50 GB faylda qatorga sakrash", "2 ms dan kam"),
        ("Qator indeksini qurish", "4.4–5.3 GB/s"),
        ("Oddiy matn va sodda regex qidiruv", "4.0–5.0 GB/s"),
        ("10 GB faylda hammasini almashtirish", "eng yuqori xotira 47–63 MB"),
        ("50 GB fayl ochiq turganda xotira", "108 MB"),
    ],
    "dl_h2": "Verilume'ni olish",
    "dl_intro": "Community Edition bepul va MIT ochiq kodli. Akkaunt yo'q, telemetriya yo'q. Hozircha Verilume "
    "binar relizi yo'q; quyida manba koddan yig'ing.",
    "dl_pending": "Quyida rejalashtirilgan reliz fayllari keltirilgan. BigText'ning rasmiy relizlari "
    "Erkinbek/bigtext loyihasida mavjud; Verilume o'rnatuvchilari va paket menejeri havolalari birinchi Verilume "
    "relizida ochiladi.",
    "dl": [
        ("Windows 10 / 11", "Explorer integratsiyasi bilan rejalashtirilgan o'rnatuvchi va ko'chma ZIP. Bo'lajak "
         "Verilume buildlari imzolanmagan; SmartScreen “More info → Run anyway” ni so'rashi mumkin.",
         [("O'rnatuvchi (.exe)", "verilume-setup-windows-x64.exe"), ("Ko'chma (.zip)", "verilume-windows-x64.zip")]),
        ("Linux x64", "AppImage va Debian/Ubuntu .deb paketlari rejalashtirilgan; keyinroq boshqa formatlar va "
         "paket kanallari qo'shiladi.",
         [("AppImage", "verilume-linux-x64.AppImage"), (".deb", "verilume-linux-x64.deb")]),
        ("macOS", "Apple Silicon va Intel ilovalari rejalashtirilgan. Hali notarizatsiya qilinmagan; bo'lajak "
         "buildlar “Maxfiylik va xavfsizlik” bo'limida odatiy tasdiqni talab qiladi.",
         [("Apple Silicon", "verilume-macos-arm64.app.zip"), ("Intel", "verilume-macos-x64.app.zip")]),
    ],
    "dl_all": "Barcha relizlar va chiqarish eslatmalari",
    "dl_pm": "Paket menejerlari (rejalashtirilgan)",
    "dl_pm_scoop": "Windows, Scoop orqali (rejalashtirilgan):",
    "dl_pm_brew": "macOS va Linux, Homebrew orqali (rejalashtirilgan):",
    "dl_pm_aur": "Arch Linux, AUR orqali (rejalashtirilgan):",
    "dl_source": "Manba koddan yig'ish",
    "dl_source_text": "rustup.rs dan Rust'ni o'rnating, so'ng bajaring:",
    "dl_source_text2": "Manba koddan yig'ish:",
    "faq_h2": "Ko'p beriladigan savollar",
    "faq": [
        ("Verilume BigText forki mi?",
         "Ha, minnatdorchilik bilan. Erkin Pardayev va hissadorlar yaratgan BigText ulkan fayl dvigateli, GUI "
         "qobig'i, buyruqlar karkasi va muharrir asosining katta qismini beradi. Verilume o'z mahsulot yo'nalishiga "
         "ega mustaqil fork; BigText github.com/Erkinbek/bigtext da alohida loyiha sifatida qoladi."),
        ("Verilume BigText'dan qanday farq qiladi?",
         "Verilume ulkan fayl muharriri va log ko'rishni asos sifatida saqlaydi va ko'p sonli kichik fayllar uchun "
         "Workspace / Corpus rejimi (doimiy manifest, parallel qidiruv va statistika), kalit bo'yicha tuzatish, "
         "tekshirish/qaytarish/qayta ijro etish bilan faqat qo'shiladigan jurnal, sxema va shakl tekshiruvlari, "
         "faqat o'qish MCP shlyuzi, tekshiruv ishlari, Markdown hisobotlari hamda AI davri ma'lumot sifatiga "
         "qaratilgan roadmap qo'shadi. Bu BigText'ning nomi o'zgartirilgan nusxasi emas."),
        ("Verilume kimlar uchun?",
         "AI ma'lumot va baholash jamoalari, ma'lumot xizmatlari va belgilash jamoalari, SRE va hodisa javobi "
         "mutaxassislari, ma'lumot muhandislari, ko'p sonli kichik fayllar jamoalari hamda 10–50 GB fayllar uchun "
         "to'liq va tez muharrir kerak bo'lgan har bir kishi uchun."),
        ("Isbotlanadigan tuzatish qanday ishlaydi?",
         "validate, schema, shapediff va keydiff muammolarni topadi va patchni yaratadi. repair ularni maqsadli "
         "yozuvlarga qo'llaydi, boshqa baytlarni qayta yozmaydi. Jurnal eski qiymatlarni saqlaydi, shuning uchun "
         "o'zgarishlarni tekshirish, qaytarish yoki qayta ijro etish va keyin siljishni aniqlash mumkin."),
        ("Verilume UltraEdit yoki EmEditor o'rnini bosadimi?",
         "Ulkan fayllarni tahrirlashda ha: 4 GB/s qidiruv, regex almashtirish, ko'p kursor, ustun rejimi, "
         "saralash, sintaksis ajratish, diff, hex ko'rinish, makrolar va xavfsiz saqlash, bepul va ochiq kodli. "
         "Plaginlar bozori yo'q; asosiy e'tibor katta fayllar, ma'lumot tuzatish va mahalliy tekshiruvga qaratilgan."),
        ("Verilume ma'lumotlarimni AI xizmatlariga yuboradimi?",
         "Standart holatda yo'q. Provayder tanlamaguningizcha AI o'chiq. So'rov mahalliy Verilume qadamlariga "
         "aylanadi; provayderga Share safely tozalashidan keyin faqat qisqa fayl profili va qadamlar natijalari "
         "ketadi. Mahalliy modellar hamma narsani kompyuterda qoldiradi. MCP serveri mahalliy stdio, standart "
         "holatda faqat o'qish va tanlangan ildiz papkasi bilan chegaralangan."),
        ("Nima bepul, nima Pro?",
         "Ushbu repozitoriydagi Community Edition MIT ochiq kodli. Pro — boshqaruv panellari, kampaniya "
         "solishtiruvi, CI tekshiruvi va MCP tasdiq jarayonlari uchun alohida xususiy mahsulot; u Community kodini "
         "yopmaydi yoki olib tashlamaydi."),
        ("Binar buildlar chiqarilganmi?",
         "Hozircha yo'q. Hozir cargo bilan manba koddan yig'ing. O'rnatuvchilar, paket menejeri kanallari va "
         "birinchi Verilume relizi keyingi paketlash bosqichida chiqariladi; BigText'ning rasmiy binarlari yuqori "
         "loyihada mavjud."),
    ],
    "privacy": "Maxfiylik va mahalliy chegaralar",
    "privacy_items": [
        "Telemetriya va akkaunt yo'q: Verilume foydalanish statistikasi yoki qulash hisobotlarini yig'maydi.",
        "Yangilanish tekshiruvi faqat siz so'raganda yoki avtomatik tekshiruvni yoqqan bo'lsangiz kuniga bir marta "
        "bo'ladi; GitHub'ga faqat versiya yuboriladi.",
        "Masofaviy fayllar va AI provayderlari faqat siz sozlaganda yoki ochganda ishlatiladi. Bulutga ketadigan "
        "AI matni tozalanadi, standart holatda har savol uchun 16 KB bilan cheklanadi va birinchi ishlatishdan "
        "oldin ko'rsatiladi; mahalliy modellar kompyuteringizda qoladi, API kalitlari tizim kalit omborida turadi.",
        "MCP shlyuzi mahalliy stdio ishlatadi, yo'llarni tanlangan ildiz bilan cheklaydi, natijalarni tozalaydi va "
        "standart holatda yozish vositalarini ko'rsatmaydi.",
    ],
    "made_by": "Muallif",
    "license": "MIT litsenziyasi",
    "lang_label": "Til",
    "nf_title": "Sahifa topilmadi",
    "nf_text": "Bu sahifa mavjud emas.",
    "nf_home": "Verilume bosh sahifasiga o'tish",
    "credit": "Verilume Community Edition — Erkin Pardayev yaratgan BigText'ning mustaqil forki; BigText "
    "hissadorlariga rahmat. MIT litsenziyasi.",
}
