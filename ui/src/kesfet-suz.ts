// KEŞFET YEREL SÜZGEÇ — "Doku&Dünya" alanının SAF mantığı (DOM/Tauri bağımsız).
//
// NEDEN VAR: Keşfet'teki Doku Paketi / Shader / Dünya / Datapaket listelerinde
// kullanıcı yüklü sonuçların arasından hızlıca istediğini bulmak istiyordu.
// Katalog (Modrinth/CurseForge) bir kez çekilir; süzgeç DEĞİŞTİĞİNDE liste
// YENİDEN ÇEKİLMEZ — aynı kayıtlar başlık + açıklama anahtar kelimeleriyle
// client-side elenir (gereksiz ağ isteği atılmaz, kaydırma konumu korunur).
//
// Bu modül yalnız eleme kuralını içerir; `node --test` ile kilitlenir
// (kesfet-suz.test.ts).

/// Süzgeçle eşleştirilebilen en az kayıt biçimi (Keşfet kartı / yerel içerik).
export interface Suzulebilir {
  /// Kaydın başlığı (kart başlığı ya da dosya adı).
  title: string;
  /// Varsa açıklama; yerel içerik kayıtlarında bulunmaz.
  description?: string;
}

/// Yazılan metne göre süzme (saf fonksiyon).
///
/// Boşlukla ayrılan HER kelime (büyük/küçük harf duyarsız) başlıkta ya da
/// açıklamada bulunmalı: "16x gerçekçi" → iki koşulu da sağlayan kayıtlar
/// kalır, diğerleri elenir. Sorgu boşsa liste OLDUĞU GİBİ döner (kopyalanmaz).
export function sonuclariSuz<T extends Suzulebilir>(liste: T[], sorgu: string): T[] {
  const q = sorgu.trim().toLowerCase();
  if (!q) return liste;
  const kelimeler = q.split(/\s+/).filter(Boolean);
  return liste.filter((r) => {
    const havuz = `${r.title || ""} ${r.description || ""}`.toLowerCase();
    return kelimeler.every((k) => havuz.includes(k));
  });
}

/// Boşlukla ayrılmış anahtar kelimeler (test/watchdog için yardımcı).
export function anahtarKelimeler(sorgu: string): string[] {
  return sorgu.trim().toLowerCase().split(/\s+/).filter(Boolean);
}