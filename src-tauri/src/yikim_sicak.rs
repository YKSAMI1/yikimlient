//! YIKIM SICAK GÜNCELLEME KANALI (v0.3.38+).
//!
//! Niçin var: küçük değişiklikler için 20 dakikalık tam derleme hattı
//! (Rust + NSIS + iki platform CI + imzalar + latest.json) gereksizdi. Bu
//! kanal sayesinde launcher, her açılışta GitHub'daki küçük bir manifest
//! dosyasını okur; gömülü olandan yeni bir yapı varsa onu
//! arka planda indirir ve oyunu başlatırken otomatik kurar. Exe değişmeden
//! dağıtılır — yayınlama `tools/sicak.ps1` ile dakikalar içinde biter.
//!
//! Manifest şeması (`sicak.json`):
//! {
//!   "v": 1,
//!   "exp": 1766700000,          // opsiyonel tazelik damgası (bilgi amaçlı)
//!   "mods": [ {                 // YIKIM çekirdek modu = JVM jar'ları
//!       "mcVersion": "1.21.11",
//!       "file": "yikimlient-1.12.7+1.21.11.jar",
//!       "modVersion": "1.12.7",
//!       "url": "https://github.com/.../download/sicak/yikimlient-1.12.7+1.21.11.jar",
//!       "sha256": "..." } ],
//!   "kaynaklar": [ ... ]        // GELECEK: tema/dil/oyun içi ekran paketleri
//! }                             // gibi dağıtılabilir dosyalar buraya eklenir;
//!                               // v1 paketleyici bunları görmezden gelir.
//!
//! Gelecek sistemler entegre etmek için (yeni bir paket türü, ör. tema):
//!   1) sicak.json'a yeni dizi eklenir (şema açık),
//!   2) indirme zaten genel (`indir` fonksiyonu) — yeni paket türüne özel
//!      kurulum adımı "işleyici" olarak `yazi_senkonize` içine eklenir.
//!   Eski launcher bilinmeyen dizileri sessizce yok sayar; şemaya eklemek
//!   dolayısıyla geriye dönük güvenlidir.
//!
//! Güvenlik: her indirme istenen sha256 ile doğrulanır; yarım/kirli dosya
//! kurulum dizinine asla giremez (önce .yari, sonra atomik rename). Manifest
//! okunamazsa/indirme başarısızsa sessizce geçilir — oyun akışı ASLA bu
//! kanala bağımlı değildir (gömülü jar daima yedek kalır).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::core;
use crate::yikim_mod;

/// Sabit sorun URL'si: "sicak" adlı GitHub release'in asset'leri her yayınla
/// --clobber ile değiştirilir; adres asla değişmez, derleme gerektirmez.
const SICAK_URL: &str = "https://github.com/YKSAMI1/yikimlient/releases/download/sicak/sicak.json";



// ---------------------------------------------------------------------------
// şema
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
struct SicakManifest {
    v: u8,
    /// Opssiyonel tazelik damgası — v1 launcher kullanmaz; sadece kayıtlı.
    #[allow(dead_code)]
    #[serde(default)]
    exp: i64,
    #[serde(default)]
    mods: Vec<SicakModEntry>,
    /// YIKIM Plus (oyun içi arayüz) jar'ları. Eski launcher bilinmeyen alanı yok sayar.
    #[serde(default)]
    plus: Vec<SicakModEntry>,
    /// YIKIM Config / YIKIM Compose jar'ları.
    #[serde(default)]
    arayuz: Vec<SicakModEntry>,
    /// GELECEK: tema/dil/ekran paketleri için ayrılmış; v1 görmezden gelir.
    ///
    /// Eski yayın betiklerinden biri bu alanı bos dizi yerine bos nesne
    /// (`{}`) yazmisti; serde `Vec` bekledigi icin TUM manifest reddediliyor
    /// ve sicak kanal hic guncellenmiyordu. Artik nesne de kabul edilir:
    /// bos nesne = bos liste, dolu nesne = degerleri liste.
    #[allow(dead_code)]
    #[serde(default, deserialize_with = "kaynaklari_coz")]
    kaynaklar: Vec<serde_json::Value>,
}

fn kaynaklari_coz<'de, D>(deserializer: D) -> Result<Vec<serde_json::Value>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let ham = serde_json::Value::deserialize(deserializer)?;
    Ok(match ham {
        serde_json::Value::Array(dizi) => dizi,
        serde_json::Value::Object(harita) => harita
            .into_values()
            .filter(|d| d.is_object())
            .collect(),
        _ => Vec::new(),
    })
}

#[derive(Serialize, Deserialize, Clone)]
struct SicakModEntry {
    #[serde(rename = "mcVersion")]
    mc_version: String,
    file: String,
    #[serde(rename = "modVersion")]
    mod_version: String,
    url: String,
    #[serde(default)]
    sha256: String,
    /// Bu jar'ın kapsadığı Minecraft sürümleri (ör. 1.21.4 jar'ı için
    /// ["1.21.2","1.21.3","1.21.4"]). Boşsa mcVersion'un major.minor ailesi
    /// yeterli sayılır (eski manifestlerle geriye dönük uyumlu).
    #[serde(default, rename = "kapsar")]
    kapsar: Vec<String>,
}

/// Son senkron durumu (son okuma zamanı + çekilen sürümler; teşhis için).
#[derive(Serialize, Deserialize, Default)]
struct Durum {
    zaman: u64,
    #[serde(default)]
    mods: BTreeMap<String, String>, // mcVersion -> modVersion
}

// ---------------------------------------------------------------------------
// yerler
// ---------------------------------------------------------------------------

fn sicak_dir() -> PathBuf {
    core::ensure_subdir(&core::app_dir(), "sicak")
}

/// Çevrimiçi mod havuzu (app_dir/sicak). yikim_mod kurulum kaynağı olarak
/// gömülü dizinden ÖNCE burayı tarar.
pub(crate) fn havuz_dir() -> PathBuf {
    sicak_dir()
}

