// KAPAK — Skin Merkezi'ndeki pelerin/elitra kartları için küçük resim yardımcıları.
//
// NEDEN VAR (kök neden):
// Tauri'nin dosya adresleyicisi `convertFileSrc` ürettiği adres, ana pencerenin
// kökünden FARKLI bir kaynakta durur (Windows'ta `http://asset.localhost/…`,
// pencere ise `http://yikim.localhost/…`). Böyle bir <img> doğrudan canvasa
// çizilip `getImageData` ile OKUNMAK istendiğinde tarayıcı "tainted canvas"
// güvenlik hatası fırlatır.
//
// Skin Merkezi'ndeki kapak kartları (`pelinCiz`) tam buradaydı: görseli 64×32
// tuvaline çizip (`atlasOzek`) ardından `getImageData` ile hangi bölgenin dolu
// olduğunu okuyordu. Hata `img.onload` içinde patladığı için kart HİÇ
// çizilmiyordu — kullanıcıya "boş gri kutu" olarak görünüyordu. Üç şeridin
// tamamı (Mojang "Pelerinlerin", "YIKIM Pelerinlerim", "YIKIM Elitralarım")
// aynı yoldan geçtiği için üçü de etkilenmişti.
//
// ÇÖZÜM: görseli `fetch` + `blob` ile AYNI KÖKENLİ bir adrese çevirip okumak —
// 3B sahne (`karakter.ts::dokuResmi`) ve skin editörü (`paftaCoz`) bu yöntemi
// zaten kullanıyor. Ayrıca okuma yine de başarısız olursa hata YUTULMAZ AMA
// kartı boş bırakmaz: ana bölgeyle devam edilir, hiçbir koşulda boş kutu kalmaz.

// NOT (.ts uzantılı içe aktarma): bu modülün saf mantığı `node --test` ile
// çalıştırılır (kapak.test.ts). Node, uzantısız göreli içe aktarmaları
// çözemez; Vite/tsc ise `.ts` uzantısını sorunsuz kabul eder
// (tsconfig: allowImportingTsExtensions).
import { ELITRA_BOLGELERI, KOZ_G, KOZ_Y, PELERIN_BOLGELERI } from "./kozmetik-pafta.ts";
import type { KozBolge } from "./kozmetik-pafta.ts";

export type KapakTur = "pelerin" | "kanat";

/** Bir atlas bölgesinin DOLU (en az bir opak piksel) olup olmadığı. */
export type DoluOkuyucu = (b: KozBolge) => boolean;
/** Atlasın opak piksellerle çizilmiş sınırları. */
export type SinirOkuyucu = () => KozBolge | null;

/**
 * Kapakta gösterilecek atlas bölgesi — SAF mantık (DOM/canvas gerektirmez).
 *
 * 1) Ana bölge (oyunun ARKADAN gördüğü yüz) doluysa onu ver.
 * 2) Boşsa DOLU ilk yüze düş (kullanıcı tasarımı başka yüze çizmiş olabilir).
 * 3) Hiçbir yüz dolu değilse atlasın opak sınırlarına düş.
 * 4) Orada da bir şey yoksa `null` → çağıran markalı yer tutucu çizer
 *    (BOŞ GRİ KUTU değil — kullanıcı isteği).
 */
export function kapakBolgesiSec(
  tur: KapakTur,
  ana: KozBolge,
  dolu: DoluOkuyucu,
  sinir: SinirOkuyucu,
): KozBolge | null {
  if (dolu(ana)) return ana;
  const yuzler = tur === "pelerin" ? PELERIN_BOLGELERI : ELITRA_BOLGELERI;
  for (const b of yuzler) {
    if (dolu(b)) return b;
  }
  return sinir();
}

/**
 * Görsel adresini AYNI KÖKENLİ kaynağa çevir (blob:) — tuvali kirletmez.
 *
 * `kaynak` çağıran tarafından `fileSrc(dosya)` ile üretilmiş asset adresidir
 * (`../main` sarmalayıcısı). Bu modül `../main`'e bağımlı DEĞİLDİR: böylece
 * saf mantık DOM/Tauri olmadan test edilebilir (kapak.test.ts).
 *
 * - Okunuyorsa: `blob:` adresi → canvas okuması güvenli.
 * - Okunamazsa (dosya yok, izin yok): verilen adrese düşer. Görsel yine
 *   GÖRÜNÜR (çizmada sorun yok); yalnız bölge okuması başarısız olur ve
 *   çağıran (`pelinCiz`) try/catch ile ana bölgeye düşer — kart boş kalmaz.
 */
