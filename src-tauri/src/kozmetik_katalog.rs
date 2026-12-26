//! KOZMETİK KATALOĞU — birden çok pelerin/elitra kaydı.
//!
//! NİYE: eskiden tek dosya vardı (`pelerin.png` / `elytra.png`); yeni bir
//! fotoğraf yükleyince öncekinin üzerine yazılıyordu. Artık her kayıt
//! `kozmetik/<tür>/<id>.png` olarak SAKLANIR ve seçilen kayıt "ana kopya"ya
//! yazılıp tüm kurulumlara dağıtılır (mevcut `kozmetik::tum_kurulumlara_yaz`
//! akışı aynen kullanılır). Böylece Skin Merkezi'nde liste hâlinde görünür.
//!
//! `aktif.json` hangi kaydın giyili olduğunu tutar: `{"pelerin":"...","kanat":"..."}`.
//! `null`/yok → o tür için YIKIM kozmetiği kapalı (oyunda vanilla görünüm).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Tür adları — UI ve dosya eşlemesi bunlara göre yapılır.
pub const PELERIN: &str = "pelerin";
pub const KANAT: &str = "kanat";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct KozKayit {
    pub id: String,
    pub ad: String,
    /// "pelerin" | "kanat"
    pub tur: String,
    /// HD (64×32'den büyük) mi?
    pub hd: bool,
    pub genislik: u32,
    pub yukseklik: u32,
    pub tarih: i64,
    /// UI'nin küçük resim için kullanacağı tam dosya yolu (okurken doldurulur).
    #[serde(default)]
    pub dosya: String,
}

fn kok() -> PathBuf {
    crate::core::app_dir().join("kozmetik")
}

fn katalog_yol() -> PathBuf {
    // v0.7.25: KATALOG da hesap bazlı — aynı bilgisayarda iki hesabın
    // kayıtlı kozmetikleri birbirine KARIŞMASIN.
    // Hesap yoksa eski (paylaşılan) yol kullanılır.
    katalog_yol_anahtar(&hesap_anahtari())
}

/// Katalog dosyasi - VERILEN hesap anahtari icin (oyun ici hesap gecisi).
fn katalog_yol_anahtar(anahtar: &str) -> PathBuf {
    let a = dosya_adi(anahtar);
    if a.is_empty() {
        return kok().join("katalog-ortak.json");
    }
    kok().join(format!("katalog-{a}.json"))
}

