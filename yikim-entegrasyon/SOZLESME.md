# YIKIM BOOST — ENTEGRASYON SÖZLESMESİ (v2)

Bu dosya iki tarafın (YikimFFA eklentisi + YıkımClient modu) uyması gereken
**tek doğruluk kaynağıdır.** Buradaki bir şey değişmeden kod yazılmaz.

---

## 0) MİMARİ NOTU — VELOCITY ARKASI

YikimFFA **bağımsız sunucu değil**, Velocity proxy arkasında çalışır:
oyuncu önce Velocity'e bağlanır, sonra YikimFFA backend sunucusuna düşer.
Bu yüzden:

- Plugin mesajları (custom payload) **Velocity üzerinden geçer**
  (Velocity `minecraft:` iç kanalları hariç, özel kanalları iki yöne
  iletir). Kanal adımız `yikimlient:...` olduğu için geçer.
- Yine de **%100 emin olmak için test komutu** var (§4). Mesaj gerçekten
  ulaşıyorsa test "BAŞARILI" der; ulaşmıyorsa Velocity tarafında kanal
  iletme ayarına bakılır.
- Sunucu tarafı **sadece backend'de (YikimFFA)** çalışır; Velocity'e kod
  gerekmez.

## 1) ÖZET

Sunucu, bir oyuncunun **YıkımClient** kullanıp kullanmadığını bir **gizli
anahtarlı el sıkışmayla** öğrenir. Oyuncu YıkımClient kullanıyorsa:

- Kill başına **sabit ekstra para** kazanır (miktar Yikim admin panelinden
  ayarlanır): `ekonomi.kill-ödülü + boost.ek-ödül`
- Tab'da adı **kırmızıdan turuncuya gradyan** olur (diğer oyunculardan ayrı)
- İntro finalinde Yıkım Boost anlatılır + ekranda **YıkımClient logosu** görünür

Client modu SADECE el sıkışmayı yapar. Para, tab ve intro tamamen
sunucu tarafında (YikimFFA) yapılır.

## 2) EL SIKIŞMA (protokol v2 — gizli anahtarlı)

Kanallar (Minecraft 1.20.5+ kuralı: `namespace:path` ZORUNLU):

```
yikimlient:dogrula    sunucu -> client   gizli anahtar (soru)
yikimlient:yanit      client -> sunucu   gizli anahtar + sürüm (cevap)
yikimlient:bilgi      sunucu -> client   boost miktarı (opsiyonel, HUD için)
```

### 2.1) `yikimlient:dogrula` (sunucu → client) — GİZLİ SORU
- **Ne zaman:** oyuncu YikimFFA sunucusuna girdiğinde ~15 tik gecikmeyle
  (Velocity/kayıt oturması için) bir kez. Ayrıca test komutunda.
- **İçerik (UTF-8 string):** **gizli anahtar** (kullanıcının atadığı yazı).
  Örnek: `YikimBoost-Gizli-Anahtar-2026`
- Nerede tutulur: YikimFFA config → `boost.gizli-anahtar`
  (kurulumda rastgele üretilir; kullanıcı isterse değiştirir).

### 2.2) `yikimlient:yanit` (client → sunucu) — GİZLİ CEVAP
- **İçerik (UTF-8 string):** `gizli-anahtar + "|" + mod-sürümü`
  Örnek: `YikimBoost-Gizli-Anahtar-2026|1.13.2`
