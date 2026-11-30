# TALİMAT — PLUGİN AGENT (YikimFFA / Paper 1.21.11)

Proje: `C:\Users\USER\Desktop\ustbybuff`

## 0) MİMARİ NOTU
YikimFFA **Velocity proxy arkasında** çalışır. Plugin mesajları Velocity
üzerinden istemciye ulaşır (özel `namespace:path` kanalları iki yöne
iletilir). Sunucu tarafı sadece backend'de (bu eklenti) çalışır; Velocity'e
kod gerekmez.

## A) YAPILACAKLAR

### A1. Gizli anahtarlı el sıkışma (protokol v2)
- Config: `boost.gizli-anahtar` (kurulumda rastgele üretilir; kullanıcı
  değiştirebilir). Kanal adları:
  - `yikimlient:dogrula` — sunucu → client (gizli anahtarı sor)
  - `yikimlient:yanit` — client → sunucu (`anahtar|sürüm` cevabı)
- Oyuncu girişinde ~15 tik sonra `dogrula` gönder (bir kez).
- `yanit` kanalını dinle: gelen string `boost.gizli-anahtar + "|" + sürüm`
  biçimindeyse oyuncuyu işaretle:
  - Bellekte: `boostUsers: Map<UUID, String>` (sürüm bilgisiyle)
  - Kalıcı: `PlayerData.yikimClient = true` (yeniden girişte de bilsin)
- Anahtar yanlışsa/cevap yoksa **işaretleme**.
- Konsol logu: `[Boost] <oyuncu> YikimClient v<x> dogrulandi`

### A2. Test komutu
`/yikim boost test <oyuncu>`:
- Oyuncuya `dogrula` gönder, 3 saniye `yanit` bekle
- Sonucu yaz: `DOGRULANDI (vx)` veya `cevap yok — Velocity kanalı iletmiyor
  olabilir veya mod anahtarı bilmiyor`
- (Velocity arkada çalıştığını anlamanın en kesin yolu bu)

### A3. Para (sabit ek ödül)
- Config: `boost.ek-odul` (varsayılan 50₺)
- Kill ödülü alan yerde: işaretli oyuncuya `ek-odul` kadar fazla ver
  (`economy.kill-reward + boost.ek-odul`)
- Kill anında satır:
  `§6⚡ Yıkım Boostu §7+₺<boost.ek-odul> ek ödül!`
- Bounty kill'de de aynı kural geçerli (sabit ekleme).

### A4. Tab gradyanı (kırmızı → turuncu)
- `GradientManager.nameComponent(player)`: listede manuel gradyan yoksa
  ve oyuncu işaretliyse → `gradientText(kırmızı, turuncu, isim)`
  (hazır fonksiyon var). Diğer oyunculara dokunma.

### A5. İntro finali — Yıkım Boost bölümü
- `IntroManager.runFinale()` içinde bounty anlatımı bittikten sonra
  (stageTicks ~230) yeni bölüm:
  - Ekranda **YıkımClient logosu** + "YIKIM BOOST" yazısı
  - Sohbet satırları:
    - `§6⚡ YıkımClient kullanan oyuncular tabda turuncu gradyanla ayrı görünür`
    - `§6⚡ Her kill'de +₺<miktar> fazla kazanır (Yikim admin panelinden ayarlanır)`
    - `§6⚡ /yikimclient ile client'ı indir`
- Logo: `/yikim pack` menüsünden yüklenen PNG (A6) font glifine çevrilir
  ve intro ekranında büyük gösterilir.

### A6. `/yikim pack` menüsüne logos yuvası
- Mevcut yuvalar (pack.png, logo.png, kit texture'ları) gibi yeni yuva:
  `textures/yikimclient-logo.png`
- Menüde "YıkımClient Logosu" satırı: ✔ HAZIR / ✘ YOK + klasör yolu
- "YENILE" bu PNG'yi de tarsın

### A7. Admin paneli
- `EconomyAdminGUI`'ye "Yıkım Boost ek ödülü" satırı
- `ChatInputListener` ile sayı al → config `boost.ek-odul`
- Gizli anahtar için de okunur/gösterilir (`/yikim boost anahtar` ile
  göster/yenile — yetkili)

## B) YAPILMAYACAKLAR
- Client moduna kod eklenmeyecek (diğer agentin işi).
- Velocity tarafına kod/eklenti yazılmayacak.
- İşareti "güvenlik" olarak kullanma (kozmetik + ödül amaçlı).

## C) DOĞRULAMA (senin sunucunda)
1. `/yikim pack` → logosu yükle → YENILE + PACK OLUŞTUR
2. Modlu oyuncu girer → `/yikim boost test <oyuncu>` → DOGRULANDI
3. Kill yap → ek ödül + satır gör
4. Tab'da isminin kırmızı→turuncu olduğunu gör (modsuz oyuncu değişmez)
5. `/intro test` → finalde boost bölümü + logo gör
6. Admin panelinden `boost.ek-odul` değiştir → mesaj ve intro yeni miktarı
   göstermeli
7. Sunucuyu kapat/aç → işaret kalıcı (PlayerData) olmalı