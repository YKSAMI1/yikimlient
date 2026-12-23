<div align="center">

<img src="site/logo.png" alt="YIKIMLient logosu" width="96" height="96" />

# YIKIMLient

**Ultra hafif, ultra hızlı Minecraft launcher ve oyun içi mod ekosistemi.**

Tauri 2 + Rust çekirdeği · Fabric mod paketleri · GitHub'dan otomatik güncellenen modlar

[Site](https://yksami1.github.io/yikimlient/) · [İndir](https://yksami1.github.io/yikimlient/#indir) · [Mod Havuzu](https://github.com/YKSAMI1/yikimlient/releases/tag/sicak) · [Lisans](LICENSE)

[![İndirme sayısı](https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2FYKsami1%2Fyikimlient%2Fmain%2Fsite%2Fdownloads.json&query=%24.total&label=indirme&color=ff8a34&logo=github)](https://github.com/YKSAMI1/yikimlient/releases)

</div>

---

## YIKIMLient nedir?

YIKIMLient, Electron'un ağırlığı olmadan çalışan modern bir Minecraft launcher'ıdır.
Tauri 2 ve Rust ile geliştirilmiştir; kurulum boyutu birkaç megabayttır, düşük RAM kullanır
ve saniyeler içinde açılır. Launcher'ın içinde dev mod jar'ları taşınmaz: YIKIM çekirdeği,
oyun içi arayüz (YIKIM Plus) ve destek modları GitHub Releases üzerindeki çevrimiçi havuzdan
sürümüne göre indirilir, SHA-256 ile doğrulanır ve her açılışta otomatik güncellenir.

Arayüz tasarımında **OneClient**'ın sade, akıcı ve zarif dilinden esinlendik. Tasarım
kararları ve ilham bu yönde olsa da tüm kod, bileşenler, grafikler ve varlıklar YIKIMLient
için özgün olarak geliştirilmiştir.

> Ücretsizdir, reklam içermez ve GPL-3.0 lisansıyla açık kaynaktır.
>
> **Her özellik herkese açık:** Orijinal hesap şartı yok — cracked hesaplar da launcher'ın tüm ayrıcalıklarından ücretsiz yararlanır.

## Neden YIKIMLient? Herkes için, hesabı ne olursa olsun

Diğer launcher'ların ve modların yalnızca orijinal (Microsoft) hesaplara sunduğu ayrıcalıkları
YIKIMLient ücretsiz olarak **herkese** verir. Microsoft hesabın olsun ya da cracked/offline
oynuyor ol; özelliklerin hiçbiri hesap türüne göre kilitlenmez:

- **Dünya paylaşımı:** Cracked oyuncular dahil herkes kendi dünyasını paylaşabilir, arkadaşlarıyla
  aynı dünyada oynayabilir.
- **Mesajlaşma ve sohbet:** Arkadaş listesi, partiler, mesajlaşma ve oyun içi sohbet herkese
  açıktır; orijinal hesap zorunlu değildir.
- **Kozmetikler:** Pelerin, elytra, kanat ve daha fazlası — herkes kendi tasarımını ücretsiz
  kullanır, farklı cihazlarda yanında taşır.
- **Modlar ve mod paketleri:** Mod kataloğu, tek tıkla mod kurulumu ve Fabric mod paketleri
  tüm oyunculara açıktır.
- **Reklamsız ve ücretsiz:** Premium üyelik, özellik kilidi ya da reklam yok; herkes aynı
  launcher'ı eksiksiz kullanır.

## Öne çıkan özellikler

- **Sürüme uygun kurulum:** Sürüme uygun Fabric adaptörü ve jar otomatik seçilir.
- **Çevrimiçi mod havuzu:** YIKIM çekirdeği, YIKIM Plus ve YIKIM Config/Compose jar'ları
  launcher paketine gömülmez. Küçük bir `sicak.json` manifesti okunur, eksik veya güncel
  olmayan dosyalar GitHub Releases'ten indirilir.
- **Atomik ve doğrulanmış kurulum:** Her indirme zorunlu SHA-256 doğrulamasından geçer;
  yarım dosyalar `.yari` uzantısıyla yazılır ve ancak doğrulandıktan sonra yerine taşınır.
  Eski ya da çakışan jar'lar temizlenir, "duplicate mod id" hataları önlenir.
- **Fabric mod paketleri:** Mod kataloğu üzerinden mod arama, sürüm filtreleme, tek tıkla
  kurulum, aç/kapat yönetimi ve mod paketi içe/dışa aktarma.
- **Hesaplar:** Microsoft hesabıyla güvenli giriş ve offline (cracked) hesap desteği. Oturum
  bilgileri yalnızca cihazında şifreli olarak tutulur; özellikler hesap türüne göre kilitlenmez.
- **Kozmetikler:** Pelerin, elytra, kanatlar ve daha fazlası; orijinal hesap şartı olmadan
  herkes kullanabilir. Hesaba bağlı kaydedilir, farklı cihazlarda geri yüklenir. Canlı 3D
  önizleme ve renk/desen düzenleme.
- **Sosyal özellikler:** Arkadaş listesi, partiler, mesajlaşma, dünya paylaşımı, oyun içi sohbet
  ve Discord doğrulama altyapısıyla topluluk entegrasyonu — cracked oyuncular dahil herkese açık.
- **Hafif çalışma:** Rust çekirdeği, düşük bellek kullanımı, arka planda gereksiz ağ
  trafiği olmadan yalnızca açılışta güncelleme kontrolü.
- **Windows ve Linux:** Windows NSIS kurulum paketi; Linux için `.deb` ve `.AppImage`
  paketleri GitHub Actions üzerinde otomatik derlenir.
- **Modern arayüz:** Koyu tema, turuncu vurgular, akıcı animasyonlar, sürükle-bırak desteği,
  yeniden başlatma perdesi ve erişilebilir kontrast.

## Ekran görüntüleri

![Mod kataloğu](site/shots/katalog.png)

*Mod kataloğu — Fabric ve Forge modlarını tek yerden ara, sürümünü seç ve kur.*

![Kozmetik stüdyosu](site/shots/kozmetik.png)

*Kozmetik stüdyosu — Pelerin, elytra ve skinlerini launcher içinde doğrudan düzenle.*

![Mod yönetimi](site/shots/modlar.png)

*Mod yönetimi — Kurulu modları aç/kapat, güncelle ve düzenle.*

## Çevrimiçi mod sistemi nasıl çalışır?

Launcher'ın paketinde jar dosyası bulunmaz; yalnızca küçük bir `manifest.json` ve UI
varlıkları yer alır. Mod dağıtımı şu adımlarla yürür:

1. **Manifest okunur:** Açılışta ve oyun başlatmadan önce
   `https://github.com/YKSAMI1/yikimlient/releases/download/sicak/sicak.json` indirilir.
   Manifest; çekirdek (`mods`), Plus (`plus`) ve arayüz (`arayuz`) paketlerini dosya adı,
   hedef Minecraft sürümü, indirme adresi ve SHA-256 ile listeler.
2. **İhtiyaç belirlenir:** Çekirdek jar'lar küçük olduğu için ihtiyaç duyulan tüm sürümler
   indirilir. Plus ve arayüz jar'ları büyük olduğundan yalnızca kurulu örneklerin (veya
   o an başlatılan örneğin) Minecraft sürümü için gerekli olanlar seçilir.
3. **İndirme ve doğrulama:** Dosyalar `app_dir/sicak` havuzuna `.yari` uzantısıyla yazılır,
   SHA-256 eşleşirse atomik olarak yeniden adlandırılır. Güvenli olmayan adres veya eksik
   doğrulama bilgisi taşıyan girdiler reddedilir.
4. **Kurulum:** `yikim_mod` havuzdaki en uygun jar'ları seçer:
   - Çekirdek: birebir Minecraft sürümü, yoksa aynı major.minor içinde en yakın patch.
   - Plus: `fabric.mod.json` içindeki `depends.minecraft` aralığı hedefi kapsamalıdır;
     böylece oynanan sürüme uygun jar doğru eşlenir.
   - Arayüz: YIKIM Config ve YIKIM Compose jar'ları sürüm kısıtına uyuyorsa kurulur.
5. **Temizlik:** Kurulumun `mods` klasöründeki eski YIKIM jar'ları kaldırılır, havuzda
   manifestte artık yer almayan eski sürümler silinir.

İnternet yoksa veya indirme başarısız olursa oyun akışı engellenmez; mevcut havuz ya da
pakette bulunan yedek dosyalar kullanılmaya devam edilir.

## İndirme

En son sürümü [proje sitesinden](https://yksami1.github.io/yikimlient/#indir) indirebilirsin.
Site işletim sistemini algılar; Windows'ta kurulum `.exe` dosyasını, Linux'ta seçtiğin
`.AppImage` veya `.deb` paketini tıklayınca doğrudan indirir.

| Platform | Dosya | Açıklama |
| --- | --- | --- |
| Windows | `YIKIMLient_<sürüm>_x64-setup.exe` | Kullanıcı hesabı için NSIS kurulumu |
| Linux (Debian/Ubuntu) | `YIKIMLient_<sürüm>_amd64.deb` | Sistem paket yöneticisiyle kurulum |
| Linux (taşınabilir) | `YIKIMLient_<sürüm>_amd64.AppImage` | Tek dosya, çalıştırılabilir |

Modların kendisi ayrıca [`sicak`](https://github.com/YKSAMI1/yikimlient/releases/tag/sicak)
havuzunda yayınlanır; launcher bunları ihtiyaç duydukça kendisi indirir.

## Kaynaktan derleme

### Gereksinimler

- [Node.js](https://nodejs.org/) 20 veya üzeri
- [Rust](https://rustup.rs/) (stable) ve Cargo
- Tauri 2 sistem bağımlılıkları

**Windows:** WebView2 (Windows 10/11'de genellikle hazır) ve Visual Studio Build Tools
(C++ iş yükü).

**Linux (Ubuntu/Debian):**

```bash
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev \
  libayatana-appindicator3-dev librsvg2-dev patchelf
```

### Adımlar

```bash
# Bağımlılıkları kur
npm ci

# Arayüzü derle ve kaynaklara kopyala (ui/dist → src-tauri/resources/ui)
npm run ui-dist

# Geliştirme modu
npm run app

# Platform paketi üret
npx tauri build --bundles nsis                 # Windows
npx tauri build --bundles appimage,deb         # Linux
```

`src-tauri/resources/mods` klasöründe yalnızca `manifest.json` bulunur; jar dosyaları
depoya ve kurulum paketine dahil edilmez. Modlar çalışma zamanında GitHub'daki `sicak`
havuzundan indirilir.

### Sürüm yükseltme

`package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json` ve
`src-tauri/resources/mods/manifest.json` içindeki sürüm bilgileri aynı olmalıdır.
`v<sürüm>` etiketiyle push edilen sürümlerde Linux paketleri GitHub Actions tarafından
derlenir ve release'e eklenir.

## Proje yapısı

```text
.
├─ ui/                       # Launcher arayüzü (TypeScript, Vite, CSS, three.js/GSAP)
├─ src-tauri/                # Tauri 2 + Rust çekirdeği
│  ├─ src/                   # Komutlar, hesap, kozmetik, sosyal, mod ve güncelleme mantığı
│  ├─ capabilities/          # Tauri izin tanımları
│  ├─ icons/                 # Uygulama ikonları
│  └─ resources/             # Emote/skin görselleri ve mods/manifest.json
├─ site/                     # Statik tanıtım sitesi (GitHub Pages)
├─ tools/ui-dist.mjs         # Arayüz üretim betiği
├─ .github/workflows/        # Linux derleme ve GitHub Pages dağıtımı
└─ LICENSE                   # GPL-3.0
```

## Site

`site/` klasörü SSG gerektirmeyen statik bir sitedir ve GitHub Pages ile yayınlanır.
`main.js`, işletim sistemini algılayıp GitHub Releases API'sinden en son Windows veya
Linux paketini seçer ve indirme düğmesini doğrudan dosya indirme adresine bağlar.
API'ye erişilemezse `latest.json` üzerinden sürümü öğrenip dosya adresini kendisi kurar;
yine de ulaşılamazsa sayfa yenileme uyarısı gösterir.

Yerelde önizlemek için:

```bash
npx serve site
```

## Gizlilik ve güvenlik

- Depoda veya launcher paketinde API anahtarı, bot token'ı, özel imza anahtarı ya da
  kişisel hesap bilgisi bulunmaz.
- İndirilen modlar bilinen dosya adı kalıpları ve zorunlu SHA-256 doğrulamasıyla kabul edilir.
- Alt hesap oturumları ve yapılandırmalar cihazda kalır; yalnızca açıkça gerekli olan
  işlemler için ağ istekleri yapılır.
- Ayrıntılı bilgi: [Gizlilik Politikası](PRIVACY.md).

## Katkı

Hata bildirimleri ve öneriler için [Issues](https://github.com/YKSAMI1/yikimlient/issues)
bölümünü kullanabilirsin. Pull request göndermeden önce:

1. Değişikliğinizi ilgili modülde küçük ve odaklı tutun.
2. `npm run check` ve `cargo test --lib` kontrollerini çalıştırın.
3. Yeni özellikleri README'ye veya ilgili dokümana ekleyin.
4. Gizli bilgi, token veya büyük ikili dosya eklemeyin.

## Lisans

Bu proje [GNU General Public License v3.0](LICENSE) ile lisanslanmıştır.

## Yasal not

YIKIMLient, Minecraft'ın resmi bir ürünü değildir; Mojang Studios veya Microsoft ile
herhangi bir bağlantısı yoktur. "Minecraft" adı ve ilgili markalar hak sahiplerine aittir.
Oyunu kullanmak için yürürlükteki Minecraft lisans kurallarına uymanız gerekir.

## Kaynakça ve Teşekkürler

YIKIMLient'ın arayüz tasarımında aşağıdaki açık kaynak projelerin yayımlanmış tasarımlarından yararlanıldı. Bu projeler ve ekipleri YIKIMLient'a katkıda bulunmamıştır; aramızda herhangi bir bağlantı, ortaklık veya onay yoktur. Tasarımlarını herkese açık paylaştıkları için teşekkür ederiz.

- **[Polyfrost](https://github.com/Polyfrost)** — açık kaynak launcher ve kütüphane projeleriyle arayüz tasarımına yön veren ekosistem.
- **[OneConfig](https://github.com/Polyfrost/OneConfig)** — açık kaynak yapılandırma kütüphanesi; yapılandırma ve mod arayüzü yaklaşımının tasarımında referans alındı.
- **[OneLauncher / OneClient](https://github.com/Polyfrost/OneLauncher)** — açık kaynak launcher ve istemcisi; YIKIMLient arayüz tasarımında OneClient'ın sade ve akıcı tasarım dilinden esinlenildi. Kod, bileşenler ve grafikler YIKIMLient için özgün olarak geliştirilmiştir.
