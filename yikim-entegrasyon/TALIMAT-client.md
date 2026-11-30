# TALİMAT — CLIENT AGENT (YıkımClient / Fabric modu)

Proje: `C:\Users\USER\Desktop\samiclient\yikim-mod`
Hedef Minecraft: **1.21.11**, Fabric Loader 0.19.5, Fabric API `0.141.6+1.21.11`
Paket kökü: `com.yikimlient.client`

## A) YAPILACAKLAR (zorunlu)

### A1. GİZLİ ANAHTARLI EL SIKIŞMA (protokol v2 — Velocity arkası için)
Kanallar: `yikimlient:dogrula` (sunucu→mod), `yikimlient:yanit` (mod→sunucu)

- Mod, `yikimlient:dogrula` kanalını dinler. Sunucu oyuncu girişinde bir
  **gizli anahtar** yollar (UTF-8 string).
- Mod gelen yazının **kendi içindeki sabit gizli anahtarla** birebir aynı
  olduğunu görürse `yikimlient:yanit` kanalına şunu yazar:
  `gizli-anahtar + "|" + mod-sürümü`   (ör. `YikimBoost-Gizli-2026|1.13.2`)
- Eşleşmiyorsa **hiçbir şey yapmaz** (sessiz). Böylece bu mesajı sadece
  YıkımClient anlar; oyuncuya/görüntüye hiçbir şey yansımaz.
- Anahtar değişirse **hem bu talimattaki hem modun içindeki** değer
  güncellenmeli (aynı yazı olmalı).

Kullanılacak Fabric API:
```java
// ClientPlayNetworking.send(Identifier, FriendlyBuf)
ClientPlayNetworking.send(
    Identifier.of("yikimlient", "hello"),
    new FriendlyBuf(PacketByteBufs.create()).writeString(YikimConfig.VERZIYA));
```
> NOT: Projede yardımcı bir `buf()` olabilir; yoksa
> `net.fabricmc.fabric.api.networking.v1.PacketByteBufs` + `FriendlyBuf` kullan.

### A2. Kanal kayıtları nerede?
Modun `onInitializeClient()` içinde, mevcut `YikimBridge`/`YikimModBridge`
benzeri merkezî bir sınıfa ekle (projede ağ kodu `YikimNet`'te görünüyor,
oraya veya ona en yakın yere konur). Kayıt örneği:
```java
ClientPlayNetworking.registerGlobalReceiver(
    Identifier.of("yikimlient", "dogrula"),
    (client, handler, buf, responseSender) -> {
        String gelen = buf.readUtf();          // sunucunun gizli anahtarı
        if (GIZLI_ANAHTAR.equals(gelen)) {       // modun sabiti
            ClientPlayNetworking.send(Identifier.of("yikimlient", "yanit"),
                buf1 -> { buf1.writeUtf(GIZLI_ANAHTAR + "|\" + SURUM); });
        }
        // eşleşmiyorsa sessiz kal
    });
```
> `GIZLI_ANAHTAR` ve `SURUM` modun kendi sabitleri (config/src içinde).

### A3. Alınacak ek kanal (opsiyonel)
`yikimlient:bilgi` → sunucu boost miktarını yollar; istersen HUD'da göster.

## B) OPSİYONEL (güzel olur, zorunlu değil)
- `yikimlient:bilgi` kanalından gelen boost miktarını HUD'da göstermeci.
  Sunucu bu bilgiyi zaten kendisi de gösteriyor; yapılmazsa kaybolan olmaz.

## C) YAPILMAYACAKLAR

- Para/tab/intro mantığı client tarafına **konmaz**. Hepsi sunucuda.
- Kanal adı büyük harfle yazılmaz (`Yikimlient:Hello` OLMAZ).
- Sürekli/tik tekrarı mesaj **gönderilmez**: cevap sadece sunucu sorunca.
- Gizli anahtarı log'a/sohbete **yazma**.

## D) BİTİNCE: LAUNCHER YAYINI HAZIRLA

Launcher güncellemeleri `yayin/` klasöründen gelir (`yayin/v<surum>/`):

1. `yikim-mod/gradle.properties` → `mod_version` sürümünü artır
2. Modu desteklenen Minecraft sürümleri için derle (projedeki derleme
   akışı/scripti neyse ona göre)
3. Launcher'ı (`src-tauri`) yeni sürümle derle
4. `yayin/v<YENI_SURUM>/` klasörü:
   - `latest.json` — `version`, `notes`, `pub_date`, `minimum`,
     `platforms` (her platform: `url` + `signature`). Mevcut
     `yayin/v0.9.9/latest.json` dosyasını örnek al, yapıyı bozma.
   - `RELEASE-NOTES.md` — bu sürümde ne düzeldi/ne eklendi
   - `SHA256SUMS.txt` — kurucuların özeti
   - kurucular: `*_x64-setup.exe`, `*_amd64.AppImage`, `*_amd64.deb`
     + her birinin `.sig` imzası
5. GitHub Releases'e yükle (`github.com/YKSAMI1/yikimlient/releases`);
   `latest.json` içindeki `url`'ler yüklediğin dosyalara bakmalı
6. **İmza anahtarı (Tauri secret key) sende yoksa** imzalama adımını
   kullanıcıya bırak; diğer her şeyi hazır bırak ve bunu DURUM.md'ye not düş.

## E) DOĞRULAMA (el testi)

1. Modu calistir, YikimFFA sunucusuna gir (Velocity uzerinden, 1.21.11).
2. Sunucuda yetkili `/yikim boost test <oyuncu>` yazar -> 3 saniye icinde
   cevap gelmeli.
3. Konsolda sunu gormelisin:
   `[Boost] <oyuncu> YikimClient v<x> dogrulandi`
   Gorunuyorsa Velocity kanali iletiyor + mod anahtari biliyor.
4. Cevap gelmiyorsa sirayla bak:
   - Mod kanali kaydetmis mi (adi kucuk harf `yikimlient:dogrula` mi?)
   - Modun icindeki gizli anahtar, plugin config'deki
     (`plugins/YikimFFA/config.yml -> boost.gizli-anahtar`) ile
     birebir ayni mi?
   - Velocity ozel kanallari iletir; engelleyen bir proxy eklentisi
     varsa ona kanali tanit.
   - Mod spawn/katilim aninda kanal hazir mi (cok erken gelen mesaji
     kacirmamak icin `sor` gelince de yanit verecek sekilde yaz).

## F) SÜRÜM bilgisi nasıl bulunur?
Projede `YikimConfig` / `gradle.properties` içinde `mod_version` var
(1.13.2). Bunu runtime'da okuyacak bir alan kullan; yoksa sabit string.