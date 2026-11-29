(function () {
  'use strict';

  var dict = {
    'meta.title': {
      tr: 'YazNot — Windows, Telefon ve Tablet İçin Çevrimdışı Öncelikli Not Defteri',
      en: 'YazNot — Offline-First Notebook for Windows, Phones & Tablets'
    },
    'meta.description': {
      tr: 'Windows masaüstü ile Android ve iOS telefon ve tabletler için açık kaynak not uygulaması. Notlarınız önce cihazınızda kaydedilir, internet gelince eşitlenir; Türkçe ve İngilizce sesli notlar tamamen cihazınızda yazıya dönüşür.',
      en: 'An open-source notebook for Windows desktop and Android/iOS phones and tablets (PWA). Notes save locally first and sync when back online, with private on-device Turkish and English speech-to-text.'
    },
    'meta.ogTitle': {
      tr: 'YazNot — Sakin, Hızlı ve Çevrimdışı Not Defteri',
      en: 'YazNot — Calm, Offline-First Note-Taking'
    },
    'meta.ogDescription': {
      tr: 'İnternet yokken bile yazın, sesinizi cihazınızda yazıya çevirin, tüm cihazlarınızda aynı defterle devam edin. Ücretsiz ve açık kaynak.',
      en: 'Write offline, dictate with on-device speech-to-text, and pick up on any device. Lightweight, private, and open source.'
    },

    skip: { tr: 'İçeriğe geç', en: 'Skip to content' },

    'nav.film': { tr: 'Tanıtım', en: 'Overview' },
    'nav.works': { tr: 'Özellikler', en: 'Features' },
    'nav.devices': { tr: 'Platformlar', en: 'Platforms' },
    'nav.guide': { tr: 'Kılavuz', en: 'Guide' },
    'nav.open': { tr: 'Uygulamayı Aç', en: 'Open App' },
    'nav.aria': { tr: 'Gezinme menüsü', en: 'Main navigation' },

    'hero.kicker': { tr: 'YazNot 1.0 · Windows, Telefon ve Tablet', en: 'YazNot 1.0 · Windows, Phones & Tablets' },
    'hero.title': {
      tr: 'Düşünceleriniz için<br><em>sakin bir defter.</em>',
      en: 'A calmer home<br><em>for your notes.</em>'
    },
    'hero.lead': {
      tr: 'Notlarınız önce cihazınıza kaydedilir; internet kesilse de yazmaya devam edersiniz, bağlantı döndüğünde hesabınızla kendiliğinden eşitlenir. Sesinizi yazıya çeviren yapay zekâ modeli de doğrudan cihazınızda çalışır — kayıtlarınız hiçbir sunucuya gönderilmez.',
      en: 'Every note is saved to your device first, so you can keep writing offline and sync automatically whenever your connection returns. Built-in speech-to-text runs entirely on your device as well—your voice never touches a server.'
    },
    'hero.open': { tr: "Mobil ve Web'de Aç", en: 'Open Mobile & Web App' },
    'hero.openSub': {
      tr: 'Android ve iOS telefon/tabletler için mağazasız kurulum (PWA)',
      en: 'Install on Android & iOS phones/tablets — no app store needed'
    },
    'hero.download': { tr: 'Windows için İndir', en: 'Download for Windows' },
    'hero.downloadSub': { tr: '2,0 MB · Windows 10 ve 11 kurulumu', en: '2.0 MB · Windows 10 & 11 installer' },
    'hero.meta': {
      tr: 'Ücretsiz · Açık kaynak (MIT) · Reklamsız ve izlemesiz',
      en: 'Free · Open source (MIT) · No ads, no tracking'
    },
    'hero.alt': {
      tr: 'YazNot uygulamasının bölüm ve not görünümü',
      en: 'The YazNot editor and sections workspace'
    },
    'hero.caption': {
      tr: 'Gerçek uygulama arayüzü · örnek hesap',
      en: 'Actual app interface · demo workspace'
    },

    'proof.aria': { tr: 'Öne çıkan özellikler', en: 'Key highlights' },
    'proof.offline': { tr: 'Anında açılış · çevrimdışı eşitleme', en: 'Instant launch · offline-first sync' },
    'proof.speech': { tr: 'Cihazda çalışan sesli not', en: 'On-device speech-to-text' },
    'proof.backup': { tr: 'Günlük otomatik masaüstü yedek', en: 'Daily automatic desktop backups' },
    'proof.export': { tr: 'PDF, Markdown ve TXT desteği', en: 'PDF, Markdown & TXT support' },

    'film.kicker': { tr: 'Kısa tanıtım', en: 'Product tour' },
    'film.title': { tr: '37 saniyede YazNot deneyimi.', en: 'See YazNot in 37 seconds.' },
    'film.lead': {
      tr: 'Gerçek arayüz görüntüleriyle hazırlanmış, sessiz ve doğrudan bir bakış.',
      en: 'A quiet, unhurried walkthrough featuring the actual desktop and web interface.'
    },
    'film.aria': { tr: 'YazNot tanıtım filmi', en: 'YazNot introduction film' },
    'film.fallback': {
      tr: 'Tarayıcınız videoyu oynatamıyor. <a href="tanitim.mp4">MP4 olarak indirin</a>.',
      en: 'Your browser cannot play the video. <a href="tanitim-en.mp4">Download the MP4</a>.'
    },
    'film.meta': { tr: '37 sn · sessiz · 1080p', en: '37 sec · silent · 1080p' },

    'works.kicker': { tr: 'Temel yetenekler', en: 'Core capabilities' },
    'works.title': { tr: 'Yazın. Konuşun. Güvende tutun.', en: 'Write. Speak. Keep it safe.' },
    'works.lead': {
      tr: 'Gereksiz karmaşadan arındırılmış üç temel işlev: düzenli yazmak, sesi yerel olarak metne çevirmek ve tüm cihazlarda aynı defterle buluşmak.',
      en: 'Three focused pillars without the clutter: structured writing, private local dictation, and effortless continuity across every device.'
    },
    'works.oneTitle': { tr: 'Yazın.', en: 'Write.' },
    'works.oneBody': {
      tr: 'Düz listeler ya da alt kategorili bölümlerle çalışın. Başlık, liste, alıntı, bağlantı ve görsel desteği; canlı kelime sayısı ve okuma süresi elinizin altında. Her satır yazdığınız anda kaydedilir.',
      en: 'Organize with flat lists or grouped sections. Format effortlessly with headings, lists, quotes, links, and images, backed by live word count, reading time, and instant auto-save.'
    },
    'works.twoTitle': { tr: 'Konuşun.', en: 'Speak.' },
    'works.twoBody': {
      tr: 'Mikrofonu açın ve konuşun; Türkçe, İngilizce ya da karma konuşmalar Rust/WebAssembly çekirdeğiyle cihazınızda yazıya dönüşsün. 2 dakikaya kadar canlı kayıt veya 5 dakikaya kadar ses dosyası desteği. Model ilk kullanımda bir kez indirilir, sonra tamamen çevrimdışı çalışır.',
      en: 'Press record and speak naturally in Turkish, English, or both—processed locally by the Rust/WebAssembly speech core. Supports up to 2-minute live recordings and 5-minute audio files. After a one-time download on first use, transcription works completely offline.'
    },
    'works.threeTitle': { tr: 'Güvende tutun.', en: 'Keep it safe.' },
    'works.threeBody': {
      tr: 'Açılışta notlarınız cihazınızdaki yerel IndexedDB önbelleğinden anında yüklenir, bulut eşitlemesi arka planda çalışır. Masaüstünde her gün otomatik yedek alınır ve hesap başına son 7 kopya güvenle saklanır.',
      en: 'On launch, your notes load instantly from local IndexedDB while cloud sync runs in the background. On desktop, YazNot creates a daily local backup and retains the last 7 snapshots per account.'
    },

    'tools.kicker': { tr: 'Ayrıntılar', en: 'Under the hood' },
    'tools.title': {
      tr: 'Yazının önüne geçmeyen güçlü araçlar.',
      en: 'Thoughtful tools that stay out of your way.'
    },
    'tools.lead': {
      tr: 'Gelişmiş özellikler klavye kısayollarının ve sade menülerin arkasında durur; editörde görsel kalabalık yoktur.',
      en: 'Every power feature lives behind a keyboard shortcut or the ⋯ menu—keeping your writing surface clean.'
    },
    'tools.searchTitle': { tr: 'Anlık arama', en: 'Instant search' },
    'tools.searchBody': {
      tr: '<code>Ctrl + K</code> ile tüm notlarda başlık ve içerik arayın; <code>Ctrl + F</code> ile yalnızca açık bölümde filtreleyin.',
      en: 'Press <code>Ctrl + K</code> to search across every notebook, or <code>Ctrl + F</code> to filter inside the current section.'
    },
    'tools.focusTitle': { tr: 'Odak ve okuma', en: 'Focus & reader' },
    'tools.focusBody': {
      tr: '<code>Ctrl + Shift + F</code> ile dikkat dağıtan her şeyi gizleyin. Oku modu, bir bölümü kitap gibi tek sayfada açar ve ilerlemeyi yüzdeyle gösterir.',
      en: 'Use <code>Ctrl + Shift + F</code> for distraction-free focus mode, or open Read view to browse an entire section like a book with progress tracking.'
    },
    'tools.sectionsTitle': { tr: 'Esnek düzen', en: 'Flexible layout' },
    'tools.sectionsBody': {
      tr: 'Düz liste veya alt kategorili yapı; emoji, renk vurgusu, liste ya da kart görünümü. Bölümleri sürükleyip bırakarak sıralayın.',
      en: 'Choose flat lists or two-level groups, customize with emojis and accent colors, switch between list and card grids, and drag to reorder.'
    },
    'tools.trashTitle': { tr: 'Geri dönüşüm', en: '30-day trash' },
    'tools.trashBody': {
      tr: 'Silinen bölüm, grup ve notlar 30 gün boyunca geri dönüşüm kutusunda korunur. Bildirimdeki Geri Al ile anında kurtarabilirsiniz.',
      en: 'Deleted sections, groups, and notes stay in the trash for 30 days, with an instant Undo toast right after deletion.'
    },
    'tools.backupTitle': { tr: 'Yedekleme', en: 'Backups' },
    'tools.backupBody': {
      tr: 'Masaüstünde günlük otomatik yedek (hesap başına son 7 kopya). İstediğiniz an taşınabilir JSON yedeği alıp geri yükleyebilirsiniz.',
      en: 'Daily automatic snapshots on desktop (last 7 per account), plus manual portable JSON export and two-mode restore.'
    },
    'tools.transferTitle': { tr: 'İçe ve dışa aktar', en: 'Import & export' },
    'tools.transferBody': {
      tr: 'Notları PDF, TXT veya Markdown olarak dışa aktarın. TXT, Markdown ve metin tabanlı PDF dosyalarını güvenle içe aktarın.',
      en: 'Export individual notes as PDF, TXT, or Markdown, export whole sections as Markdown, and safely import TXT, Markdown, or PDF files.'
    },
    'tools.sharingTitle': { tr: 'Paylaşım', en: 'Sharing' },
    'tools.sharingBody': {
      tr: 'Bir bölümü, grubu veya notu e-postayla gönderin. Alıcı Paylaşımlar → Gelen sekmesinden kabul edip kendi defterine eklesin.',
      en: 'Send a section, group, or note directly to another user by email. Recipients review and accept it under Shares → Incoming.'
    },
    'tools.accountsTitle': { tr: 'Çoklu hesap', en: 'Multi-account' },
    'tools.accountsBody': {
      tr: 'Aynı cihazda birden fazla hesabı açık tutun. Her hesabın notları, geri dönüşümü ve ayarları birbirinden tamamen ayrıdır.',
      en: 'Keep multiple accounts signed in on one device with strictly isolated notes, trash, and preferences per account.'
    },

    'devices.kicker': { tr: 'Platformlar', en: 'Platforms' },
    'devices.title': { tr: 'Tek defter, her cihazda.', en: 'One notebook, across all your devices.' },
    'devices.lead': {
      tr: 'Bilgisayarınızda uzun notlar üzerinde çalışın; telefon ve tabletinizde ana ekranınıza eklediğiniz PWA mobil sürümüyle her yerden devam edin.',
      en: 'Draft long-form work on Windows and pick up anywhere on your phone or tablet with the installable PWA mobile edition—always synced to one account.'
    },
    'devices.desktopLabel': { tr: 'Windows Masaüstü', en: 'Windows Desktop' },
    'devices.desktopTitle': { tr: 'Hafif ve yerel uygulama.', en: 'Lightweight native app.' },
    'devices.desktopBody': {
      tr: 'Yalnızca 2,4 MB tek kurulum dosyası. Tauri 2, Rust ve Windows 10/11 üzerindeki yerleşik WebView2 ile çalışır; ek bağımlılık gerektirmez.',
      en: 'A single 2.4 MB installer powered by Tauri 2, Rust, and built-in WebView2 on Windows 10 and 11—no extra runtimes needed.'
    },
    'devices.desktopOne': {
      tr: 'Yerel PDF dışa/içe aktarma (saf Rust) ve doğrudan diske kaydetme',
      en: 'Native PDF export & pure-Rust PDF import with direct file saving'
    },
    'devices.desktopTwo': { tr: 'Her gün otomatik yerel JSON yedekleme (son 7 kopya)', en: 'Daily automatic local JSON backups (last 7 copies)' },
    'devices.desktopThree': {
      tr: 'İlk açılışta eski yedeklerden tek tıkla veri taşıma',
      en: 'One-click migration from older backups on first launch'
    },
    'devices.desktopCta': { tr: 'Windows için İndir', en: 'Download for Windows' },
    'devices.desktopCtaSub': { tr: '2,0 MB · Windows 10/11 (64-bit)', en: '2.0 MB · Windows 10/11 (64-bit)' },
    'devices.desktopNote': {
      tr: 'Kurulum dosyası henüz kod imzalı değildir. Windows SmartScreen uyarırsa: Daha fazla bilgi → Yine de çalıştır adımlarını izleyin.',
      en: 'The installer is not code-signed yet. If Windows SmartScreen warns you, choose More info → Run anyway.'
    },
    'devices.phoneLabel': { tr: 'Telefon ve Tablet · Android / iOS (PWA)', en: 'Phones & Tablets · Android / iOS (PWA)' },
    'devices.phoneTitle': { tr: 'Mobil sürüm: mağazasız, tam ekran uygulama.', en: 'The mobile app—no app store needed.' },
    'devices.phoneBody': {
      tr: "YazNot'un telefon ve tablet sürümü PWA olarak sunulur. Tamamen ücretsiz ve kâr amacı gütmeyen açık kaynak bir proje olduğu için App Store veya Play Store yerine doğrudan ana ekranınıza kurulur; tam ekran açılır, çevrimdışı çalışır ve Windows ile anında eşitlenir.",
      en: "YazNot's edition for Android and iOS phones and tablets ships as an installable PWA. Because YazNot is a free, non-profit open-source project, it skips app-store fees and installs straight to your home screen—running full-screen, working offline, and staying synced with Windows."
    },
    'devices.phoneOne': { tr: 'Telefon veya tabletinizin tarayıcısında YazNot\'u açın.', en: 'Open YazNot in your phone or tablet browser.' },
    'devices.phoneTwo': { tr: 'Ana ekranınıza ekleyip gerçek bir mobil uygulama gibi kullanın.', en: 'Add it to your home screen and use it like a native mobile app.' },
    'devices.phoneNote': {
      tr: 'Android (Chrome): Menü → Uygulamayı yükle · iPhone / iPad (Safari): Paylaş → Ana Ekrana Ekle',
      en: 'Android (Chrome): Menu → Install app · iPhone / iPad (Safari): Share → Add to Home Screen'
    },
    'devices.phoneCta': { tr: 'Telefon / Tablette Aç →', en: 'Open on Phone / Tablet →' },

    'guide.kicker': { tr: 'Kullanım kılavuzu', en: 'User guide' },
    'guide.title': { tr: 'Aradığınız her yanıt uygulamanın içinde.', en: 'Built-in documentation, always offline.' },
    'guide.lead': {
      tr: 'Her ekranın sağ alt köşesindeki ? düğmesi çevrimdışı çalışan kapsamlı kılavuzu açar. Dilerseniz PDF sürümünü de indirebilirsiniz.',
      en: 'Tap the ? button in the bottom-right corner on any screen to open the offline guide, or download the printable PDF edition.'
    },
    'guide.cover': { tr: 'Kullanım Kılavuzu', en: 'User Guide' },
    'guide.topic1': { tr: 'Başlarken, bölümler ve düzen', en: 'Getting started, sections & layouts' },
    'guide.topic2': { tr: 'Cihazda sesten metne dikte', en: 'On-device speech-to-text' },
    'guide.topic3': { tr: 'Yedekleme, içe/dışa aktarma ve paylaşım', en: 'Backups, import/export & sharing' },
    'guide.topic4': { tr: 'Klavye kısayolları ve sorun giderme', en: 'Keyboard shortcuts & troubleshooting' },
    'guide.pdf': { tr: 'PDF Kılavuzu Aç', en: 'Open PDF Guide' },
    'guide.open': { tr: 'Uygulamayı Başlat →', en: 'Open in App →' },
    'guide.pdfNote': { tr: 'PDF · 8 sayfa · Türkçe', en: 'PDF · 7 pages · English' },

    'faq.kicker': { tr: 'Sık sorulanlar', en: 'FAQ' },
    'faq.title': { tr: 'Merak edilenler.', en: 'Common questions.' },
    'faq.lead': { tr: 'Kullanmaya başlamadan önce bilmeniz gereken temel noktalar.', en: 'Everything you might want to know before getting started.' },
    'faq.q1': { tr: 'YazNot tamamen ücretsiz mi?', en: 'Is YazNot free?' },
    'faq.a1': {
      tr: 'Evet. YazNot, MIT lisansıyla yayınlanan ücretsiz, kâr amacı gütmeyen ve açık kaynaklı bir yazılımdır. Windows masaüstü uygulaması da telefon ve tabletler için sunulan PWA mobil sürümü de tamamen ücretsizdir; reklam veya abonelik içermez.',
      en: 'Yes. YazNot is a free, non-profit, open-source app under the MIT licence. Both the Windows desktop app and the installable PWA mobile edition for phones and tablets are completely free, with no ads or subscriptions.'
    },
    'faq.q2': { tr: 'Kullanmak için hesap açmam gerekir mi?', en: 'Do I need an account?' },
    'faq.a2': {
      tr: 'Evet. Notlarınızın cihazlar arasında eşitlenebilmesi için Google hesabınızla veya e-postanıza gelen tek kullanımlık kodla giriş yapmanız gerekir. Aynı cihazda birden fazla hesap kullanabilirsiniz.',
      en: 'Yes. Signing in with Google or a one-time email code links your notes for cross-device sync. You can keep multiple accounts signed in on the same device.'
    },
    'faq.q3': { tr: 'Notlarım nerede saklanıyor?', en: 'Where are my notes stored?' },
    'faq.a3': {
      tr: 'Notlarınız önce cihazınızdaki yerel IndexedDB veritabanına kaydedilir, ardından hesabınıza bağlı Supabase veritabanıyla eşitlenir. Uygulamada analitik veya takip kodu yoktur; tüm verilerinizi istediğiniz an JSON, Markdown, TXT veya PDF olarak dışa aktarabilirsiniz.',
      en: 'Notes are stored locally in IndexedDB first and synced to your account in Supabase. There is zero analytics or tracking, and you can export all your data anytime as JSON, Markdown, TXT, or PDF.'
    },
    'faq.q4': { tr: 'Ses kayıtlarım herhangi bir sunucuya gönderiliyor mu?', en: 'Is my voice audio ever uploaded?' },
    'faq.a4': {
      tr: 'Hayır. Ses çözümleme tamamen cihazınızda çalışır. İlk kullanımda yaklaşık 56 MB boyutundaki model bir kez indirilir ve önbelleğe alınır; kayıtlarınız ve ses dosyalarınız hiçbir zaman cihaz dışına çıkmaz.',
      en: 'Never. Transcription runs locally on your device. After a one-time ~56 MB model download on first use, all audio and transcripts stay strictly on your device.'
    },
    'faq.q5': { tr: 'Hangi dilleri destekliyor?', en: 'Which languages are supported?' },
    'faq.a5': {
      tr: 'Arayüz, kullanım kılavuzu ve sesten metne motoru Türkçe ve İngilizce dillerini destekler. Dili istediğiniz zaman ⋯ → Ayarlar → Dil üzerinden değiştirebilirsiniz.',
      en: 'The interface, user guide, and speech-to-text engine all support Turkish and English. You can switch languages anytime under ⋯ → Settings → Language.'
    },

    'footer.tagline': {
      tr: 'Notlarınız her zaman size aittir. İstediğiniz cihazda yazın, dilediğiniz formatta dışa aktarın.',
      en: 'Your notes belong to you. Write on any device, export in open formats anytime.'
    },
    'footer.app': { tr: 'Mobil / Web', en: 'Mobile / Web' },
    'footer.download': { tr: 'Windows', en: 'Windows' },
    'footer.guide': { tr: 'Kılavuz', en: 'Guide' },
    'footer.privacy': { tr: 'Gizlilik', en: 'Privacy' },
    'footer.colophon': { tr: 'Açık kaynak · MIT Lisansı', en: 'Open source · MIT Licence' },
    'footer.navAria': { tr: 'Alt bağlantılar', en: 'Footer links' }
  };

  var STORAGE_KEY = 'yaznot_site_lang';

  function currentLang() {
    var lang = document.documentElement.lang;
    return lang === 'en' ? 'en' : 'tr';
  }

  function apply(lang) {
    if (lang !== 'en' && lang !== 'tr') lang = 'tr';
    document.documentElement.lang = lang;
    document.documentElement.dataset.lang = lang;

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

    var shot = document.querySelector('.browser img');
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

    try { localStorage.setItem(STORAGE_KEY, lang); } catch (e) {}
    try {
      var url = new URL(location.href);
      url.searchParams.set('lang', lang);
      history.replaceState(null, '', url.toString());
    } catch (e) {}
  }

  document.querySelectorAll('[data-set-lang]').forEach(function (button) {
    button.addEventListener('click', function () {
      apply(button.getAttribute('data-set-lang'));
    });
  });

  apply(currentLang());
})();