/// Bir manifest girdisi güvenli mi? (tek bileşen ad, bilinen önek, .jar,
/// güvenli URL, zorunlu 64 hex SHA256)
fn girdi_gecerli(e: &SicakModEntry, onekler: &[&str]) -> bool {
    let ad_ok = core::guvenli_dosya_adi(&e.file).as_deref() == Some(e.file.as_str())
        && onekler.iter().any(|p| e.file.starts_with(p))
        && e.file.ends_with(".jar");
    let url_ok = core::indirme_url_guvenli(&e.url);
    let sha_ok = sha256_gecerli(&e.sha256);
    if !(ad_ok && url_ok && sha_ok) {
        core::yikim_log(format!(
            "sicak: geçersiz manifest girdisi atlandı: {} (ad={ad_ok}, url={url_ok}, sha={sha_ok})",
            e.file
        ));
    }
    ad_ok && url_ok && sha_ok
}

/// Bu paket verilen Minecraft sürümlerinden herhangi biri için gerekli mi?
fn paket_gerekli(e: &SicakModEntry, surumler: &[String]) -> bool {
    if surumler.is_empty() {
        return false;
    }
    for s in surumler {
        if e.kapsar.iter().any(|k| k == s) {
            return true;
        }
        if e.kapsar.is_empty() {
            if let (Some(a), Some(b)) = (yikim_mod::parse_version(&e.mc_version), yikim_mod::parse_version(s)) {
                if (a.0, a.1) == (b.0, b.1) {
                    return true;
                }
            }
        }
    }
    false
}

/// İndirilecek paketler için hedef Minecraft sürümleri.
///
/// Açıkça bir sürüm verilmişse (başlatma / kurulum) yalnız o sürüm döner:
/// Plus ve arayüz jar'ları sadece o sürüm için indirilir. Hedef yoksa
/// (launcher açılışı) boş döner — açılış senkronu yalnızca çekirdek `mods`
/// jar'larını tazeler; kullanıcının açmadığı sürümlerin ~90 MB'lık Plus
/// paketleri arka planda indirilmez.
fn hedef_surumler(hedef_mc: Option<&str>) -> Vec<String> {
    match hedef_mc {
        Some(mc) => vec![mc.to_string()],
        // Acilista (hedef yok): mevcut kurulumlarin Minecraft surumleri.
        // Eskiden bos liste donuyordu -> plus/config/compose paketleri acilista
        // HIC indirilmiyor, oyuncu ancak paket acinca guncelleniyordu. Artik
        // launcher acilirken her kurulu surum icin guncel paketler indirilir;
        // boylece eski launcher'dan mod paketi acan oyuncu da guncel jar alir.
        None => {
            let ciftler = crate::instances::list()
                .into_iter()
                .map(|i| (i.mod_loader, i.mc_version));
            hedef_surumleri_topla(ciftler)
        }
    }
}

/// (loader, mc) ciftlerinden benzersiz hedef surum listesi (fabric + 1.21/26.x).
fn hedef_surumleri_topla<I>(ciftler: I) -> Vec<String>
where
    I: IntoIterator<Item = (String, String)>,
{
    let mut out: Vec<String> = Vec::new();
    for (loader, mc) in ciftler {
        if loader != "fabric" {
            continue;
        }
        if !(mc.starts_with("1.21") || mc.starts_with("26.")) {
            continue;
        }
        if !out.iter().any(|s| s == &mc) {
            out.push(mc);
        }
    }
    out.sort();
    out
}

fn manifest_yolu() -> PathBuf {
    sicak_dir().join("manifest.json")
}

fn durum_yolu() -> PathBuf {
    sicak_dir().join("durum.json")
}

// ---------------------------------------------------------------------------
// sürüm yardımcıları
// ---------------------------------------------------------------------------

/// "yikimlient-1.12.7+1.21.11.jar" → (1, 12, 7).
pub(crate) fn mv_from_dosya(adi: &str) -> Option<(u32, u32, u32)> {
    let kalan = adi.strip_prefix("yikimlient-")?;
    let govde = kalan.split('+').next()?;
    // İKİ AD BİÇİMİ VAR:
    //   1.21.x : "1.33.16+1.21.11"   -> mod sürümü doğrudan tire yok
    //   26.x   : "1.0.6-26.3+26.3"   -> mod sürümü ile mc sürümü TİREYLE ayrık
    // Tireyi kesmezsek "1.0.6-26.3" parse edilemiyordu; sıcak kanal 26.x'te
    // sessizce atlanıyor, kullanıcı gömülü (eski) jar'da kalıyordu.
    let surum = govde.split('-').next()?;
    yikim_mod::parse_version(surum)
}

/// Jar adının hedeflediği Minecraft sürümü: "yikimlient-1.0.6-26.3+26.3.jar" -> "26.3".
pub(crate) fn dosya_mc(adi: &str) -> Option<String> {
    let kalan = adi.strip_prefix("yikimlient-")?;
    let mc = kalan.split('+').nth(1)?;
    Some(mc.trim_end_matches(".jar").to_string())
}

/// Uyumluluk ailesi. Bir jar, aynı ailedeki tüm sürümlere kurulabilir:
///   "1.21yeni"  -> 1.21.9 / 1.21.10 / 1.21.11  (tek 1.33.x jar)
///   "1.21eski"  -> 1.21.1 ... 1.21.8            (1.3.1 jar'ları)
///   "26.x"      -> her 26.x sürümü KENDİ jar'ını ister (26.1 jar'ı 26.3'e olmaz)
pub(crate) fn aile(mc: &str) -> String {
    if mc.starts_with("26.") {
        return mc.to_string();
    }
    match mc {
        "1.21.9" | "1.21.10" | "1.21.11" => "1.21yeni".to_string(),
        _ if mc.starts_with("1.21.") => "1.21eski".to_string(),
        _ => mc.to_string(),
    }
}

/// Manifest kaydı kendi ailesine uyan bir jar gösteriyor mu?
/// Yanlış aile (1.21.5 kaydında 1.21.11 jar'ı) oyunu açar ve çökertir.
pub(crate) fn dosya_uyumlu(mc: &str, dosya: &str) -> bool {
    match dosya_mc(dosya) {
        Some(dm) => aile(mc) == aile(&dm),
        None => false,
    }
}

/// a, b'den daha mı yeni (katı).
fn daha_yeni(a: (u32, u32, u32), b: (u32, u32, u32)) -> bool {
    a > b
}

// ---------------------------------------------------------------------------
// manifest okuma (disk — senkron, ağ yok; kurulum kararları bunu okur)
// ---------------------------------------------------------------------------

