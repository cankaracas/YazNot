(function () {
  var dict = {
    'meta.title': {
      tr: 'YazNot — Windows, Telefon ve Tablet İçin Çevrimdışı Öncelikli Not Defteri',
      en: 'YazNot — Offline-First Notebook for Windows, Phones & Tablets'
    },
    'meta.description': {
      tr: 'Windows masaüstü ile Android ve iOS telefon ve tabletler için açık kaynak not uygulaması. Notlarınız önce cihazınızda kaydedilir, internet gelince eşitlenir. Türkçe ve İngilizce sesli notlar tamamen cihazınızda yazıya dönüşür.',
      en: 'Open-source offline-first notebook for Windows desktop and Android/iOS phones and tablets. Notes save locally first, sync when online, and transcribe Turkish & English speech directly on your device.'
    },
    'meta.ogTitle': {
      tr: 'YazNot — Açtığın An Yaz',
      en: 'YazNot — Open and Write'
    },
    'meta.ogDescription': {
      tr: 'İnternet yokken bile yazın, sesinizi cihazınızda yazıya çevirin, tüm cihazlarınızda aynı defterle devam edin. Ücretsiz ve açık kaynak.',
      en: 'Write offline, transcribe speech locally on your device, and keep the same notebook across Windows and mobile. Free and open source.'
    },

    'skip': { tr: 'İçeriğe geç', en: 'Skip to content' },
    'nav.aria': { tr: 'Gezinme menüsü', en: 'Primary navigation' },
    'nav.stage': { tr: 'Önizleme', en: 'Preview' },
    'nav.craft': { tr: 'Mimari', en: 'Architecture' },
    'nav.features': { tr: 'Araçlar', en: 'Tools' },
    'nav.platforms': { tr: 'İndir', en: 'Download' },
    'nav.open': { tr: 'Uygulamayı Aç', en: 'Open App' },
    'nav.themeAria': { tr: 'Temayı değiştir', en: 'Toggle color theme' },

    'hero.eyebrow': {
      tr: 'Windows · iOS · Android · Açık kaynak',
      en: 'Windows · iOS · Android · Open source'
    },
    'hero.title': {
      tr: 'Açtığın an yaz.<span class="h1-sub">İnternet yoksa da, konuşarak da.</span>',
      en: 'Open and write.<span class="h1-sub">Offline by default, private by design.</span>'
    },
    'hero.lead': {
      tr: 'Her satır önce cihazına yazılır, bağlantı geldiğinde hesabınla eşitlenir. Sesli notlar ise harici sunuculara gitmeden doğrudan kendi işlemcinde metne dönüşür.',
      en: 'Every line saves to your device first and syncs when you reconnect. Voice notes transcribe right on your processor without ever touching an external server.'
    },
    'hero.open': { tr: "Mobil ve Web'de Aç", en: 'Open Mobile & Web' },
    'hero.download': { tr: 'Windows için İndir · 1,9 MB', en: 'Download for Windows · 1.9 MB' },
    'hero.meta': {
      tr: 'MIT Lisansı · Reklamsız · Sıfır telemetri',
      en: 'MIT License · No ads · Zero telemetry'
    },
    'hero.alt': {
      tr: 'YazNot uygulamasının bölüm ve not görünümü',
      en: 'YazNot sections and editor workspace'
    },

    'stage.tablistAria': { tr: 'Önizleme modu', en: 'Preview mode' },
    'stage.tabApp': { tr: 'Uygulama', en: 'App' },
    'stage.tabVideo': { tr: '37 sn Tanıtım', en: '37s Walkthrough' },
    'stage.tabSandbox': { tr: 'Canlı Dene', en: 'Try Live' },
    'stage.hint': { tr: 'Gerçek arayüz · 1.0', en: 'Actual interface · 1.0' },

    'film.aria': { tr: 'YazNot tanıtım filmi', en: 'YazNot introduction film' },
    'film.fallback': {
      tr: 'Tarayıcınız videoyu oynatamıyor. <a href="tanitim.mp4">MP4 olarak indirin</a>.',
      en: 'Your browser cannot play the video. <a href="tanitim-en.mp4">Download the MP4</a>.'
    },

    'sandbox.searchLabel': { tr: 'Notlarda ara', en: 'Search notes' },
    'sandbox.searchPlaceholder': { tr: 'Notlarda ara...', en: 'Search notes...' },
    'sandbox.listAria': { tr: 'Örnek notlar', en: 'Sample notes' },
    'sandbox.saved': { tr: 'Yerel önbelleğe kaydedildi', en: 'Saved to local cache' },
    'sandbox.focus': { tr: 'Odak modu', en: 'Focus mode' },
    'sandbox.titleAria': { tr: 'Not başlığı', en: 'Note title' },
    'sandbox.bodyAria': { tr: 'Not içeriği', en: 'Note content' },
    'sandbox.empty': { tr: 'Eşleşen not yok.', en: 'No matching notes.' },

    'craft.eyebrow': { tr: 'Mühendislik', en: 'Engineering' },
    'craft.title': { tr: 'Şişkinlik olmadan hız.', en: 'Speed without the bloat.' },
    'craft.lead': {
      tr: "Aynı arayüz Windows'ta Tauri 2 ve WebView2 üzerinde, telefonda ise doğrudan tarayıcının WebAssembly motorunda çalışır.",
      en: 'The same interface runs on Tauri 2 and native WebView2 on Windows, and directly inside mobile WebAssembly on phones and tablets.'
    },
    'craft.sizeMeta': { tr: 'Kurulum boyutu', en: 'Installer footprint' },
    'craft.sizeTitle': { tr: 'Sadece 1,9 MB Windows kurulumu.', en: 'Just a 1.9 MB Windows installer.' },
    'craft.sizeBody': {
      tr: 'Sıfır ek çalışma zamanı paketi. HTML temizleme, arama, PDF ayrıştırma ve ses çözümleme %91 saf Rust ve WebAssembly içinde döner.',
      en: 'Zero bundled runtimes. HTML sanitization, search, PDF parsing, and speech decoding all run in 91% pure Rust and WebAssembly.'
    },
    'craft.barsAria': { tr: 'Boyut karşılaştırması', en: 'Size comparison' },
    'craft.sizeVal': { tr: '1,9 MB', en: '1.9 MB' },
    'craft.electronLabel': { tr: 'Tipik Electron not uygulamaları', en: 'Typical Electron note apps' },
    'craft.stat1Label': { tr: 'Rust oranı', en: 'Pure Rust' },
    'craft.stat1Val': { tr: '%91', en: '91%' },
    'craft.stat2Label': { tr: 'Açılış', en: 'Cold start' },
    'craft.stat3Label': { tr: 'Telemetri', en: 'Telemetry' },
    'craft.sttMeta': { tr: 'Cihazda yapay zeka', en: 'On-device AI' },
    'craft.sttTitle': { tr: 'Sesin cihazdan çıkmaz.', en: 'Audio stays on your device.' },
    'craft.sttBody': {
      tr: 'Duyu-small int8 modeli (~56 MB) ilk kullanımda SHA-256 doğrulamasıyla tek sefer iner, sonra internetsiz çalışır.',
      en: 'The Duyu-small int8 model (~56 MB) downloads once with SHA-256 verification and runs offline afterward.'
    },
    'craft.syncMeta': { tr: 'Çift yönlü eşitleme', en: 'Two-way sync' },
    'craft.syncTitle': { tr: 'Önce cihaz, sonra bulut.', en: 'Device first, cloud second.' },
    'craft.syncBody': {
      tr: "Değişiklikler anında IndexedDB'ye yazılır. İki cihaz aynı anda düzenleme yaparsa not bazlı birleştirme veri kaybını önler.",
      en: 'Edits save to IndexedDB immediately. If two devices edit at once, item-level merging keeps both changes safe.'
    },

    'features.eyebrow': { tr: 'Araçlar', en: 'Tools' },
    'features.title': { tr: 'Yazının önüne geçmeyen güç.', en: 'Power that stays out of the way.' },
    'features.lead': {
      tr: 'Karmaşık araç çubukları yok. İhtiyacın olan her özellik kısayolların ve sade menülerin arkasında durur.',
      en: 'No cluttered toolbars. Every capability lives behind clean shortcuts and quiet menus.'
    },
    'features.tablistAria': { tr: 'Özellik seçimi', en: 'Feature selector' },
    'feat.searchTitle': { tr: 'Anlık arama', en: 'Instant search' },
    'feat.searchDesc': {
      tr: 'Ctrl + K ile tüm defterde ara, Ctrl + F ile açık bölümde süz.',
      en: 'Search across every notebook with Ctrl + K, or filter the open section with Ctrl + F.'
    },
    'feat.focusTitle': { tr: 'Odak ve kitap modu', en: 'Focus & reader view' },
    'feat.focusDesc': {
      tr: 'Ctrl + Shift + F ile kenar çubuğunu gizle veya bölümü kitap gibi oku.',
      en: 'Hide the sidebar with Ctrl + Shift + F, or read a full section like a book.'
    },
    'feat.backupTitle': { tr: '30 gün çöp ve otomatik yedek', en: '30-day trash & daily backups' },
    'feat.backupDesc': {
      tr: 'Bildirimden anında geri al. Masaüstünde her gün son 7 kopya saklanır.',
      en: 'Undo from toasts right away; desktop keeps the last 7 daily JSON snapshots.'
    },
    'feat.exportTitle': { tr: 'PDF, Markdown ve TXT', en: 'PDF, Markdown & TXT' },
    'feat.exportDesc': {
      tr: 'İstediğin an dışa aktar, metin tabanlı PDF dosyalarını saf Rust ile içe al.',
      en: 'Export anytime, or import text-based PDFs directly with pure Rust.'
    },
    'feat.shareTitle': { tr: 'E-posta ile paylaşım', en: 'Share by email' },
    'feat.shareDesc': {
      tr: 'Tekil notu, grubu veya bölümü gönder. Alıcı Gelen kutusundan kabul etsin.',
      en: 'Send a note, group, or section by email; recipients accept from their Incoming inbox.'
    },
    'feat.accountsTitle': { tr: 'Çoklu hesap izolasyonu', en: 'Multi-account isolation' },
    'feat.accountsDesc': {
      tr: 'Aynı cihazda iş ve kişisel hesapları birbirine karışmadan açık tut.',
      en: 'Keep work and personal accounts signed in on one device with isolated storage.'
    },

    'platforms.eyebrow': { tr: 'Platformlar', en: 'Platforms' },
    'platforms.title': { tr: 'Tek defter, her ekranda.', en: 'One notebook, every screen.' },
    'platforms.lead': {
      tr: 'Bilgisayarda yazdığına telefonda devam et. Uygulama mağazası ücreti veya abonelik yok.',
      en: 'Pick up on your phone right where you left off on desktop. No app store fees or subscriptions.'
    },
    'platforms.winTag': { tr: 'Windows 10 & 11 · 64-bit', en: 'Windows 10 & 11 · 64-bit' },
    'platforms.winTitle': { tr: 'Windows Masaüstü', en: 'Windows Desktop' },
    'platforms.winBody': {
      tr: 'Yerleşik WebView2 ile çalışan 1,9 MB kurulum dosyası. İnternet bağlantısı olmasa bile tüm yerel yedekler ve PDF araçları elinin altında.',
      en: 'A 1.9 MB installer powered by built-in WebView2. Local backups and native PDF tools work even completely offline.'
    },
    'platforms.win1': {
      tr: 'Yerel PDF dışa/içe aktarma ve doğrudan diske kaydetme',
      en: 'Native PDF export/import and direct disk saving'
    },
    'platforms.win2': {
      tr: 'Günlük otomatik JSON yedekleme (hesap başına 7 kopya)',
      en: 'Daily automatic JSON backups (last 7 per account)'
    },
    'platforms.win3': {
      tr: 'İlk açılışta eski yerel yedeklerden tek tıkla aktarım',
      en: 'One-click migration from legacy local backups on first run'
    },
    'platforms.winCta': {
      tr: 'YazNot-Setup-1.0.0.exe İndir (1,9 MB)',
      en: 'Download YazNot-Setup-1.0.0.exe (1.9 MB)'
    },
    'platforms.winNote': {
      tr: 'Kurulum dosyası kod imzalı değildir. SmartScreen uyarısında: Daha fazla bilgi → Yine de çalıştır.',
      en: 'The installer is unsigned. If Windows SmartScreen prompts you: More info → Run anyway.'
    },
    'platforms.mobTag': { tr: 'iOS & Android · PWA', en: 'iOS & Android · PWA' },
    'platforms.mobTitle': { tr: 'Telefon ve Tablet', en: 'Phones & Tablets' },
    'platforms.mobBody': {
      tr: 'Mağaza gerekmeden doğrudan ana ekranına ekle. Tam ekran açılır, çevrimdışı çalışır ve Windows ile anında eşitlenir.',
      en: 'Add straight to your home screen without an app store. Launches full-screen, works offline, and stays synced with Windows.'
    },
    'platforms.osAria': { tr: 'Mobil işletim sistemi', en: 'Mobile operating system' },
    'platforms.mobCta': { tr: 'Mobil ve Web Uygulamasını Aç', en: 'Open Mobile & Web App' },

    'guide.eyebrow': { tr: 'Kullanım kılavuzu', en: 'User guide' },
    'guide.title': { tr: 'Her yanıt uygulamanın içinde.', en: 'Built-in documentation, always offline.' },
    'guide.lead': {
      tr: 'Sağ alt köşedeki ? düğmesi çevrimdışı kılavuzu açar. İstersen yazdırılabilir PDF kopyasını da indirebilirsin.',
      en: 'Tap the ? button in the bottom-right corner on any screen for the offline guide, or open the printable PDF.'
    },
    'guide.pdf': { tr: 'PDF Kılavuzu Aç', en: 'Open PDF Guide' },
    'guide.pdfNote': { tr: 'PDF · 8 sayfa · Türkçe', en: 'PDF · 7 pages · English' },
    'guide.topic1': { tr: 'Başlarken, bölümler ve düzen', en: 'Getting started, sections & layouts' },
    'guide.topic2': { tr: 'Cihazda sesten metne dikte', en: 'On-device speech-to-text' },
    'guide.topic3': { tr: 'Yedekleme, içe/dışa aktarma ve paylaşım', en: 'Backups, import/export & sharing' },
    'guide.topic4': { tr: 'Klavye kısayolları ve sorun giderme', en: 'Keyboard shortcuts & troubleshooting' },

    'faq.title': { tr: 'Sık sorulanlar.', en: 'Common questions.' },
    'faq.q1': { tr: 'YazNot tamamen ücretsiz mi?', en: 'Is YazNot free?' },
    'faq.a1': {
      tr: 'Evet. YazNot, MIT lisanslı, ticari olmayan ve açık kaynaklı bir yazılımdır. Windows uygulaması da mobil PWA sürümü de ücretsizdir, reklam veya abonelik yoktur.',
      en: 'Yes. YazNot is a free, non-profit, MIT-licensed open-source app. Both Windows desktop and the mobile PWA are free with no ads or subscriptions.'
    },
    'faq.q2': { tr: 'Kullanmak için hesap açmam gerekir mi?', en: 'Do I need an account?' },
    'faq.a2': {
      tr: 'Cihazlar arasında eşitleme için Google hesabınla veya e-postana gelen tek kullanımlık kodla giriş yapabilirsin. Aynı cihazda birden fazla hesap kullanmak da mümkün.',
      en: 'Sign in with Google or a one-time email code to sync across devices. You can also keep multiple accounts signed in on one device.'
    },
    'faq.q3': { tr: 'Notlarım nerede saklanıyor?', en: 'Where are my notes stored?' },
    'faq.a3': {
      tr: 'Notların önce cihazındaki yerel IndexedDB veritabanına yazılır, ardından hesabına bağlı Supabase veritabanıyla eşitlenir. Tüm verilerini istediğin an JSON, Markdown, TXT veya PDF olarak dışa aktarabilirsin.',
      en: 'Notes are saved locally in IndexedDB first and synced to your Supabase account. You can export everything anytime as JSON, Markdown, TXT, or PDF.'
    },
    'faq.q4': { tr: 'Ses kayıtlarım herhangi bir sunucuya gönderiliyor mu?', en: 'Is my voice audio ever uploaded?' },
    'faq.a4': {
      tr: 'Hayır. Ses çözümleme tamamen kendi cihazında çalışır. İlk kullanımda yaklaşık 56 MB boyutundaki model bir kez indirilir ve önbelleğe alınır, ses dosyaların cihaz dışına çıkmaz.',
      en: 'Never. Transcription runs locally on your device. After a one-time ~56 MB model download on first use, all audio stays strictly on your device.'
    },
    'faq.q5': { tr: 'Hangi dilleri destekliyor?', en: 'Which languages are supported?' },
    'faq.a5': {
      tr: 'Arayüz, kullanım kılavuzu ve sesten metne motoru Türkçe ile İngilizceyi destekler. Dili istediğin zaman Ayarlar üzerinden değiştirebilirsin.',
      en: 'The interface, user guide, and speech-to-text engine all support Turkish and English. Switch anytime in Settings.'
    },

    'footer.colophon': { tr: 'Açık kaynak · MIT Lisansı · © 2026', en: 'Open source · MIT License · © 2026' },
    'footer.app': { tr: 'Mobil / Web', en: 'Mobile / Web' },
    'footer.download': { tr: 'Windows', en: 'Windows' },
    'footer.guide': { tr: 'Kılavuz', en: 'Guide' },
    'footer.privacy': { tr: 'Gizlilik', en: 'Privacy' },
    'footer.navAria': { tr: 'Alt bağlantılar', en: 'Footer links' }
  };

  var SANDBOX_NOTES = {
    tr: [
      {
        id: 'n1',
        title: 'Gece aklıma gelenler',
        body: 'Sabah ilk iş ders notlarındaki özetleri PDF olarak dışa aktar.\n\nTelefondan kaydettiğim sesli notu da kontrol et, internet yokken bile cihazda çözülmüştü.'
      },
      {
        id: 'n2',
        title: 'Roman Taslağı · Bölüm 3',
        body: 'İstasyonun ışıkları yağmurun altında soluk görünüyordu. Cebindeki defteri çıkardı, sadece üç satır yazıp kapattı.'
      },
      {
        id: 'n3',
        title: 'Haftalık alışveriş ve işler',
        body: '- Kahve çekirdeği\n- Defter yedeğini kontrol et\n- Sunum metnini Markdown olarak indir'
      }
    ],
    en: [
      {
        id: 'n1',
        title: 'Late-night ideas',
        body: 'Export the lecture summary as PDF first thing in the morning.\n\nAlso check the voice memo from my phone; it transcribed offline on the train.'
      },
      {
        id: 'n2',
        title: 'Novel Draft · Chapter 3',
        body: 'The station lamps looked pale under the rain. He pulled the small notebook from his coat, wrote three lines, and closed it.'
      },
      {
        id: 'n3',
        title: 'Weekly checklist',
        body: '- Coffee beans\n- Verify desktop JSON backup\n- Export outline to Markdown'
      }
    ]
  };

  var FEATURE_PREVIEWS = {
    search: {
      tr: '<div class="preview-card"><div class="preview-head"><strong>Tüm Defterde Ara</strong><span class="preview-kbd">Ctrl + K</span></div><div class="preview-list"><div class="preview-row"><span><strong>Ders Notları</strong> · Ses olayları özeti</span><small>3 eşleşme</small></div><div class="preview-row"><span><strong>Günlük</strong> · Yağmurlu akşam notu</span><small>1 eşleşme</small></div><div class="preview-row"><span><strong>Roman Taslağı</strong> · İstasyon sahnesi</span><small>2 eşleşme</small></div></div></div>',
      en: '<div class="preview-card"><div class="preview-head"><strong>Search Everywhere</strong><span class="preview-kbd">Ctrl + K</span></div><div class="preview-list"><div class="preview-row"><span><strong>Study Notes</strong> · Phonetics summary</span><small>3 matches</small></div><div class="preview-row"><span><strong>Journal</strong> · Rainy evening entry</span><small>1 match</small></div><div class="preview-row"><span><strong>Novel Draft</strong> · Train station scene</span><small>2 matches</small></div></div></div>'
    },
    focus: {
      tr: '<div class="preview-card"><div class="preview-head"><strong>Odak ve Oku Modu</strong><span class="preview-kbd">Ctrl + Shift + F</span></div><div class="preview-prose">Kenar çubuğu ve dikkat dağıtan düğmeler gizlenir. Bölümdeki tüm notlar kitap akışıyla tek sayfada okunur.</div><div class="preview-progress"><span></span></div></div>',
      en: '<div class="preview-card"><div class="preview-head"><strong>Focus & Reader View</strong><span class="preview-kbd">Ctrl + Shift + F</span></div><div class="preview-prose">Sidebars and chrome fade out. Browse an entire section continuously like a book with reading progress at the top.</div><div class="preview-progress"><span></span></div></div>'
    },
    backup: {
      tr: '<div class="preview-card"><div class="preview-head"><strong>Günlük Otomatik Yedek</strong><span class="preview-pill">Son 7 kopya</span></div><div class="preview-list"><div class="preview-row"><span>yaznot-backup-2026-12-15.json</span><small>334 KB</small></div><div class="preview-row"><span>yaznot-backup-2026-12-14.json</span><small>331 KB</small></div><div class="preview-row"><span>Geri dönüşüm kutusu · 30 gün</span><small>Geri Al</small></div></div></div>',
      en: '<div class="preview-card"><div class="preview-head"><strong>Daily Automatic Backups</strong><span class="preview-pill">Last 7 copies</span></div><div class="preview-list"><div class="preview-row"><span>yaznot-backup-2026-12-15.json</span><small>334 KB</small></div><div class="preview-row"><span>yaznot-backup-2026-12-14.json</span><small>331 KB</small></div><div class="preview-row"><span>30-day trash retention</span><small>Instant Undo</small></div></div></div>'
    },
    export: {
      tr: '<div class="preview-card"><div class="preview-head"><strong>Açık Formatlarla Taşı</strong><span class="preview-pill">Saf Rust</span></div><div class="preview-list"><div class="preview-row"><span><strong>PDF Dışa / İçe Aktar</strong> · Yerel WebView2 + lopdf</span><small>.pdf</small></div><div class="preview-row"><span><strong>Markdown</strong> · Tek not veya tüm bölüm</span><small>.md</small></div><div class="preview-row"><span><strong>Düz Metin</strong> · Taşınabilir çıktı</span><small>.txt</small></div></div></div>',
      en: '<div class="preview-card"><div class="preview-head"><strong>Open Formats Anytime</strong><span class="preview-pill">Pure Rust</span></div><div class="preview-list"><div class="preview-row"><span><strong>PDF Export & Import</strong> · WebView2 + lopdf</span><small>.pdf</small></div><div class="preview-row"><span><strong>Markdown</strong> · Single note or full section</span><small>.md</small></div><div class="preview-row"><span><strong>Plain Text</strong> · Clean portable text</span><small>.txt</small></div></div></div>'
    },
    share: {
      tr: '<div class="preview-card"><div class="preview-head"><strong>Gelen Paylaşım</strong><span class="preview-pill">E-posta</span></div><div class="preview-list"><div class="preview-row"><span><strong>Ders Notları</strong> · Bir arkadaşın paylaştı</span><small>Kabul Et</small></div><div class="preview-row"><span>Tek tıkla kendi defterine kopyalanır</span><small>İzole</small></div></div></div>',
      en: '<div class="preview-card"><div class="preview-head"><strong>Incoming Share</strong><span class="preview-pill">Email</span></div><div class="preview-list"><div class="preview-row"><span><strong>Study Notes</strong> · Shared with your email</span><small>Accept</small></div><div class="preview-row"><span>Copies cleanly into your own notebook</span><small>Isolated</small></div></div></div>'
    },
    accounts: {
      tr: '<div class="preview-card"><div class="preview-head"><strong>Çoklu Hesap</strong><span class="preview-pill">İzole IndexedDB</span></div><div class="preview-list"><div class="preview-row"><span><strong>Kişisel Hesap</strong> · Aktif oturum</span><small>Senkronize</small></div><div class="preview-row"><span><strong>İş / Okul Hesabı</strong> · Ayrı not ve çöp</span><small>Hazır</small></div></div></div>',
      en: '<div class="preview-card"><div class="preview-head"><strong>Multi-Account</strong><span class="preview-pill">Isolated DB</span></div><div class="preview-list"><div class="preview-row"><span><strong>Personal Account</strong> · Active session</span><small>Synced</small></div><div class="preview-row"><span><strong>Work / Study Account</strong> · Separate vault</span><small>Ready</small></div></div></div>'
    }
  };

  var OS_STEPS = {
    ios: {
      tr: [
        'Safari tarayıcısında <strong>yaznot.vercel.app/app</strong> adresini aç.',
        'Alt çubuktaki <strong>Paylaş</strong> simgesine dokun ve <strong>Ana Ekrana Ekle</strong> seçeneğini seç.',
        'Ana ekrandan tam ekran aç; sol kenardan sağa kaydırarak bölümlere ve paylaşımlara hızla eriş.'
      ],
      en: [
        'Open <strong>yaznot.vercel.app/app</strong> in Safari on your iPhone or iPad.',
        'Tap the <strong>Share</strong> icon and choose <strong>Add to Home Screen</strong>.',
        'Launch full-screen from your Home Screen; swipe from the left edge to open sections and shares.'
      ]
    },
    android: {
      tr: [
        'Chrome tarayıcısında <strong>yaznot.vercel.app/app</strong> adresini aç.',
        'Sağ üstteki <strong>Menü (⋮)</strong> içinden <strong>Uygulamayı yükle</strong> veya <strong>Ana ekrana ekle</strong> de.',
        'Ana ekrandan tam ekran aç; internet yokken bile not al ve sesini cihazında yazıya çevir.'
      ],
      en: [
        'Open <strong>yaznot.vercel.app/app</strong> in Chrome on your Android device.',
        'Tap the <strong>Menu (⋮)</strong> and select <strong>Install app</strong> or <strong>Add to Home screen</strong>.',
        'Launch full-screen from your home screen; write and transcribe speech offline on your device.'
      ]
    }
  };

  var LANG_KEY = 'yaznot_site_lang';
  var THEME_KEY = 'yaznot_site_theme';
  var activeFeature = 'search';
  var activeOs = /android/i.test(navigator.userAgent || '') ? 'android' : 'ios';
  var sandboxLang = 'tr';
  var activeSandboxId = 'n1';
  var sandboxData = JSON.parse(JSON.stringify(SANDBOX_NOTES));

  function currentLang() {
    return document.documentElement.lang === 'en' ? 'en' : 'tr';
  }

  function applyTheme(theme) {
    if (theme !== 'dark' && theme !== 'light') theme = 'light';
    document.documentElement.dataset.theme = theme;
    var metaTheme = document.querySelector('meta[name="theme-color"]');
    if (metaTheme) metaTheme.setAttribute('content', theme === 'dark' ? '#0a0a0c' : '#f5f5f7');
    document.querySelectorAll('[data-toggle-theme]').forEach(function (btn) {
      btn.setAttribute('aria-pressed', theme === 'dark' ? 'true' : 'false');
    });
    try { localStorage.setItem(THEME_KEY, theme); } catch (e) {}
  }

  function renderFeaturePreview() {
    var stage = document.getElementById('feature-stage');
    if (!stage) return;
    var lang = currentLang();
    var item = FEATURE_PREVIEWS[activeFeature] || FEATURE_PREVIEWS.search;
    stage.innerHTML = item[lang];
  }

  function renderOsSteps() {
    var list = document.getElementById('os-steps');
    if (!list) return;
    var lang = currentLang();
    var steps = (OS_STEPS[activeOs] || OS_STEPS.ios)[lang];
    list.innerHTML = steps.map(function (html, idx) {
      return '<li><span>0' + (idx + 1) + '</span><div>' + html + '</div></li>';
    }).join('');
  }

  function updateSandboxCounts() {
    var bodyEl = document.getElementById('sandbox-body');
    var wordsEl = document.getElementById('sandbox-words');
    var readEl = document.getElementById('sandbox-read');
    if (!bodyEl || !wordsEl || !readEl) return;
    var text = bodyEl.value.trim();
    var words = text ? text.split(/\s+/).length : 0;
    var mins = Math.max(1, Math.ceil(words / 200));
    var lang = currentLang();
    wordsEl.textContent = words + (lang === 'en' ? ' words' : ' kelime');
    readEl.textContent = mins + (lang === 'en' ? ' min read' : ' dk okuma');
  }

  function loadSandboxNote(id) {
    var notes = sandboxData[sandboxLang];
    var found = notes.find(function (n) { return n.id === id; }) || notes[0];
    if (!found) return;
    activeSandboxId = found.id;
    var titleEl = document.getElementById('sandbox-title');
    var bodyEl = document.getElementById('sandbox-body');
    if (titleEl) titleEl.value = found.title;
    if (bodyEl) bodyEl.value = found.body;
    updateSandboxCounts();
    renderSandboxList();
  }

  function renderSandboxList() {
    var listEl = document.getElementById('sandbox-list');
    var searchEl = document.getElementById('sandbox-search');
    if (!listEl) return;
    var locale = currentLang() === 'tr' ? 'tr-TR' : 'en-US';
    var q = (searchEl ? searchEl.value : '').trim().toLocaleLowerCase(locale);
    var notes = sandboxData[sandboxLang].filter(function (n) {
      if (!q) return true;
      return n.title.toLocaleLowerCase(locale).indexOf(q) !== -1 || n.body.toLocaleLowerCase(locale).indexOf(q) !== -1;
    });
    if (!notes.length) {
      listEl.innerHTML = '<div class="sandbox-empty">' + dict['sandbox.empty'][currentLang()] + '</div>';
      return;
    }
    listEl.innerHTML = '';
    notes.forEach(function (n) {
      var btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'sandbox-item' + (n.id === activeSandboxId ? ' is-selected' : '');
      btn.setAttribute('role', 'option');
      btn.setAttribute('aria-selected', n.id === activeSandboxId ? 'true' : 'false');
      var strong = document.createElement('strong');
      strong.textContent = n.title || (currentLang() === 'en' ? 'Untitled' : 'Başlıksız');
      var preview = document.createElement('span');
      preview.textContent = n.body.replace(/\s+/g, ' ').trim();
      btn.appendChild(strong);
      btn.appendChild(preview);
      btn.addEventListener('click', function () { loadSandboxNote(n.id); });
      listEl.appendChild(btn);
    });
  }

  function applyLang(lang, updateUrl) {
    if (lang !== 'en' && lang !== 'tr') lang = 'tr';
    document.documentElement.lang = lang;
    document.documentElement.dataset.lang = lang;
    sandboxLang = lang;

    document.querySelectorAll('[data-i18n]').forEach(function (el) {
      var item = dict[el.getAttribute('data-i18n')];
      if (item) el.textContent = item[lang];
    });
    document.querySelectorAll('[data-i18n-html]').forEach(function (el) {
      var item = dict[el.getAttribute('data-i18n-html')];
      if (item) el.innerHTML = item[lang];
    });
    document.querySelectorAll('[data-i18n-aria]').forEach(function (el) {
      var item = dict[el.getAttribute('data-i18n-aria')];
      if (item) el.setAttribute('aria-label', item[lang]);
    });
    document.querySelectorAll('[data-i18n-alt]').forEach(function (el) {
      var item = dict[el.getAttribute('data-i18n-alt')];
      if (item) el.setAttribute('alt', item[lang]);
    });
    document.querySelectorAll('[data-i18n-placeholder]').forEach(function (el) {
      var item = dict[el.getAttribute('data-i18n-placeholder')];
      if (item) el.setAttribute('placeholder', item[lang]);
    });

    document.title = dict['meta.title'][lang];
    var description = document.querySelector('meta[name="description"]');
    if (description) description.setAttribute('content', dict['meta.description'][lang]);
    var ogTitle = document.querySelector('meta[property="og:title"]');
    if (ogTitle) ogTitle.setAttribute('content', dict['meta.ogTitle'][lang]);
    var ogDescription = document.querySelector('meta[property="og:description"]');
    if (ogDescription) ogDescription.setAttribute('content', dict['meta.ogDescription'][lang]);
    var ogLocale = document.querySelector('meta[property="og:locale"]');
    if (ogLocale) ogLocale.setAttribute('content', lang === 'en' ? 'en_US' : 'tr_TR');

    document.querySelectorAll('[data-set-lang]').forEach(function (button) {
      var active = button.getAttribute('data-set-lang') === lang;
      button.setAttribute('aria-pressed', active ? 'true' : 'false');
      button.classList.toggle('active', active);
    });

    document.querySelectorAll('[data-guide-pdf]').forEach(function (link) {
      link.setAttribute('href', lang === 'en' ? 'kilavuz-en.pdf' : 'kilavuz.pdf');
    });

    var shot = document.querySelector('.stage-shot');
    if (shot) {
      var nextShot = shot.getAttribute('data-shot-' + lang);
      if (nextShot && shot.getAttribute('src') !== nextShot) shot.setAttribute('src', nextShot);
    }

    var video = document.getElementById('promo-video');
    if (video) {
      var source = video.querySelector('source');
      var nextSource = source && source.getAttribute('data-src-' + lang);
      var nextPoster = video.getAttribute('data-poster-' + lang);
      var changed = false;
      if (nextSource && source.getAttribute('src') !== nextSource) {
        source.setAttribute('src', nextSource);
        changed = true;
      }
      if (nextPoster && video.getAttribute('poster') !== nextPoster) {
        video.setAttribute('poster', nextPoster);
        changed = true;
      }
      if (changed) {
        try { video.load(); } catch (e) {}
      }
    }

    renderFeaturePreview();
    renderOsSteps();
    loadSandboxNote(activeSandboxId);

    try { localStorage.setItem(LANG_KEY, lang); } catch (e) {}
    if (updateUrl) {
      try {
        var url = new URL(location.href);
        url.searchParams.set('lang', lang);
        history.replaceState(null, '', url.toString());
      } catch (e) {}
    }
  }

  // Language switcher
  document.querySelectorAll('[data-set-lang]').forEach(function (button) {
    button.addEventListener('click', function () {
      applyLang(button.getAttribute('data-set-lang'), true);
    });
  });

  // Theme switcher
  document.querySelectorAll('[data-toggle-theme]').forEach(function (button) {
    button.addEventListener('click', function () {
      var next = document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark';
      applyTheme(next);
    });
  });

  // Hero stage segmented tabs
  document.querySelectorAll('[data-stage-tab]').forEach(function (tab) {
    tab.addEventListener('click', function () {
      var target = tab.getAttribute('data-stage-tab');
      document.querySelectorAll('[data-stage-tab]').forEach(function (t) {
        t.setAttribute('aria-selected', t === tab ? 'true' : 'false');
      });
      document.querySelectorAll('[data-stage-panel]').forEach(function (panel) {
        var match = panel.getAttribute('data-stage-panel') === target;
        panel.hidden = !match;
        panel.classList.toggle('is-active', match);
      });
      if (target !== 'video') {
        var video = document.getElementById('promo-video');
        if (video && !video.paused) {
          try { video.pause(); } catch (e) {}
        }
      }
    });
  });

  // Live sandbox editing & search
  var sbTitle = document.getElementById('sandbox-title');
  var sbBody = document.getElementById('sandbox-body');
  var sbSearch = document.getElementById('sandbox-search');
  var sbFocus = document.getElementById('sandbox-focus');
  var sbRoot = document.getElementById('sandbox-root');

  if (sbTitle) {
    sbTitle.addEventListener('input', function () {
      var note = sandboxData[sandboxLang].find(function (n) { return n.id === activeSandboxId; });
      if (note) { note.title = sbTitle.value; renderSandboxList(); }
    });
  }
  if (sbBody) {
    sbBody.addEventListener('input', function () {
      var note = sandboxData[sandboxLang].find(function (n) { return n.id === activeSandboxId; });
      if (note) { note.body = sbBody.value; updateSandboxCounts(); renderSandboxList(); }
    });
  }
  if (sbSearch) {
    sbSearch.addEventListener('input', renderSandboxList);
  }
  if (sbFocus && sbRoot) {
    sbFocus.addEventListener('click', function () {
      var on = sbRoot.classList.toggle('is-focus');
      sbFocus.setAttribute('aria-pressed', on ? 'true' : 'false');
    });
  }
  document.addEventListener('keydown', function (e) {
    var sandboxPanel = document.getElementById('panel-sandbox');
    if (sandboxPanel && !sandboxPanel.hidden && (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      if (sbSearch) sbSearch.focus();
    }
  });

  // Interactive Feature Inspector
  var featTabs = Array.prototype.slice.call(document.querySelectorAll('[data-feature]'));
  function selectFeature(tab) {
    activeFeature = tab.getAttribute('data-feature');
    featTabs.forEach(function (t) {
      var active = t === tab;
      t.classList.toggle('is-active', active);
      t.setAttribute('aria-selected', active ? 'true' : 'false');
    });
    renderFeaturePreview();
  }
  featTabs.forEach(function (tab, idx) {
    tab.addEventListener('click', function () { selectFeature(tab); });
    tab.addEventListener('keydown', function (e) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowRight') {
        e.preventDefault();
        var next = featTabs[(idx + 1) % featTabs.length];
        next.focus();
        selectFeature(next);
      } else if (e.key === 'ArrowUp' || e.key === 'ArrowLeft') {
        e.preventDefault();
        var prev = featTabs[(idx - 1 + featTabs.length) % featTabs.length];
        prev.focus();
        selectFeature(prev);
      }
    });
  });

  // Platform OS switch
  document.querySelectorAll('[data-os-tab]').forEach(function (tab) {
    tab.setAttribute('aria-selected', tab.getAttribute('data-os-tab') === activeOs ? 'true' : 'false');
    tab.addEventListener('click', function () {
      activeOs = tab.getAttribute('data-os-tab');
      document.querySelectorAll('[data-os-tab]').forEach(function (t) {
        t.setAttribute('aria-selected', t === tab ? 'true' : 'false');
      });
      renderOsSteps();
    });
  });

  // Subtle single orchestrated scroll reveal
  var reduced = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  if ('IntersectionObserver' in window && !reduced) {
    document.documentElement.classList.add('has-reveal');
    var obs = new IntersectionObserver(function (entries) {
      entries.forEach(function (entry) {
        if (entry.isIntersecting) {
          entry.target.classList.add('is-visible');
          obs.unobserve(entry.target);
        }
      });
    }, { threshold: 0.08 });
    document.querySelectorAll('[data-reveal]').forEach(function (el) {
      obs.observe(el);
    });
  }

  applyTheme(document.documentElement.dataset.theme || 'light');
  applyLang(currentLang(), false);
})();
