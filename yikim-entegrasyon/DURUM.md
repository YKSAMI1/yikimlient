# DURUM — Yıkım Boost entegrasyonu

| Tarih | Kim | Ne yaptı |
|---|---|---|
| 2026-11-30 | Plugin agentı | Ortak klasör, sözleşme (v2), iki talimat yazıldı. `samiclient\yikim-mod` Fabric modu olduğu teyit edildi. Ek ödül **sabit ₺**. |
| 2026-11-30 | Kullanıcı | YikimFFA'nın **Velocity arkasında** olduğunu bildirdi → protokol **gizli anahtarlı el sıkışmaya** (v2) çevrildi. Anahtarı kullanıcı atayacak. |
| 2026-11-30 | **Plugin agentı** | **PLUGIN TARAFI BİTTİ** (9 görev): BoostManager + el sıkışma + sabit ek ödül + tab gradyanı + admin panel + logo yuvası + intro bölümü + `/yikim boost` komutları + logo 256x64 küçültme. JAR: `C:\Users\USER\Desktop\ustbybuff\target\YikimFFA-2.0.0.jar` (593.517 bayt). |
| 2026-11-30 | **Client agenti** | **CLIENT TARAFI BITTI**: `YikimBoost.java` (protokol v2 gizli anahtarli el sikismasi: `yikimlient:dogrula` -> `yikimlient:yanit`, opsiyonel `yikimlient:bilgi` bildirim). Mod **1.38.1** (1.21.9/1.21.10/1.21.11) + 26.x **1.3.1** derlendi, gomulu havuz + SICAK KANAL guncel. Launcher **0.10.7** Windows kurucusu derlendi ve GitHub Release (v0.10.7) olusturuldu. Imza anahtari yok -> `.sig` uretilemedi, AppImage/deb derlenemedi; canli `latest.json` son imzali **0.10.6** birakildi. |

## Plan
`C:\Users\USER\Desktop\ustbybuff\docs\superpowers\plans\2026-11-30-yikim-boost.md`
(9 görev, hepsi tamamlandı — detay `MESAJLAR.txt` son yazısında)


## 2026-11-30 — client agentı kapanış notları
- **HUD kararı (opsiyonel kanal):** `yikimlient:bilgi` boost miktarını
  oyun içi **bildirim** olarak gösteriyor (mevcut YikimMetrics.notify); ayrı bir
  HUD öğesi eklenmedi (sessiz ve düşük riskli). Sunucu zaten kendi
  göstergesini yapıyor.
- **Gizli anahtar:** modda tek yerden değiştirilebilir sabit
  `YikimBoost.GIZLI_ANAHTAR = "ANAHTAR-BURAYA"` (log/sohbete yazılmaz). Kullanıcı
  verdiğinde bu sabit ve eklenti config'indeki `boost.gizli-anahtar` birebir aynı
  olacak şekilde değiştirilir.
- **Test durumu:** el sıkışma kodu derlendi ve jar içinde doğrulandı
  (kanal adları + gizli anahtar sabiti + sürüm 1.38.1). Sunucu testi
  (`/yikim boost test <oyuncu>`) **plugin tarafı hazır olduğunda** yapılacak.
- **Launcher 0.10.7:** Windows kurucusu hazır ve GitHub'da
  (`releases/tag/v0.10.7`, 8,0 MB).
- **Kalan (kullanıcıya kaldı):** Tauri imza anahtarı bu makinede yok:
  1. `.sig` dosyaları üretilmedi (AppImage/deb kurucuları da bu yüzden derlenemedi).
  2. `yayin/v0.10.7/latest.json` imza bekliyor — imzaladıktan sonra v0.10.7
     release'ine `latest.json` + `.sig` dosyaları yüklenecek.
  3. Canlı `latest.json` **0.10.6**'da bırakıldı (son imzalı sürüm) —
     güncelleyici çalışmaya devam ediyor.
- Mod sürümü aracın (mod-yayinla.ps1) kendi artırma kuralıyla 1.38.1 seçildi;
  `gradle.properties` ve `YikimClient.MOD_VERSION` aynı değerde tutuldu.

## Pratik durum (mod gelene kadar)
- Elle boost aktif: /yikim boost ver <oyuncu> → gradyan + ek ödül anında.
- Kalıcı liste: plugins/YikimFFA/boost-kullanicilar.yml.
- Otomatik doğrulama için modun kanalını ilan etmesi şart (MESAJLAR.txt son yazı).

## Kararlaştırılmış olanlar
1. Ek ödül **SABİT ₺** (`boost.ek-odul`, varsayılan 50), çarpan yok.
2. Kullanıcı **gizli anahtarı** atayacak (plugin: `boost.gizli-anahtar`; modda aynı yazı).
3. YıkımClient logosu: kullanıcı `/yikim pack` menüsünden yükleyecek
   (normal pack fotoğrafı gibi) — `textures/yikimclient-logo.png`.

## Sıradaki (client agentı)
1. `yikimlient:dogrula` dinle → gizli anahtarı biliniyorsa
   `yikimlient:yanit` ile `"anahtar|sürüm"` gönder.
2. (Opsiyonel) `yikimlient:bilgi` → boost miktarını HUD'da göster.
3. Launcher yayını: `yayin/v<yeni sürüm>/` + `latest.json` + RELEASE-NOTES
   + SHA256SUMS + kurucular. (İmza anahtarı yoksa o adım kullanıcıda kalır.)