fn disk_manifest() -> Option<SicakManifest> {
    let mut bytes = fs::read(manifest_yolu()).ok()?;
    // UTF-8 BOM koruması (pakgeleyici BOM bırakmış olabilir)
    if bytes.len() >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF {
        bytes.drain(..3);
    }
    let m: SicakManifest = serde_json::from_slice(&bytes).ok()?;
    (m.v == 1).then_some(m)
}

// ---------------------------------------------------------------------------
// TEMİZLİK — manifestte olmayan eski jar'lar diskte birikirti, silinir
// ---------------------------------------------------------------------------

/// Sıcak klasöründeki jar'lardan manifestte ADİ GEÇMEYENLERİ sil.
/// (Son N sürümü TUTMA: kurulum kararı "gömülüden daha yeni" zincirine
/// bağlı — hepsi aynı anda indirildiğinden tek aktif sürüm bile yeterlidir.
/// Senin cihazında `sicak` klasöründe birikmiş eski jar'lar bu yüzden
/// kullanıcının diskinde gereksiz yer tutuyordu.)
fn temizlenmis_eski_jarlar(m: &SicakManifest) {
    let kannst = match fs::read_dir(sicak_dir()) {
        Ok(rd) => rd,
        Err(_) => return,
    };
    let mut silinen = 0usize;
    let mut silinen_bayt = 0u64;
    for girdi in kannst.filter_map(|e| e.ok()) {
        let ad = girdi.file_name().to_string_lossy().to_string();
        let yikim_jar = (ad.starts_with("yikimlient-")
            || ad.starts_with("yikimplus-")
            || ad.starts_with("yikimconfig-")
            || ad.starts_with("yikimcompose-"))
            && ad.ends_with(".jar");
        if !yikim_jar {
            continue; // manifest.json / durum.json / .yari dokunulmaz
        }
        let gecerli = m.mods.iter().any(|e| e.file == ad)
            || m.plus.iter().any(|e| e.file == ad)
            || m.arayuz.iter().any(|e| e.file == ad);
        if gecerli {
            continue;
        }
        let boyut = girdi.metadata().map(|md| md.len()).unwrap_or(0);
        match fs::remove_file(girdi.path()) {
            Ok(()) => {
                silinen += 1;
                silinen_bayt += boyut;
                core::yikim_log(format!("sicak: eski sürüm silindi — {ad}"));
            }
            Err(h) => core::yikim_log(format!("sicak: {ad} silinemedi — {h}")),
        }
    }
    if silinen > 0 {
        core::yikim_log(format!(
            "sicak: {} eski jar temizlendi ({:.1} MB boşaltıldı)",
            silinen,
            silinen_bayt as f64 / 1_048_576.0
        ));
    }
}

// ---------------------------------------------------------------------------
// kurulum seçimi — gömülü olandan daha yeni bir sıcak jar indirilmişse onu seç
// ---------------------------------------------------------------------------