export async function kapakYolu(kaynak: string): Promise<string> {
  if (!kaynak) return "";
  try {
    const yanit = await fetch(kaynak);
    if (!yanit.ok) return kaynak;
    const bayt = await yanit.arrayBuffer();
    return URL.createObjectURL(new Blob([bayt]));
  } catch {
    return kaynak;
  }
}

/** Kapak görselini 64×32 atlasına indirir (bölge okumak için). */
export function kapakAtlas(img: HTMLImageElement): HTMLCanvasElement | null {
  const c = document.createElement("canvas");
  c.width = KOZ_G;
  c.height = KOZ_Y;
  const g = c.getContext("2d", { willReadFrequently: true });
  if (!g) return null;
  g.imageSmoothingEnabled = false;
  g.clearRect(0, 0, KOZ_G, KOZ_Y);
  g.drawImage(img, 0, 0, KOZ_G, KOZ_Y);
  return c;
}

/** Atlasın opak piksellerle çizilmiş sınırları (tüm yüzler boşsa). */
function atlasSiniri(g: CanvasRenderingContext2D): KozBolge | null {
  const veri = g.getImageData(0, 0, KOZ_G, KOZ_Y).data;
  let sol = KOZ_G;
  let ust = KOZ_Y;
  let sag = -1;
  let alt = -1;
  for (let y = 0; y < KOZ_Y; y++) {
    for (let x = 0; x < KOZ_G; x++) {
      if (veri[(y * KOZ_G + x) * 4 + 3] <= 8) continue;
      if (x < sol) sol = x;
      if (x > sag) sag = x;
      if (y < ust) ust = y;
      if (y > alt) alt = y;
    }
  }
  if (sag < sol) return null;
  return { id: "atlas", ad: "Atlas", x: sol, y: ust, w: sag - sol + 1, h: alt - ust + 1 };
}

/**
 * Atlas üzerinde gösterilecek bölge (canvas sürümü).
 * Tuval "tainted" olursa `getImageData` fırlatır — burada yakalanmaz,
 * çağıran (`pelinCiz`) zaten try/catch ile sarar.
 */
export function kapakBolgesi(
  atlas: HTMLCanvasElement,
  tur: KapakTur,
  ana: KozBolge,
): KozBolge | null {
  const g = atlas.getContext("2d", { willReadFrequently: true });
  if (!g) return ana;
  const dolu = (b: KozBolge): boolean => {
    const x = Math.max(0, Math.min(KOZ_G - 1, b.x));
    const y = Math.max(0, Math.min(KOZ_Y - 1, b.y));
    const w = Math.max(1, Math.min(KOZ_G - x, b.w));
    const h = Math.max(1, Math.min(KOZ_Y - y, b.h));
    const veri = g.getImageData(x, y, w, h).data;
    for (let i = 3; i < veri.length; i += 4) if (veri[i] > 8) return true;
    return false;
  };
  return kapakBolgesiSec(tur, ana, dolu, () => atlasSiniri(g));
}

/** Uzun kozmetik adını karta sığdır (ortadan kısar). */
function kisalt(ad: string): string {
  const s = ad.trim();
  if (s.length <= 12) return s;
  return `${s.slice(0, 11)}…`;
}

/**
 * Görsel bulunamazsa BOŞ GRİ KUTU DEĞİL: modun marka renginde, isimli
 * "YIKIM" etiketli yer tutucu.
 *
 * Böylece kullanıcı "yükleniyor" ile "görsel yok" durumunu ayırt eder.
 */
export function kapakYok(canvas: HTMLCanvasElement, ad: string): void {
  const g = canvas.getContext("2d");
  if (!g) return;
  const w = canvas.width || 40;
  const h = canvas.height || 64;
  g.clearRect(0, 0, w, h);
  // marka zemini + çerçevesi
  g.fillStyle = "rgba(255, 122, 24, 0.11)";
  g.fillRect(0, 0, w, h);
  g.strokeStyle = "rgba(255, 122, 24, 0.55)";
  g.lineWidth = 1;
  g.strokeRect(0.5, 0.5, w - 1, h - 1);
  // YIKIM etiketi (modun marka rengi)
  g.fillStyle = "#ff8a3d";
  g.textAlign = "center";
  g.textBaseline = "middle";
  g.font = `700 ${Math.max(7, Math.round(h * 0.14))}px ui-sans-serif, system-ui, sans-serif`;
  g.fillText("YIKIM", w / 2, h * 0.42);
  // isim (küçük) — hangi kozmetik olduğu görünsün
  if (ad) {
    g.font = `600 ${Math.max(6, Math.round(h * 0.1))}px ui-sans-serif, system-ui, sans-serif`;
    g.fillStyle = "rgba(255, 168, 106, 0.92)";
    g.fillText(kisalt(ad), w / 2, h * 0.62);
  }
}