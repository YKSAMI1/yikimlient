//! YIKIM çekirdek modu — gömülü jar'ların kurulumlara otomatik eklenmesi.
//!
//! Eski client'ın oyun içi modu (v1.3.1, mixin yok, olay tabanlı) launcher'la
//! birlikte taşınır: `resources/mods/manifest.json` hangi Minecraft sürümüne
//! hangi jar gidiyorsa onu söyler. Kurulum `cmd_create_instance`,
//! `cmd_install_pack_files` ve `cmd_launch_instance` noktalarında denenir;
//! **asla kurulumu/oyunu bloklamaz** — hata yalnızca loglanır (mod eksikse
//! oyun yine açılır).
//!
//! Sürüm eşleme kuralı:
//!   1. manifest'te birebir sürüm varsa o jar,
//!   2. yoksa aynı minor sürüm (1.21.x) içinde hedefe en yakın patch
//!      (eşitlikte küçük patch tercih edilir — adaptör geriye dönüktür).
//! Modun tamamı Fabric + 1.21 ailesine göredir; başka loader/sürümde sessizce
//! atlanır.
//!
//! Arayüz paketleri (YIKIM Config / YIKIM Compose) de gömülü mods dizininden
//! kurulur: eski OneConfig/PolyCompose jar'ları "duplicate mod id" olmaması
//! için yükseltmede silinir.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use tauri::Manager;

use crate::core;
use crate::instances::Instance;

/// manifest.json'daki tek satır.
#[derive(serde::Deserialize)]
struct ManifestEntry {
    #[serde(rename = "mcVersion")]
    mc_version: String,
    file: String,
}

/// Jar'ın mods listesindeki görüntüsü — Modrinth'te olmadığı için veri URI'si.
/// Turuncu zemin üzerinde beyaz Y (marka diline uygun, temadan bağımsız).
pub const YIKIM_ICON_DATA_URI: &str = "data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'><rect width='24' height='24' rx='6' fill='%23ff7a18'/><text x='12' y='16.5' font-family='Segoe UI,system-ui,sans-serif' font-size='13.5' font-weight='700' fill='white' text-anchor='middle'>Y</text></svg>";