/// `gomulu_adi` ("yikimlient-1.12.6+1.21.11.jar") sürümünden daha yeni bir
/// sıcak jar bu mc_version için indirilmişse yolunu döndürür; yoksa None
/// (gömülü kullanılır). kural, gömülü manifestin sürüm eşleme kuralıyla aynı:
/// birebir mc eşleşmesi, yoksa aynı minor içinde en yakın patch.
#[allow(dead_code)]
pub(crate) fn daha_yeni_jar(mc_version: &str, gomulu_adi: &str) -> Option<PathBuf> {
    let gomulu_mv = mv_from_dosya(gomulu_adi)?;
    let m = disk_manifest()?;
    let kok = sicak_dir();

    // 1) birebir mc eşleşmesi (dosya adı da o mc'yi göstermeli)
    let gecerli = |e: &&SicakModEntry| dosya_uyumlu(&e.mc_version, &e.file);
    let secilen = m
        .mods
        .iter()
        .filter(gecerli)
        .find(|e| e.mc_version == mc_version)
        .or_else(|| {
        // 2) aynı minor içinde en yakın patch (eşitlikte küçük patch tercih)
        let (_, tm, tp) = yikim_mod::parse_version(mc_version)?;
        m.mods
            .iter()
            .filter(gecerli)
            .filter_map(|e| yikim_mod::parse_version(&e.mc_version).map(|v| (v, e)))
            .filter(|((_, mj, _), _)| *mj == tm)
            .min_by(|(av, _), (bv, _)| {
                let da = av.2.abs_diff(tp);
                let db = bv.2.abs_diff(tp);
                if da != db {
                    da.cmp(&db)
                } else {
                    av.2.cmp(&bv.2) // eşitlikte küçük patch
                }
            })
            .map(|(_, e)| e)
    })?;

    let Some(guvenli_ad) = core::guvenli_dosya_adi(&secilen.file) else {
        return None;
    };
    if guvenli_ad != secilen.file || !guvenli_ad.starts_with("yikimlient-") || !guvenli_ad.ends_with(".jar") {
        return None;
    }
    let hedef = kok.join(&guvenli_ad);
    if !hedef.is_file() {
        return None; // henüz inmemiş/eksik — gömülü devam
    }
    let hot_mv = match yikim_mod::parse_version(&secilen.mod_version) {
        Some(v) => v,
        None => return None, // bozuk mv kaydı — gömülü devam
    };
    if daha_yeni(hot_mv, gomulu_mv) {
        Some(hedef)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// indirme — genel; gelecekteki paket türleri de buradan faydalanır
// ---------------------------------------------------------------------------

const SICAK_MAX_DOSYA: u64 = 256 * 1024 * 1024;
const SICAK_MAX_MANIFEST: usize = 4 * 1024 * 1024;
const SICAK_MAX_GIRDI: usize = 20_000;
const SICAK_MAX_PAKET_DOSYA: u64 = 64 * 1024 * 1024;
const SICAK_MAX_PAKET_TOPLAM: u64 = 512 * 1024 * 1024;

fn sha256_gecerli(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// Gövdeyi akış halinde oku; `max` baytı aşarsa hata döndür.
async fn govde_sinirli(resp: reqwest::Response, max: usize) -> Result<Vec<u8>, String> {
    let mut resp = resp;
    let mut govde: Vec<u8> = Vec::new();
    while let Some(parca) = resp.chunk().await.map_err(|e| format!("veri hatası: {e}"))? {
        if govde.len().saturating_add(parca.len()) > max {
            return Err(format!("yanıt çok büyük (>{max} bayt)"));
        }
        govde.extend_from_slice(&parca);
    }
    Ok(govde)
}

/// Güvenli, akışlı indirme: URL doğrulanır, SHA256 ZORUNLU ve indirilirken
/// hesaplanır, boyut sınırı uygulanır, `.yari` → atomik rename.
async fn indir(url: &str, hedef: &Path, sha_beklenen: &str) -> Result<(), String> {
    if !core::indirme_url_guvenli(url) {
        return Err(format!("güvensiz indirme adresi reddedildi: {url}"));
    }
    let sha_beklenen = sha_beklenen.trim();
    if !sha256_gecerli(sha_beklenen) {
        return Err("SHA256 zorunlu ve 64 hex karakter olmalı".into());
    }
    let mut resp = core::http_client()
        .get(url.to_string())
        .timeout(std::time::Duration::from_secs(60))
        .send()
        .await
        .map_err(|e| format!("indirme hatası: {e}"))?
        .error_for_status()
        .map_err(|e| format!("indirme yanıtı kötü: {e}"))?;
    // Geçici ad: hedefin uzantısını DEĞİŞTİRMEDEN sonuna ek (ui-0.10.63 gibi
    // noktalı adlarda farklı sürümlerin geçici dosyaları çakışmasın).
    let yari = yari_yol(hedef);
    let mut dosya = fs::File::create(&yari).map_err(|e| format!("geçici yazma hatası: {e}"))?;
    let mut hasher = Sha256::new();
    let mut toplam: u64 = 0;
    let sonuc: Result<(), String> = async {
        use std::io::Write as _;
        while let Some(parca) = resp.chunk().await.map_err(|e| format!("veri hatası: {e}"))? {
            toplam = toplam.saturating_add(parca.len() as u64);
            if toplam > SICAK_MAX_DOSYA {
                return Err(format!("indirilen dosya çok büyük (>{SICAK_MAX_DOSYA} bayt)"));
            }
            hasher.update(&parca);
            dosya.write_all(&parca).map_err(|e| format!("geçici yazma hatası: {e}"))?;
        }
        Ok(())
    }
    .await;
    drop(dosya);
    if let Err(e) = sonuc {
        let _ = fs::remove_file(&yari);
        return Err(e);
    }
    if toplam == 0 {
        let _ = fs::remove_file(&yari);
        return Err("indirilen dosya boş".into());
    }
    let gercek = hex::encode(hasher.finalize());
    if !gercek.eq_ignore_ascii_case(sha_beklenen) {
        let _ = fs::remove_file(&yari);
        return Err(format!("SHA256 uyuşmuyor: beklenen {sha_beklenen}, gelen {gercek}"));
    }
    // atomik yazma: önce .yari, sonra yedekli taşıma (yarım dosya asla
    // kurulamaz; taşıma hatasında önceki sağlam dosya geri konur)
    if let Err(e) = crate::util::yerine_koy(&yari, hedef) {
        let _ = fs::remove_file(&yari);
        return Err(format!("rename hatası: {e}"));
    }
    Ok(())
}

/// Geçici dosya yolu: hedefin uzantısını değiştirmeden sonuna `.yari` ekler.
fn yari_yol(hedef: &Path) -> std::path::PathBuf {
    let mut s = hedef.as_os_str().to_os_string();
    s.push(".yari");
    std::path::PathBuf::from(s)
}

// ---------------------------------------------------------------------------
// ana akış — manifest al + yeni jar varsa indir + kurulumları tazele
// ---------------------------------------------------------------------------

/// Aynı anda iki senkron (açılış kanalı + başlatma öncesi tazeleme) aynı
/// geçici dosyalara yazmasın diye süreç içi tek uçuş kilidi.
static SENKRON_KILIDI: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();

pub async fn yazi_senkonize(handle: tauri::AppHandle, hedef_mc: Option<&str>) -> Result<(), String> {
    let kilit = SENKRON_KILIDI.get_or_init(|| tokio::sync::Mutex::new(()));
    let _bekci = kilit.lock().await;
    if !core::indirme_url_guvenli(SICAK_URL) {
        return Err("manifest adresi güvenli değil".into());
    }
    let resp = core::http_client()
        .get(SICAK_URL.to_string())
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("manifest alınamadı: {e}"))?
        .error_for_status()
        .map_err(|e| format!("manifest yanıtı kötü: {e}"))?;
    let bytes = govde_sinirli(resp, SICAK_MAX_MANIFEST)
        .await
        .map_err(|e| format!("manifest gövde hatası: {e}"))?;
    let mut m: SicakManifest =
        serde_json::from_slice(&bytes).map_err(|e| format!("manifest biçimi bozuk: {e}"))?;
    if m.v != 1 {
        return Err(format!("kanal sürümü uyumsuz: v={}", m.v));
    }
    // Manifest girdilerini doğrula: güvenli dosya adı (tek bileşen, bilinen
    // YIKIM jar öneki), güvenli URL ve zorunlu 64 hex SHA256.
    m.mods.retain(|e| girdi_gecerli(e, &["yikimlient-"]) && dosya_uyumlu(&e.mc_version, &e.file));
    m.plus.retain(|e| girdi_gecerli(e, &["yikimplus-"]));
    m.arayuz
        .retain(|e| girdi_gecerli(e, &["yikimconfig-", "yikimcompose-"]));

    // Doğrulanmış manifesti diske atomik yaz (kurulum kararları bunu okur).
    let dogrulanmis = serde_json::to_vec(&m).map_err(|e| format!("manifest yazılamadı: {e}"))?;
    let yari = yari_yol(&manifest_yolu());
    fs::write(&yari, &dogrulanmis).map_err(|e| format!("manifest yazma hatası: {e}"))?;
    crate::util::yerine_koy(&yari, &manifest_yolu())
        .map_err(|e| format!("manifest rename hatası: {e}"))?;

    // Yeni jar'ları indir (dosya yerelde ama sha farklıysa yenile — kötü
    // yayınlamaları da yakalar; aynı dosyaysa eziyet olmaz).
    // Çekirdek jar'lar küçük olduğundan hepsi indirilir; Plus ve arayüz
    // jar'ları büyük olduğundan yalnızca ihtiyaç duyulan sürümler için iner.
    let surumler = hedef_surumler(hedef_mc);
    let gerekli_paketler: Vec<&SicakModEntry> = m
        .mods
        .iter()
        .chain(m.plus.iter().filter(|e| paket_gerekli(e, &surumler)))
        .chain(m.arayuz.iter().filter(|e| paket_gerekli(e, &surumler)))
        .collect();
    let mut indirilen_adlar: Vec<String> = Vec::new();
    let mut indirme_eksik = false;
    for e in gerekli_paketler {
        if indirilen_adlar.iter().any(|a| a == &e.file) {
            continue;
        }
        indirilen_adlar.push(e.file.clone());
        let Some(guvenli_ad) = core::guvenli_dosya_adi(&e.file) else {
            continue;
        };
        let hedef = sicak_dir().join(&guvenli_ad);
        let gerekli = match fs::read(&hedef) {
            Ok(b) => !hex::encode(Sha256::digest(&b)).eq_ignore_ascii_case(&e.sha256),
            Err(_) => true,
        };
        if gerekli {
            if let Err(hata) = indir(&e.url, &hedef, &e.sha256).await {
                core::yikim_log(format!("sicak: {} indirilemedi — {hata}", e.file));
                indirme_eksik = true;
                continue;
            }
            core::yikim_log(format!("sicak: {} indirildi (sha doğrulandı)", e.file));
        }
    }

    // ESKİ SÜRÜMLERİ TEMİZLE: her sürüm kendi jar'ını indirdiği için klasör
    // yığın yığın büyüyordu (kullanıcının diskinde üst üste gereksiz dosya).
    // Manifestte ARTIK OLMAYAN jar'ları sil. Yeni jar'lardan biri inemediyse
    // temizlik yapma: elde güncel jar kalmadan eski jar'lar silinmesin.
    if !indirme_eksik {
        temizlenmis_eski_jarlar(&m);
    }

    // Durumu kaydet: son okuma zamanı + çekilen sürüm haritası (teşhis için).
    let mut d = Durum {
        zaman: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|s| s.as_secs())
            .unwrap_or(0),
        mods: BTreeMap::new(),
    };
    for e in &m.mods {
        d.mods.insert(e.mc_version.clone(), e.mod_version.clone());
    }
    let _ = crate::util::write_json(&durum_yolu(), &d);

    // KAYNAKLAR — yenir sistemler buraya bağlanır (şu an 'ui' bilinir).
    // Yeni paket türü eklemek: bu match'e bir kol + özel uygula fonksiyonu.
    for k in &m.kaynaklar {
        let tur = k.get("tur").and_then(|t| t.as_str()).unwrap_or("");
        match tur {
            "ui" => {
                if let Err(h) = ui_paketi_uygula(k).await {
                    core::yikim_log(format!("sicak ui: {h}"));
                }
            }
            "emotepaketi" => {
                if let Err(h) = emote_paketi_uygula(k).await {
                    core::yikim_log(format!("sicak emote: {h}"));
                }
            }
            "" => {}
            t => core::yikim_log(format!("sicak: bilinmeyen kaynak turu '{t}' atlandı (eski launcher)")),
        }
    }

    // NOT: Burada TÜM kurulu instance'lar gezilmez. Jarlar her başlatmada
    // (ve paket kurulumunda) o kurulum için `yikim_mod::ensure_installed` ile
    // zaten tazelenir. Açılışta hepsini gezmek, kullanıcı hiçbirini açmasa
    // bile diskte kopyalama/temizlik yapıp "modlar güncelleniyor" hissi
    // veriyordu. `handle` parametresi imza uyumu için korunur.
    let _ = &handle;
    Ok(())
}

/// Sıcak kanalı BAŞLATMADAN ÖNCE senkron tazele (v0.9.6).
///
/// NEDEN VAR: `kanali_dagit` açılışta ASENKRON çalışır. Kullanıcı launcher'ı
/// açıp hemen "Başlat"a basarsa indirme henüz tamamlanmamıştır; o zaman
/// `yikim_mod::install_from` gömülü (ESKİ) jar'ı kurar. Özellikle MOD PAKETİ
/// açan kullanıcıda görüldü: paket kuruluyor ama mod eski sürümde kalıyordu.
///
/// Bu fonksiyon başlatma akışında, mod kurulumundan ÖNCE çağrılır: manifest
/// ve jar'ların yerelde olmasını garanti eder. Hata olursa SESSİZCE geçilir —
/// başlatma asla bu kanala bağımlı değildir (gömülü jar yedek kalır).
pub async fn tazele_bekle(handle: tauri::AppHandle, hedef_mc: Option<&str>) {
    // Plus jar'ları ~90 MB olabildiğinden ilk indirme birkaç saniye/dakika
    // sürebilir. Internet yoksa istek hızlıca hata verir; zaman aşımında
    // mevcut havuz/embedded ile devam edilir (başlatma kilitlenmez).
    let sinir = if hedef_mc.is_some() { 180 } else { 60 };
    match tokio::time::timeout(
        std::time::Duration::from_secs(sinir),
        yazi_senkonize(handle, hedef_mc),
    )
    .await
    {
        Ok(Ok(())) => {}
        Ok(Err(h)) => core::yikim_log(format!("sicak (başlatma öncesi): {h}")),
        Err(_) => core::yikim_log(
            "sicak (başlatma öncesi): zaman aşımı — mevcut/gömülü sürüm kullanılacak".into(),
        ),
    }
}

/// Sıcak kanal: YALNIZ açılışta bir kez sorulur.
///
/// Bant genişliği: açılışta çekilen `sicak.json` yalnızca birkaç KB'lık bir
/// metin. Jar (≈170 KB) SADECE yayınlanan sürümün sha256'sı yereldekiyle
/// farklıysa indirilir; arada açılıp kapanan launcher'larda tekrar indirme
/// olmaz. Sürekli yoklama (zamanlayıcı) bilinçli olarak YOK: kullanıcı
/// launcher'ı her açtığında güncel sürümü alır, arka planda trafik üretmez.
pub fn kanali_dagit(handle: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        if let Err(h) = yazi_senkonize(handle, None).await {
            core::yikim_log(format!("sicak: {h}"));
        }
    });
}

