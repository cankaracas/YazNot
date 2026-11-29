# YazNot

[English](README.md) · **Türkçe**

YazNot, **Windows masaüstü** ile **Android ve iOS telefon ve tabletler** için tasarlanmış sakin, hızlı ve çevrimdışı öncelikli bir not defteridir. Notlarınızı bölümler ve isteğe bağlı alt gruplar halinde düzenleyin, Türkçe ve İngilizce konuşmalarınızı doğrudan cihazınızda yazıya çevirin ve internet bağlantınız olmasa bile kesintisiz yazmaya devam edin. Her değişiklik önce cihazınıza kaydedilir, bağlantı kurulduğunda hesabınızla Supabase üzerinden eşitlenir.

**Tauri 2**, **Rust** ve **WebAssembly** ile yalnızca **2,4 MB** boyutunda hafif bir Windows masaüstü kurulumu olarak derlenen YazNot, aynı arayüzü **telefonlar ve tabletler için kurulabilir bir PWA (Progressive Web App) mobil sürümü** olarak da sunar. Kâr amacı gütmeyen, ücretsiz ve açık kaynaklı bir proje olduğu için App Store veya Play Store ücretlerine takılmadan doğrudan ana ekranınıza kurulur, tam ekran ve çevrimdışı çalışır (ve dilediğiniz masaüstü tarayıcıdan da açılır). Arayüz ve uygulama içi kullanım kılavuzu tamamen çift dillidir (Türkçe ve İngilizce).

![YazNot editörü](vercel/app-shot-tr.png)

## Deneyin

