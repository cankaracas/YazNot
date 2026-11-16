(function () {
  'use strict';

  var dict = {
    'meta.title': {
      tr: 'YazNot — Windows ve web için çevrimdışı not defteri',
      en: 'YazNot — an offline notebook for Windows and the web'
    },
    'meta.description': {
      tr: 'Açık kaynak not defteri: Windows ve tarayıcıda çalışır. Notlar önce cihazda, sonra hesabında. Türkçe ve İngilizce konuşma cihazda yazıya dönüşür.',
      en: 'An open-source notebook for Windows and the browser. Notes save on your device first, then sync to your account. Turkish and English speech stays on the device.'
    },
    'meta.ogTitle': { tr: 'YazNot', en: 'YazNot' },
    'meta.ogDescription': {
      tr: 'Yaz, konuş, kaybetme. Windows ve tarayıcıda çalışan açık kaynak not defteri.',
      en: "Write, speak, don't lose it. An open-source notebook for Windows and the browser."
    },

    skip: { tr: 'İçeriğe geç', en: 'Skip to content' },

    'nav.film': { tr: 'Tanıtım', en: 'Tour' },
    'nav.works': { tr: 'Ne yapar', en: 'What it does' },
    'nav.devices': { tr: 'Cihazlar', en: 'Devices' },
    'nav.guide': { tr: 'Kılavuz', en: 'Guide' },
    'nav.open': { tr: "YazNot'u aç", en: 'Open YazNot' },
    'nav.aria': { tr: 'Sayfa', en: 'Page' },

    'hero.kicker': { tr: 'YazNot 1.0 · Windows ve web', en: 'YazNot 1.0 · Windows and the web' },
    'hero.title': {
      tr: 'Yaz. Konuş.<br><em>Kaybolmasın.</em>',
      en: 'Write. Speak.<br><em>Nothing lost.</em>'
    },
    'hero.lead': {
      tr: 'Yazdığın her şey önce bu cihazda kaydedilir: internet olmasa da yazabilirsin, bağlantı gelince notlar kendiliğinden eşitlenir. Konuşma da cihazında yazıya dönüşür; kayıt bir sunucuya gitmez.',
      en: 'Everything you write is saved on this device first. Keep writing with no connection; notes sync on their own when it comes back. Speech works the same way: the model runs on your device, so recordings never reach a server.'
    },
    'hero.open': { tr: "YazNot'u aç", en: 'Open YazNot' },
    'hero.openSub': {
      tr: 'Tarayıcıda açılır · telefonda uygulama olur',
      en: 'In the browser · an app on your phone'
    },
    'hero.download': { tr: 'Windows için indir', en: 'Download for Windows' },
    'hero.downloadSub': { tr: '4,5 MB · kurulum dosyası', en: '4.5 MB · installer' },
    'hero.meta': {
      tr: 'Ücretsiz · açık kaynak · giriş gerekir',
      en: 'Free · open source · sign-in required'
    },
    'hero.alt': {
      tr: 'YazNot uygulamasının bölüm ekranı',
      en: 'The editor in the YazNot app'
    },
    'hero.caption': {
      tr: 'Bölüm ekranı · demo hesap',
      en: 'Editor · demo account'
    },

    'proof.aria': { tr: 'Özellikler', en: 'Features' },
    'proof.offline': { tr: 'Çevrimdışı çalışır', en: 'Works offline' },
    'proof.speech': { tr: 'Ses sunucuya gitmez', en: 'Audio stays on the device' },
    'proof.backup': { tr: 'Masaüstünde günlük yedek', en: 'Daily backup on desktop' },
    'proof.export': { tr: 'PDF · TXT · Markdown', en: 'PDF · TXT · Markdown' },

    'film.kicker': { tr: 'Tanıtım filmi', en: 'Video' },
    'film.title': { tr: '37 saniyede YazNot.', en: 'YazNot in 37 seconds.' },
    'film.lead': {
      tr: 'Sessiz bir tanıtım: gerçek arayüz, demo hesap, sesli anlatım yok.',
      en: 'A silent introduction: the real interface, a demo account, no voice-over.'
    },
    'film.aria': { tr: 'YazNot tanıtım videosu', en: 'YazNot introduction video' },
    'film.fallback': {
      tr: 'Tarayıcın videoyu oynatamıyor. <a href="tanitim.mp4">MP4 olarak indir</a>.',
      en: 'Your browser cannot play the video. <a href="tanitim-en.mp4">Download the MP4</a>.'
    },
    'film.meta': { tr: '37 sn · sessiz · 1080p', en: '37 sec · silent · 1080p' },

    'works.kicker': { tr: 'Ne yapar', en: 'What it does' },
    'works.title': { tr: 'Yaz. Konuş. Sakla.', en: 'Write. Speak. Keep.' },
    'works.lead': {
      tr: 'Defterin üç işi var: yazmak, konuşmayı yazıya çevirmek ve aynı notları her cihazda bulmak.',
      en: 'Three jobs in one notebook: writing, turning speech into text, and finding the same notes on every device.'
    },
    'works.oneTitle': { tr: 'Yaz.', en: 'Write.' },
    'works.oneBody': {
      tr: 'Bölümler ve gruplar, zengin metin. Araç çubuğunda başlık, liste, alıntı, bağlantı ve görsel var; kelime sayısı ve okuma süresi başlığın altında. Her değişiklik kendiliğinden kaydedilir.',
      en: 'Sections and groups, rich text. The toolbar has headings, lists, quotes, links and images, and the word count and reading time sit under the title. Every change is saved as you type.'
    },
    'works.twoTitle': { tr: 'Konuş.', en: 'Speak.' },
    'works.twoBody': {
      tr: 'Mikrofonu aç, konuş. Türkçe ya da İngilizce, cihazdaki modelle yazıya dönüşür. 2 dakikaya kadar kayıt, 5 dakikaya kadar ses dosyası; model bir kez indirilir (56 MB), sonra çevrimdışı çalışır.',
      en: 'Open the microphone and talk. Turkish or English becomes text on your device. Up to 2 minutes of recording or a 5-minute audio file; the 56 MB model downloads once, then works offline.'
    },
    'works.threeTitle': { tr: 'Sakla.', en: 'Keep.' },
    'works.threeBody': {
      tr: 'Not önce bu cihazda durur, sonra hesabına eşitlenir. Çevrimdışıyken biriken değişiklikler bağlantı gelince gönderilir. Masaüstünde her gün yedek alınır: hesap başına son 7 kopya.',
      en: 'A note is stored on this device first, then synced to your account. Changes made offline are sent when the connection returns. On desktop a backup runs every day and keeps the last 7 copies per account.'
    },

    'tools.kicker': { tr: 'Ayrıntılar', en: 'Details' },
    'tools.title': {
      tr: 'Yazının önüne geçmeyen aletler.',
      en: 'Tools that stay out of your writing.'
    },
    'tools.lead': {
      tr: 'Hepsi kısayoldan ya da ⋯ menüsünden açılır. Editörün üstünde düğme kalabalığı yok.',
      en: 'Each one opens from a shortcut or the ⋯ menu. No button clutter above the editor.'
    },
    'tools.searchTitle': { tr: 'Arama', en: 'Search' },
    'tools.searchBody': {
      tr: '<code>Ctrl + K</code> bütün notlarda başlık ve metin arar. Açık bölümün araması <code>Ctrl + F</code>.',
      en: '<code>Ctrl + K</code> searches titles and text across all notes. <code>Ctrl + F</code> searches the open section.'
    },
    'tools.focusTitle': { tr: 'Odak ve okuma', en: 'Focus and reading' },
    'tools.focusBody': {
      tr: '<code>Ctrl + Shift + F</code> odak modu. Oku, bölümü tek sayfa gibi açar ve ilerlemeyi yüzdeyle gösterir.',
      en: '<code>Ctrl + Shift + F</code> is focus mode. Read opens a section as one page and shows progress as a percentage.'
    },
    'tools.sectionsTitle': { tr: 'Bölümler', en: 'Sections' },
    'tools.sectionsBody': {
      tr: 'Düz liste ya da gruplu düzen. Emoji, renk, liste ya da kart görünümü; sıralamayı sürükleyerek değiştir.',
      en: 'Flat list or grouped layout. Emoji, colour, list or card view; drag to reorder.'
    },
    'tools.trashTitle': { tr: 'Geri dönüşüm', en: 'Trash' },
    'tools.trashBody': {
      tr: 'Sildiğin her şey 30 gün geri dönüşümde bekler. Bildirimdeki Geri Al hemen geri getirir.',
      en: 'Everything you delete waits 30 days in the trash. Undo in the notification brings it back at once.'
    },
    'tools.backupTitle': { tr: 'Yedek', en: 'Backup' },
    'tools.backupBody': {
      tr: 'Masaüstünde her gün kendiliğinden yedek alınır, hesap başına son 7 kopya saklanır. JSON olarak alıp geri yükleyebilirsin.',
      en: 'On desktop a backup runs every day and keeps the last 7 copies per account. You can also save and restore JSON.'
    },
    'tools.transferTitle': { tr: 'İçe ve dışa', en: 'Import and export' },
    'tools.transferBody': {
      tr: 'Notu PDF, TXT ya da Markdown olarak kaydet. TXT, Markdown ve PDF içe aktar; bölümün tamamını tek Markdown dosyası olarak dışa aktar.',
      en: 'Save a note as PDF, TXT or Markdown. Import TXT, Markdown or PDF; export a whole section as one Markdown file.'
    },
    'tools.sharingTitle': { tr: 'Paylaşım', en: 'Sharing' },
    'tools.sharingBody': {
      tr: "Bölümü, grubu ya da notu e-postayla gönder. Alıcı Paylaşımlar → Gelen'den kabul eder, kendi hesabına ekler.",
      en: 'Send a section, group or note by email. The recipient accepts it from Shares → Incoming and adds it to their own account.'
    },
    'tools.accountsTitle': { tr: 'Hesaplar', en: 'Accounts' },
    'tools.accountsBody': {
      tr: 'Tek cihazda birden çok hesap. Notlar, geri dönüşüm ve ayarlar hesap başına ayrı tutulur.',
      en: 'Several accounts on one device. Notes, trash and settings are kept separate for each.'
    },

    'devices.kicker': { tr: 'Cihazlar', en: 'Devices' },
    'devices.title': { tr: 'Aynı defter, her cihazda.', en: 'One notebook, on every device.' },
    'devices.lead': {
      tr: "Windows'ta uzun yazılar, telefonda hızlı notlar; ikisi aynı hesapta buluşur.",
      en: 'Long writing on Windows, quick notes on the phone; both meet in the same account.'
    },
    'devices.desktopLabel': { tr: 'Windows', en: 'Windows' },
    'devices.desktopTitle': { tr: 'Masaüstü uygulaması.', en: 'The desktop app.' },
    'devices.desktopBody': {
      tr: "Tek kurulum, 4,5 MB. WebView2 ile çalışır; Windows 10 ve 11'de başka bir şey kurmak gerekmez. İnternet olmadan yaz, bağlantı gelince eşitle.",
      en: 'One 4.5 MB install. It runs on WebView2, which Windows 10 and 11 already have. Write without a connection and sync when it returns.'
    },
    'devices.desktopOne': {
      tr: 'Yerel PDF dışa aktarma ve dosyaya kaydetme',
      en: 'PDF export and saving files locally'
    },
    'devices.desktopTwo': { tr: 'Her gün otomatik yedek (son 7)', en: 'A daily automatic backup (last 7)' },
    'devices.desktopThree': {
      tr: 'İlk açılışta eski yedekten taşıma',
      en: 'Migration from an older backup on first launch'
    },
    'devices.desktopCta': { tr: 'Windows için indir', en: 'Download for Windows' },
    'devices.desktopCtaSub': { tr: '4,5 MB · Windows 10/11', en: '4.5 MB · Windows 10/11' },
    'devices.desktopNote': {
      tr: 'Kurulum paketi kod imzalı değil. SmartScreen uyarırsa: Daha fazla bilgi → Yine de çalıştır.',
      en: 'The installer is not code-signed. If SmartScreen warns: More info → Run anyway.'
    },
    'devices.phoneLabel': { tr: 'Telefon · PWA', en: 'Phone · PWA' },
    'devices.phoneTitle': { tr: 'Tarayıcıda, uygulama gibi.', en: 'An app from the browser.' },
    'devices.phoneBody': {
      tr: 'Mağaza indirmesi yok. Adresi aç, ana ekranına ekle; aynı hesap, aynı notlar.',
      en: 'No store download. Open the address, add it to your home screen; the same account brings the same notes.'
    },
    'devices.phoneOne': { tr: 'Adresi aç.', en: 'Open the address.' },
    'devices.phoneTwo': { tr: 'Ana ekrana ekle.', en: 'Add it to your home screen.' },
    'devices.phoneNote': {
      tr: 'Android Chrome: Uygulamayı yükle · iPhone Safari: Paylaş → Ana Ekrana Ekle',
      en: 'Android Chrome: Install app · iPhone Safari: Share → Add to Home Screen'
    },
    'devices.phoneCta': { tr: 'Telefonda aç →', en: 'Open on your phone →' },

    'guide.kicker': { tr: 'Kılavuz', en: 'Guide' },
    'guide.title': { tr: 'Kılavuz uygulamanın içinde.', en: 'The guide is inside the app.' },
    'guide.lead': {
      tr: 'Sağ alttaki ? düğmesi her ekranda durur ve çevrimdışı çalışır. Aynı metnin PDF sürümü de var.',
      en: 'The ? button in the bottom-right corner is on every screen and works offline. The same text also ships as a PDF.'
    },
    'guide.cover': { tr: 'Kullanım kılavuzu', en: 'User guide' },
    'guide.topic1': { tr: 'İlk not ve bölümler', en: 'The first note and sections' },
    'guide.topic2': { tr: 'Sesten metne', en: 'Speech to text' },
    'guide.topic3': { tr: 'Yedek, dışa aktarma, paylaşım', en: 'Backup, export, sharing' },
    'guide.topic4': { tr: 'Kısayollar ve sorun giderme', en: 'Shortcuts and troubleshooting' },
    'guide.pdf': { tr: "PDF'i aç", en: 'Open the PDF' },
    'guide.open': { tr: 'Uygulamada aç →', en: 'Open in the app →' },
    'guide.pdfNote': { tr: 'PDF · 7 sayfa · Türkçe', en: 'PDF · 7 pages · English' },

    'faq.kicker': { tr: 'Kısa cevaplar', en: 'Short answers' },
    'faq.title': { tr: 'Sık sorulanlar.', en: 'Common questions.' },
    'faq.lead': { tr: 'Kurulumdan önce bilinmesi gerekenler.', en: 'What to know before you install.' },
    'faq.q1': { tr: 'Ücretsiz mi?', en: 'Is it free?' },
    'faq.a1': {
      tr: 'Evet. Uygulama MIT lisansıyla açık kaynak; Windows kurulumu ve web sürümü ücretsiz.',
      en: 'Yes. The app is open source under the MIT licence; the Windows installer and the web app are free.'
    },
    'faq.q2': { tr: 'Hesap açmam gerekiyor mu?', en: 'Do I need an account?' },
    'faq.a2': {
      tr: 'Evet. Google hesabıyla ya da e-postana gelen tek kullanımlık kodla giriş yaparsın. Notlar hesaba bağlıdır; aynı cihazda birden çok hesap açabilirsin.',
      en: 'Yes. Sign in with Google or a one-time code sent to your email. Notes are tied to the account, and one device can hold several accounts.'
    },
    'faq.q3': { tr: 'Notlarım nerede duruyor?', en: 'Where are my notes stored?' },
    'faq.a3': {
      tr: 'Önce cihazında durur; giriş yaptığında hesabına bağlı Supabase veritabanına eşitlenir. Uygulamada reklam, analitik ya da kullanım takibi yok. Her şeyi JSON, Markdown, TXT ya da PDF olarak dışa aktarabilirsin.',
      en: 'On your device first, then in the Supabase database behind your account when you are signed in. There is no advertising, analytics or usage tracking. You can export everything as JSON, Markdown, TXT or PDF.'
    },
    'faq.q4': { tr: 'Ses kaydım bir sunucuya gidiyor mu?', en: 'Does my audio reach a server?' },
    'faq.a4': {
      tr: "Hayır. Model cihazında çalışır; ilk kullanımda yaklaşık 56 MB'lık model bir kez indirilir. Kayıtlar ve ses dosyaları yüklenmez.",
      en: 'No. The model runs on your device; it downloads once (about 56 MB) on first use. Recordings and audio files are never uploaded.'
    },

    'faq.q5': { tr: 'Arayüz hangi dillerde?', en: 'Which languages does the interface use?' },
    'faq.a5': {
      tr: 'Türkçe ve İngilizce. ⋯ → Ayarlar → Dil ile değiştirilir; seçim cihazda hatırlanır.',
      en: 'Turkish and English. Change it under ⋯ → Settings → Language; the choice is remembered on the device.'
    },

    'footer.tagline': {
      tr: 'Notlar senin. İstediğin cihazda yaz, istediğin an dışa aktar.',
      en: 'Your notes are yours. Write on any device, export them whenever you like.'
    },
    'footer.app': { tr: 'Uygulama', en: 'App' },
    'footer.download': { tr: 'Windows', en: 'Windows' },
    'footer.guide': { tr: 'Kılavuz', en: 'Guide' },
    'footer.privacy': { tr: 'Gizlilik', en: 'Privacy' },
    'footer.colophon': { tr: 'Açık kaynak · MIT lisansı', en: 'Open source · MIT licence' },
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
