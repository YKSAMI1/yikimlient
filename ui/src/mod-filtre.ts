// MOD EKLE FİLTRESİ — "Mod ekle" kilidinin SAF mantığı (DOM/Tauri bağımsız).
//
// KÖK NEDEN: launcher'da bir mod paketinden "Mod Ekle" seçildiğinde Keşfet
// kataloğu (popüler liste + arama sonuçları) o kurulumun Minecraft sürümüne ve
// yükleyicisine BAKMAKSIZIN dolduruluyordu; kullanıcı 1.21.11 + Fabric paketine
// 1.20.1 ya da Forge modunu kurmaya çalışıyordu (oyun açılışta çöküyordu).
//
// Bu modül filtreyi KURULUM kaydından türetir: yükleyici kanonik kimliğe
// indirgenir ("Fabric" / "fabric-loader" → "fabric"), süzgeç etiketi
// (kullanıcıya görünen kilit yazısı) ve Modrinth süzgeçleri (facet) burada
// üretilir. Böylece filtre tek yerde doğrulanır ve `node --test` ile
// kilitlenir (mod-filtre.test.ts).

/// "Mod ekle" akışında kurulumdan okunan ZORUNLU süzgeç.
export interface ModFiltre {
  /// Hedef kurulum kimliği — mod her zaman BURAYA kurulur.
  instanceId: string;
  /// Kurulumun Minecraft sürümü ("1.21.11"). Boşsa sürüm süzgeci uygulanmaz.
  surum: string;
  /// Kurulumun yükleyicisi, KÜÇÜK harf kanonik kimlik ("fabric").
  /// "vanilla" / bilinmeyen → "" (yükleyici süzgeci yok).
  loader: string;
}

/// Modrinth/CurseForge tarafında tanınan mod yükleyici kimlikleri.
export const YUKLEYICILER = ["fabric", "quilt", "forge", "neoforge"];

/// Kullanıcıya gösterilecek yükleyici adı ("fabric" → "Fabric").
/// Bilinmeyen değer olduğu gibi gösterilir (eski davranış korunur).
export function yukleyiciAdi(loader: string): string {
  const id = yukleyiciNormalize(loader);
  if (id) return { fabric: "Fabric", quilt: "Quilt", forge: "Forge", neoforge: "NeoForge" }[id] || id;
  const ham = loader.trim();
  return ham && ham.toLowerCase() !== "vanilla" ? ham : "";
}

/// Paket manifest'inden/instance kaydından gelen HAM yükleyici metnini kanonik
/// kimliğe indirir: "Fabric" / "FABRIC" / "fabric-loader" → "fabric",
/// "Neo Forge" → "neoforge". "vanilla", boş ya da bilinmeyen → "" (süzgeç yok).
///
/// Neden gerekli: `.yikimpack` manifest'indeki yükleyici metni olduğu gibi
/// `mod_loader` alanına yazılıyordu (commands.rs). Ham metin süzgece
/// yapıştırılırsa Modrinth `categories:Fabric` süzgecini tanımaz → liste BOŞ
/// geliyordu (kullanıcı "hiç mod yok" sanıyordu).
export function yukleyiciNormalize(ham: string): string {
  if (!ham) return "";
  const t = ham.trim().toLowerCase().replace(/[\s_-]+/g, "");
  if (t.startsWith("neoforge")) return "neoforge"; // "neoforge", "neoforgeloader"
  if (t.startsWith("fabric")) return "fabric"; // "fabric", "fabricloader"
  if (t.startsWith("quilt")) return "quilt";
  if (t.startsWith("forge")) return "forge";
  return ""; // vanilla / bilinmeyen → süzgeç uygulanmaz
}

/// Kurulum kaydından "mod ekle" filtresini çıkarır.
///
/// Sürüm VE yükleyici birlikte boşsa (eski/bozuk kayıt) `null` döner:
/// Keşfet normal (süzülmemiş) haliyle açılır — kilit yok.
export function filtreSec(
  inst: { id?: string; mc_version?: string; mod_loader?: string } | null | undefined,
): ModFiltre | null {
  if (!inst) return null;
  const instanceId = String(inst.id || "").trim();
  const surum = String(inst.mc_version || "").trim();
  const loader = yukleyiciNormalize(String(inst.mod_loader || ""));
  if (!instanceId) return null;
  if (!surum && !loader) return null;
  return { instanceId, surum, loader };
}

/// Kullanıcıya görünen filtre etiketi: "Sürüm 1.21.11 • Fabric".
export function filtreEtiketi(f: ModFiltre | null): string {
  if (!f) return "";
  const parcalar: string[] = [];
  if (f.surum) parcalar.push(`Sürüm ${f.surum}`);
  const ad = yukleyiciAdi(f.loader);
  if (ad) parcalar.push(ad);
  return parcalar.join(" • ");
}

/// Kilidin NASIL seçildiğini anlatan tam cümle (kilit rozeti + süzgeç kutusu
/// ipucu): "Sürüm 1.21.11 • Fabric — kurulumun ayarlarına göre kilitli".
export function filtreKilitMesaji(f: ModFiltre | null): string {
  const etiket = filtreEtiketi(f);
  if (!etiket) return "";
  return `${etiket} — kurulumun ayarlarına göre kilitli`;
}

/// Modrinth arama süzgeçleri (facet):
/// `[[project_type:mod],[categories:fabric],[versions:1.21.11]]`
///
/// Yükleyici kanonik kimliğe indirilir (büyük/küçük harf duyarsız eşleşme),
/// sürüm boşsa ya da yükleyici boşsa ilgili süzgeç HİÇ eklenmez.
export function modrinthFacetleri(kind: string, loader: string, surum: string): string[][] {
  const tur = kind.trim() || "mod";
  const facets: string[][] = [[`project_type:${tur}`]];
  const yk = yukleyiciNormalize(loader) || loader.trim().toLowerCase();
  if (yk && yk !== "vanilla") facets.push([`categories:${yk}`]);
  const sur = surum.trim();
  if (sur) facets.push([`versions:${sur}`]);
  return facets;
}

/// Katalog isteğinin ayak izi — aynı imza ikinci kez gelirse katalog AĞ'A
/// ÇIKILMADAN önbellekten çizilir (proje sayfasına gidip dönmek listeyi
/// baştan indiriyordu).
export function filtreImza(kind: string, query: string, surum: string, loader: string): string {
  return [kind.trim(), query.trim(), surum.trim(), yukleyiciNormalize(loader)].join("|");
}