- **Mod ne yapar:** bu kanalı dinler; gelen yazı `modun içindeki sabit`
  **gizli anahtarla** eşleşiyorsa (veya config'inde ayarlıysa) yanıtı
  gönderir. Eşleşmiyorsa **hiçbir şey yapmaz** (sessiz kalır).
  Böylece sadece YıkımClient bu mesajı "anlar"; diğer modlar/oyuncular
  göremez ve cevaplayamaz.
- **Sunucu ne yapar:** cevabı alır; içindeki anahtar `boost.gizli-anahtar`
  ile aynıysa oyuncuyu "YıkımClient kullanıcısı" işaretler (bellek +
  PlayerData). Anahtar yanlışsa/cevap yoksa işaretlemez.

### 2.3) `yikimlient:bilgi` (sunucu → client) — OPSİYONEL
- **İçerik (UTF-8 string):** JSON, örn.
  `{"ek_odul":50,"mesaj":"Yıkım Boost aktif"}`
- **Client tarafı:** isterse HUD'da gösterir. Zorunlu değil.

### 2.4) Neden gizli anahtar?
- Mesaj oyuncuya **hiç görünmez** (plugin kanalı, sohbet değil).
- Anahtarı bilmeyen bir mod/oyuncu sahte "ben client'im" diyemez.
- Anahtarı **kullanıcı atar** (kullanıcı isteği) — hem plugin config'inde
  hem de modun içinde aynı değer olmalı.
- **Değiştirilirse iki taraf da güncellenmeli** (sözleşme notu).

## 3) SUNUCU TARAFI (YikimFFA) — TALIMAT-plugin.md
1. `yikimlient:yanit` kanalını dinle, cevabı anahtarla karşılaştır
2. Oyuncuyu işaretle (bellek + `PlayerData.yikimClient`)
3. `boost.ek-odul` kadar ek para (sabit)
4. Tab gradyanı: kırmızı → turuncu
5. İntro finaline Yıkım Boost bölümü + logo
6. `/yikim pack` menüsüne logo yuvası
7. **`/yikim boost test <oyuncu>`** → el sıkışmayı elle dene

## 4) CLIENT TARAFI (YıkımClient) — TALIMAT-client.md
1. `yikimlient:dogrula` alıcısı: gelen anahtar biliniyorsa
   `yikimlient:yanit` ile `anahtar|sürüm` gönder
2. (Opsiyonel) `yikimlient:bilgi` alıcısı + HUD
3. Modun içinde sabit **gizli anahtar** (kullanıcının atadığı yazı)

## 5) KISITLAR / DİKKAT
- Kanal adı **küçük harf + `namespace:path`**.
- Anahtar iki tarafta **birebir aynı** olmalı; değişince ikisi de değişir.
- Sunucu cevabı alamazsa oyuncuyu işaretlemez (güvenli taraf).
- İşaret oyuncu başına tutulur (çok oyunculu çakışma olmasın).
- Bu doğrulama **kozmetik + ödül** amaçlıdır; "güvenlik" değil.
  Gerçek güvenlik gerekiyorsa `guvenlik-api` ile ayrıca konuşulur.

## 6) TEST AKIŞI ("nasıl anlarız çalıştığını?")
```
1. Oyuncu YıkımClient ile sunucuya girer (Velocity üzerinden)
2. Plugin ~15 tik sonra yikimlient:dogrula gönderir
3. Mod yikimlient:yanit ile anahtar|sürüm döner
4. Plugin oyuncuyu işaretler: konsolda
     [Boost] <oyuncu> YikimClient v1.13.2 dogrulandi
5. Yetkili kendi testi için: /yikim boost test <oyuncu>
   -> "gonderildi, cevap bekleniyor" -> 3 sn içinde
      "[Boost] <oyuncu> DOGRULANDI" ya da "cevap yok (Velocity kanal
      iletmiyor veya mod anahtarı bilmiyor)" yazar
6. Cevap yoksa: Velocity'in özel kanalları ilettiğinden emin ol
   (Velocity varsayılan olarak iletir; engelleyen bir proxy eklentisi
   varsa ona kanalı tanıt)
```
## 3) PROTOKOL v3 — MOD SUNUCUYA ILK MESAJI ATAR (2026-11-30 19:xx, GUNCEL)

### NEDEN DEGISTI
Kullanici /yikim boost test komutunu calistirdiginda oyuncusu sunucudan
ATILDI (istemci koptu). Istemci ekrani:

    Internal Exception: io.netty.handler.codec.DecoderException:
    Failed to decode packet 'clientbound/minecraft:custom_payload'

Yani SUNUCU -> ISTEMCI plugin mesaji bu istemcide COZULEMIYOR (paketin
kendisi bozuk geliyor). ISTEMCI -> SUNUCU mesaji ise sorunsuz: voicechat,
Skript, ItemsAdder gibi eklentiler boyle calisiyor ve baglanti bozulmuyor.

### YENI KURAL (v3)
    sunucu -> mod : HIC MESAJ YOK   (sunucu asla plugin mesaji GONDERMEZ)
    mod -> sunucu : yikimlient:yanit    (UTF-8: "gizli-anahtar|surum")

Mod, oyuncu oyuna/dunyaya girince bunu KENDILIGINDEN gonderir (sunucunun
sormasini BEKLEMEZ). Sunucu anahtari dogrulayinca boost acilir
(gradyan + kill basina sabit ek odul).

### MOD TARAFINDA YAPILACAK TEK IS (Fabric)
`java
public static final Identifier KANAL =
    Identifier.of("yikimlient", "yanit");   // "yikimlient:yanit"
public static final String  GIZLI_ANAHTAR = "yikimffayklientyksaminekadarzoranahtardemi";

// 1) oyuncu oyuna girince (world join) bir kez:
sendHandshake();

// 2) (guvenlik) sunucudan onay gelmedigi icin her 30 saniyede bir tekrar:
sendHandshake();
`

sendHandshake():
`java
void sendHandshake() {
    if (client.player == null || client.getConnection() == null) return;
    String mesaj = GIZLI_ANAHTAR + "|" + MOD_VERSION;   // "anahtar|surum"
    byte[] data = mesaj.getBytes(StandardCharsets.UTF_8);
    // CustomPayload id = KANAL, data = yukaridaki byte[]
    client.getNetworkHandler().sendPacket(
        new CustomPayload(KANAL, new FriendlyByteBuf(...).writeBytes(data)));
    // ya da Fabric API: ClientPlayNetworking.send(new CustomPayload(KANAL, bytes))
}
`

### TEHIS (sadece yeni mod hazir oldugunda)
    /yikim boost gonder <oyuncu>    -> sunucu paketi elle atar (KULLANMA,
                                      eski istemcilerde oyuncuyu dusurur)
    /yikim boost test <oyuncu>      -> sadece DURUM RAPORU verir (gonderim yok)

### SUNUCUDAKI ELLE BOOST (mod gelmeden de calisir)
    /yikim boost ver <oyuncu>       -> gradyan + ek odul (kalici listede)
    /yikim boost al <oyuncu>
    /yikim boost liste