/// Hesap anahtarını DOSYA ADINA çevir (':' → '_' gibi; Windows'ta ':' yasak).
/// Anahtarlı türevlerde (oyun içi hesap geçişi) dosya adı buradan üretilir.
fn dosya_adi(anahtar: &str) -> String {
    anahtar
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

/// Katalogun hesap anahtarı (boşsa paylaşılan/ortaş katalog).
fn katalog_anahtari() -> String {
    let a = hesap_anahtari();
    if a.is_empty() {
        return "ortak".to_string();
    }
    dosya_adi(&a)
}

/// Aktif hesabın kısa anahtarı ("" = hesap yok).
///
/// v0.7.12 — "her hesabın pelerinleri ayrı olsun": seçim dosyaları hesap
/// anahtarıyla ayrılır. Hesap yoksa eski (paylaşılan) dosya kullanılır.
pub fn hesap_anahtari() -> String {
    // MERKEZİ seçim (süreç-içi `--hesap` geçersiz kılması dahil): iki
    // launcher açıkken her biri kendi hesabının kozmetik dosyalarını görür.
    match crate::commands::secili_hesap() {
        Ok(hesap) => crate::skins::hesap_anahtari(&hesap),
        Err(_) => String::new(),
    }
}

/// Hesaba özel dosya yolu; hesap yoksa paylaşılan dosya.
pub fn hesap_dosya(ad: &str) -> PathBuf {
    hesap_dosya_anahtar(ad, &hesap_anahtari())
}

/// Hesaba özel dosya yolu — ANAHTAR vermeye izinli türevi.
///
/// Oyun içi hesap köprüsünde merkezî seçim yerine GEÇİŞ YAPILAN hesabın
/// kendi anahtarı verilir (iki launcher açıkken `--hesap` geçersiz kılması
/// merkezî seçimi eski hesapta tutabilir).
pub fn hesap_dosya_anahtar(ad: &str, anahtar: &str) -> PathBuf {
    if anahtar.is_empty() {
        kok().join(format!("{ad}.json"))
    } else {
        kok().join(format!("{ad}-{anahtar}.json"))
    }
}

fn aktif_yol() -> PathBuf {
    hesap_dosya("aktif")
}

fn tur_dosya_yolu(tur: &str, id: &str) -> PathBuf {
    kok().join(tur).join(format!("{id}.png"))
}

pub fn gecerli_tur(tur: &str) -> bool {
    tur == PELERIN || tur == KANAT
}

/// Kimlik yalnız rakam/harf/-/_ içerir (yol kaçışı olmasın).
fn gecerli_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 40
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Katalogdaki tüm kayıtlar (en yeniden eskiye).
pub fn liste() -> Vec<KozKayit> {
    liste_anahtar(&hesap_anahtari())
}

/// Katalog kayitlari - VERILEN hesap anahtari icin.
pub fn liste_anahtar(anahtar: &str) -> Vec<KozKayit> {
    let mut liste: Vec<KozKayit> = std::fs::read_to_string(katalog_yol_anahtar(anahtar))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    liste.retain(|k| gecerli_tur(&k.tur) && gecerli_id(&k.id));
    for k in liste.iter_mut() {
        k.dosya = tur_dosya_yolu(&k.tur, &k.id)
            .to_string_lossy()
            .to_string();
    }
    liste.sort_by(|a, b| b.tarih.cmp(&a.tarih));
    liste
}

fn yaz(liste: &[KozKayit]) {
    yaz_anahtar(liste, &hesap_anahtari());
}

fn yaz_anahtar(liste: &[KozKayit], anahtar: &str) {
    let _ = std::fs::create_dir_all(kok());
    let temiz: Vec<&KozKayit> = liste.iter().collect();
    if let Ok(govde) = serde_json::to_vec_pretty(&temiz) {
        let _ = std::fs::write(katalog_yol_anahtar(anahtar), govde);
    }
}

/// Aktif kayıt kimlikleri: `{"pelerin": Option<String>, "kanat": Option<String>}`
pub fn aktifler() -> serde_json::Value {
    aktifler_anahtar(&hesap_anahtari())
}

/// Aktif kayıtlar — VERİLEN hesap anahtarı için.
pub fn aktifler_anahtar(anahtar: &str) -> serde_json::Value {
    // Hesaba özel dosya yoksa eski PAYLAŞILAN dosyadan devralınır: yeni hesap
    // ilk açılışta o anki görünümle başlar, sonra kendi seçimini tutar.
    let js: serde_json::Value = std::fs::read_to_string(hesap_dosya_anahtar("aktif", anahtar))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    let al = |t: &str| -> serde_json::Value {
        match js.get(t).and_then(|v| v.as_str()) {
            Some(id) if gecerli_id(id) => serde_json::Value::String(id.to_string()),
            _ => serde_json::Value::Null,
        }
    };
    serde_json::json!({ PELERIN: al(PELERIN), KANAT: al(KANAT) })
}

pub fn aktif_id(tur: &str) -> Option<String> {
    aktif_id_anahtar(tur, &hesap_anahtari())
}

/// Aktif kayıt — VERİLEN hesap anahtarı için.
pub fn aktif_id_anahtar(tur: &str, anahtar: &str) -> Option<String> {
    aktifler_anahtar(anahtar)
        .get(tur)
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

pub fn aktif_yaz(tur: &str, id: Option<&str>) {
    aktif_yaz_anahtar(tur, id, &hesap_anahtari());
}

/// Aktif kaydı VERİLEN hesap anahtarı için yaz (oyun içi hesap köprüsü:
/// merkezî seçim yerine geçiş yapılan hesabın kendi dosyası yazılır).
pub fn aktif_yaz_anahtar(tur: &str, id: Option<&str>, anahtar: &str) {
    let mut js = aktifler_anahtar(anahtar);
    if let Some(obj) = js.as_object_mut() {
        obj.insert(
            tur.to_string(),
            match id {
                Some(v) if gecerli_id(v) => serde_json::Value::String(v.to_string()),
                _ => serde_json::Value::Null,
            },
        );
    }
    let _ = std::fs::create_dir_all(kok());
    if let Ok(govde) = serde_json::to_vec_pretty(&js) {
        let _ = std::fs::write(hesap_dosya_anahtar("aktif", anahtar), govde);
    }
}

/// Yeni kayıt ekler ve AKTİF yapar. `png` doğrulanmış PNG baytlarıdır.
pub fn ekle(tur: &str, ad: &str, png: &[u8]) -> Result<KozKayit, String> {
    ekle_anahtar(tur, ad, png, &hesap_anahtari())
}

/// Yeni kayıt ekler ve AKTİF yapar — VERİLEN hesap anahtarı için.
pub fn ekle_anahtar(
    tur: &str,
    ad: &str,
    png: &[u8],
    anahtar: &str,
) -> Result<KozKayit, String> {
    if !gecerli_tur(tur) {
        return Err("bilinmeyen kozmetik türü".into());
    }
    let (g, y) = crate::kozmetik::png_boyut(png).ok_or("görsel okunamadı")?;
    if g < crate::kozmetik::DOKU_G || y < crate::kozmetik::DOKU_Y {
        return Err("görsel en az 64×32 olmalı".into());
    }
    let tarih = crate::core::now_millis();
    let id = format!("{tur}-{tarih}");
    let yol = tur_dosya_yolu(tur, &id);
    std::fs::create_dir_all(yol.parent().unwrap_or(&kok()))
        .map_err(|e| format!("klasör oluşturulamadı: {e}"))?;
    std::fs::write(&yol, png).map_err(|e| format!("kayıt yazılamadı: {e}"))?;

    let mut liste = liste_anahtar(anahtar);
    let kayit = KozKayit {
        id: id.clone(),
        ad: if ad.trim().is_empty() {
            varsayilan_ad(tur, &liste)
        } else {
            ad.trim().to_string()
        },
        tur: tur.to_string(),
        hd: g > crate::kozmetik::DOKU_G || y > crate::kozmetik::DOKU_Y,
        genislik: g,
        yukseklik: y,
        tarih,
        dosya: yol.to_string_lossy().to_string(),
    };
    liste.push(kayit.clone());
    yaz_anahtar(&liste, anahtar);
    aktif_yaz_anahtar(tur, Some(&id), anahtar);
    Ok(kayit)
}

/// Piksel editöründen kaydederken: AKTİF kayıt varsa onun dosyasını tazeler
/// (her "Kaydet" yeni kayıt üretmesin), yoksa yeni kayıt açar.
pub fn ekle_veya_guncelle(tur: &str, png: &[u8]) -> Result<KozKayit, String> {
    ekle_veya_guncelle_anahtar(tur, png, &hesap_anahtari())
}

/// `ekle_veya_guncelle` — VERİLEN hesap anahtarı için.
pub fn ekle_veya_guncelle_anahtar(
    tur: &str,
    png: &[u8],
    anahtar: &str,
) -> Result<KozKayit, String> {
    // HD ve 64x32 kayıtlar birbirinin üzerine yazılmaz: aktif kayıt HD fotoğraf
    // ise piksel editöründen "Kaydet" yeni bir kayıt açar (HD tasarım bozulmaz).
    let yeni_hd = crate::kozmetik::png_boyut(png)
        .map(|(g, y)| g > crate::kozmetik::DOKU_G || y > crate::kozmetik::DOKU_Y)
        .unwrap_or(false);
    if let Some(id) = aktif_id_anahtar(tur, anahtar) {
        let ayni_tur = liste_anahtar(anahtar)
            .iter()
            .any(|k| k.tur == tur && k.id == id && k.hd == yeni_hd);
        if !ayni_tur {
            return ekle_anahtar(tur, "", png, anahtar);
        }
    }
    if let Some(id) = aktif_id_anahtar(tur, anahtar) {
        let mut liste = liste_anahtar(anahtar);
        if let Some(k) = liste.iter_mut().find(|k| k.tur == tur && k.id == id) {
            let (g, y) = crate::kozmetik::png_boyut(png).ok_or("görsel okunamadı")?;
            std::fs::create_dir_all(kok().join(tur)).ok();
            std::fs::write(tur_dosya_yolu(tur, &k.id), png)
                .map_err(|e| format!("kayıt yazılamadı: {e}"))?;
            k.genislik = g;
            k.yukseklik = y;
            k.hd = g > crate::kozmetik::DOKU_G || y > crate::kozmetik::DOKU_Y;
            k.tarih = crate::core::now_millis();
            let kopya = k.clone();
            // `liste_anahtar` dosya alanını doldurur; yazarken zararsız.
            yaz_anahtar(&liste, anahtar);
            return Ok(kopya);
        }
    }
    ekle_anahtar(tur, "", png, anahtar)
}

/// Var olan kaydın dosyasını yeni içerikle tazeler (özellikle oyunda görünen
/// bölgeye kırpılmış kopyayı kataloga da yazmak için: önizleme = oyun).
pub fn guncelle(tur: &str, id: &str, png: &[u8]) -> Result<(), String> {
    guncelle_anahtar(tur, id, png, &hesap_anahtari())
}

/// `guncelle` — VERİLEN hesap anahtarı için.
pub fn guncelle_anahtar(
    tur: &str,
    id: &str,
    png: &[u8],
    anahtar: &str,
) -> Result<(), String> {
    let mut liste = liste_anahtar(anahtar);
    let (g, y) = crate::kozmetik::png_boyut(png).ok_or("görsel okunamadı")?;
    if let Some(k) = liste.iter_mut().find(|k| k.tur == tur && k.id == id) {
        std::fs::write(tur_dosya_yolu(tur, &k.id), png)
            .map_err(|e| format!("kayıt yazılamadı: {e}"))?;
        k.genislik = g;
        k.yukseklik = y;
        k.hd = g > crate::kozmetik::DOKU_G || y > crate::kozmetik::DOKU_Y;
        yaz_anahtar(&liste, anahtar);
        return Ok(());
    }
    Err("kayıt bulunamadı".into())
}

fn varsayilan_ad(tur: &str, liste: &[KozKayit]) -> String {
    let n = liste.iter().filter(|k| k.tur == tur).count() + 1;
    let ad = if tur == PELERIN { "Pelerin" } else { "Elitra" };
    format!("{ad} {n}")
}

/// Kaydın PNG içeriği.
pub fn icerik(tur: &str, id: &str) -> Option<Vec<u8>> {
    if !gecerli_tur(tur) || !gecerli_id(id) {
        return None;
    }
    std::fs::read(tur_dosya_yolu(tur, id)).ok()
}

/// Kaydın diskteki dosya yolu (yalnız dosya gerçekten varsa).
/// Launcher ana menü/önizleme artık HD katalog dosyasını doğrudan kullanır.
pub fn dosya_yolu(tur: &str, id: &str) -> Option<PathBuf> {
    if !gecerli_tur(tur) || !gecerli_id(id) {
        return None;
    }
    let yol = tur_dosya_yolu(tur, id);
    yol.is_file().then_some(yol)
}

/// Kaydı siler; aktif olan silindiyse aktiflik de kalkar.
pub fn sil(tur: &str, id: &str) -> Result<(), String> {
    sil_anahtar(tur, id, &hesap_anahtari())
}

/// `sil` — VERİLEN hesap anahtarı için.
pub fn sil_anahtar(tur: &str, id: &str, anahtar: &str) -> Result<(), String> {
    if !gecerli_tur(tur) || !gecerli_id(id) {
        return Err("geçersiz kayıt".into());
    }
    let mut liste = liste_anahtar(anahtar);
    let once = liste.len();
    liste.retain(|k| !(k.tur == tur && k.id == id));
    if liste.len() == once {
        return Err("kayıt bulunamadı".into());
    }
    let _ = std::fs::remove_file(tur_dosya_yolu(tur, id));
    yaz_anahtar(&liste, anahtar);
    if aktif_id_anahtar(tur, anahtar).as_deref() == Some(id) {
        aktif_yaz_anahtar(tur, None, anahtar);
    }
    Ok(())
}

/// Kaydı yeniden adlandırır.
pub fn ad_ver(tur: &str, id: &str, ad: &str) -> Result<(), String> {
    ad_ver_anahtar(tur, id, ad, &hesap_anahtari())
}

/// `ad_ver` — VERİLEN hesap anahtarı için.
pub fn ad_ver_anahtar(tur: &str, id: &str, ad: &str, anahtar: &str) -> Result<(), String> {
    let ad = ad.trim();
    if ad.is_empty() {
        return Err("ad boş olamaz".into());
    }
    let mut liste = liste_anahtar(anahtar);
    let mut bulundu = false;
    for k in liste.iter_mut() {
        if k.tur == tur && k.id == id {
            k.ad = ad.to_string();
            bulundu = true;
        }
    }
    if !bulundu {
        return Err("kayıt bulunamadı".into());
    }
    yaz_anahtar(&liste, anahtar);
    Ok(())
}

/// ESKİ TEK KOPYA: `pelerin.png` / `elytra.png` varsa ve katalog boşsa
/// onu ilk kayıt olarak içeri al. (Kullanıcı yeni yüklemese de eski tasarım
/// Skin Merkezi'nde görünsün.)
pub fn ilk_aktar() {
    for tur in [PELERIN, KANAT] {
        if liste().iter().any(|k| k.tur == tur) {
            continue;
        }
        let dosya = if tur == PELERIN { "pelerin.png" } else { "elytra.png" };
        // DUZELTME 2026-12-10: paylaşılan "ana kopya" yerine bu hesabın kendi
        // deposundan oku. Ana kopya son açılan hesabın tasarımını taşıdığı için
        // ondan aktarmak başka hesaplara yabancı tasarımını ekliyordu.
        let anahtar = hesap_anahtari();
        let png = if anahtar.is_empty() {
            match std::fs::read(crate::core::app_dir().join(dosya)) {
                Ok(p) => p,
                Err(_) => continue,
            }
        } else {
            match crate::guvenlik::hesap_kozmetik_oku(&anahtar, dosya) {
                Some(p) => p,
                None => continue,
            }
        };
        if crate::kozmetik::png_boyut(&png).is_none() {
            continue;
        }
        if let Ok(k) = ekle(tur, "", &png) {
            // Oyunda kapalıysa katalogda da giyili görünmesin.
            if !crate::kozmetik::aktif(dosya) {
                aktif_yaz(tur, None);
            }
            let _ = k;
        }
    }
}

/// Aktif kayıt yokken (ör. Kozmetik sayfasından yeniden açıldı) en son
/// kaydı takar; hiç kayıt yoksa eski tek kopyayı içeri alır.
///
/// DÜZELTME (2026-12-10): "en son kayıt" başka bir hesabın dosyası olabilir —
/// katalog hesap bazlı ama PNG dosyaları paylaşılan klasörde duruyor. Eskiden
/// hesabın seçimi yoksa son kayıt körükle takılıyordu; bu, başka hesabın
/// pelerinini görünür hâle getiriyordu ("herkeste aynı pelerin").
/// Artık yalnızca BU hesabın kendi deposunda dosyası olan kayıt takılır;
/// hiç böyle kayıt yoksa hiçbir şey takılmaz (oyunda gömülü varsayılan).
pub fn aktif_yoksa_son(tur: &str) {
    if aktif_id(tur).is_some() {
        return;
    }
    // Katalog artık hesap bazlı (katalog-<anahtar>.json): bu hesabın listesindeki
    // en yeni kayıt bu hesaba aittir. Eskiden `bu_hesabin_dosyasi` aranıyordu;
    // katalog dosyaları `kozmetik/<tür>/<id>.png` altında olduğu için kontrol hep
    // başarısız oluyor ve kapat→aç sonrası tasarım geri takılmıyordu.
    let kayit = liste()
        .into_iter()
        .find(|k| k.tur == tur && icerik(tur, &k.id).is_some());
    if let Some(son) = kayit {
        aktif_yaz(tur, Some(&son.id));
    } else {
        ilk_aktar();
    }
}

/// Kayıt BU hesabın kendi kozmetik deposundan mı geliyor?
/// (Dosya yolu `guvenlik/kozmetik/<anahtar>/...` altındaysa evet.)
#[allow(dead_code)]
fn bu_hesabin_dosyasi(anahtar: &str, dosya: &str) -> bool {
    if anahtar.is_empty() {
        // Hesap yok: eski paylaşılan davranış korunur (tek kullanıcılı kurulum).
        return true;
    }
    let kok = crate::guvenlik::guvenlik_dir().join("kozmetik");
    let dosya_kok = std::path::Path::new(dosya)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();
    dosya_kok.starts_with(kok.join(anahtar))
}

#[cfg(test)]
mod testler {
    #[test]
    fn id_dogrulama() {
        assert!(super::gecerli_id("pelerin-123"));
        assert!(!super::gecerli_id("../x"));
        assert!(!super::gecerli_id(""));
        assert!(!super::gecerli_tur("baska"));
    }

    /// Hesap eşlemesi: katalog kaydı yalnızca o hesabın kendi deposundaysa
    /// ona takılabilir. Başka hesabın dosyası takılmaz (2026-12-10 düzeltmesi).
    #[test]
    fn kayit_hesabin_kendi_dosyasina_ait_olmalı() {
        // KİLİT ŞART: `guvenlik_dir()` `YIKIM_APP_DIR` ortam değişkeninden
        // türetiliyor ve komşu testler bu değişkeni değiştirir. Kilit olmadan
        // test tam olarak o değişim anında çalışıp başarısız oluyordu
        // (paralel test flake'i).
        let _kilit = crate::test_kilit::kilitle();
        let kok = crate::guvenlik::guvenlik_dir().join("kozmetik");
        let benim = kok.join("offline_aaaa").join("pelerin-1.png");
        let baska = kok.join("offline_bbbb").join("pelerin-2.png");
        // kendi dosyam: evet
        assert!(super::bu_hesabin_dosyasi("offline_aaaa", benim.to_str().unwrap()));
        // başka hesabın dosyası: hayır
        assert!(!super::bu_hesabin_dosyasi("offline_aaaa", baska.to_str().unwrap()));
        // hesap yoksa (eski tek kullanıcı) her dosya kabul edilir
        assert!(super::bu_hesabin_dosyasi("", baska.to_str().unwrap()));
    }

    /// Anahtarlı türevler: dosya adında ':' ve boşluk gibi Windows-yasak
    /// karakterler '_' ile değişir (katalog/aktif dosyaları hesap bazlı).
    #[test]
    fn dosya_adi_guvenli_kimlik_uretir() {
        assert_eq!(super::dosya_adi("offline:abc"), "offline_abc");
        assert_eq!(super::dosya_adi("ms:dEf-9"), "ms_dEf-9");
        assert_eq!(super::dosya_adi(""), "");
        // anahtarsız yol paylaşılan (ortaş) dosyaya düşer
        assert!(super::hesap_dosya_anahtar("aktif", "").ends_with("aktif.json"));
        assert!(super::hesap_dosya_anahtar("aktif", "offline_abc")
            .to_string_lossy()
            .ends_with("aktif-offline_abc.json"));
    }

    /// Aktif seçim dosyaları hesap bazlı: iki hesabın seçimi birbirine
    /// karışmaz (oyun içi hesap geçişinde eski hesabın kaydı okunmaz).
    #[test]
    fn aktif_secim_hesap_bazli_ayri() {
        let _kilit = crate::test_kilit::kilitle();
        let d = std::env::temp_dir().join(format!("yikim-katalog-{}", rand::random::<u64>()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("kozmetik")).unwrap();
        std::env::set_var("YIKIM_APP_DIR", &d);

        let a = super::hesap_dosya_anahtar("aktif", "offline_aaaa");
        let b = super::hesap_dosya_anahtar("aktif", "offline_bbbb");
        std::fs::write(&a, br#"{"pelerin":"pelerin-1"}"#).unwrap();
        std::fs::write(&b, br#"{"pelerin":null,"kanat":"kanat-2"}"#).unwrap();

        assert_eq!(
            super::aktif_id_anahtar(super::PELERIN, "offline_aaaa").as_deref(),
            Some("pelerin-1")
        );
        assert_eq!(super::aktif_id_anahtar(super::PELERIN, "offline_bbbb"), None);
        assert_eq!(
            super::aktif_id_anahtar(super::KANAT, "offline_bbbb").as_deref(),
            Some("kanat-2")
        );
        // kaydı olmayan üçüncü hesap: boş (paylaşılan dosyadan devralma yok)
        assert_eq!(super::aktif_id_anahtar(super::PELERIN, "offline_cccc"), None);
        // iki hesabın dosya yolları farklı
        assert_ne!(a, b);

        std::env::remove_var("YIKIM_APP_DIR");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Skin Merkezi kapak görselleri için veri sözleşmesi regresyon testi.
    ///
    /// KÖK NEDEN BAĞLAMI: launcher'ın Skin Merkezi'ndeki pelerin/elitra kartları
    /// bir süre hiç çizilmiyordu. Kayıt listesindeki `dosya` alanı boş/eksik
    /// dönerse UI'nin `<img src>` boş kalır ve kart gri kutu olarak görünür
    /// (aynı şikayet "kapak görseli boş" diye de geçti). Bu test, her kaydın
    /// diske gerçekten yazılmış OKUNUR bir yol taşıdığını garanti eder.
    #[test]
    fn kayit_dosya_yolu_okunur_olagi() {
        let _kilit = crate::test_kilit::kilitle();
        let d = std::env::temp_dir().join(format!("yikim-katalog-dosya-{}", rand::random::<u64>()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("kozmetik")).unwrap();
        std::env::set_var("YIKIM_APP_DIR", &d);

        // Gerçekçi 64×32 atlas: 10×16 dış yüz dolu (2 nokta), kalan saydam.
        let mut pikseller = vec![String::new(); crate::kozmetik::ATLAS_PIKSEL];
        for i in 0..crate::kozmetik::ATLAS_PIKSEL {
            let x = (i as u32) % crate::kozmetik::DOKU_G;
            let y = (i as u32) / crate::kozmetik::DOKU_G;
            if (1..11).contains(&x) && (1..17).contains(&y) {
                pikseller[i] = "#ff8a3d".to_string();
            }
        }
        let png = crate::kozmetik::atlas_png(&pikseller, super::PELERIN)
            .expect("atlas png uretilemedi");

        let kayit = super::ekle(super::PELERIN, "Pelerin", &png).expect("kayit eklenemedi");
        // 1) kaydın dosya alanı geçerli bir yol
        let yol = std::path::Path::new(&kayit.dosya);
        assert!(yol.is_file(), "kaydin dosyasi diskte bulunamadi: {}", kayit.dosya);
        // 2) liste() aynı yolu taşımalı (UI bu alanı okuyor)
        let listedeki = super::liste()
            .into_iter()
            .find(|k| k.id == kayit.id)
            .expect("kayit listede yok");
        assert_eq!(listedeki.dosya, kayit.dosya);
        assert!(std::path::Path::new(&listedeki.dosya).is_file());
        // 3) icerik() gerçekten PNG baytı dönmeli (asset protokolü bu dosyayı
        //    sunacak — boş dönse kapak görseli gri kutu olurdu)
        let icerik = super::icerik(super::PELERIN, &kayit.id).expect("icerik okunamadi");
        assert_eq!(icerik, png);
        assert!(crate::kozmetik::png_boyut(&icerik).is_some(), "icerik gecerli PNG degil");

        std::env::remove_var("YIKIM_APP_DIR");
        let _ = std::fs::remove_dir_all(&d);
    }
}