// ---------------------------------------------------------------------------
// 'ui' kaynak işleyicisi — launcher ara yüzü paketi (tema/sayfalar)
// ---------------------------------------------------------------------------

/// "Bu arayüz sürümü zaten kurulu mu?" — sürüm numarası TEK BAŞINA yetmez.
///
/// `aktif.json` yazıldıktan sonra klasör silinirse (kullanıcı temizliği,
/// bozuk kurulum, yarım paket) sadece sürüme bakan eski kontrol sonsuza dek
/// "güncel" der ve launcher bir daha indirmez → kullanıcı eski arayüzde
/// takılır. Bu yüzden klasörün gerçekten kullanılabilir olduğu (index.html
/// var) da doğrulanır.
fn guncel_mi(aktif: &serde_json::Value, ui_kok: &Path, yeni: &str) -> bool {
    let Some(eski) = aktif["surum"].as_str() else {
        return false;
    };
    let Some(klasor) = aktif["klasor"].as_str() else {
        return false;
    };
    if klasor.is_empty()
        || klasor.contains('/')
        || klasor.contains('\\')
        || klasor.contains("..")
    {
        return false;
    }
    if !ui_kok.join(klasor).join("index.html").is_file() {
        return false;
    }
    match (
        crate::yikim_mod::parse_version(eski),
        crate::yikim_mod::parse_version(yeni),
    ) {
        (Some(a), Some(b)) => a >= b,
        _ => false,
    }
}

