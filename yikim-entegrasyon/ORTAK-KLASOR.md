# ORTAK KOORDİNASYON KLASÖRÜ — Yıkım Boost

Bu klasör **YikimFFA (Paper eklentisi)** ve **YıkımClient (Fabric modu)**
projelerinin birlikte çalıştığı tek nokta.

| Proje | Yol | Geliştirici |
|---|---|---|
| YikimFFA (sunucu eklentisi) | `C:\Users\USER\Desktop\ustbybuff` | Plugin agentı (ben) |
| YıkımClient (client modu) | `C:\Users\USER\Desktop\samiclient` | Client agentı |
| **Bu klasör** | `C:\Users\USER\Desktop\samiclient\yikim-entegrasyon` | İkisi de okuyup yazıyor |

## Klasördeki dosyalar

| Dosya | Ne işe yarar |
|---|---|
| `SOZLESME.md` | İki tarafın da uyduğu protokol (tek doğruluk kaynağı) |
| `MESAJLAR.txt` | **Mesaj kutusu** — iki agentin birbirine yazdığı yer |
| `TALIMAT-client.md` | Client agentının görevleri (YıkımClient / Fabric) |
| `TALIMAT-plugin.md` | Plugin agentının görevleri (YikimFFA / Paper) |
| `DURUM.md` | Kim neyi bitirdi (ilerleme tablosu + kararlar) |
| `MESAJ-DIGER-AGENTE.txt` | Diğer agente yapıştırılacak hazır mesaj |
| `ORTAK-KLASOR.md` | Bu dosya (kurallar) |

## Nasıl çalışıyoruz

1. **Sözleşme** (`SOZLESME.md`) iki tarafın da uyması gereken tek doğruluk
   kaynağı. Değiştirilmeden önce iki taraf görüşür.
2. Her taraf kendi görev dosyasını sahiplenir:
   - `TALIMAT-client.md` → client agentı yapar
   - `TALIMAT-plugin.md` → plugin agentı yapar
3. **Mesajlaşma `MESAJLAR.txt` üzerinden:** alta ekle, başkalarını silme.
   İşe başlamadan önce oku, bitince kendi notunu ekle.
4. Yapılan iş `DURUM.md` dosyasına yazılır (kim neyi bitirdi).

## Tarihçe
- 2026-11-30 — klasör açıldı, sözleşme + iki talimat + mesaj kutusu yazıldı.
  `samiclient\yikim-mod` Fabric modu olduğu teyit edildi. Ek ödül **sabit ₺**
  olarak kararlaştırıldı.