/// Gömülü mods dizinini bul. Yerleşim platforma göre değişir:
///  - NSIS:     <exe>\resources\mods
///  - AppImage: $APPDIR(/usr)?/resources/mods
///  - deb:      /usr/lib/<paket>/resources/mods (tauri resource_dir)
/// Bu yüzden aday köklerde (resource_dir, $APPDIR, exe dizini) "mods/manifest.json"
/// arayan sınırlı derinlikte bir arama yapılır — hiçbir yerleşime körü körüne
/// bağlı kalmadan bulunur (Linux'ta "mod güncellenmiyor" şikayetinin panzehiri).
fn embedded_mods_dir(app: &tauri::AppHandle) -> Option<PathBuf> {
    let mut kokler: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = app.path().resource_dir() {
        kokler.push(rd);
    }
    if let Ok(ad) = std::env::var("APPDIR") {
        kokler.push(PathBuf::from(&ad));
        kokler.push(PathBuf::from(ad).join("usr"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(ebeveyn) = exe.parent() {
            kokler.push(ebeveyn.to_path_buf());
            kokler.push(ebeveyn.join("resources"));
        }
    }
    // geliştirme (cargo dev) yedeği — derleme anı yolu
    kokler.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    for kok in &kokler {
        if let Some(bulunan) = mods_dir_ara(kok, 0) {
            return Some(bulunan);
        }
    }
    None
}

/// `dir` altında (derinlik <= 5) `mods/manifest.json` içeren dizini arar.
fn mods_dir_ara(dir: &Path, derinlik: u8) -> Option<PathBuf> {
    if derinlik > 5 {
        return None;
    }
    let mods = dir.join("mods");
    if mods.join("manifest.json").is_file() {
        return Some(mods);
    }
    if let Ok(rd) = dir.read_dir() {
        for girdi in rd.filter_map(|e| e.ok()) {
            let yol = girdi.path();
            if yol.is_dir() {
                if let Some(bulunan) = mods_dir_ara(&yol, derinlik + 1) {
                    return Some(bulunan);
                }
            }
        }
    }
    None
}

fn load_manifest(dir: &Path) -> Option<Vec<ManifestEntry>> {
    let mut bytes = fs::read(dir.join("manifest.json")).ok()?;
    // UTF-8 BOF koruması: bazı paketleyiciler BOM bırakıyor; serde_json BOM'u reddeder.
    if bytes.len() >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF {
        bytes.drain(..3);
    }
    let text = String::from_utf8(bytes).ok()?;
    let js: serde_json::Value = serde_json::from_str(&text).ok()?;
    let arr = js["mods"].as_array()?;
    let mut out = Vec::new();
    for m in arr {
        let mc = m["mcVersion"].as_str()?.to_string();
        let file = m["file"].as_str()?.to_string();
        out.push(ManifestEntry { mc_version: mc, file });
    }
    if out.is_empty() { None } else { Some(out) }
}

/// "1.21.11" → (1, 21, 11); "1.21" → (1, 21, 0); beklenmedik biçimde None.
/// sıcak kanal (yikim_sicak) da sürüm karşılaştırmalarında bunu kullanır.
pub(crate) fn parse_version(v: &str) -> Option<(u32, u32, u32)> {
    let p: Vec<u32> = v
        .split('.')
        .map(|s| s.trim().parse::<u32>().ok())
        .collect::<Option<_>>()?;
    match p.len() {
        3 => Some((p[0], p[1], p[2])),
        2 => Some((p[0], p[1], 0)),
        _ => None,
    }
}

/// Hedef sürüm için en uygun jar dosyası.
fn pick_jar_for(mc_version: &str, dir: &Path) -> Option<PathBuf> {
    let entries = load_manifest(dir)?;
    // 1) birebir
    if let Some(e) = entries.iter().find(|e| e.mc_version == mc_version) {
        let p = dir.join(&e.file);
        if p.is_file() { return Some(p); }
    }
    // 2) aynı major.minor içinde en yakın patch
    let (tmaj, tmin, tpat) = parse_version(mc_version)?;
    let mut best: Option<((u32, u32, u32), &ManifestEntry)> = None;
    for e in &entries {
        let (mj, mn, pt) = match parse_version(&e.mc_version) {
            Some(v) => v,
            None => continue,
        };
        if (mj, mn) != (tmaj, tmin) { continue; }
        let dist = pt.abs_diff(tpat);
        let better = match best {
            None => true,
            Some(((bmj, bmn, bpt), _)) => {
                dist < bpt.abs_diff(tpat)
                    || (dist == bpt.abs_diff(tpat) && pt < bpt) // eşitlikte küçük sürüm
                    || (mj, mn) != (bmj, bmn)
            }
        };
        if better { best = Some(((mj, mn, pt), e)); }
    }
    best.map(|(_, e)| dir.join(&e.file)).filter(|p| p.is_file())
}

/// Kurulumda YIKIM jar'larının adları (yükseltme tespiti için).
/// Çekirdek (`yikimlient-`) ve oyun içi arayüz (`yikimplus-`) birlikte sayılır:
/// Fabric aynı mod id'sini iki jar'da görünce oyunu açmadığı için ikisi de
/// yükseltmede temizlenmeli (eski sürümler "duplicate mod id" hatası veriyordu).
fn installed_yikim_jars(mods_dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = mods_dir.read_dir() {
        for e in rd.filter_map(|e| e.ok()) {
            let n = e.file_name().to_string_lossy().to_lowercase();
            let yikim = n.starts_with("yikimlient-") || n.starts_with("yikimplus-");
            if yikim && n.ends_with(".jar") {
                out.push(e.path());
            }
        }
    }
    out
}

/// Kurulumda eski arayüz jar'larının adları (OneConfig/PolyCompose).
/// YIKIM Config (`oneconfig` mod id) ve YIKIM Compose (`polycompose` mod id)
/// bu iki jar'ın yerini alır; Fabric aynı mod id'sini iki jar'da görünce
/// oyunu açmadığı için eskiler yükseltmede temizlenir.
/// Not: `yikimconfig-`/`yikimcompose-` adları `oneconfig-`/`polycompose-`
/// ile BAŞLAMAZ — yenileriyle çakışmaz.
fn installed_uygulama_jars(mods_dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = mods_dir.read_dir() {
        for e in rd.filter_map(|e| e.ok()) {
            let n = e.file_name().to_string_lossy().to_lowercase();
            let eski = n.starts_with("oneconfig-") || n.starts_with("polycompose-");
            if eski && n.ends_with(".jar") {
                out.push(e.path());
            }
        }
    }
    out
}

/// Kurulumda YIKIM Config / YIKIM Compose jar'larının adları.
/// Sabit adlı (`yikimconfig-1.21.11-fabric.jar`) jar'lar sürüm adı taşımadığı
/// için içerik karşılaştırmalı kopyalama ayrıca gerekir; burada ise sürüm
/// yükseltmesinde adı değişen (ör. farklı MC sürümüne geçen) eski arayüz
/// kopyaları temizlik listesine girer.
fn installed_arayuz_jars(mods_dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = mods_dir.read_dir() {
        for e in rd.filter_map(|e| e.ok()) {
            let n = e.file_name().to_string_lossy().to_lowercase();
            let arayuz = n.starts_with("yikimconfig-") || n.starts_with("yikimcompose-");
            if arayuz && n.ends_with(".jar") {
                out.push(e.path());
            }
        }
    }
    out
}

/// fabric.mod.json `depends.minecraft` kısıtını hedef sürüme göre değerlendirir.
/// Desteklenen biçimler: "*" / boş, "1.21.11", "~26.1", ">=1.21 <1.21.2",
/// "<=...", ">...", "=...", virgül/boşlukla ayrılmış birden çok koşul.
fn mc_kisiti_uygun(kisit: &str, hedef: (u32, u32, u32)) -> bool {
    for parca in kisit.split(|c: char| c == ',' || c.is_whitespace()) {
        let parca = parca.trim();
        if parca.is_empty() || parca == "*" {
            continue;
        }
        let kontrol = if let Some(r) = parca.strip_prefix(">=") {
            parse_version(r).map(|v| hedef >= v)
        } else if let Some(r) = parca.strip_prefix("<=") {
            parse_version(r).map(|v| hedef <= v)
        } else if let Some(r) = parca.strip_prefix('>') {
            parse_version(r).map(|v| hedef > v)
        } else if let Some(r) = parca.strip_prefix('<') {
            parse_version(r).map(|v| hedef < v)
        } else if let Some(r) = parca.strip_prefix('~') {
            parse_version(r).map(|v| {
                // ~26.1 → >=26.1.0 <26.2.0
                hedef >= v && (hedef.0, hedef.1) == (v.0, v.1)
            })
        } else if let Some(r) = parca.strip_prefix('=') {
            parse_version(r).map(|v| hedef == v)
        } else {
            parse_version(parca).map(|v| hedef == v)
        };
        if let Some(true) = kontrol {
            continue;
        }
        if kontrol.is_none() {
            // Tanınmayan koşul: kısıtı yok say (eksik bilgiyle jar'ı engelleme).
            continue;
        }
        return false;
    }
    true
}

/// Jar'ın fabric.mod.json içindeki minecraft kısıtı hedef sürümü kapsıyor mu?
/// Jar okunamazsa true döner (eski davranış korunur).
fn jar_mc_kapsiyor(jar: &Path, hedef: (u32, u32, u32)) -> bool {
    let Ok(dosya) = fs::File::open(jar) else { return true };
    let Ok(mut arsiv) = zip::ZipArchive::new(dosya) else { return true };
    let Ok(mut giris) = arsiv.by_name("fabric.mod.json") else { return true };
    let mut metin = String::new();
    if std::io::Read::read_to_string(&mut giris, &mut metin).is_err() {
        return true;
    }
    let Ok(js) = serde_json::from_str::<serde_json::Value>(&metin) else { return true };
    let kisit = js["depends"]["minecraft"].as_str().unwrap_or("*");
    mc_kisiti_uygun(kisit, hedef)
}

/// "yikimlient-1.39.59+1.21.11.jar" / "yikimlient-1.3.6-26.1+26.1.jar"
/// adından Minecraft sürümünü çıkarır ("1.21.11" / "26.1").
fn dosya_mc_surumu(adi: &str, onek: &str) -> Option<String> {
    let kalan = adi.strip_prefix(onek)?.strip_suffix(".jar")?;
    let (_, mc) = kalan.split_once('+')?;
    Some(mc.to_string())
}

/// Jar adından mod sürümünü çıkarır ("yikimlient-1.39.59+1.21.11.jar" → (1,39,59)).
fn dosya_mod_surumu(adi: &str, onek: &str) -> Option<(u32, u32, u32)> {
    let kalan = adi.strip_prefix(onek)?.strip_suffix(".jar")?;
    let (govde, _) = kalan.split_once('+')?;
    parse_version(govde.split('-').next()?)
}

/// Çevrimiçi havuz + gömülü dizinlerdeki YIKIM çekirdek jar'ından hedefe
/// uyanı seçer: birebir mc eşleşmesi (en yeni mod sürümü), yoksa aynı
/// major.minor içinde en yakın patch. Havuz önceliklidir.
fn pick_core_jar_dirs(mc_version: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    struct Aday {
        mc: (u32, u32, u32),
        ver: (u32, u32, u32),
        yol: PathBuf,
    }
    let mut adaylar: Vec<Aday> = Vec::new();
    for dir in dirs {
        let Ok(rd) = dir.read_dir() else { continue };
        for e in rd.filter_map(|e| e.ok()) {
            let ad = e.file_name().to_string_lossy().to_string();
            if !ad.starts_with("yikimlient-") || !ad.ends_with(".jar") {
                continue;
            }
            let Some(mc_s) = dosya_mc_surumu(&ad, "yikimlient-") else { continue };
            let Some(mc) = parse_version(&mc_s) else { continue };
            let Some(ver) = dosya_mod_surumu(&ad, "yikimlient-") else { continue };
            adaylar.push(Aday { mc, ver, yol: e.path() });
        }
    }
    let hedef = parse_version(mc_version)?;
    let (tmaj, tmin, tpat) = hedef;
    // 1) birebir (sayısal eşitlik: "1.21" == "1.21.0"): en yeni mod sürümü
    let mut best: Option<&Aday> = None;
    for a in &adaylar {
        if a.mc != hedef {
            continue;
        }
        if best.map(|b| a.ver > b.ver).unwrap_or(true) {
            best = Some(a);
        }
    }
    if let Some(a) = best {
        return Some(a.yol.clone());
    }
    // 2) aynı major.minor içinde en yakın patch (eşitlikte küçük patch, sonra yeni mod)
    let mut yakin: Option<&Aday> = None;
    for a in &adaylar {
        if (a.mc.0, a.mc.1) != (tmaj, tmin) {
            continue;
        }
        let better = match yakin {
            None => true,
            Some(b) => {
                let da = a.mc.2.abs_diff(tpat);
                let db = b.mc.2.abs_diff(tpat);
                da < db
                    || (da == db
                        && (a.mc.2 < b.mc.2 || (a.mc.2 == b.mc.2 && a.ver > b.ver)))
            }
        };
        if better {
            yakin = Some(a);
        }
    }
    yakin.map(|a| a.yol.clone())
}

/// Hedef Minecraft sürümüne uyan YIKIM Plus jar'ı birden çok dizinde aranır
/// (çevrimiçi havuz önce, gömülü yedek sonra). Birden fazla varsa en yeni
/// mod sürümü kazanır. Bulunamazsa None — bu durumda el ile kurulmuş Plus
/// jar'a dokunulmaz (kullanıcı kopyalamayı sürdürebilsin).
fn pick_plus_jar_dirs(mc_version: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    // Plus jar'ları: yikimplus-<modSurum>+<mcSurum>.jar. Kaynak projesi olmayan ara
    // sürümler (ör. 1.21 → 1.21.1, 26.1.1 → 26.1) aynı major.minor içindeki en
    // yakın patch'in jar'ını kullanır; jar'ın fabric.mod.json aralığı da bunu kapsar.
    let mut adaylar: Vec<((u32, u32, u32), (u32, u32, u32), PathBuf)> = Vec::new();
    for dir in dirs {
        let Ok(rd) = dir.read_dir() else { continue };
        for e in rd.filter_map(|e| e.ok()) {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if !n.starts_with("yikimplus-") || !n.ends_with(".jar") {
                continue;
            }
            let ham = n
                .trim_start_matches("yikimplus-")
                .trim_end_matches(".jar");
            let Some((ver_str, mc_str)) = ham.split_once('+') else { continue };
            let Some(ver) = parse_version(ver_str) else { continue };
            let Some(mc) = parse_version(mc_str) else { continue };
            adaylar.push((mc, ver, e.path()));
        }
    }
    let hedef = parse_version(mc_version)?;
    let (tmaj, tmin, tpat) = hedef;
    // Jar'ın kendi minecraft kısıtı hedefi kapsamalı (ör. 1.21.2 → 1.21.4 jar'ı,
    // 1.21.9 → 1.21.10 jar'ı, 26.1.1 → ~26.1). Kısıt genişletilmemişse elenir.
    let adaylar: Vec<_> = adaylar
        .into_iter()
        .filter(|(_, _, p)| jar_mc_kapsiyor(p, hedef))
        .collect();
    // 1) birebir sürüm: en yeni mod sürümü kazanır
    let mut best: Option<((u32, u32, u32), PathBuf)> = None;
    for (mc, ver, p) in &adaylar {
        if *mc != (tmaj, tmin, tpat) {
            continue;
        }
        if best.as_ref().map(|(b, _)| ver > b).unwrap_or(true) {
            best = Some((*ver, p.clone()));
        }
    }
    if let Some((_, p)) = best {
        return Some(p);
    }
    // 2) aynı major.minor içinde en yakın patch (eşitlikte küçük patch)
    let mut yakin: Option<((u32, u32, u32), (u32, u32, u32), PathBuf)> = None;
    for (mc, ver, p) in adaylar {
        if (mc.0, mc.1) != (tmaj, tmin) {
            continue;
        }
        let d = mc.2.abs_diff(tpat);
        let better = match &yakin {
            None => true,
            Some((bmc, bver, _)) => {
                let bd = bmc.2.abs_diff(tpat);
                d < bd || (d == bd && (mc.2 < bmc.2 || (mc.2 == bmc.2 && ver > *bver)))
            }
        };
        if better {
            yakin = Some((mc, ver, p));
        }
    }
    yakin.map(|(_, _, p)| p)
}

/// Tek dizinli sarmalayıcı (birim testleri / eski çağrılar için).
fn pick_plus_jar(mc_version: &str, embedded_dir: &Path) -> Option<PathBuf> {
    pick_plus_jar_dirs(mc_version, &[embedded_dir.to_path_buf()])
}

/// YIKIM Config/Compose jar'ından hedef MC sürümüne uyanı seçer.
/// Ad kalıpları: `yikimconfig-1.21.11-fabric.jar` / `yikimconfig-1.21.11+1.21.11.jar`.
/// Jar'ın fabric.mod.json minecraft kısıtı hedefi kapsamalıdır; aynı
/// major.minor dışındaki sürümler asla seçilmez. Birden fazla eşleşirse
/// adı en büyük olan kazanır — deterministik seçim.
fn pick_prefixed_jar_dirs(mc_version: &str, dirs: &[PathBuf], prefix: &str) -> Option<PathBuf> {
    let hedef = parse_version(mc_version)?;
    // Dosya adına göre tekilleştir: AYNI ad hem çevrimiçi havuzda hem gömülü
    // yedekte bulunur. Dizin sırası havuz → gömülü olduğundan İLK görülen
    // (havuz) korunur. Eski hata: hepsi toplanıp sabit sıralamayla `pop()`
    // edildiğinde aynı adlı gömülü (ESKİ) jar seçiliyor, config/compose hiç
    // güncellenmiyordu.
    let mut uyan: BTreeMap<String, PathBuf> = BTreeMap::new();
    for dir in dirs {
        let Ok(rd) = dir.read_dir() else { continue };
        for e in rd.filter_map(|e| e.ok()) {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if !n.starts_with(prefix) || !n.ends_with(".jar") {
                continue;
            }
            if uyan.contains_key(&n) {
                continue; // daha önceki dizin (havuz) kazanır
            }
            let Some(mc_s) = dosya_mc_surumu(&n, prefix).or_else(|| {
                // "yikimconfig-1.21.11-fabric.jar": önek sonrası tire ile ayrılır
                let kalan = n.strip_prefix(prefix)?.strip_suffix(".jar")?;
                kalan.split('-').next().map(|s| s.to_string())
            }) else {
                continue;
            };
            let Some(mc) = parse_version(&mc_s) else { continue };
            if (mc.0, mc.1) != (hedef.0, hedef.1) {
                continue;
            }
            if !jar_mc_kapsiyor(&e.path(), hedef) {
                continue;
            }
            uyan.entry(n).or_insert_with(|| e.path());
        }
    }
    uyan.into_values().last()
}

fn pick_prefixed_jar(mc_version: &str, embedded_dir: &Path, prefix: &str) -> Option<PathBuf> {
    pick_prefixed_jar_dirs(mc_version, &[embedded_dir.to_path_buf()], prefix)
}

/// YIKIM çekirdeğini kurulumun mods klasörüne EKLE veya GÜNCELLE.
/// Hedef sürümün jar'ı zaten varsa dokunmaz; farklı bir YIKIM jar'ı varsa
/// (sürüm yükseltme) eskisini kaldırıp yenisini koyar. Fabric aynı mod id'sini
/// iki jar'da görmeyi reddettiği için eski kopya asla bırakılmaz; oyun kapalıyken
/// çağrıldığı için dosya kilidi pratikte sorun olmaz.
/// Dönüş: gerçekten kopyalandı mı. Hata durumunda Err döner; çağıran yalnız
/// loglar — oyun akışı asla bloklanmaz.
pub fn ensure_installed(app: &tauri::AppHandle, inst: &Instance) -> Result<bool, String> {
    // Kaynak sırası: çevrimiçi havuz (app_dir/sicak) → gömülü yedek dizini.
    let mut dirs: Vec<PathBuf> = vec![crate::yikim_sicak::havuz_dir()];
    if let Some(g) = embedded_mods_dir(app) {
        dirs.push(g);
    }
    install_from_dirs(&dirs, inst)
}

/// Çekirdek kurulum: kaynak jar dizini + kurulum → mods klasörüne kopya.
/// AppHandle'sız; birim testleri de burayı kullanır.
pub fn install_from(embedded_dir: &Path, inst: &Instance) -> Result<bool, String> {
    install_from_dirs(&[embedded_dir.to_path_buf()], inst)
}

/// İki dosyanın içeriği birebir aynı mı? (boyut + bayt karşılaştırması)
/// Okuma hatasında `false` döner: şüphede kalınca kopyalamak güncel sürümü
/// garanti eder.
fn ayni_icerik(src: &Path, dst: &Path) -> bool {
    use std::io::Read;
    let (Ok(a), Ok(b)) = (fs::metadata(src), fs::metadata(dst)) else {
        return false;
    };
    if !a.is_file() || !b.is_file() || a.len() != b.len() {
        return false;
    }
    let (Ok(mut fa), Ok(mut fb)) = (fs::File::open(src), fs::File::open(dst)) else {
        return false;
    };
    let mut ba = [0u8; 64 * 1024];
    let mut bb = [0u8; 64 * 1024];
    loop {
        let na = match fa.read(&mut ba) {
            Ok(n) => n,
            Err(_) => return false,
        };
        let nb = match fb.read(&mut bb) {
            Ok(n) => n,
            Err(_) => return false,
        };
        if na != nb || ba[..na] != bb[..nb] {
            return false;
        }
        if na == 0 {
            return true;
        }
    }
}

/// Jar'ı hedefe atomik kopyalar: `hedef.jar.yari` dosyasına yazıp rename eder.
/// Aynı adlı hedefin içeriği zaten aynıysa hiç dokunmaz ve `false` döner.
/// Aynı adla yeniden yayınlanan jar'lar (ör. `yikimconfig-1.21.11-fabric.jar`)
/// eskiden `!dst.is_file()` yüzünden hiç güncellenmiyordu.
fn atomik_kopyala(src: &Path, dst: &Path) -> Result<bool, String> {
    if ayni_icerik(src, dst) {
        return Ok(false);
    }
    let ad = dst
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "mod.jar".into());
    let yari = dst.with_file_name(format!("{ad}.yari"));
    let _ = fs::remove_file(&yari);
    let beklenen = fs::metadata(src).map(|m| m.len()).unwrap_or(0);
    let yazilan = match fs::copy(src, &yari) {
        Ok(n) => n,
        Err(e) => {
            let _ = fs::remove_file(&yari);
            return Err(format!("{ad} kopyalanamadı: {e}"));
        }
    };
    if yazilan != beklenen {
        let _ = fs::remove_file(&yari);
        return Err(format!("{ad} eksik kopyalandı ({yazilan}/{beklenen} bayt)"));
    }
    if let Err(e) = fs::rename(&yari, dst) {
        let _ = fs::remove_file(&yari);
        return Err(format!("{ad} yerine konamadı: {e}"));
    }
    Ok(true)
}

/// Kurulumda hedef listesinde OLMAYAN eski YIKIM jar'ları.
/// Çekirdek + Plus + eski OneConfig/PolyCompose + YIKIM Config/Compose.
fn eski_jars(mods_dir: &Path, hedefler: &[&Path]) -> Vec<PathBuf> {
    installed_yikim_jars(mods_dir)
        .into_iter()
        .chain(installed_uygulama_jars(mods_dir))
        .chain(installed_arayuz_jars(mods_dir))
        .filter(|p| !hedefler.iter().any(|h| *h == p.as_path()))
        .collect()
}

/// Emekliye ayrılan modları (ör. litefps) mods/ klasöründen çıkarıp
/// `retired_mods/` altına taşır. Tekrar çağrılması zararsızdır: ilk taşımadan
/// sonra mods/ içinde eşleşen dosya kalmaz (tek seferlik temizlik).
pub fn emekli_modlari_ayir(inst: &Instance) -> u32 {
    if inst.mod_loader != "fabric" {
        return 0;
    }
    emekli_modlari_ayir_dirs(&inst.mods_dir(), &inst.dir().join("retired_mods"))
}

/// `emekli_modlari_ayir`'ın dosya sistemi çekirdeği (test edilebilir).
fn emekli_modlari_ayir_dirs(mods_dir: &Path, retired_dir: &Path) -> u32 {
    let prefixes: Vec<String> = crate::modpacks::retired_mod_prefixes()
        .into_iter()
        .map(crate::modpacks::mod_key_norm)
        .collect();
    let mut retired = 0u32;
    let Ok(rd) = fs::read_dir(&mods_dir) else { return 0 };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.ends_with(".jar") && !name.ends_with(".jar.disabled") {
            continue;
        }
        let base = name.trim_end_matches(".disabled").trim_end_matches(".jar");
        let key = crate::modpacks::mod_key_norm(base);
        if !prefixes.iter().any(|p| key.starts_with(p)) {
            continue;
        }
        if fs::create_dir_all(&retired_dir).is_err() {
            continue;
        }
        let hedef = retired_dir.join(&name);
        if hedef.exists() {
            let _ = fs::remove_file(&hedef);
        }
        match fs::rename(e.path(), &hedef) {
            Ok(_) => {
                retired += 1;
                core::yikim_log(format!("emekli mod ayrıldı ({name}) → retired_mods/"));
            }
            Err(err) => core::yikim_log(format!("emekli mod ayrılamadı ({name}): {err}")),
        }
    }
    if retired > 0 {
        core::yikim_log(format!(
            "emekli mod temizliği: {retired} dosya retired_mods/ klasörüne taşındı"
        ));
    }
    retired
}