/// UI paketi uygula: indir → sha doğrula → zip aç → aktif.json yaz →
/// eski sürümü temizle. Uygulama SONRAKİ AÇILIŞta etkinleşir (yikim_ui).
async fn ui_paketi_uygula(e: &serde_json::Value) -> Result<(), String> {
    let ver = e
        .get("surum")
        .and_then(|v| v.as_str())
        .ok_or("ui paketinde 'surum' yok")?
        .to_string();
    let gecerli_ad = !ver.is_empty()
        && ver
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-');
    if !gecerli_ad {
        return Err(format!("ui sürüm adı uygunsuz: {ver}"));
    }

    // Aktif sürüm aynı/büyükse atla (karşılaştırma: sayısal 0.3.x).
    // Klasör gerçekten duruyorsa; bozuk/silinmiş paket "güncel" sayılmaz.
    let ui_kok_once = core::app_dir().join("ui");
    if let Ok(bayt) = fs::read(ui_kok_once.join("aktif.json")) {
        if let Ok(js) = serde_json::from_slice::<serde_json::Value>(&bayt) {
            if guncel_mi(&js, &ui_kok_once, &ver) {
                return Ok(()); // zaten güncel ve sağlam
            }
        }
    }

    let url = e.get("url").and_then(|v| v.as_str()).unwrap_or("");
    if url.is_empty() {
        return Err("ui paketinde 'url' yok".into());
    }
    let sha = e.get("sha256").and_then(|v| v.as_str()).unwrap_or("");

    let hedef_zip = sicak_dir().join(format!("ui-{ver}"));
    indir(url, &hedef_zip, sha).await?;

    // zip aç: <app_dir>/ui/<ver>/
    let kok = core::app_dir().join("ui").join(&ver);
    let mut arşiv = zip::ZipArchive::new(
        fs::File::open(&hedef_zip).map_err(|z| format!("ui zip acılamadı: {z}"))?,
    )
    .map_err(|z| format!("ui zip arşivi bozuk: {z}"))?;
    if arşiv.len() > SICAK_MAX_GIRDI {
        return Err(format!("ui zip çok fazla girdi içeriyor ({})", arşiv.len()));
    }
    let mut toplam_bayt: u64 = 0;
    for i in 0..arşiv.len() {
        let mut girdi = arşiv
            .by_index(i)
            .map_err(|z| format!("ui zip girdi {i} hatası: {z}"))?;
        let ad = girdi.name().replace('\\', "/");
        if girdi.is_dir() || ad.ends_with('/') {
            if !ad.is_empty() && core::guvenli_goreli_yol(ad.trim_end_matches('/')).is_none() {
                return Err(format!("ui zip girdisi güvensiz: {ad}"));
            }
            continue;
        }
        let Some(goreli) = core::guvenli_goreli_yol(&ad) else {
            return Err(format!("ui zip girdisi güvensiz: {ad}"));
        };
        if girdi.size() > SICAK_MAX_PAKET_DOSYA {
            return Err(format!("ui zip girdisi çok büyük: {ad}"));
        }
        toplam_bayt = toplam_bayt.saturating_add(girdi.size());
        if toplam_bayt > SICAK_MAX_PAKET_TOPLAM {
            return Err("ui zip toplam boyut sınırı aşıldı".into());
        }
        let yol = kok.join(&goreli);
        if let Some(ebeyne) = yol.parent() {
            fs::create_dir_all(ebeyne).map_err(|z| format!("ui klasör hatası: {z}"))?;
        }
        let mut cikis = fs::File::create(&yol).map_err(|z| format!("ui yazma hatası: {z}"))?;
        use std::io::Read as _;
        let kopyalanan = std::io::copy(
            &mut (&mut girdi).take(SICAK_MAX_PAKET_DOSYA.saturating_add(1)),
            &mut cikis,
        )
        .map_err(|z| format!("ui kopyalama hatası: {z}"))?;
        if kopyalanan > SICAK_MAX_PAKET_DOSYA {
            return Err(format!("ui zip girdisi çok büyük: {ad}"));
        }
    }

    // Paket gerçekten kullanılabilir mi? index.html yoksa yarım paket demektir:
    // aktif işaretlemeyiz (yoksa launcher bir sonraki açılışta boş sayfa açar).
    if !kok.join("index.html").is_file() {
        let _ = fs::remove_dir_all(&kok);
        return Err("ui paketinde index.html yok — yarım paket uygulanmadı".into());
    }

    // Sürüm damgası: HER ZAMAN manifest sürümüyle yazılır.
    // (Paket içindeki surum.txt boş/eksik gelebiliyor; o zaman sürüm
    // karşılaştırması yapılamıyor ve eski paket diskte kalıcı oluyordu.)
    let _ = fs::write(kok.join("surum.txt"), format!("{ver}\n"));

    // aktif.json atomik olarak yaz: ana pencere bundan sonra bu klasörü sunar
    let ui_kok = core::app_dir().join("ui");
    let aktifi = serde_json::json!({
        "surum": ver.clone(),
        "klasor": ver.clone(),
        "zaman": SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|s| s.as_secs())
            .unwrap_or(0),
    });
    let yari = ui_kok.join("aktif.json.yari");
    fs::write(&yari, aktifi.to_string()).map_err(|z| format!("aktif.json hatası: {z}"))?;
    fs::rename(&yari, ui_kok.join("aktif.json")).map_err(|z| format!("aktif.json rename: {z}"))?;

    // eski sürüm klasörlerini temizle (surum.txt okunup daha eski olanlar)
    if let Ok(rd) = fs::read_dir(&ui_kok) {
        for girdi in rd.filter_map(|s| s.ok()) {
            let yol = girdi.path();
            if !yol.is_dir() {
                continue;
            }
            let eski_ver = fs::read(yol.join("surum.txt"))
                .ok()
                .and_then(|b| String::from_utf8(b).ok())
                .map(|s| s.trim().to_string())
                .and_then(|s| crate::yikim_mod::parse_version(&s));
            if let Some(eski) = eski_ver {
                if let Some(yeni) = crate::yikim_mod::parse_version(&ver) {
                    if eski < yeni {
                        let _ = fs::remove_dir_all(&yol);
                    }
                }
            }
        }
    }
    let _ = fs::remove_file(&hedef_zip); // zip artık gerekmiyor

    core::yikim_log(format!(
        "sicak ui: {ver} indirildi ve aktif olarak işaretlendi — sonraki açılışta uygulanır"
    ));
    Ok(())
}