- **Tanıtım sayfası:** [yaznot.vercel.app](https://yaznot.vercel.app/)
- **Mobil (Android/iOS PWA) ve Web:** [yaznot.vercel.app/app](https://yaznot.vercel.app/app/) — uygulama mağazası gerekmeden telefon ve tablet ana ekranına kurulur
- **Windows kurulumu:** [YazNot-Setup-1.0.0.exe](https://yaznot.vercel.app/YazNot-Setup-1.0.0.exe) (2,0 MB, Windows 10/11 64-bit)
- **Kullanım kılavuzu (PDF):** [Türkçe](https://yaznot.vercel.app/kilavuz.pdf) · [English](https://yaznot.vercel.app/kilavuz-en.pdf) (uygulamanın içinde de yer alır)
- **Kaynak kod:** [github.com/cankaracas/YazNot](https://github.com/cankaracas/YazNot)

Cihazlar arası eşitleme için Google hesabınızla veya e-postanıza gelen tek kullanımlık kodla oturum açmanız gerekir. Yayınlanan web uygulaması `vercel/app/config.js` içindeki Supabase projesini kullanır; kendi derlemeniz ise yapılandırdığınız Supabase projesine bağlanır.

## Öne çıkan yetenekler

- **Anında açılış ve çevrimdışı öncelikli mimari.** Açılışta notlarınız cihazdaki IndexedDB önbelleğinden anında ekrana gelir, bulut eşitlemesi arka planda çalışır. Mobil PWA sürümü Stale-While-Revalidate service worker ile açılış gecikmesini ortadan kaldırır.
- **Rust + WebAssembly çekirdeği ve cihazda gizli sesli not.** HTML temizleme, Markdown/HTML dönüştürme, arama, istatistik ve çöp/yedek birleştirme `rust/text-core` (WASM) içinde; ses DSP, mel-fbank, SentencePiece ve CTC/beam çözümleme ise `rust/stt-core` (WASM) içinde çalışır. [Duyu-small](https://huggingface.co/KaanAydinli/Duyu-small) int8 ONNX modeli ilk kullanımda SHA-256 doğrulamasıyla indirilir (masaüstünde ONNX Runtime WASM dosyası da tek seferlik doğrulanıp önbelleğe alınır; böylece kurulum **2,4 MB** kalır) ve sonrasında tamamen çevrimdışı çalışır. Ses kayıtlarınız hiçbir sunucuya gönderilmez.
- **Düzenli ve dikkat dağıtmayan yazma alanı.** Düz listeler veya iki kademeli alt kategorili bölümler, emoji ve renk vurguları, liste veya kart görünümü, zengin metin (başlıklar, listeler, alıntılar, bağlantılar, sıkıştırılmış görseller), canlı kelime sayısı, okuma süresi, `Ctrl+Shift+F` odak modu ve kitap gibi okuma görünümü.
- **Hızlı arama ve güvenli kurtarma.** `Ctrl+K` tüm notlarda, `Ctrl+F` açık bölümde arama yapar. Toplu seçimle taşıyın, dışa aktarın veya silin; bildirimden anında geri alın ya da 30 günlük geri dönüşüm kutusundan kurtarın.
- **Açık formatlar ve yedekleme.** Notları PDF, TXT veya Markdown olarak dışa aktarın; tüm bölümü tek Markdown dosyası olarak alın; TXT, Markdown ve metin tabanlı PDF dosyalarını içe aktarın; taşınabilir JSON yedekleri oluşturup geri yükleyin. Masaüstü uygulaması ayrıca her gün otomatik yedek alır (hesap başına son 7 kopya).
- **Paylaşım ve çoklu hesap.** Bölümleri, grupları veya tekil notları e-posta ile paylaşın (`Paylaşımlar → Gelen`). Aynı cihazda birden çok hesabı birbirinden tamamen izole notlar ve ayarlarla açık tutun.
- **Sıfır telemetri.** Analitik, reklam, hata takip SDK'sı veya kullanım izlemesi yoktur.

Windows masaüstü sürümü bunlara ek olarak yerel WebView2 PDF dışa aktarma, saf Rust PDF metin içe aktarma (`lopdf`), doğrudan diske dosya kaydetme ve ilk açılışta eski yerel yedeklerden tek tıkla veri taşıma sunar.

## Proje yapısı

```text
ui/                     Masaüstü ve PWA için tek kaynak arayüz
 ├── app.js             Bölümler, editör, arama, paylaşım, geri dönüşüm, yedekleme
 ├── cloud-api.js       Supabase Auth/Storage + IndexedDB + çevrimdışı kuyruk
 ├── i18n.js            Çalışma anı Türkçe / İngilizce dil katmanı
 ├── text-bridge.js     rust/text-core WASM modülüne tembel streaming köprüsü
 ├── guide.js           İhtiyaç anında yüklenen çevrimdışı kullanım kılavuzu
 ├── stt/               Cihazda sesten metne motoru (Web Worker + rust/stt-core WASM)
 └── platform.js        Tauri yerel köprüsü (tarayıcıda null)

rust/                   Ortak Rust ve WebAssembly paketleri
 ├── text-core/         HTML temizleme, Markdown/HTML, Türkçe arama, istatistik, çöp/birleştirme
 ├── stt-core/          Ses DSP, mel-fbank, NPY/NPZ, SentencePiece, CTC/beam çözümleyici
 ├── yaznot-build/      Derleme CLI (masaüstü hazırlama, PWA, Vercel, kılavuz, önbellek hash)
 ├── cache-rs/          Yerel N-API önbellek sürümleme modülü
 └── scripts-rs/        Yerel N-API web derleme modülü

src-tauri/              Rust masaüstü kabuğu (Tauri 2)
 ├── commands/          Dosya, görsel, günlük yedek, saf Rust PDF içe aktarma, Google OAuth
 ├── memory.rs          WebView2 boşta/arka planda düşük bellek politikası
 ├── window_state.rs    Pencere konumu/boyutu ve tek örnek kilidi
 └── tauri.conf.json    CSP, paket bilgileri, uygulama kimliği

web/                    PWA manifest, service worker ve mobil stiller
vercel/                 Çift dilli tanıtım sayfası ve yayınlanabilir statik site kökü
scripts/                Kurulum, kılavuz, PWA ve Vercel üretim betikleri
tests/                  Otomatik jsdom arayüz, hesap, paketleme, kılavuz ve STT testleri
```

Yerel masaüstü özellikleri yetki kısıtlamalı küçük bir köprü üzerinden açılır; tarayıcı ortamında aynı arayüz otomatik olarak standart Web API'lerini kullanır. Veri modeli ve köprü sözleşmesi için [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) dosyasına bakabilirsiniz.

## Gereksinimler

- **Node.js 20+**
- Windows'ta masaüstü derlemesi için **Rust 1.77+** ve MSVC araç zinciri
- **wasm32-unknown-unknown** hedefi ve **wasm-bindgen-cli 0.2.100**
  (`rustup target add wasm32-unknown-unknown` ve
  `cargo install wasm-bindgen-cli --version 0.2.100`)
- Windows'ta **Visual Studio C++ derleme araçları**
- Windows 10/11'de **WebView2** (güncel sistemlerde hazır gelir)
- Hesaplar ve eşitleme için bir **Supabase projesi**

## Başlangıç

```bash
git clone https://github.com/cankaracas/YazNot.git
cd YazNot
npm ci
cp web/config.example.json web/config.json   # Supabase adresini ve publishable anahtarı yazın
```

Aynı Rust/WebAssembly arayüzünü hedefe göre derleyip çalıştırın:

```bash
npm run build:wasm      # arayüz ve STT crate'lerini WebAssembly'e derler
npm run build:pwa       # dist/pwa/ klasörünü oluşturur
npm run serve           # http://127.0.0.1:8080
npm run build:desktop   # dist/desktop/ hazırlar ve YazNot.exe üretir
```

`npm run build:desktop` Windows çalıştırılabilir dosyasını proje köküne yazar.
NSIS kurulum paketi `crates/yaznot-desktop/` içinde `npx tauri build` ile ayrıca
üretilir.

### Supabase kurulumu

1. Yeni bir Supabase projesi oluşturun.
2. [docs/SUPABASE.md](docs/SUPABASE.md) içindeki SQL şemasını çalıştırarak satır düzeyi güvenliğe (RLS) sahip `kv_store` ve `shares` tablolarını oluşturun.
3. Kullanmak istediğiniz giriş yöntemlerini açın (E-posta OTP ve/veya Google OAuth).
4. Uygulama adresinizi **Authentication → URL Configuration** bölümüne ekleyin.

`web/config.json` içine yalnızca **publishable** (anon) anahtar yazılmalıdır. `web/config.json`, `service_role` anahtarı, `.env` dosyaları veya başka hiçbir gizli bilgi repository'ye commit edilmemelidir.

## Testler

```bash
cargo test --workspace --exclude yaznot-desktop
cargo clippy --workspace --exclude yaznot-desktop --all-targets -- -D warnings
cargo test -p yaznot-desktop
```

Sesten metne modeli `yaznot-stt-core` parite testleriyle doğrulanır; isteğe bağlı
gerçek model testi yerel model ve ses dosyaları gerektirir, ayrıntılar için
[docs/STT.md](docs/STT.md).

## Yayınlama

`vercel/` klasörü statik sitenin köküdür ve sunucuda derleme adımı olmadan
yayınlanır. Arayüzü değiştirdikten sonra PWA'yı yeniden üretip takip edilen
yayın klasörüne kopyalayın:

```bash
npm run build:pwa
# dist/pwa/* dosyalarını vercel/app/ içine kopyalayın (kılavuz PDF'lerini koruyarak)
```

```text
vercel/
├── index.html, style.css, site.js   Çift dilli tanıtım sayfası
├── app/                             Kurulabilir PWA
├── tanitim.mp4, tanitim-en.mp4      Türkçe ve İngilizce tanıtım filmleri
├── kilavuz.pdf, kilavuz-en.pdf      Türkçe ve İngilizce PDF kılavuzlar
└── YazNot-Setup-<sürüm>.exe         Windows NSIS kurulum dosyası
```

Vercel projesi kök dizin olarak `vercel/` klasörünü kullanır. Üretilen site dosyaları takip edildiği için Git push işlemi doğrudan doğrulanmış sürümü yayınlar. Alan adınızı değiştirdiğinizde Supabase yönlendirme adreslerini güncellemeyi unutmayın.

## Güvenlik ve gizlilik

- Bulut verileri yapılandırılan Supabase projesinde saklanır ve satır düzeyi güvenlik (RLS) ile hesap bazında izole edilir.
- Sesten metne motoru tamamen cihazda çalışır; ses kayıtları hiçbir yere yüklenmez.
- Uygulamada telemetri, analitik veya reklam SDK'sı yoktur.
- Güvenlik açığı bildirimi için [SECURITY.md](SECURITY.md), veri akışı ayrıntıları için [docs/PRIVACY.md](docs/PRIVACY.md) dosyalarına göz atın.

## Belgeler

- [Mimari](docs/ARCHITECTURE.md)
- [Geliştirme ve derleme](docs/DEVELOPMENT.md)
- [Supabase kurulumu](docs/SUPABASE.md)
- [Gizlilik](docs/PRIVACY.md)
- [Sesten metne](docs/STT.md)
- [User guide (English)](docs/USER-GUIDE.md)
- [Kullanım kılavuzu (Türkçe)](docs/USER-GUIDE.tr.md)
- [Yol haritası](docs/ROADMAP.md)

## Teşekkür

Cihazda sesten metne özelliği, **Kaan Aydınlı** tarafından Apache-2.0 lisansıyla yayınlanan [Duyu-small](https://huggingface.co/KaanAydinli/Duyu-small) modelini kullanır. Model çalışma anında indirilir ve kullanıcının cihazında çalışır. YazNot bağımsız bir projedir; model yazarıyla bağlantılı değildir veya onun tarafından onaylanmış değildir.

Tauri, ONNX Runtime, PDF.js ve Supabase geliştiricilerine; kodunu, modelini ve belgelerini açıkça paylaşan tüm topluluklara teşekkür ederiz. Ayrıntılar için [ACKNOWLEDGEMENTS.md](ACKNOWLEDGEMENTS.md) ve [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Katkı

Hata bildirimleri, özellik önerileri ve pull request'ler memnuniyetle karşılanır. Katkıda bulunmadan önce lütfen [CONTRIBUTING.md](CONTRIBUTING.md) dosyasını okuyun.

## Lisans

[MIT](LICENSE)