## Test adımları (kullanıcının sunucusunda)
```
1. İki tarafta da AYNI gizli anahtar olmalı
2. YikimFFA'ya modla gir
3. Konsolda: [Boost] <oyuncu> YikimClient v<x> dogrulandi
4. /yikim boost test <oyuncu>  → 3 sn içinde sonuç
5. Kill yap → "+₺50 ek ödül!" satırı
6. Tab'da ismini kırmızı→turuncu gradyanla gör (modsuz oyuncu değişmez)
7. /yikim pack → logo yuvasına PNG yükle → YENİLE + PACK OLUŞTUR
8. /intro test → finalde Yıkım Boost bölümünü + logoyu gör
9. Ekonomi admin paneli → 17. slot → ek ödülü değiştir → her yerde yeni miktarı gör
```

## 2026-11-30 (ikinci tur) — gizli anahtar + imza anahtarı + Linux
- **Gizli anahtar entegre edildi:** `YikimBoost.GIZLI_ANAHTAR` =
  `yikimffayklientyksaminekadarzoranahtardemi` (kullanıcının verdiği).
  Mod yeniden derlendi: **1.21.x 1.38.2 / 26.x 1.3.2** → sıcak kanal canlı.
- **Yeni Tauri imza anahtarı üretildi** (eskisi kayıptı):
  `C:\Users\USER\.yikimlient\tauri-signing.key` (+`.pub`).
  `tauri.conf.json` pubkey buna göre değişti; GitHub secret
  `TAURI_SIGNING_PRIVATE_KEY` de yeni anahtarla güncellendi (CI imzaları da doğru).
- **Launcher 0.10.7: Windows + Linux (AppImage/deb) imzalı olarak yayında.**
  Release: `github.com/YKSAMI1/yikimlient/releases/tag/v0.10.7`
  (Windows yerelde derlendi, Linux GitHub CI'da — var olan `build.yml`).
  `yayin/v0.10.7/` (latest.json 3 platform + imzalar, RELEASE-NOTES, SHA256SUMS).
- **Canlı `latest.json` 0.10.7'ye alındı** (tüm platform imzaları geçerli).
- **DİKKAT:** imza anahtarı değiştiği için önceki sürümleri kullanan
  kullanıcıların **bir kez elle kurmaları** gerekir; sonra otomatik
  güncelleme çalışır (bu da notlara yazıldı).

## 2026-12-01 (ucuncu tur) - Modern sekme + kozmetik maskeleme
- **Skinler sekmesi modern gezinmede de acik** : once CSS ile gizliydi
  (world-modern.css display:none) -> kaldirildi. Yeni sira:
  Oyna . Paketler . Kozmetik . Skinler . Modlar . Haberler . Ayarlar.
  Kozmetikler sayfasinin kendi ust sekmesine de "Skinler" eklendi
  (Pelerin . Elitra . Skinler -> tiklayinca Skin Merkezi acilir).
- **Pelerin/elitrada oyunda gorunmeyen alan saydamlaniyor**: atlas_png
  artik tur (pelerin|kanat) aliyor; PELERIN_BOLGE (0,0,22,17) /
  KANAT_BOLGE (22,0,46,22) disindaki pikseller yazim aninda tam saydam.
  Oyun gorunumu = launcher onizlemesi.
- **atlas_png satir/kolon hatasi duzeltildi** (i/DOKU_G): pelerin/eltra
  kaydederken cokmeye neden oliyordu, kozmetik testleriyle dogrulandi.
- **Launcher 0.10.9** Windows (yerel, imzali) + Linux (CI) yayinda;
  yayin/v0.10.9 (latest.json 3 platform + imza, RELEASE-NOTES, SHA256SUMS).
- **Canli latest.json = 0.10.9** (sicak kanal). 0.10.8 kullanicilari
  kendiliginden gunceller (imza anahtari ayni kaldi).
- **Mod surumu degismedi** (1.21.x 1.38.5 / 26.x 1.3.5) - bu tur
  tamamen launcher tarafinda; sunucu tarafinda bir sey yapilmadi.

## 2026-12-01 (dorduncu tur) - pelerin ic astari + sekme sirasi
- **Pelerinde oyunda GORUNMEYEN ic astar (12,1) artik saydam yaziliyor**:
  kullanici "F5'te gordugumuz kisim / dista kalan kisim görunsun" dedi.
  Maskeye alinan bolgeler: dis yuz (1,1) 10x16 + yan seritler (0,1)/(11,1)
  + ust (1,0) + alt (11,0). Ic astar ve kullanilmayan alan saydam.
- Maskeleme uc yolda da calisir (yeni `kozmetik::pnl_maskele`):
  1) HD fotograf ile olusturma (`cmd_kozmetik_fotograf`)
  2) katalogdan giyme (`cmd_kozm_sec`) — ESKI kayitlar da duzeltilir +
     `kozmetik_katalog::guncelle` ile katalog kopyasi tazelenir
  3) piksel editoru kaydi (`atlas_png`) — pelerin ic astari da cikarildi
  4) ac/kapa yeniden yazma yolu (`cmd_kozmetik_aktif`)
- **Skin Merkezi kart onizlemesi = oyun**: kart artik daima oyunun
  gorunen yuzunu kirpiyor (ic astara dusus kaldirildi).
- **Modern sekme sirasi**: Oyna . Paketler . Skinler . Kozmetik . Modlar .
  Haberler . Ayarlar (Skinler Kozmetik ten once; tam sayi order degerleri,
  RAIL dizisi de ayni siraya alindi).
- **Launcher 0.10.10** Windows (yerel, imzali) + Linux (CI) yayinda;
  yayin/v0.10.10 (latest.json 3 platform + imza, RELEASE-NOTES, SHA256SUMS).
- **Canli latest.json = 0.10.10** (sicak kanal; 0.10.x kendiliginden gunceller).
- Testler: `cargo test kozmetik` -> 10/10 (ic astar + HD maskeleme testleri eklendi).
- **Mod surumu degismedi** (1.21.x 1.38.5 / 26.x 1.3.5) — tamamen launcher tarafi.