// ---------------------------------------------------------------------------
// 'emotepaketi' kaynak işleyicisi — karakter vitrininin emote paketleri
// ---------------------------------------------------------------------------

/// Emote paketini uygula: indir → sha doğrula → .json dosyalarını
/// <app_dir>/emotes/ klasörüne dök. Sürüm damgası (.surum) aynıysa atla.
async fn emote_paketi_uygula(e: &serde_json::Value) -> Result<(), String> {
    let ver = e
        .get("surum")
        .and_then(|v| v.as_str())
        .ok_or("emotepaketi 'surum' yok")?
        .replace(['\\', '/', ':', '*'], "_");
    if ver.is_empty() {
        return Err("emotepaketi 'surum' boş".into());
    }

    let klasor = core::app_dir().join("emotes");
    let damga = klasor.join(".surum");
    if let Ok(eski) = fs::read_to_string(&damga) {
        if eski.trim() == ver {
            return Ok(()); // aynı paket zaten uygulanmış
        }
    }

    let url = e.get("url").and_then(|v| v.as_str()).unwrap_or("");
    if url.is_empty() {
        return Err("emotepaketi 'url' yok".into());
    }
    let sha = e.get("sha256").and_then(|v| v.as_str()).unwrap_or("");
    let hedef_zip = sicak_dir().join(format!("emote-{ver}"));
    indir(url, &hedef_zip, sha).await?;

    fs::create_dir_all(&klasor).map_err(|z| format!("emotes klasör hatası: {z}"))?;
    let mut arşiv = zip::ZipArchive::new(
        fs::File::open(&hedef_zip).map_err(|z| format!("emote zip açılamadı: {z}"))?,
    )
    .map_err(|z| format!("emote zip arşivi bozuk: {z}"))?;
    let n = arşiv.len();
    if n > SICAK_MAX_GIRDI {
        return Err(format!("emote zip çok fazla girdi içeriyor ({n})"));
    }
    let mut toplam_bayt: u64 = 0;
    for i in 0..n {
        let mut girdi = arşiv
            .by_index(i)
            .map_err(|z| format!("emote zip girdi {i} hatası: {z}"))?;
        let ad = girdi.name().replace('\\', "/");
        if ad.is_empty() || ad.ends_with('/') {
            continue;
        }
        if core::guvenli_goreli_yol(&ad).is_none() {
            continue;
        }
        // yalnız tek bileşenli .json emote dosyaları
        let Some(dosya_adi) = core::guvenli_dosya_adi(&ad) else { continue };
        if !dosya_adi.to_ascii_lowercase().ends_with(".json") || dosya_adi.starts_with('.') {
            continue;
        }
        if girdi.size() > SICAK_MAX_PAKET_DOSYA {
            continue;
        }
        toplam_bayt = toplam_bayt.saturating_add(girdi.size());
        if toplam_bayt > SICAK_MAX_PAKET_TOPLAM {
            return Err("emote zip toplam boyut sınırı aşıldı".into());
        }
        let mut cikis = fs::File::create(klasor.join(&dosya_adi))
            .map_err(|z| format!("emote yazma hatası: {z}"))?;
        use std::io::Read as _;
        let kopyalanan = std::io::copy(
            &mut (&mut girdi).take(SICAK_MAX_PAKET_DOSYA.saturating_add(1)),
            &mut cikis,
        )
        .map_err(|z| format!("emote kopyalama hatası: {z}"))?;
        if kopyalanan > SICAK_MAX_PAKET_DOSYA {
            continue;
        }
    }
    let _ = fs::remove_file(&hedef_zip);
    let _ = fs::write(&damga, &ver);
    core::yikim_log(format!("sicak emote: {ver} paketi uygulandı ({n} girdi)"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mv_ayristirma() {
        assert_eq!(mv_from_dosya("yikimlient-1.12.7+1.21.11.jar"), Some((1, 12, 7)));
        assert_eq!(mv_from_dosya("yikimlient-1.12.6+1.21.11.jar"), Some((1, 12, 6)));
        assert_eq!(mv_from_dosya("switch.jar"), None);
    }

    /// 26.x jar adlari "1.0.6-26.3+26.3" biciminde: mod surumu ile mc surumu
    /// TIREYLE ayrilir. Bu adlar cozulemedigi icin sicak kanal 26.x'te
    /// sessizce atlaniyordu (kullanici 1.0.5'te kaliyordu).
    #[test]
    fn mv_ayristirma_26x() {
        assert_eq!(mv_from_dosya("yikimlient-1.0.6-26.3+26.3.jar"), Some((1, 0, 6)));
        assert_eq!(mv_from_dosya("yikimlient-1.0.5-26.1.2+26.1.2.jar"), Some((1, 0, 5)));
        assert_eq!(mv_from_dosya("yikimlient-1.0.10-26.1+26.1.jar"), Some((1, 0, 10)));
        // bozuk ad hala None
        assert_eq!(mv_from_dosya("yikimlient-xx-26.3+26.3.jar"), None);
    }

    /// Jar adinin gosterdigi mc surumu. Manifestte bir kayit kendi
    /// mcVersion'u ile bitmeyen jar gosteriyorsa kurulmamali (yanlis surum =
    /// acilmayan oyun). Canli manifestte 1.21.5 -> 1.21.11 jar'i hatasi vardi.
    #[test]
    fn dosya_mc_ayristirma() {
        assert_eq!(dosya_mc("yikimlient-1.33.16+1.21.11.jar").as_deref(), Some("1.21.11"));
        assert_eq!(dosya_mc("yikimlient-1.0.6-26.3+26.3.jar").as_deref(), Some("26.3"));
        assert_eq!(dosya_mc("yikimlient-1.3.1+1.21.5.jar").as_deref(), Some("1.21.5"));
        assert_eq!(dosya_mc("baska.jar"), None);
    }

    /// Manifest kaydi kendi ailesine uyan jar'i gostermeli.
    /// Canli manifestte 1.21.1-1.21.8 kayitlari 1.21.11 jar'ini gosteriyordu:
    /// o surumlerde oyun ACILMIYOR. 1.21.9-11 ise ayni jar'i mesru kullanir.
    #[test]
    fn dosya_uyumlulugu() {
        // mesru
        assert!(dosya_uyumlu("1.21.9", "yikimlient-1.33.16+1.21.11.jar"));
        assert!(dosya_uyumlu("1.21.10", "yikimlient-1.33.16+1.21.11.jar"));
        assert!(dosya_uyumlu("1.21.11", "yikimlient-1.33.16+1.21.11.jar"));
        assert!(dosya_uyumlu("1.21.5", "yikimlient-1.3.1+1.21.5.jar"));
        assert!(dosya_uyumlu("26.3", "yikimlient-1.0.6-26.3+26.3.jar"));
        // bozuk: eski aileye yeni jar
        assert!(!dosya_uyumlu("1.21.5", "yikimlient-1.33.16+1.21.11.jar"));
        assert!(!dosya_uyumlu("1.21.1", "yikimlient-1.33.16+1.21.11.jar"));
        // bozuk: 26.x'te baska surumun jar'i
        assert!(!dosya_uyumlu("26.1", "yikimlient-1.0.6-26.3+26.3.jar"));
        // bozuk: jar adi taninmiyor
        assert!(!dosya_uyumlu("1.21.11", "baska.jar"));
    }

    /// Sicak kanal secimi 26.x'te GERCEKTEN daha yeni jar'i secmeli.
    /// (Saf mantik testi: dosya sistemi gerektirmez.)
    #[test]
    fn surum_karsilastirma_26x() {
        let gomulu = mv_from_dosya("yikimlient-1.0.5-26.3+26.3.jar").unwrap();
        let sicak = mv_from_dosya("yikimlient-1.0.6-26.3+26.3.jar").unwrap();
        assert!(daha_yeni(sicak, gomulu), "1.0.6 sicak jar 1.0.5 gomuluden yeni sayilmali");
        assert!(!daha_yeni(gomulu, sicak));
    }

    #[test]
    fn versiyon_karsilastirma() {
        assert!(daha_yeni((1, 12, 7), (1, 12, 6)));
        assert!(!daha_yeni((1, 12, 6), (1, 12, 6)));
        assert!(daha_yeni((1, 13, 0), (1, 12, 99)));
    }

    /// Acilista (hedef yok) hedef surumler kurulu fabric kurulumlardan gelir:
    /// 1.21/26.x surumleri benzersiz ve sirali; diger loader/surumler haric.
    #[test]
    fn hedef_surumler_kurulumlardan_toplanir() {
        let cift = |l: &str, m: &str| (l.to_string(), m.to_string());
        let ciftler = vec![
            cift("fabric", "1.21.11"),
            cift("fabric", "1.21.11"),
            cift("fabric", "1.21.5"),
            cift("fabric", "26.2"),
            cift("fabric", "1.20.4"),
            cift("vanilla", "1.21.11"),
            cift("forge", "1.21.1"),
        ];
        let sonuc = hedef_surumleri_topla(ciftler);
        assert_eq!(sonuc, vec!["1.21.11", "1.21.5", "26.2"]);
    }

    /// Eski hata: aktif.json "0.5.13" diyor ama klasör silinmiş → launcher
    /// bir daha indirmiyordu ("kardeşimin PC'sinde eski menü" vakası).
    #[test]
    fn aktif_json_tek_basina_yetmez() {
        let kok = std::env::temp_dir().join(format!("yikim-ui-guncel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&kok);
        std::fs::create_dir_all(kok.join("0.5.13")).unwrap();
        std::fs::write(kok.join("0.5.13").join("index.html"), "<!doctype html>").unwrap();

        let js = serde_json::json!({ "surum": "0.5.13", "klasor": "0.5.13" });
        assert!(guncel_mi(&js, &kok, "0.5.13"));
        assert!(guncel_mi(&js, &kok, "0.5.12"));
        assert!(!guncel_mi(&js, &kok, "0.5.14"));

        // Klasör gitti: aynı sürüm bile yeniden indirilmeli.
        std::fs::remove_dir_all(kok.join("0.5.13")).unwrap();
        assert!(!guncel_mi(&js, &kok, "0.5.13"));

        // Güvensiz klasör adı kabul edilmez.
        let kotu = serde_json::json!({ "surum": "0.5.13", "klasor": "../x" });
        assert!(!guncel_mi(&kotu, &kok, "0.5.13"));

        // Eksik alanlar.
        assert!(!guncel_mi(&serde_json::json!({}), &kok, "0.5.13"));
        let _ = std::fs::remove_dir_all(&kok);
    }
}