fn install_from_dirs(dirs: &[PathBuf], inst: &Instance) -> Result<bool, String> {
    // ROZET: kurulumun kendi rozeti yoksa ana kopyadan doğrula.
    // (Eskiden rozet yalnızca çizim anındaki kurulumlara yazılıyordu →
    // sonradan açılan mod paketinde "kendi rozetim görünmüyor" sorunu.)
    if crate::rozet::kuruluma_dogrula(&inst.dir()) {
        crate::core::yikim_log(format!("rozet: '{}' kurulumuna kopyalandı", inst.name));
    }
    if inst.mod_loader != "fabric" {
        return Ok(false); // mod yalnızca Fabric
    }
    if !(inst.mc_version.starts_with("1.21") || inst.mc_version.starts_with("26.")) {
        return Ok(false); // jar'lar 1.21 ve 26.x ailelerine göredir
    }
    let mods_dir = inst.mods_dir();
    // Cakisan/emekli modlari (or. litefps) oyundan cikar - tek seferlik temizlik.
    let _ = emekli_modlari_ayir(inst);
    fs::create_dir_all(&mods_dir).map_err(|e| format!("mods klasörü açılamadı: {e}"))?;
    // Çekirdek jar: havuz (indirilen güncel sürüm) öncelikli, gömülü yedek sonra.
    let jar = pick_core_jar_dirs(&inst.mc_version, dirs)
        .ok_or_else(|| format!("{} için YIKIM modu jar'ı henüz indirilmedi", inst.mc_version))?;
    let file_name = jar
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .ok_or("jar dosya adı okunamadı")?;
    let target = mods_dir.join(&file_name);
    // YIKIM Plus: oyun içi arayüz ayrı jar; hedef sürümünki de kurulur.
    let plus_jar = pick_plus_jar_dirs(&inst.mc_version, dirs);
    let plus_target = plus_jar.as_ref().and_then(|p| {
        p.file_name()
            .map(|s| mods_dir.join(s.to_string_lossy().to_string()))
    });
    // YIKIM Config + YIKIM Compose: OneConfig/PolyCompose'in yerini alan
    // Türkçe markalı jar'lar (mod id'leri aynı: oneconfig/polycompose).
    let config_jar = pick_prefixed_jar_dirs(&inst.mc_version, dirs, "yikimconfig-");
    let compose_jar = pick_prefixed_jar_dirs(&inst.mc_version, dirs, "yikimcompose-");
    let config_target = config_jar.as_ref().and_then(|p| {
        p.file_name()
            .map(|s| mods_dir.join(s.to_string_lossy().to_string()))
    });
    let compose_target = compose_jar.as_ref().and_then(|p| {
        p.file_name()
            .map(|s| mods_dir.join(s.to_string_lossy().to_string()))
    });
    // sürüm yükseltme: hedefte OLMAYAN eski çekirdek + Plus + arayüz
    // (OneConfig/PolyCompose) jar'larını kaldır (kopyalamadan ÖNCE — iki
    // kopya aynı anda durursa Fabric "duplicate mod id" ile oyunu açmaz).
    // Hedef sürüm zaten kurulu olsa bile eski kalıntı temizlenir: "aynı mod
    // iki jar'da" hatası bir daha çıkmasın.
    let mut hedefler: Vec<&Path> = vec![target.as_path()];
    if let Some(t) = plus_target.as_deref() {
        hedefler.push(t);
    }
    if let Some(t) = config_target.as_deref() {
        hedefler.push(t);
    }
    if let Some(t) = compose_target.as_deref() {
        hedefler.push(t);
    }
    let existing = eski_jars(&mods_dir, &hedefler);
    for old in &existing {
        if let Err(e) = fs::remove_file(old) {
            // silinemeyen eski jar varsa güncellemeyi DENEME: eski sürümle devam
            core::yikim_log(format!(
                "eski YIKIM modu kaldırılamadı ({}) — güncelleme ertelendi: {e}",
                old.display()
            ));
            return Ok(false);
        }
    }
    let mut kopyalandi = false;
    // İçerik karşılaştırmalı atomik kopya: aynı adlı jar yeniden yayınlandıysa
    // (ya da yarım kalmış eski kopya varsa) hedef tazelenir.
    if atomik_kopyala(&jar, &target)
        .map_err(|e| format!("YIKIM modu: {e}"))?
    {
        kopyalandi = true;
    }
    if let (Some(src), Some(dst)) = (plus_jar.as_ref(), plus_target.as_ref()) {
        if atomik_kopyala(src, dst).map_err(|e| format!("YIKIM Plus: {e}"))? {
            core::yikim_log(format!(
                "YIKIM Plus kuruldu: {}",
                dst.file_name().unwrap_or_default().to_string_lossy()
            ));
            kopyalandi = true;
        }
    }
    // YIKIM Config (ayarlar) ve YIKIM Compose (arayüz kitaplığı):
    // OneConfig/PolyCompose'in yerini alan markalı jar'lar.
    if let (Some(src), Some(dst)) = (config_jar.as_ref(), config_target.as_ref()) {
        if atomik_kopyala(src, dst).map_err(|e| format!("YIKIM Config: {e}"))? {
            core::yikim_log(format!(
                "YIKIM Config kuruldu: {}",
                dst.file_name().unwrap_or_default().to_string_lossy()
            ));
            kopyalandi = true;
        }
    }
    if let (Some(src), Some(dst)) = (compose_jar.as_ref(), compose_target.as_ref()) {
        if atomik_kopyala(src, dst).map_err(|e| format!("YIKIM Compose: {e}"))? {
            core::yikim_log(format!(
                "YIKIM Compose kuruldu: {}",
                dst.file_name().unwrap_or_default().to_string_lossy()
            ));
            kopyalandi = true;
        }
    }
    if existing.is_empty() && !kopyalandi {
        core::yikim_log(format!("YIKIM modları güncel: {file_name}"));
    } else {
        core::yikim_log(format!(
            "YIKIM modları güncellendi: {file_name} ({} eski jar kaldırıldı)",
            existing.len()
        ));
    }
    Ok(kopyalandi)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join("mods")
    }

    /// BOM'lu manifest bile okunmalı — paketleyici BOM bırakırsa kurulum çökmemeli.
    #[test]
    fn bomlu_manifest_okunur() {
        let tmp = std::env::temp_dir().join(format!("yikim-bom-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let ham = "\u{FEFF}{\"mods\":[{\"mcVersion\":\"1.21.11\",\"file\":\"test.jar\"}]}";
        std::fs::write(tmp.join("manifest.json"), ham).unwrap();
        let girdi = load_manifest(&tmp).expect("BOM'lu manifest okunamadi");
        assert_eq!(girdi.len(), 1);
        assert_eq!(girdi[0].file, "test.jar");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    fn jar_dosyasi(dir: &Path, ad: &str, boyut: usize) {
        std::fs::write(dir.join(ad), vec![b'x'; boyut]).unwrap();
    }

    #[test]
    fn birebir_surum_eslesir() {
        let d = std::env::temp_dir().join(format!("yikim-core-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        jar_dosyasi(&d, "yikimlient-1.39.59+1.21.11.jar", 10);
        let j = pick_core_jar_dirs("1.21.11", &[d.clone()]).expect("1.21.11 jar yok");
        assert!(j.file_name().unwrap().to_string_lossy().contains("1.21.11"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn bilinmeyen_surum_en_yakina_duser() {
        let d = std::env::temp_dir().join(format!("yikim-core2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        jar_dosyasi(&d, "yikimlient-1.39.59+1.21.11.jar", 10);
        // gelecekteki sürüm → aynı minor içinde en yakın küçük patch
        let j = pick_core_jar_dirs("1.21.12", &[d.clone()]).expect("yedek jar yok");
        assert!(j.file_name().unwrap().to_string_lossy().contains("1.21.11"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn patchsiz_surum_ilk_patche_duser() {
        let d = std::env::temp_dir().join(format!("yikim-core3-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        jar_dosyasi(&d, "yikimlient-1.3.2+1.21.jar", 10);
        jar_dosyasi(&d, "yikimlient-1.39.59+1.21.11.jar", 10);
        // "1.21" (patch'siz) için birebir 1.21 jar'ı seçilmeli.
        let sonuc = pick_core_jar_dirs("1.21", &[d.clone()]).expect("1.21 jar yok");
        let ad = sonuc.file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(ad, "yikimlient-1.3.2+1.21.jar", "beklenmeyen jar: {ad}");
        // Gömülü olmayan ileri sürüm aynı minor içinde en yakın küçük patch'e düşer.
        let ileri = pick_core_jar_dirs("1.21.12", &[d.clone()]).expect("yedek jar yok");
        assert!(ileri.file_name().unwrap().to_string_lossy().contains("1.21.11"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn plus_yakin_surume_duser() {
        let tmp = std::env::temp_dir().join(format!("yikim-plus-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("yikimplus-1.38.1+1.21.4.jar"), b"x").unwrap();
        std::fs::write(tmp.join("yikimplus-1.38.1+1.21.8.jar"), b"x").unwrap();
        std::fs::write(tmp.join("yikimplus-1.38.1+26.1.jar"), b"x").unwrap();
        std::fs::write(tmp.join("yikimplus-1.38.1+26.2.jar"), b"x").unwrap();
        let ad = |mc: &str| {
            pick_plus_jar(mc, &tmp)
                .unwrap()
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_string()
        };
        // birebir
        assert_eq!(ad("1.21.4"), "yikimplus-1.38.1+1.21.4.jar");
        // ara sürümler aynı major.minor içinde en yakın patch: 1.21.2/3 → 1.21.4
        assert_eq!(ad("1.21.2"), "yikimplus-1.38.1+1.21.4.jar");
        assert_eq!(ad("1.21.3"), "yikimplus-1.38.1+1.21.4.jar");
        assert_eq!(ad("1.21.1"), "yikimplus-1.38.1+1.21.4.jar");
        // 26.1.1/26.1.2 → ~26.1 jar'ı (26.2'ye değil)
        assert_eq!(ad("26.1.1"), "yikimplus-1.38.1+26.1.jar");
        assert_eq!(ad("26.1.2"), "yikimplus-1.38.1+26.1.jar");
        // farklı minor eşleşmez
        assert!(pick_plus_jar("1.20.4", &tmp).is_none());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn baska_minor_eslesmez() {
        let d = std::env::temp_dir().join(format!("yikim-core4-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        jar_dosyasi(&d, "yikimlient-1.39.59+1.21.11.jar", 10);
        assert!(pick_core_jar_dirs("1.20.4", &[d.clone()]).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Plus jar'ı sürüme göre seçilir: 1.21.11 → yikimplus-...+1.21.11.
    #[test]
    fn plus_jar_surume_gore_seciliyor() {
        let d = std::env::temp_dir().join(format!("yikim-plus-sec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        jar_dosyasi(&d, "yikimplus-1.38.74+1.21.11.jar", 10);
        let j = pick_plus_jar("1.21.11", &d).expect("1.21.11 için Plus jar yok");
        let ad = j.file_name().unwrap().to_string_lossy().to_string();
        assert!(ad.starts_with("yikimplus-"), "beklenmeyen jar: {ad}");
        assert!(ad.ends_with("+1.21.11.jar"), "beklenmeyen jar: {ad}");
        // farklı minor sürümde Plus jar'ı seçilmez (None)
        assert!(pick_plus_jar("1.20.4", &d).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// YIKIM Config/Compose jar'ları sürüme göre seçilir; eski adlarla
    /// (OneConfig-/polycompose-) eşleşmeyeceği gibi farklı prefix'i seçer.
    #[test]
    fn yikim_arayuz_jar_surume_gore_seciliyor() {
        let d = std::env::temp_dir().join(format!("yikim-arayuz-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        jar_dosyasi(&d, "yikimconfig-1.21.11-fabric.jar", 10);
        jar_dosyasi(&d, "yikimcompose-1.21.11-fabric.jar", 10);
        let cfg = pick_prefixed_jar("1.21.11", &d, "yikimconfig-").expect("1.21.11 için YIKIM Config jar yok");
        let ad = cfg.file_name().unwrap().to_string_lossy().to_string();
        assert!(ad.starts_with("yikimconfig-"), "beklenmeyen jar: {ad}");
        assert!(ad.contains("-1.21.11-"), "beklenmeyen jar: {ad}");
        let cmp = pick_prefixed_jar("1.21.11", &d, "yikimcompose-").expect("1.21.11 için YIKIM Compose jar yok");
        let ad2 = cmp.file_name().unwrap().to_string_lossy().to_string();
        assert!(ad2.starts_with("yikimcompose-"), "beklenmeyen jar: {ad2}");
        // farklı minor sürümde YIKIM Config/Compose seçilmez (None)
        assert!(pick_prefixed_jar("1.20.4", &d, "yikimconfig-").is_none());
        assert!(pick_prefixed_jar("1.20.4", &d, "yikimcompose-").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Ayni adli arayuz jari hem cevrimici havuzda hem gomulu yedekte varsa
    /// HAVUZDAKI (dizin sirasinda ilk) secilir; gomulu eski kopya asla kazanmaz.
    #[test]
    fn ayni_adli_arayuz_jari_havuzdan_seciliyor() {
        let kok = std::env::temp_dir().join(format!("yikim-havuz-sec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&kok);
        let havuz = kok.join("sicak");
        let gomulu = kok.join("gomulu");
        std::fs::create_dir_all(&havuz).unwrap();
        std::fs::create_dir_all(&gomulu).unwrap();
        std::fs::write(havuz.join("yikimconfig-1.21.11-fabric.jar"), b"yeni-havuz").unwrap();
        std::fs::write(gomulu.join("yikimconfig-1.21.11-fabric.jar"), b"eski-gomulu").unwrap();
        std::fs::write(havuz.join("yikimcompose-1.21.11-fabric.jar"), b"yeni-compose").unwrap();
        std::fs::write(gomulu.join("yikimcompose-1.21.11-fabric.jar"), b"eski-compose").unwrap();

        let sec = pick_prefixed_jar_dirs("1.21.11", &[havuz.clone(), gomulu.clone()], "yikimconfig-")
            .expect("config jar yok");
        assert_eq!(sec, havuz.join("yikimconfig-1.21.11-fabric.jar"));
        let sec2 = pick_prefixed_jar_dirs("1.21.11", &[havuz.clone(), gomulu.clone()], "yikimcompose-")
            .expect("compose jar yok");
        assert_eq!(sec2, havuz.join("yikimcompose-1.21.11-fabric.jar"));
        assert_eq!(std::fs::read(&sec).unwrap(), b"yeni-havuz");
        let _ = std::fs::remove_dir_all(&kok);
    }

/// Eski arayüz jar'ları (OneConfig-/polycompose-) temizlik listesine girer,
/// yenileri (yikimconfig-/yikimcompose-) asla.
#[test]
fn eski_uygulama_jar_tespiti() {
    let tmp = std::env::temp_dir().join(format!("yikim-ui-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let eski = tmp.join("OneConfig-1.21.11-fabric-1.10.4.jar");
    std::fs::write(&eski, b"x").unwrap();
    let eski2 = tmp.join("polycompose-1.21.11-fabric-3.1.2.jar");
    std::fs::write(&eski2, b"x").unwrap();
    let yeni = tmp.join("yikimconfig-1.21.11-fabric.jar");
    std::fs::write(&yeni, b"x").unwrap();
    let yeni2 = tmp.join("yikimcompose-1.21.11-fabric.jar");
    std::fs::write(&yeni2, b"x").unwrap();
    let bul = installed_uygulama_jars(&tmp);
    assert_eq!(bul.len(), 2, "yalnızca eski arayüz jar'ları bulunmalı: {bul:?}");
    assert!(bul.iter().all(|p| {
        let n = p.file_name().unwrap().to_string_lossy().to_lowercase();
        n.starts_with("oneconfig-") || n.starts_with("polycompose-")
    }));
    let _ = std::fs::remove_dir_all(&tmp);
}

/// Çekirdek kurulum: havuzdaki jar geçici kurulum klasörüne kopyalanmalı.
    #[test]
    fn kurulum_jari_kopyalar() {
        let d = std::env::temp_dir().join(format!("yikim-kaynak-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        jar_dosyasi(&d, "yikimlient-1.39.59+1.21.11.jar", 100_001);
        let tmp = std::env::temp_dir().join(format!("yikim-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("mods")).unwrap();
        let jar = pick_core_jar_dirs("1.21.11", &[d.clone()]).unwrap();
        let dst = tmp.join("mods").join(jar.file_name().unwrap());
        std::fs::copy(&jar, &dst).unwrap();
        assert!(dst.is_file());
        assert!(std::fs::metadata(&dst).unwrap().len() > 100_000);
        let _ = std::fs::remove_dir_all(&tmp);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn eski_arayuz_ve_mod_jarlari_hedef_disi_temizlenir() {
        let tmp = std::env::temp_dir().join(format!("yikim-eski-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let adlar = [
            "yikimlient-1.39.59+1.21.11.jar",
            "yikimlient-1.39.61+1.21.11.jar",
            "yikimplus-1.38.74+1.21.11.jar",
            "yikimplus-1.38.75+1.21.11.jar",
            "yikimconfig-1.21.10-fabric.jar",
            "yikimconfig-1.21.11-fabric.jar",
            "yikimcompose-1.21.10-fabric.jar",
            "yikimcompose-1.21.11-fabric.jar",
            "OneConfig-1.21.11-fabric-1.10.4.jar",
            "polycompose-1.21.11-fabric-3.1.2.jar",
            "baska-mod.jar",
        ];
        for a in adlar {
            std::fs::write(tmp.join(a), b"x").unwrap();
        }
        let core = tmp.join("yikimlient-1.39.61+1.21.11.jar");
        let plus = tmp.join("yikimplus-1.38.75+1.21.11.jar");
        let cfg = tmp.join("yikimconfig-1.21.11-fabric.jar");
        let cmp = tmp.join("yikimcompose-1.21.11-fabric.jar");
        let eski = eski_jars(&tmp, &[&core, &plus, &cfg, &cmp]);
        let adlar: Vec<String> = eski
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(adlar.len(), 6, "eski jar sayısı: {adlar:?}");
        for beklenen in [
            "yikimlient-1.39.59+1.21.11.jar",
            "yikimplus-1.38.74+1.21.11.jar",
            "yikimconfig-1.21.10-fabric.jar",
            "yikimcompose-1.21.10-fabric.jar",
            "OneConfig-1.21.11-fabric-1.10.4.jar",
            "polycompose-1.21.11-fabric-3.1.2.jar",
        ] {
            assert!(adlar.iter().any(|a| a == beklenen), "{beklenen} eksik: {adlar:?}");
        }
        // Hedefler ve alakasız mod dokunulmaz.
        for korunan in [&core, &plus, &cfg, &cmp, &tmp.join("baska-mod.jar")] {
            assert!(!eski.iter().any(|p| p == korunan), "yanlışlıkla silinecek: {}", korunan.display());
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ayni_adli_jar_icerik_degisince_atomik_guncellenir() {
        let tmp = std::env::temp_dir().join(format!("yikim-atomik-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let src = tmp.join("kaynak").join("yikimconfig-1.21.11-fabric.jar");
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();
        std::fs::write(&src, b"eski-icerik").unwrap();
        let dst = tmp.join("mods").join("yikimconfig-1.21.11-fabric.jar");
        std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
        std::fs::write(&dst, b"eski-icerik").unwrap();
        assert!(!atomik_kopyala(&src, &dst).unwrap(), "aynı içerikte kopyalanmamalı");
        // Aynı ad, aynı boyut, farklı bayt: içerik karşılaştırması yakalamalı.
        std::fs::write(&src, b"yeni-icerik").unwrap();
        assert!(atomik_kopyala(&src, &dst).unwrap(), "değişen içerik kopyalanmalı");
        assert_eq!(std::fs::read(&dst).unwrap(), b"yeni-icerik");
        assert!(!atomik_kopyala(&src, &dst).unwrap(), "ikinci çağrı gereksiz kopyalamamalı");
        assert!(!tmp.join("mods").join("yikimconfig-1.21.11-fabric.jar.yari").exists(), ".yari kalıntısı kalmamalı");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// Emekli modlar (özellikle litefps) mods/ içinden çıkarılıp retired_mods/
    /// altına taşınır; YIKIM ve normal modlara dokunulmaz; ikinci çağrı no-op.
    #[test]
    fn emekli_modlar_retired_mods_altina_tasinir() {
        let tmp = std::env::temp_dir().join(format!("yikim-retired-{}-{}", std::process::id(), 4242));
        let _ = std::fs::remove_dir_all(&tmp);
        let mods = tmp.join("mods");
        let retired = tmp.join("retired_mods");
        std::fs::create_dir_all(&mods).unwrap();
        let adlar = [
            "litefps-1.0.0+fabric-1.21.11.jar",
            "LiteFPS-1.0.1.jar.disabled",
            "zoomify-2.14.0+mc1.21.11.jar",
            "sodium-fabric-0.6.13+mc1.21.11.jar",
            "yikimlient-2.0.0+1.21.11.jar",
            "fabric-api-0.130.0+1.21.11.jar",
        ];
        for a in adlar {
            std::fs::write(mods.join(a), b"x").unwrap();
        }
        let n = emekli_modlari_ayir_dirs(&mods, &retired);
        assert_eq!(n, 3, "3 emekli mod taşınmalıydı");
        for tasinan in [
            "litefps-1.0.0+fabric-1.21.11.jar",
            "LiteFPS-1.0.1.jar.disabled",
            "zoomify-2.14.0+mc1.21.11.jar",
        ] {
            assert!(!mods.join(tasinan).exists(), "{tasinan} mods/ içinde kalmamalı");
            assert!(retired.join(tasinan).is_file(), "{tasinan} retired_mods/ içine taşınmalı");
        }
        for kalan in [
            "sodium-fabric-0.6.13+mc1.21.11.jar",
            "yikimlient-2.0.0+1.21.11.jar",
            "fabric-api-0.130.0+1.21.11.jar",
        ] {
            assert!(mods.join(kalan).is_file(), "{kalan} dokunulmamalı");
        }
        assert_eq!(emekli_modlari_ayir_dirs(&mods, &retired), 0, "ikinci çağrı no-op olmalı");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
