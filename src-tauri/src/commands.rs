use crate::{
    auth, config::YikimConfig, core, instances, instances::Instance, launcher, modpacks, repos,
    stats, util::write_json, yikim_mod,
};
use base64::Engine as _;
use image::ImageDecoder as _;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

// ---------- yardımcılar ----------

fn accounts_path() -> PathBuf {
    core::accounts_path()
}

pub(crate) fn load_accounts() -> Vec<auth::Account> {
    crate::util::read_json(&accounts_path()).unwrap_or_default()
}

pub(crate) fn save_accounts(list: &[auth::Account]) -> Result<(), String> {
    write_json(&accounts_path(), &list)
}

#[derive(Serialize)]
pub struct SanitizedAccount {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub uuid: String,
}

fn sanitize(a: &auth::Account) -> SanitizedAccount {
    SanitizedAccount {
        id: a.id.clone(),
        name: a.name.clone(),
        kind: a.kind.clone(),
        uuid: a.uuid.clone(),
    }
}

/// Launcher açılışında komut satırından okunan SÜREÇ-İÇİ hesap geçersiz
/// kılması: `--hesap <id>` veya `--account <id>`.
///
/// Neden var: AYNI anda iki launcher açıldığında (ör. "YKSAMI1" ve "zurna"
/// pencereleri) her biri FARKLI hesapla oynamalı. config.json paylaşıldığı
/// için tek bir `last_selected_account` buna yetmez — seçim süreç başına
/// ayrıştırılır.
///
/// KALICI DEĞİL: config.json'a (cfg.last_selected_account) ASLA yazılmaz;
/// değer yalnızca bu süreç açık kaldığı sürece yaşar. Kullanıcı arayüzden
/// açıkça hesap seçerse (cmd_select_account) geçersiz kılma kalkar.
static HESAP_GEVERSIZ_KILMA: std::sync::RwLock<Option<String>> =
    std::sync::RwLock::new(None);

/// Komut satırından hesap geçersiz kılmasını AYIKLA: `--hesap <id>` /
/// `--account <id>` (boşluklu) ya da `--hesap=<id>` / `--account=<id>`.
/// Birden fazla verilirse SON verilen kazanır. Argüman yoksa `None`.
///
/// Değer başka bir komut satırı bayrağına benziyorsa (`--hesap --foo`) alma:
/// kullanıcı hesap kimliğini eksik yazmış olabilir → varsayılana dönülür.
pub fn hesap_argumanini_ayikla(args: &[String]) -> Option<String> {
    let mut son: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let deger = if a == "--hesap" || a == "--account" {
            args.get(i + 1).cloned()
        } else if let Some(v) = a.strip_prefix("--hesap=") {
            Some(v.to_string())
        } else if let Some(v) = a.strip_prefix("--account=") {
            Some(v.to_string())
        } else {
            None
        };
        if let Some(d) = deger
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && !s.starts_with("--"))
        {
            son = Some(d);
            i += 2;
            continue;
        }
        i += 1;
    }
    son
}

/// Açılışta çağrılır (lib.rs): argümanı ayrıştırıp süreç-içi seçimi kaydeder.
/// Bilinmeyen id burada SESSİZCE saklanır; hesap listede yoksa okuma
/// anında varsayılan hesaba dönülür (hata fırlatılmaz).
pub fn hesap_geversiz_kilma_kur(id: &str) {
    let id = id.trim();
    if id.is_empty() {
        return;
    }
    if let Ok(mut k) = HESAP_GEVERSIZ_KILMA.write() {
        *k = Some(id.to_string());
    }
    core::yikim_log(format!(
        "launcher süreç-içi hesap seçimi: {id} (kalıcı değil — yalnız bu pencere)"
    ));
}

/// Süreç-içi geçersiz kılma varsa HAM id (yoksa None). Yalnız teşhis/test.
pub fn hesap_geversiz_kilma() -> Option<String> {
    HESAP_GEVERSIZ_KILMA.read().ok().and_then(|k| k.clone())
}

/// Geçersiz kılmadayı kaldır (kullanıcı arayüzden hesap seçtiğinde).
pub fn hesap_geversiz_kilma_temizle() {
    if let Ok(mut k) = HESAP_GEVERSIZ_KILMA.write() {
        *k = None;
    }
}

/// MERKEZİ seçili hesap: önce süreç-içi geçersiz kılma, yoksa
/// `cfg.last_selected_account`, en sonda listedeki ilk hesap.
///
/// TÜM hesap okuyan noktalar (başlatma, köprü, kozmetik, yetki) bunu
/// kullanır — böylece iki launcher iki farklı hesapla çalışır.
pub fn secili_hesap() -> Result<auth::Account, String> {
    let list = load_accounts();
    if let Ok(k) = HESAP_GEVERSIZ_KILMA.read() {
        if let Some(id) = k.as_ref() {
            if let Some(hesap) = list.iter().find(|a| a.id == *id) {
                return Ok(hesap.clone());
            }
            core::yikim_log(format!(
                "hesap geçersiz kılması listede yok ({id}) → varsayılana dönülüyor"
            ));
        }
    }
    let cfg = YikimConfig::load_or_default();
    list.iter()
        .find(|a| a.id == cfg.last_selected_account)
        .or_else(|| list.first())
        .cloned()
        .ok_or_else(|| "hesap yok".into())
}

/// Erişim uyumluluğu için eski ad — artık süreç-içi geçersiz kılmayı da
/// görür (tek satır, bütün çağrı noktaları aynı merkeze bağlanır).
pub fn selected_account() -> Result<auth::Account, String> {
    secili_hesap()
}

// ---------- durum ----------

#[derive(Serialize)]
pub struct StateResponse {
    pub config: YikimConfig,
    pub accounts: Vec<SanitizedAccount>,
    pub instances: Vec<Instance>,
    pub featured_versions: Vec<String>,
    /// İndirilebilen TÜM Minecraft sürümleri (release + snapshot + eski sürümler).
    /// Keşfet'in sürüm süzgeci kutu "hızlı seçim" yerine tam listeden beslenir —
    /// ara sürümler (1.21.4, 1.21.6 …) bu sayede listede görünür.
    pub all_versions: Vec<String>,
    /// Yalnız stabil (release) sürümler, yeni → eski. Keşfet "Oyun sürümü"
    /// kutusunun tek doğru kaynağı: 26.4 / 26.3 / 26.2 / 26.1.2 / 26.1 …
    pub release_versions: Vec<String>,
    /// snapshot + old_beta + old_alpha (manifest sırası = yeni → eski).
    /// UI bunları yalnız "Snapshot'ları göster" işaretliyken listeler.
    pub snapshot_versions: Vec<String>,
    pub curseforge: bool,
    pub sys: SystemInfo,
}

#[tauri::command]
pub async fn cmd_get_state() -> Result<StateResponse, String> {
    let cfg = YikimConfig::load_or_default();
    let sys = system_info_inner().await;
    // Manifest önbelleği yerelde okunur: ağ beklemeden açılış (önbellek
    // yaşlı olsa bile hemen döner; tazeleme arka planda `warm_caches`'te).
    // Önbellek hiç yoksa (ilk açılış) ağdan çekilir.
    let surumler = match launcher::list_versions_yerel() {
        Some(l) => l,
        None => launcher::list_versions_ayrik().await.unwrap_or_default(),
    };
    Ok(StateResponse {
        config: cfg,
        accounts: load_accounts().iter().map(sanitize).collect(),
        instances: instances::list(),
        featured_versions: modpacks::featured_versions(),
        all_versions: surumler.all,
        release_versions: surumler.release,
        snapshot_versions: surumler.snapshot,
        curseforge: repos::curseforge_available(),
        sys,
    })
}

#[tauri::command]
pub async fn cmd_save_settings(
    app: AppHandle,
    mut config: YikimConfig,
) -> Result<YikimConfig, String> {
    // Aralık doğrulaması: 0 eşzamanlılık indirme motorunu panikletir, aşırı
    // RAM değeri oyunu açamaz hale getirir.
    config.download_concurrency = config.download_concurrency.clamp(1, 32);
    config.default_ram_mb = config.default_ram_mb.clamp(512, 65536);
    config.save()?;
    // Köprü: tema her kurulumun .yikim/theme.json'ına yazılır — oyun açıkken bile
    // YikimTheme.sync() mtime'ı izlediği için renkler anında oyuna yansır.
    for inst in instances::list() {
        crate::curtain::write_theme_json(&inst, &config);
    }
    // tema değişince UI'ya haber ver
    let _ = app.emit("config-changed", &config);
    Ok(config)
}

// ---------- hesaplar ----------

#[tauri::command]
pub async fn cmd_list_accounts() -> Result<Vec<SanitizedAccount>, String> {
    Ok(load_accounts().iter().map(sanitize).collect())
}

// ---------- sahne emote paketleri ----------

/// Paketle gelen animasyonlar (herkeste hazır, Türkçe adlarla).
/// Dosyalar derlemeye gömülür (include_bytes!) → kurulumda ayrı kaynak gerekmez.
/// Adlar Türkçe ve kullanıcıya görünen addır; dosya adı ASCII slug'dır.
const YERLESIK_EMOTELER: &[(&str, &str, &[u8])] = &[
    ("mambo-donus", "Mambo Dönüş", include_bytes!("../resources/emotes/mambo-donus.emotecraft")),
    ("yaslanma", "Yaslanma", include_bytes!("../resources/emotes/yaslanma.emotecraft")),
    ("eller-arkada-yaslanma", "Eller Arkada Yaslanma", include_bytes!("../resources/emotes/eller-arkada-yaslanma.emotecraft")),
    ("eller-kafa-arkasinda", "Eller Kafa Arkasında Yaslanma", include_bytes!("../resources/emotes/eller-kafa-arkasinda-yaslanma.emotecraft")),
    ("yana-uzanma", "Yana Uzanma", include_bytes!("../resources/emotes/yana-uzanma.emotecraft")),
    ("meditasyon", "Meditasyon", include_bytes!("../resources/emotes/meditasyon.emotecraft")),
    ("dramatik-olum", "Dramatik Şekilde Ölüm", include_bytes!("../resources/emotes/dramatik-olum.emotecraft")),
    ("cehenneme-cekilme", "Cehenneme Çekilme", include_bytes!("../resources/emotes/cehenneme-cekilme.emotecraft")),
    ("breakdance-flare", "Breakdance Flare", include_bytes!("../resources/emotes/breakdance-flare.emotecraft")),
    ("ta-da", "Ta da!", include_bytes!("../resources/emotes/ta-da.emotecraft")),
    ("67", "67", include_bytes!("../resources/emotes/67.emotecraft")),
];

/// Paket animasyonlarını `emotes/` klasörüne bir kez açar.
/// Var olan dosyaya DOKUNMAZ (kullanıcı silerse geri gelmez); yalnız eksik
/// olanları yazar. JSON'un `name` alanı Türkçe görünen adla değiştirilir,
/// `yikim_yerlesik: true` işareti paket animasyonu olduğunu söyler.
fn yerlesik_emoteleri_kur(dir: &std::path::Path) {
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    for (slug, baslik, bayt) in YERLESIK_EMOTELER {
        let hedef = dir.join(format!("yerlesik-{slug}.json"));
        if hedef.exists() {
            continue;
        }
        let Ok(icerik) = emote_icerik_coz(bayt) else { continue };
        let Ok(mut js) = serde_json::from_str::<serde_json::Value>(&icerik) else { continue };
        if let Some(nesne) = js.as_object_mut() {
            nesne.insert("name".into(), serde_json::json!(baslik));
            nesne.insert("yikim_yerlesik".into(), serde_json::json!(true));
        }
        let _ = std::fs::write(&hedef, serde_json::to_string(&js).unwrap_or(icerik));
    }
}

/// Launcher karakter vitrinine eklenmiş emote'ları listeler: [{adi, baslik, icerik, yerlesik}]
#[tauri::command]
pub fn cmd_list_emotes() -> Result<Vec<serde_json::Value>, String> {
    let dir = crate::core::app_dir().join("emotes");
    yerlesik_emoteleri_kur(&dir);
    let mut out: Vec<serde_json::Value> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        let mut dosyalar: Vec<std::path::PathBuf> =
            rd.filter_map(|s| s.ok()).map(|s| s.path()).collect();
        dosyalar.sort();
        for yol in dosyalar {
            if yol.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            if let Ok(icerik) = std::fs::read_to_string(&yol) {
                let adi = yol.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
                let yerlesik = adi.starts_with("yerlesik-");
                // Görünen ad: JSON'daki `name` (paket animasyonlarında Türkçe),
                // yoksa dosya adı.
                let baslik = serde_json::from_str::<serde_json::Value>(&icerik)
                    .ok()
                    .and_then(|j| j["name"].as_str().map(str::to_string))
                    .unwrap_or_else(|| adi.trim_end_matches(".json").to_string());
                out.push(serde_json::json!({
                    "adi": adi,
                    "baslik": baslik,
                    "icerik": icerik,
                    "yerlesik": yerlesik,
                }));
            }
        }
    }
    Ok(out)
}

/// Deneme alanından emote kaydet (launcher vitrinine kalıcı ekle)
#[tauri::command]
pub fn cmd_add_emote(icerik: String) -> Result<serde_json::Value, String> {
    emote_kaydet(&icerik)
}

/// Kaydetme ortak yolu: isim güvenliği + emotes/ klasörüne yaz.
///
/// Aynı emote'u tekrar yüklemek dosya çoğaltmaz: önce `uuid` eşleşmesine,
/// sonra ada bakılır ve bulunan dosyanın ÜZERİNE yazılır (Blockbench'te
/// güncelleyip yeniden sürükleme akışı). Eşleşme yoksa `ad.json`,
/// `ad-1.json`, … boş olan ilk ad kullanılır.
fn emote_kaydet(icerik: &str) -> Result<serde_json::Value, String> {
    let js: serde_json::Value = serde_json::from_str(icerik).map_err(|z| format!("geçersiz json: {z}"))?;
    let adi = js["name"].as_str().unwrap_or("emote").trim().to_string();
    let uuid = js["uuid"].as_str().unwrap_or("").trim().to_string();
    let guvenli: String = adi
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' })
        .collect();
    let guvenli = if guvenli.is_empty() { "emote".into() } else { guvenli };
    let dir = crate::core::app_dir().join("emotes");
    std::fs::create_dir_all(&dir).map_err(|z| z.to_string())?;

    // 1) mevcut dosyalarda aynı emote var mı? (uuid, yoksa ad)
    let mut mevcut: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
        .map(|rd| rd.filter_map(|s| s.ok()).map(|s| s.path()).collect())
        .unwrap_or_default();
    mevcut.sort();
    for yol in mevcut {
        if yol.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(eski) = std::fs::read_to_string(&yol) else { continue };
        let Ok(ej) = serde_json::from_str::<serde_json::Value>(&eski) else { continue };
        let ayni_uuid = !uuid.is_empty() && ej["uuid"].as_str().unwrap_or("").trim() == uuid;
        let ayni_ad = uuid.is_empty() && ej["name"].as_str().unwrap_or("").trim() == adi;
        if ayni_uuid || ayni_ad {
            std::fs::write(&yol, icerik).map_err(|z| z.to_string())?;
            let ad = yol.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
            return Ok(serde_json::json!({ "adi": ad, "guncellendi": true }));
        }
    }

    // 2) yeni dosya: boş ad bul
    let mut ad = format!("{guvenli}.json");
    let mut i = 1;
    while dir.join(&ad).exists() {
        ad = format!("{guvenli}-{i}.json");
        i += 1;
    }
    std::fs::write(dir.join(&ad), icerik).map_err(|z| z.to_string())?;
    Ok(serde_json::json!({ "adi": ad, "guncellendi": false }))
}

/// Emote dosya baytlarını JSON metnine çevirir.
/// Üç biçim desteklenir:
///   1) ZIP arşiv (PK\x03\x04) — içindeki emote.json çıkarılır
///   2) İkili Emotecraft paketi (0x10 FILE) — emote_binary çözer
///   3) Düz JSON (emote.json) — olduğu gibi döner
fn emote_icerik_coz(bayt: &[u8]) -> Result<String, String> {
    if bayt.len() > 16 * 1024 * 1024 {
        return Err("dosya çok büyük (16 MB üstü)".into());
    }
    if bayt.len() > 4 && bayt[0..4] == [0x50, 0x4B, 0x03, 0x04] {
        let imleç = std::io::Cursor::new(bayt);
        let mut arşiv = zip::ZipArchive::new(imleç)
            .map_err(|z| format!("emotecraft arşivi açılamadı: {z}"))?;
        let mut bulundu: Option<String> = None;
        for i in 0..arşiv.len() {
            let mut e = arşiv.by_index(i).map_err(|z| z.to_string())?;
            if !e.is_file() || !e.name().ends_with(".json") {
                continue;
            }
            let mut s = String::new();
            use std::io::Read;
            e.read_to_string(&mut s).map_err(|z| z.to_string())?;
            if let Ok(js) = serde_json::from_str::<serde_json::Value>(&s) {
                if js.get("emote").is_some() {
                    bulundu = Some(s);
                    break;
                }
            }
        }
        bulundu.ok_or_else(|| "arşivde emote.json bulunamadı".to_string())
    } else if crate::emote_binary::ikili_mi(bayt) {
        // İkili Emotecraft paketi → eski Emotecraft JSON biçimine çevir
        crate::emote_binary::coz_json(bayt)
    } else {
        String::from_utf8(bayt.to_vec())
            .map_err(|_| "dosya ne zip ne emote paketi ne metin".to_string())
    }
}

/// .emotecraft dosyasını içe aktar ve vitrin paketine kaydet.
#[tauri::command]
pub fn cmd_import_emote_dosyasi(path: String) -> Result<serde_json::Value, String> {
    let yol = std::path::PathBuf::from(&path);
    let bayt = std::fs::read(&yol).map_err(|z| format!("dosya okunamadı: {z}"))?;
    let icerik = emote_icerik_coz(&bayt)?;
    let ad = yol.file_name().and_then(|n| n.to_str()).unwrap_or("emote");
    let mut r = emote_kaydet(&icerik)?;
    r["kaynak"] = serde_json::json!(ad);
    Ok(r)
}

/// Dışarıdan animasyon ekle: dosya seçici (çoklu) → emotes/ klasörüne yaz.
/// Eklenen animasyon YALNIZ bu bilgisayardaki bu kullanıcıda geçerlidir;
/// paket animasyonlarını etkilemez ve başka oyunculara gitmez.
#[tauri::command]
pub async fn cmd_pick_emote(app: AppHandle) -> Result<Vec<serde_json::Value>, String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = std::sync::mpsc::channel::<Vec<String>>();
    app.dialog()
        .file()
        .set_title("Animasyon ekle (.emotecraft)")
        .add_filter("Emotecraft animasyonu", &["emotecraft", "json"])
        .pick_files(move |yollar| {
            let liste = yollar
                .map(|v| v.into_iter().map(|p| p.to_string()).collect())
                .unwrap_or_default();
            let _ = tx.send(liste);
        });
    let yollar = rx.recv().map_err(|_| "seçim penceresi kapandı".to_string())?;
    let mut eklenen = Vec::new();
    for yol in yollar {
        match cmd_import_emote_dosyasi(yol) {
            Ok(v) => eklenen.push(v),
            Err(e) => return Err(e),
        }
    }
    Ok(eklenen)
}

/// Deneme alanı (tarayıcı dosya seçici / HTML5 sürükle-bırak) için:
/// baytları çöz ama KAYDETME — oturum listesine eklenip önizlensin.
#[tauri::command]
pub fn cmd_emote_bayt_coz(veri: Vec<u8>) -> Result<String, String> {
    emote_icerik_coz(&veri)
}

/// Emote sil (yalnız dosya adı; yol geçişi kapalı)
#[tauri::command]
pub fn cmd_delete_emote(adi: String) -> Result<bool, String> {
    if adi.is_empty() || adi.contains("..") || adi.contains('/') || adi.contains('\\') {
        return Err("uygunsuz emote adı".into());
    }
    let yol = crate::core::app_dir().join("emotes").join(&adi);
    match std::fs::remove_file(&yol) {
        Ok(()) => Ok(true),
        Err(_) => Ok(false),
    }
}


/// Kozmetik ÇİZME / KATALOGTAN SEÇME kapısı (v0.7.25).
///
/// Kural: launcher'da giriş yapmamış hesap yalnız varsayılan YIKIM
/// pelerin/elitrasını açıp kapatabilir — kendi tasarımını ÇİKEMEZ ve
/// katalogdaki başka kayıtları seçemez.
fn kozmetik_cizim_kapisi() -> Result<(String, String), String> {
    let (anahtar, tur) = kozmetik_yetki_kapisi()?;
    let yetki = crate::hesap_yetki::yerel_yetki(&anahtar);
    if !crate::hesap_yetki::cizim_izinli(&yetki) {
        return Err("rol_yok: kendi kozmetigini cizmek icin launcher'da giris yap".into());
    }
    Ok((anahtar, tur))
}

/// Güncelleme davranışı için platform / paket türü.
///
/// Linux'ta `.deb` / `.rpm` kurulumları kendini güncelleyemez: dpkg/rpm
/// yönetici izni ister, masaüstünden açılan GUI'de `sudo` terminali yoktur.
/// UI bu bilgiyle "paketi indir" yolunu gösterir. AppImage kendini günceller.
#[tauri::command]
pub fn cmd_guncelleme_bilgi() -> serde_json::Value {
    use tauri::utils::config::BundleType;
    let os = std::env::consts::OS;
    let bundle = match tauri::utils::platform::bundle_type() {
        Some(BundleType::Deb) => "deb",
        Some(BundleType::Rpm) => "rpm",
        Some(BundleType::AppImage) => "appimage",
        Some(BundleType::Nsis) | Some(BundleType::Msi) => "windows",
        Some(BundleType::App) | Some(BundleType::Dmg) => "macos",
        _ => {
            // Geliştirme derlemesi / tanınmayan paket: AppImage ortam değişkeni.
            if os == "linux" && std::env::var_os("APPIMAGE").is_some() {
                "appimage"
            } else {
                ""
            }
        }
    };
    serde_json::json!({ "os": os, "bundle": bundle })
}

/// Güncelleme dosyaya yazıldıktan sonra launcher'ı YENİ dosyadan başlat.
///
/// Linux (AppImage): Tauri updater güncellemeyi mevcut AppImage dosyasının
/// üzerine yazar ama süreci yeniden başlatmaz (Windows NSIS'ten farklı).
/// Eskiden arayüz 900 ms sonra süreci kapatıyordu; uygulama bir daha
/// açılmıyordu ("kendini imha ediyor" hissi). Artık yeni AppImage ayrı bir
/// süreç olarak başlatılır, eski süreç kısa süre sonra çıkar.
#[tauri::command]
pub fn cmd_guncelleme_sonrasi_ac() -> Result<(), String> {
    use std::process::{Command, Stdio};
    let mut komut = if let Some(appimage) = std::env::var_os("APPIMAGE") {
        let yol = std::path::PathBuf::from(appimage);
        if !yol.is_file() {
            return Err("AppImage dosyası bulunamadı".into());
        }
        Command::new(yol)
    } else {
        let exe = std::env::current_exe().map_err(|e| format!("launcher yolu okunamadı: {e}"))?;
        Command::new(exe)
    };
    komut.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(target_os = "linux")]
    {
        // Yeni AppImage kendi başlatıcı ortamını kendisi kurar; dış kabuğun
        // FUSE/AppRun ortam değişkenlerini taşıma.
        komut.env_remove("LD_LIBRARY_PATH");
        komut.env_remove("APPDIR");
        komut.env_remove("OWD");
    }
    komut
        .spawn()
        .map_err(|e| format!("yeniden başlatılamadı: {e}"))?;
    // Yeni süreç başladıktan sonra eski süreci kapat (çocuk süreci öldürmez).
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(500));
        std::process::exit(0);
    });
    Ok(())
}

// ---------- kozmetik (özel pelerin + elitra kanadı) ----------

/// Kozmetik DEĞİŞTİRME yetkisi kapısı.
///
/// Kural: doğrulanmamış hesap kozmetik değiştiremez (tasarım §9). Hesabı
/// kullanmaya devam eder, yalnız pelerin/elitra düzenlemesi kilitlidir.
/// Dönen `(hesap_anahtari, tur)` ile kayıt hesap bazlı saklanır.
fn kozmetik_yetki_kapisi() -> Result<(String, String), String> {
    let acc = selected_account().map_err(|_| "hesap yok")?;
    let tur = if acc.kind == "microsoft" { "microsoft" } else { "cracked" };
    let anahtar = crate::hesap_yetki::hesap_anahtari(&acc.name, tur, &acc.uuid);
    let yetki = crate::hesap_yetki::yerel_yetki(&anahtar);
    if !crate::hesap_yetki::kozmetik_izinli(&yetki) {
        return Err(
            "kozmetik_kilidi: kozmetik degistirmek icin hesabini dogrula (Ayarlar → Guvenlik)".into(),
        );
    }
    Ok((anahtar, tur.to_string()))
}

/// Özel pelerin ve/veya elitra atlasını kaydet.
///
/// `pelerin` / `kanat`: 2048 renk (64×32, satır satır) — her girdi "#rrggbb"
/// ya da "" (saydam). `None` → o kozmetiğe dokunma. Tamamen boş liste →
/// kozmetik kaldırılır (dosya silinir, sunucudan düşer); oyunda pelerin hiç
/// görünmez, elitra ise normal Minecraft elitrası olur.
/// Dosyalar tüm kurulumların `.yikim/pelerin.png` / `.yikim/elytra.png`
/// yoluna yazılır → mod oyun açıkken bile bir sonraki kalp atışında uygular.
#[tauri::command]
pub async fn cmd_kozmetik_kaydet(
    pelerin: Option<Vec<String>>,
    kanat: Option<Vec<String>>,
) -> Result<serde_json::Value, String> {
    // Rol Discord'da yeni verilmiş/alınmış olabilir: kapı SUNUCU yetkisine
    // bakmalı (yerel kayıt eskimiş kalırsa yükleme reddediliyordu).
    crate::guvenlik_komut::rol_tazele().await;
    let (hesap_anahtari, _tur) = kozmetik_cizim_kapisi()?;
    let hesap = selected_account().map_err(|_| "hesap yok")?;
    let katalog_anahtari = crate::skins::hesap_anahtari(&hesap);
    let var_mi = |liste: &Option<Vec<String>>| -> bool {
        liste
            .as_ref()
            .map(|p| p.iter().any(|h| !h.trim().is_empty()))
            .unwrap_or(false)
    };
    let mut yuklenen_pelerin: Option<String> = None;
    let mut yuklenen_kanat: Option<String> = None;
    let mut kurulum = 0usize;

    if let Some(liste) = pelerin.as_ref() {
        if var_mi(&pelerin) {
            let png = crate::kozmetik::atlas_png(liste, "pelerin")?;
            crate::guvenlik::hesap_kozmetik_kapali_yaz(&hesap_anahtari, "pelerin.png", false);
            let _ = crate::kozmetik::aktif_ayarla("pelerin.png", true);
            kurulum += crate::kozmetik::tum_kurulumlara_yaz("pelerin.png", &png);
            crate::kozmetik::kucuk_yaz("pelerin.png", &png);
            crate::guvenlik::hesap_kozmetik_yaz(&hesap_anahtari, "pelerin.png", &png);
            let _ = crate::kozmetik_katalog::ekle_veya_guncelle_anahtar(
                crate::kozmetik_katalog::PELERIN,
                &png,
                &katalog_anahtari,
            );
            yuklenen_pelerin = Some(crate::kozmetik::b64(&png));
        } else {
            crate::kozmetik::tum_kurulumlardan_sil("pelerin.png");
            crate::guvenlik::hesap_kozmetik_sil(&hesap_anahtari, "pelerin.png");
            crate::kozmetik_katalog::aktif_yaz_anahtar(
                crate::kozmetik_katalog::PELERIN,
                None,
                &katalog_anahtari,
            );
            yuklenen_pelerin = Some(String::new());
        }
    }
    if let Some(liste) = kanat.as_ref() {
        if var_mi(&kanat) {
            let png = crate::kozmetik::atlas_png(liste, "kanat")?;
            crate::guvenlik::hesap_kozmetik_kapali_yaz(&hesap_anahtari, "elytra.png", false);
            let _ = crate::kozmetik::aktif_ayarla("elytra.png", true);
            kurulum += crate::kozmetik::tum_kurulumlara_yaz("elytra.png", &png);
            crate::kozmetik::kucuk_yaz("elytra.png", &png);
            crate::guvenlik::hesap_kozmetik_yaz(&hesap_anahtari, "elytra.png", &png);
            let _ = crate::kozmetik_katalog::ekle_veya_guncelle_anahtar(
                crate::kozmetik_katalog::KANAT,
                &png,
                &katalog_anahtari,
            );
            yuklenen_kanat = Some(crate::kozmetik::b64(&png));
        } else {
            crate::kozmetik::tum_kurulumlardan_sil("elytra.png");
            crate::guvenlik::hesap_kozmetik_sil(&hesap_anahtari, "elytra.png");
            crate::kozmetik_katalog::aktif_yaz_anahtar(
                crate::kozmetik_katalog::KANAT,
                None,
                &katalog_anahtari,
            );
            yuklenen_kanat = Some(String::new());
        }
    }

    let cfg = YikimConfig::load_or_default();
    let ucak = crate::kozmetik::ucak(&cfg);
    let mut yuklendi = false;
    let mut hata = String::new();
    if yuklenen_pelerin.is_some() || yuklenen_kanat.is_some() {
        match crate::kozmetik::sunucuya_yukle(
            &hesap.uuid,
            &hesap.name,
            yuklenen_pelerin,
            yuklenen_kanat,
            ucak.as_deref(),
        )
        .await
        {
            Ok(()) => yuklendi = true,
            Err(e) => hata = e,
        }
    }
    // Katalog + kurulum kopyaları + degisim işareti (açık oyun anında görsün).
    crate::kozmetik_kopru::katalog_yenile(&hesap);
    Ok(serde_json::json!({
        "kurulum": kurulum,
        "yuklendi": yuklendi,
        "hata": hata,
    }))
}

/// Kozmetik sayfasındaki aç/kapa düğmesi katalogdaki "TAKILI" rozetiyle
/// çelişmesin: kapatınca aktif kayıt silinir, açınca en son kayıt geri takılır.
fn kozmetik_aktif_esle(tur: &str, acik: bool, katalog_anahtari: &str) {
    if acik {
        crate::kozmetik_katalog::aktif_yoksa_son(tur);
    } else {
        crate::kozmetik_katalog::aktif_yaz_anahtar(tur, None, katalog_anahtari);
    }
}

/// Kayıtlı kozmetik atlaslarını oku + sahne önizlemesi için dosya yolları.
///
/// `*_varsayilan`: gömülü YIKIM tasarımı. Hiç kayıt yoksa editör/önizleme
/// boş tuval yerine bunu gösterir (ve "kayıtlı" sayılmaz).
#[tauri::command]
pub fn cmd_kozmetik_oku() -> Result<serde_json::Value, String> {
    let pelerin_yol = crate::core::app_dir().join("pelerin.png");
    let kanat_yol = crate::core::app_dir().join("elytra.png");
    // KÖK NEDEN ("launcher'da kendi yüklediğim tasarım görünmüyor"): bu komut
    // yalnız ana kopyayı (başka hesabın/eski kurulumun dosyasını) okuyordu.
    // Önce seçili hesabın kendi deposuna bak: tasarım varsa ve çizim izni
    // açıksa o gösterilir; yoksa ana kopyaya/yerel dosyaya düşülür.
    let (hesap_id, hesap_anahtar, katalog_anahtari) = match selected_account() {
        Ok(acc) => {
            let tur = if acc.kind == "microsoft" { "microsoft" } else { "cracked" };
            (
                acc.id.clone(),
                crate::hesap_yetki::hesap_anahtari(&acc.name, tur, &acc.uuid),
                crate::skins::hesap_anahtari(&acc),
            )
        }
        Err(_) => (String::new(), String::new(), String::new()),
    };
    let anahtar = if hesap_anahtar.is_empty() {
        None
    } else {
        Some(hesap_anahtar.clone())
    };
    let izinli = anahtar
        .as_deref()
        .map(crate::kozmetik::ozel_izinli)
        .unwrap_or(false);
    let hesap_atlas = |ad: &str| -> Option<Vec<String>> {
        if !izinli {
            return None;
        }
        let key = anahtar.as_deref()?;
        let png = crate::guvenlik::hesap_kozmetik_oku(key, ad)?;
        crate::kozmetik::bayttan_atlas(&png)
    };
    let hesap_dosya = |ad: &str| -> Option<String> {
        // İzin yokken hesap deposundaki ÖZEL tasarımın yolu HİÇ verilmez:
        // webview önizleme için `asset://` ile okumasın (HD fotoğraf sızıntısı).
        if !izinli {
            return None;
        }
        let key = anahtar.as_deref()?;
        let p = crate::guvenlik::hesap_kozmetik_dir(key).join(ad);
        p.is_file().then(|| p.to_string_lossy().to_string())
    };
    let hesap_aktif = |ad: &str| -> Option<bool> {
        let key = anahtar.as_deref()?;
        Some(!crate::guvenlik::hesap_kozmetik_kapali(key, ad))
    };
    // Hesap varsa YALNIZ o hesabin deposu okunur: ana kopya (pelerin.png)
    // onceki hesabin tasimasi olabilir, geri dusmek sizintiya yol acar.
    // Hesap yoksa (tek kullanicili eski kurulum) eski davranis korunur.
    let eski_hesap = anahtar.is_none();
    // KATALOG (HD dahil): hesabın seçili katalog kaydı varsa launcher/önizleme
    // artık o dosyayı kullanır. Eski tek kopya (hesap deposu 64x32) yalnız katalog
    // henüz boşsa devreye girer; yoksa HD tasarım yerine eski piksel kopya
    // görünüyordu (ana menüde pelerin piksel piksel).
    let katalog_dosya = |tur: &str, ad: &str| -> Option<String> {
        if !izinli || katalog_anahtari.is_empty() {
            return None;
        }
        let id = crate::kozmetik_katalog::aktif_id_anahtar(tur, &katalog_anahtari)?;
        if id == "varsayilan" {
            return crate::kozmetik::varsayilan_onizleme_yolu(ad);
        }
        crate::kozmetik_katalog::dosya_yolu(tur, &id)
            .map(|p| p.to_string_lossy().to_string())
            .or_else(|| crate::kozmetik::varsayilan_onizleme_yolu(ad))
    };
    let katalog_atlas = |tur: &str| -> Option<Vec<String>> {
        if !izinli || katalog_anahtari.is_empty() {
            return None;
        }
        let id = crate::kozmetik_katalog::aktif_id_anahtar(tur, &katalog_anahtari)?;
        if id == "varsayilan" {
            return None;
        }
        let png = crate::kozmetik_katalog::icerik(tur, &id)?;
        crate::kozmetik::bayttan_atlas(&png)
    };
    let katalog_kayitli = |tur: &str| -> bool {
        if !izinli || katalog_anahtari.is_empty() {
            return false;
        }
        crate::kozmetik_katalog::aktif_id_anahtar(tur, &katalog_anahtari).is_some()
            || crate::kozmetik_katalog::liste_anahtar(&katalog_anahtari)
                .iter()
                .any(|k| k.tur == tur)
    };
    // Önizleme dosyası: izinli hesabın kendi tasarımı → eski tek kullanıcılı
    // kurulumun ana kopyası → her durumda gömülü varsayılan YIKIM tasarımı.
    // Böylece izin kalkınca önizlemeler boş kalmaz ve özel tasarım sızmaz.
    let onizleme_dosya = |ad: &str, tur: &str, ana: &std::path::Path| -> Option<String> {
        if izinli && katalog_kayitli(tur) {
            return katalog_dosya(tur, ad);
        }
        if let Some(p) = hesap_dosya(ad) {
            return Some(p);
        }
        if eski_hesap && ana.is_file() {
            return Some(ana.to_string_lossy().to_string());
        }
        crate::kozmetik::varsayilan_onizleme_yolu(ad)
    };
    let eski_atlas = |ad: &str, tur: &str| -> Option<Vec<String>> {
        if !izinli {
            return None;
        }
        if katalog_kayitli(tur) {
            return katalog_atlas(tur);
        }
        hesap_atlas(ad)
    };
    let pelerin = eski_atlas("pelerin.png", crate::kozmetik_katalog::PELERIN)
        .or_else(|| if eski_hesap { crate::kozmetik::yerel_pelerin() } else { None });
    let kanat = eski_atlas("elytra.png", crate::kozmetik_katalog::KANAT)
        .or_else(|| if eski_hesap { crate::kozmetik::yerel_kanat() } else { None });
    let aktif_durum = |ad: &str, tur: &str| -> bool {
        if izinli && katalog_kayitli(tur) {
            return katalog_dosya(tur, ad).is_some()
                && hesap_aktif(ad).unwrap_or(true);
        }
        hesap_aktif(ad).unwrap_or_else(|| crate::kozmetik::aktif(ad))
    };
    Ok(serde_json::json!({
        "pelerin": pelerin,
        "kanat": kanat,
        "pelerin_varsayilan": crate::kozmetik::varsayilan_atlas(false),
        "kanat_varsayilan": crate::kozmetik::varsayilan_atlas(true),
        "pelerin_dosya": onizleme_dosya("pelerin.png", crate::kozmetik_katalog::PELERIN, &pelerin_yol),
        "kanat_dosya": onizleme_dosya("elytra.png", crate::kozmetik_katalog::KANAT, &kanat_yol),
        "pelerin_aktif": aktif_durum("pelerin.png", crate::kozmetik_katalog::PELERIN),
        "kanat_aktif": aktif_durum("elytra.png", crate::kozmetik_katalog::KANAT),
        "izinli": izinli,
        "hesap_id": hesap_id,
        "hesap_anahtar": hesap_anahtar,
    }))
}

/// HD FOTOĞRAF kozmetiği: PNG'yi olduğu gibi yazar (64×32 zorunluluğu yok).
///
/// Editörde fotoğraftan üretilen pafta 64×32'nin tam katıdır; mod dokuyu kendi
/// çözünürlüğünde yükler. Presence sunucusu ~32 KB gövde sınırı koyduğu için
/// diğer oyunculara 64×32 küçültülmüş kopya gider (yerelde HD kalır).
#[tauri::command]
pub async fn cmd_kozmetik_fotograf(
    tur: String,
    png: String,
    duz: Option<bool>,
    sekil: Option<String>,
) -> Result<serde_json::Value, String> {
    // HD fotoğraf / maske yükleme de çizim kapısı: rolü sunucudan tazele.
    crate::guvenlik_komut::rol_tazele().await;
    let (hesap_anahtari, _tur) = kozmetik_cizim_kapisi()?;
    let hesap = selected_account().map_err(|_| "hesap yok")?;
    let katalog_anahtari = crate::skins::hesap_anahtari(&hesap);
    let duz = duz.unwrap_or(false);
    let ad = match tur.as_str() {
        "pelerin" => "pelerin.png",
        "kanat" | "elitra" => "elytra.png",
        _ => return Err("bilinmeyen kozmetik türü".into()),
    };
    let ham = crate::kozmetik::png_coz(&png)?;
    // "Düz dikdörtgen" gibi saydam alan bırakan paftalarda fotoğraf varsayılan
    // dokunun ÜZERİNE maske olarak biner (boş kalan yerlerde vanilla görünür).
    let veri = if ad == "elytra.png" {
        // Pelerin şekli seçildiyse (374 bitlik maske) onun silueti uygulanır;
        // aksi halde mevcut vanilya elytra maskesi (geriye uyumlu yol).
        let secilen = sekil
            .as_deref()
            .filter(|m| crate::kozmetik::pelerin_maskesi_gecerli(m));
        match secilen.and_then(|m| crate::kozmetik::elytra_sekil_maskele(&ham, m)) {
            Some(maskeli) => maskeli,
            None => crate::kozmetik::elytra_maskele(&ham).unwrap_or(ham),
        }
    } else {
        // Pelerin: yalnız oyunda ARKADAN görünen yüzler yazılır — iç astar
        // (gövdeye bakan yüz) ve boş alan saydamlanır. Kullanıcı isteği:
        // "tüm pelerinler için dışta kalan / F5'te gördüğümüz kısım görünsün".
        crate::kozmetik::pnl_maskele_duz(&ham, "pelerin", duz).unwrap_or(ham)
    };
    // BOYUT SINIRI: Worker dokuyu 600 KB (base64 ~690.000 karakter) ile
    // sinirlar; asildiginda 400 "doku cok buyuk" doner ve MODUN kendi yayini
    // da dosyayi atar → diger oyuncular hic doku gormez. Sigmayan HD pafta
    // yariya (64x32 izgarasinin kati) kucultulur; yine de sigmazsa Turkce
    // aciklama ile reddedilir.
    let veri = if veri.len() > crate::kozmetik::DOKU_EN_FAZLA_BAYT
        || crate::kozmetik::b64(&veri).len() > crate::kozmetik::B64_EN_FAZLA
    {
        match crate::kozmetik::sinira_kucult(&veri) {
            Some(k) => k,
            None => {
                return Err(
                    "görsel çok büyük: en fazla 600 KB olabilir — küçültüp tekrar dene".into(),
                )
            }
        }
    } else {
        veri
    };
    let (genislik, yukseklik) = crate::kozmetik::png_boyut(&veri).ok_or("görsel okunamadı")?;
    if genislik < crate::kozmetik::DOKU_G || yukseklik < crate::kozmetik::DOKU_Y {
        return Err("görsel en az 64×32 olmalı".into());
    }
    // Kapatılmış olsa bile yeni yükleme kozmetiği yeniden açar; eski "kapalı"
    // işareti kalırsa tasarım launcher'da/oyunda hiç görünmezdi.
    crate::guvenlik::hesap_kozmetik_kapali_yaz(&hesap_anahtari, ad, false);
    let _ = crate::kozmetik::aktif_ayarla(ad, true);
    let kurulum = crate::kozmetik::tum_kurulumlara_yaz(ad, &veri);
    // Hesap bazlı depo: bu tasarım yalnız bu hesapta görünür.
    crate::guvenlik::hesap_kozmetik_yaz(&hesap_anahtari, ad, &veri);
    // 64×32 kopya: mod bunu presence sunucusuna gönderir (gövde sınırı).
    crate::kozmetik::kucuk_yaz(ad, &veri);
    // KATALOG: her yüklenen fotoğraf AYRI bir kayıt olur (Skin Merkezi'nde
    // liste hâlinde seçilebilsin). Taslak adlar "Pelerin 3" gibi otomatik.
    let koz_tur = if ad == "pelerin.png" {
        crate::kozmetik_katalog::PELERIN
    } else {
        crate::kozmetik_katalog::KANAT
    };
    let _ = crate::kozmetik_katalog::ekle_anahtar(koz_tur, "", &veri, &katalog_anahtari);

    let cfg = YikimConfig::load_or_default();
    let ucak = crate::kozmetik::ucak(&cfg);
    let kucuk = crate::kozmetik::kucuk_png_b64(&veri).unwrap_or_default();
    let mut yuklendi = false;
    let mut hata = String::new();
    let (pelerin, kanat) = if ad == "pelerin.png" {
        (Some(kucuk), None)
    } else {
        (None, Some(kucuk))
    };
    match crate::kozmetik::sunucuya_yukle(
        &hesap.uuid,
        &hesap.name,
        pelerin,
        kanat,
        ucak.as_deref(),
    )
    .await
    {
        Ok(()) => yuklendi = true,
        Err(e) => hata = e,
    }
    // Yeni kayıt katalogda aktif olur; kurulumlara yaz + işaret bırak.
    crate::kozmetik_kopru::katalog_yenile(&hesap);
    Ok(serde_json::json!({
        "kurulum": kurulum,
        "yuklendi": yuklendi,
        "hata": hata,
        "genislik": genislik,
        "yukseklik": yukseklik,
    }))
}

/// Özel pelerin / elitrayı oyunda etkinleştir ya da pasife al.
///
/// KURAL: varsayılan YIKIM pelerini/elitrası DOĞRULANMAMIŞ hesaba da açıktır.
/// Bu yüzden burada doğrulama/rol aranmaz — yalnız seçili hesap gerekir.
/// (Eski kod `kozmetik_yetki_kapisi` kullandığı için doğrulanmamış hesapta
/// anahtar hiç çalışmıyordu.)
///
/// Pasifken kurulumlara "kapalı" işareti yazılır (mod vanilla görünüm kullanır);
/// ana kopya ve hesabın tasarımı korunur — tekrar açınca aynı tasarım gelir.
#[tauri::command]
pub async fn cmd_kozmetik_aktif(
    pelerin: Option<bool>,
    kanat: Option<bool>,
) -> Result<serde_json::Value, String> {
    let acc = selected_account().map_err(|_| "hesap yok")?;
    let tur = if acc.kind == "microsoft" { "microsoft" } else { "cracked" };
    let anahtar = crate::hesap_yetki::hesap_anahtari(&acc.name, tur, &acc.uuid);
    let katalog_anahtari = crate::skins::hesap_anahtari(&acc);
    let izinli = crate::kozmetik::ozel_izinli(&anahtar);

    // Kapalı durumu HESAP BAZLI saklanır: bir hesapta kapatmak diğerini etkilemez.
    if let Some(acik) = pelerin {
        crate::guvenlik::hesap_kozmetik_kapali_yaz(&anahtar, "pelerin.png", !acik);
        kozmetik_aktif_esle(crate::kozmetik_katalog::PELERIN, acik, &katalog_anahtari);
    }
    if let Some(acik) = kanat {
        crate::guvenlik::hesap_kozmetik_kapali_yaz(&anahtar, "elytra.png", !acik);
        kozmetik_aktif_esle(crate::kozmetik_katalog::KANAT, acik, &katalog_anahtari);
    }
    // Kurulum bazlı uygula: seçili katalog/Mojang pelerini, hesabın kendi
    // tasarımı ya da gömülü varsayılan; başka hesabın açık oyunu ATLANIR.
    if pelerin.is_some() || kanat.is_some() {
        crate::hesap_kopru::kozmetik_gecisi_tum(&acc);
    }

    // Sunucudaki kopya da güncellenir: pasifken boş gönderilir, diğer YIKIMLient
    // oyuncuları vanilla görünümü görür. Rol kilidinde özel tasarım YÜKLENMEZ.
    //
    // Kaynak HESABIN KENDİ deposudur (ana kopya başka hesabın tasarımı olabilir);
    // depoda tasarım yoksa gömülü varsayılanın 64×32 kopyası gider.
    let hesap_kucuk = |ad: &str| -> String {
        let png = crate::guvenlik::hesap_kozmetik_oku(&anahtar, ad)
            .or_else(|| crate::kozmetik::varsayilan_png(ad).map(|p| p.to_vec()));
        png.and_then(|p| crate::kozmetik::kucuk_png_b64(&p))
            .unwrap_or_default()
    };
    let kc = match pelerin {
        Some(true) if izinli => Some(hesap_kucuk("pelerin.png")),
        Some(false) => Some(String::new()),
        _ => None,
    };
    let ke = match kanat {
        Some(true) if izinli => Some(hesap_kucuk("elytra.png")),
        Some(false) => Some(String::new()),
        _ => None,
    };

    let mut yuklendi = false;
    let mut hata = String::new();
    if kc.is_some() || ke.is_some() {
        let cfg = YikimConfig::load_or_default();
        let ucak = crate::kozmetik::ucak(&cfg);
        match crate::kozmetik::sunucuya_yukle(&acc.uuid, &acc.name, kc, ke, ucak.as_deref()).await {
            Ok(()) => yuklendi = true,
            Err(e) => hata = e,
        }
    }
    Ok(serde_json::json!({
        "pelerin_aktif": !crate::guvenlik::hesap_kozmetik_kapali(&anahtar, "pelerin.png"),
        "kanat_aktif": !crate::guvenlik::hesap_kozmetik_kapali(&anahtar, "elytra.png"),
        "yuklendi": yuklendi,
        "hata": hata,
    }))
}

// ---------- kozmetik kataloğu (çoklu pelerin/elitra) ----------

/// Kayıtlı pelerin/elitralar + hangisinin giyili olduğu.
#[tauri::command]
pub fn cmd_kozm_katalog() -> Result<serde_json::Value, String> {
    crate::kozmetik_katalog::ilk_aktar();
    let hesap = selected_account().ok();
    let katalog_anahtari = hesap
        .as_ref()
        .map(crate::skins::hesap_anahtari)
        .unwrap_or_default();
    let yetki = hesap.as_ref().map(|a| {
        let tur = if a.kind == "microsoft" { "microsoft" } else { "cracked" };
        let yetki = crate::hesap_yetki::hesap_anahtari(&a.name, tur, &a.uuid);
        (crate::kozmetik::ozel_izinli(&yetki), yetki)
    });
    if let Some((false, yetki)) = yetki {
        // İzin yok (YIKM etiketi kalktı / doğrulanmadı): katalogda YALNIZ
        // varsayılan YIKIM pelerini/elitrası görünür ve seçili olan odur
        // (kapalı değilse). Özel kayıtların yolu/adedi arayüze sızmaz.
        let kayitlar = vec![
            serde_json::json!({
                "id": "varsayilan",
                "ad": "YIKIM Varsayılan",
                "tur": crate::kozmetik_katalog::PELERIN,
                "hd": false,
                "genislik": 64,
                "yukseklik": 32,
                "tarih": 0,
                "dosya": crate::kozmetik::varsayilan_onizleme_yolu("pelerin.png").unwrap_or_default(),
            }),
            serde_json::json!({
                "id": "varsayilan",
                "ad": "YIKIM Varsayılan",
                "tur": crate::kozmetik_katalog::KANAT,
                "hd": false,
                "genislik": 64,
                "yukseklik": 32,
                "tarih": 0,
                "dosya": crate::kozmetik::varsayilan_onizleme_yolu("elytra.png").unwrap_or_default(),
            }),
        ];
        let aktif_durum = |dosya: &str| -> serde_json::Value {
            if crate::guvenlik::hesap_kozmetik_kapali(&yetki, dosya) {
                serde_json::Value::Null
            } else {
                serde_json::json!("varsayilan")
            }
        };
        return Ok(serde_json::json!({
            "kayitlar": kayitlar,
            "aktif": {
                "pelerin": aktif_durum("pelerin.png"),
                "kanat": aktif_durum("elytra.png"),
            },
        }));
    }
    Ok(serde_json::json!({
        "kayitlar": crate::kozmetik_katalog::liste_anahtar(&katalog_anahtari),
        "aktif": crate::kozmetik_katalog::aktifler_anahtar(&katalog_anahtari),
    }))
}

/// Katalogdan bir kaydı giy. `id` boş/None → o türün YIKIM kozmetiği kapanır
/// (oyunda vanilla/Mojang görünümü kalır; Mojang pelerini SEÇİLİ kalır).
#[tauri::command]
pub async fn cmd_kozm_sec(tur: String, id: Option<String>) -> Result<serde_json::Value, String> {
    // Kapatma yalnız kozmetik izni ister; başka kayıt GİYMEK "launcher girişi"
    // rolü ister (aşağıda ayrı kontrol).
    crate::guvenlik_komut::rol_tazele().await;
    let (hesap_anahtari, _tur) = kozmetik_yetki_kapisi()?;
    let hesap = selected_account().map_err(|_| "hesap yok")?;
    let katalog_anahtari = crate::skins::hesap_anahtari(&hesap);
    if !crate::kozmetik_katalog::gecerli_tur(&tur) {
        return Err("bilinmeyen kozmetik türü".into());
    }
    let dosya = if tur == crate::kozmetik_katalog::PELERIN {
        "pelerin.png"
    } else {
        "elytra.png"
    };
    let secili = id.as_deref().map(str::trim).filter(|s| !s.is_empty());

    // "KAPAT" (kayıt seçmeden boşaltma) yalnız kozmetik izni ister: rolü
    // olmayan hesap taşıdığı YIKIM kozmetiğini kapatabilir. Baska bir kaydı
    // GIYMEK ise çizim kapısı (launcher girişi) ister.
    let mut kucuk = String::new();
    match secili {
        Some(kid) => {
            // Varsayılan YIKIM tasarımı doğrulanmış her hesaba açıktır; katalogdaki
            // BAŞKA bir kaydı giymek ise çizme kapısı ister (launcher girişi + YIKM).
            if kid != "varsayilan"
                && !crate::hesap_yetki::cizim_izinli(&crate::hesap_yetki::yerel_yetki(&hesap_anahtari))
            {
                return Err(
                    "rol_yok: katalogdan baska bir kozmetik giymek icin launcher'da giris yap"
                        .into(),
                );
            }
            let png = if kid == "varsayilan" {
                // Gömülü varsayılan YIKIM tasarımı: katalog kaydı yoktur.
                crate::kozmetik::varsayilan_png(dosya)
                    .map(|p| p.to_vec())
                    .ok_or("kayıt bulunamadı")?
            } else {
                let png_ham =
                    crate::kozmetik_katalog::icerik(&tur, kid).ok_or("kayıt bulunamadı")?;
                // Katalogdan giyilen kayıt da oyunda görünen bölgeye kırpılır:
                // eskiden iç astar boyalı capelerde oyunda "fazladan yüz" çıkıyordu.
                let maske_tur = if dosya == "elytra.png" { "kanat" } else { "pelerin" };
                let png = crate::kozmetik::pnl_maskele(&png_ham, maske_tur).unwrap_or(png_ham);
                // Katalog kopyasını da tazele: Skin Merkezi önizlemesi oyunda
                // görünenle birebir olsun (iç astar eskiden orada da görünüyordu).
                let _ = crate::kozmetik_katalog::guncelle_anahtar(
                    &tur,
                    kid,
                    &png,
                    &katalog_anahtari,
                );
                png
            };
            // Önce "kapalı" işaretini kaldır, sonra yaz (tum_kurulumlara_yaz
            // pasifken kurulumlara yazmıyor).
            crate::guvenlik::hesap_kozmetik_kapali_yaz(&hesap_anahtari, dosya, false);
            crate::kozmetik::aktif_ayarla(dosya, true)?;
            crate::kozmetik::tum_kurulumlara_yaz(dosya, &png);
            crate::guvenlik::hesap_kozmetik_yaz(&hesap_anahtari, dosya, &png);
            crate::kozmetik::kucuk_yaz(dosya, &png);
            crate::kozmetik_katalog::aktif_yaz_anahtar(
                &tur,
                Some(kid),
                &katalog_anahtari,
            );
            kucuk = crate::kozmetik::kucuk_png_b64(&png).unwrap_or_default();
        }
        None => {
            crate::kozmetik::aktif_ayarla(dosya, false)?;
            // Hesabın kendi tasarımı SİLİNMEZ; yalnız kapatılır (yeniden açınca gelir).
            crate::guvenlik::hesap_kozmetik_kapali_yaz(&hesap_anahtari, dosya, true);
            crate::kozmetik_katalog::aktif_yaz_anahtar(&tur, None, &katalog_anahtari);
        }
    }
    // Katalog + kurulum kopyaları + degisim işareti (açık oyun anında görsün).
    crate::kozmetik_kopru::katalog_yenile(&hesap);

    // Diğer YIKIMLient oyuncuları da görsün (boş = kaldır).
    let cfg = YikimConfig::load_or_default();
    let ucak = crate::kozmetik::ucak(&cfg);
    let mut yuklendi = false;
    let mut hata = String::new();
    let (p, k) = if tur == crate::kozmetik_katalog::PELERIN {
        (Some(kucuk.clone()), None)
    } else {
        (None, Some(kucuk.clone()))
    };
    match crate::kozmetik::sunucuya_yukle(&hesap.uuid, &hesap.name, p, k, ucak.as_deref()).await {
        Ok(()) => yuklendi = true,
        Err(e) => hata = e,
    }
    Ok(serde_json::json!({
        "aktif": crate::kozmetik_katalog::aktifler_anahtar(&katalog_anahtari),
        "yuklendi": yuklendi,
        "hata": hata,
    }))
}

/// Katalogdan kayıt sil (dosyasıyla birlikte).
#[tauri::command]
pub fn cmd_kozm_sil(tur: String, id: String) -> Result<serde_json::Value, String> {
    let katalog_anahtari = selected_account()
        .map(|a| crate::skins::hesap_anahtari(&a))
        .unwrap_or_default();
    crate::kozmetik_katalog::sil_anahtar(&tur, &id, &katalog_anahtari)?;
    // Aktif kayıt silindiyse kurulumdaki pelerin/elitra kopyası da kalksın.
    if let Ok(hesap) = selected_account() {
        crate::kozmetik_kopru::katalog_yenile(&hesap);
    }
    Ok(serde_json::json!({
        "kayitlar": crate::kozmetik_katalog::liste_anahtar(&katalog_anahtari),
        "aktif": crate::kozmetik_katalog::aktifler_anahtar(&katalog_anahtari),
    }))
}

/// Katalog kaydını yeniden adlandır.
#[tauri::command]
pub fn cmd_kozm_ad(tur: String, id: String, ad: String) -> Result<serde_json::Value, String> {
    let katalog_anahtari = selected_account()
        .map(|a| crate::skins::hesap_anahtari(&a))
        .unwrap_or_default();
    crate::kozmetik_katalog::ad_ver_anahtar(&tur, &id, &ad, &katalog_anahtari)?;
    // Oyun içi seçici listesi de yeni adı görsün.
    if let Ok(hesap) = selected_account() {
        crate::kozmetik_kopru::katalog_yenile(&hesap);
    }
    Ok(serde_json::json!({
        "kayitlar": crate::kozmetik_katalog::liste_anahtar(&katalog_anahtari)
    }))
}

// ---------- rozet (isim başı logosu) ----------

/// Launcher'da çizilen 8×8 logoyu kaydet.
///
/// - Tüm kurulumların `.yikim/rozet.png` dosyasına yazılır → mod oyun içinde
///   isim başına basar (sunucu fark etmez, F5/TAB dahil).
/// - Presence sunucusuna yüklenir → diğer YIKIMLient oyuncuları da görür.
///
/// `pikseller`: 64 giriş, her biri "#rrggbb" ya da "" (boş piksel).
#[tauri::command]
pub async fn cmd_rozet_ciz(pikseller: Vec<String>) -> Result<serde_json::Value, String> {
    let png = crate::rozet::pikselleri_png(&pikseller)?;
    // Ham RGBA: renk kanalı sırası protokolde sabit → turuncu↔mavi takası yok.
    let px = crate::rozet::pikselleri_px(&pikseller)?;
    let kurulum = crate::rozet::tum_kurulumlara_yaz(&png);
    let cfg = YikimConfig::load_or_default();
    let ucak = crate::rozet::ucak(&cfg);
    let mut yuklendi = false;
    let mut hata = String::new();
    if let Ok(hesap) = selected_account() {
        match crate::rozet::sunucuya_yukle(&png, &px, &hesap.uuid, &hesap.name, ucak.as_deref()).await {
            Ok(()) => yuklendi = true,
            Err(e) => hata = e,
        }
    } else {
        hata = "seçili hesap yok".into();
    }
    // C maddesi: rozet (ad başı logosu) değişti — AÇIK OYUN anında tazelsin.
    crate::guvenlik::degisim_isareti_yaz("rozet", "");
    Ok(serde_json::json!({
        "kurulum": kurulum,
        "yuklendi": yuklendi,
        "hata": hata,
    }))
}

/// Rozet atölyesi yetkim var mı?
///
/// Yöneticilik yerel config'ten (atolye_admin), izinlilik ise hem yerelden
/// (atolye_izinli) hem PRESENCE SUNUCUSUNDAN okunur — böylece sahibin izin
/// verdiği oyuncu, kendi launcher'ında listeyi görmeden atölyeyi kullanabilir.
#[tauri::command]
pub async fn cmd_rozet_yetki() -> Result<serde_json::Value, String> {
    let cfg = YikimConfig::load_or_default();
    let hesap = selected_account().ok();
    let isim = hesap.as_ref().map(|h| h.name.clone()).unwrap_or_default();
    let microsoft = hesap
        .as_ref()
        .map(|h| h.kind == "microsoft")
        .unwrap_or(false);
    let admin = microsoft && cfg.atolye_admin.iter().any(|a| a.eq_ignore_ascii_case(&isim));
    let yerel_izin = cfg.atolye_izinli.iter().any(|a| a.eq_ignore_ascii_case(&isim));
    let mut uzak: Vec<String> = Vec::new();
    if let Some(h) = &hesap {
        if let Ok(liste) =
            crate::rozet::izin_listesi_oku(&h.uuid, &h.name, crate::rozet::izin_ucagi(&cfg).as_deref()).await
        {
            uzak = liste;
        }
    }
    let mut izinler = uzak;
    // KALICILIK (v0.4.11): presence sunucusu ücretsiz katmanda yeniden
    // başlayınca izin listesini kaybediyor → "verdiğim yetkiler gidiyor".
    // Sunucu boş liste döndürdüğünde, launcher'ın kendi kaydı (atolye_izinli)
    // varsa geri basılır. Böylece yetki bir kez verilir, açıkça listeden
    // çıkarılana kadar kalır.
    if izinler.is_empty() && !cfg.atolye_izinli.is_empty() && admin {
        match crate::rozet::izin_listesi_yaz(&cfg.atolye_izinli, crate::rozet::izin_ucagi(&cfg).as_deref()).await {
            Ok(()) => izinler = cfg.atolye_izinli.clone(),
            Err(e) => crate::core::yikim_log(format!("izin geri yazılamadı: {e}")),
        }
    }
    Ok(serde_json::json!({
        "admin": admin,
        "microsoft": microsoft,
        "izinli": microsoft && (admin || yerel_izin || izinler.iter().any(|a| a.eq_ignore_ascii_case(&isim))),
        "isim": isim,
        "izinler": izinler,
    }))
}

/// Kayıtlı rozeti oku (launcher açılışında editörü doldurmak için).
#[tauri::command]
pub fn cmd_rozet_oku() -> Result<serde_json::Value, String> {
    Ok(serde_json::json!({ "pikseller": crate::rozet::yerel_rozet() }))
}

/// Rozeti sil: dosyalar kaldırılır + sunucudan düşer (standart Y'ye dönüş).
#[tauri::command]
pub async fn cmd_rozet_sil() -> Result<serde_json::Value, String> {
    let kurulum = crate::rozet::tum_kurulumlardan_sil();
    let cfg = YikimConfig::load_or_default();
    let ucak = crate::rozet::ucak(&cfg);
    let mut silindi = false;
    if let Ok(hesap) = selected_account() {
        silindi = crate::rozet::sunucudan_sil(&hesap.uuid, ucak.as_deref()).await.is_ok();
    }
    // C maddesi: rozet silindi — AÇIK OYUN anında tazelsin.
    crate::guvenlik::degisim_isareti_yaz("rozet", "");
    Ok(serde_json::json!({ "kurulum": kurulum, "sunucu": silindi }))
}

/// Beyaz listeyi yayınla: yalnız bu isimler kendi rozetini çizebilir.
#[tauri::command]
pub async fn cmd_rozet_izinler(isimler: Vec<String>) -> Result<serde_json::Value, String> {
    let cfg = YikimConfig::load_or_default();
    let ucak = crate::rozet::izin_ucagi(&cfg);
    // Yönetici hesapları her zaman listede kalsın (kendini kilitlemesin).
    let mut liste: Vec<String> = isimler
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    for admin in &cfg.atolye_admin {
        if !liste.iter().any(|l| l.eq_ignore_ascii_case(admin)) {
            liste.push(admin.clone());
        }
    }
    // Yerel kayıt: sunucu listeyi kaybederse buradan geri yazılır.
    let mut kayit = YikimConfig::load_or_default();
    kayit.atolye_izinli = liste.clone();
    let _ = kayit.save();
    match crate::rozet::izin_listesi_yaz(&liste, ucak.as_deref()).await {
        Ok(()) => Ok(serde_json::json!({ "yuklendi": true, "izinler": liste })),
        Err(e) => Ok(serde_json::json!({ "yuklendi": false, "izinler": liste, "hata": e })),
    }
}

/// Gömülü varsayılan skinler (Mojang'ın resmi Steve/Alex paftaları).
/// Paketlenmiş kaynak yoluna bağımlı kalmamak için doğrudan binary'ye gömülür.
pub(crate) const VARSAYILAN_STEVE: &[u8] = include_bytes!("../resources/skins/steve.png");
pub(crate) const VARSAYILAN_ALEX: &[u8] = include_bytes!("../resources/skins/alex.png");

/// Varsayılan skini cache'e yazıp {dosya, slim, varsayilan} döner.
/// Asset protokolü yalnız `$APPDATA` kapsamını açtığı için gömülü yol doğrudan verilemez.
fn varsayilan_skin(slim: bool) -> serde_json::Value {
    let (ad, bayt) = if slim {
        ("alex.png", VARSAYILAN_ALEX)
    } else {
        ("steve.png", VARSAYILAN_STEVE)
    };
    let cache = core::app_dir().join("cache");
    let yol = cache.join(format!("varsayilan-{ad}"));
    let gecerli = std::fs::metadata(&yol).map(|m| m.len() > 0).unwrap_or(false);
    if !gecerli {
        if std::fs::create_dir_all(&cache).is_err() || std::fs::write(&yol, bayt).is_err() {
            return serde_json::json!({ "varsayilan": true });
        }
    }
    serde_json::json!({
        "dosya": yol.to_string_lossy(),
        "slim": slim,
        "varsayilan": true,
        "pelerin": null
    })
}

// Mojang API önbelleği: disk skin yokken her çağrı api.mojang.com +
// sessionserver.mojang.com + textures.minecraft.net'e gidiyordu. Pozitif/
// negatif TTL, eşzamanlı tekilleştirme ve 429/5xx geri çekilmesi uygulanır.
const MOJANG_UUID_OLUMLU_SN: u64 = 30 * 60;
const MOJANG_UUID_RED_SN: u64 = 5 * 60;
const MOJANG_SKIN_OLUMLU_SN: u64 = 30 * 60;
const MOJANG_SKIN_RED_SN: u64 = 5 * 60;
const MOJANG_HATA_BEKLEME_MS: u64 = 2 * 60_000;
const MOJANG_429_BEKLEME_MS: u64 = 5 * 60_000;
const MOJANG_429_UST_MS: u64 = 30 * 60_000;

fn mojang_uuid_onbellek(
) -> &'static std::sync::Mutex<
    std::collections::HashMap<String, (Option<String>, std::time::Instant)>,
> {
    static D: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, (Option<String>, std::time::Instant)>>,
    > = std::sync::OnceLock::new();
    D.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn mojang_skin_onbellek(
) -> &'static std::sync::Mutex<
    std::collections::HashMap<String, (Option<(Vec<u8>, bool)>, std::time::Instant)>,
> {
    static D: std::sync::OnceLock<
        std::sync::Mutex<
            std::collections::HashMap<String, (Option<(Vec<u8>, bool)>, std::time::Instant)>,
        >,
    > = std::sync::OnceLock::new();
    D.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn mojang_geri_cekme() -> &'static std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>
{
    static D: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>,
    > = std::sync::OnceLock::new();
    D.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn mojang_geri_cekme_var_mi(kapsam: &str) -> bool {
    let Ok(h) = mojang_geri_cekme().lock() else {
        return false;
    };
    h.get(kapsam)
        .map(|b| *b > std::time::Instant::now())
        .unwrap_or(false)
}

fn mojang_geri_cekme_koy(kapsam: &str, sure_ms: u64) {
    if let Ok(mut h) = mojang_geri_cekme().lock() {
        h.insert(
            kapsam.to_string(),
            std::time::Instant::now() + std::time::Duration::from_millis(sure_ms),
        );
    }
}

fn mojang_kilidi(anahtar: &str) -> std::sync::Arc<tokio::sync::Mutex<()>> {
    static D: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<tokio::sync::Mutex<()>>>>,
    > = std::sync::OnceLock::new();
    let h = D.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut h = match h.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    h.entry(anahtar.to_string())
        .or_insert_with(|| std::sync::Arc::new(tokio::sync::Mutex::new(())))
        .clone()
}

fn mojang_retry_after_sn(r: &reqwest::Response) -> Option<u64> {
    r.headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
}

fn mojang_429_sure(retry: Option<u64>) -> u64 {
    retry
        .map(|s| s.saturating_mul(1000).clamp(MOJANG_429_BEKLEME_MS, MOJANG_429_UST_MS))
        .unwrap_or(MOJANG_429_BEKLEME_MS)
}

/// İsimden Mojang UUID'si çözer (offline hesap gerçek bir premium hesaba aitse).
async fn mojang_uuid(ad: &str) -> Option<String> {
    let anahtar = ad.trim().to_lowercase();
    if anahtar.is_empty() {
        return None;
    }
    let onbellekten = || -> Option<String> {
        let h = mojang_uuid_onbellek().lock().ok()?;
        let (deger, z) = h.get(&anahtar)?;
        let ttl = if deger.is_some() {
            MOJANG_UUID_OLUMLU_SN
        } else {
            MOJANG_UUID_RED_SN
        };
        if z.elapsed().as_secs() < ttl {
            Some(deger.clone().unwrap_or_default())
        } else {
            None
        }
    };
    if let Some(v) = onbellekten() {
        return if v.is_empty() { None } else { Some(v) };
    }
    if mojang_geri_cekme_var_mi("uuid") {
        return None;
    }
    let kilit = mojang_kilidi(&format!("uuid:{anahtar}"));
    let _g = kilit.lock().await;
    if let Some(v) = onbellekten() {
        return if v.is_empty() { None } else { Some(v) };
    }
    if mojang_geri_cekme_var_mi("uuid") {
        return None;
    }
    let url = format!(
        "https://api.mojang.com/users/profiles/minecraft/{}",
        urlencoding::encode(ad.trim())
    );
    let sonuc: Option<String> = match core::http_client().get(url).send().await {
        Ok(r) => {
            let durum = r.status().as_u16();
            if durum == 429 {
                mojang_geri_cekme_koy("uuid", mojang_429_sure(mojang_retry_after_sn(&r)));
                return None;
            }
            if durum >= 500 {
                mojang_geri_cekme_koy("uuid", MOJANG_HATA_BEKLEME_MS);
                return None;
            }
            if r.status().is_success() {
                match r.json::<serde_json::Value>().await {
                    Ok(j) => j["id"]
                        .as_str()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                    Err(_) => None,
                }
            } else {
                None
            }
        }
        Err(_) => {
            mojang_geri_cekme_koy("uuid", MOJANG_HATA_BEKLEME_MS);
            return None;
        }
    };
    if let Ok(mut h) = mojang_uuid_onbellek().lock() {
        h.insert(anahtar, (sonuc.clone(), std::time::Instant::now()));
        if h.len() > 500 {
            h.retain(|_, (_, z)| z.elapsed().as_secs() < MOJANG_UUID_OLUMLU_SN);
        }
    }
    sonuc
}

/// Mojang profilinden skin baytları + slim bilgisini çeker.
async fn mojang_skin(uuid: &str) -> Option<(Vec<u8>, bool)> {
    let anahtar = uuid.trim().replace('-', "").to_lowercase();
    if anahtar.is_empty() {
        return None;
    }
    let onbellekten = || -> Option<Option<(Vec<u8>, bool)>> {
        let h = mojang_skin_onbellek().lock().ok()?;
        let (deger, z) = h.get(&anahtar)?;
        let ttl = if deger.is_some() {
            MOJANG_SKIN_OLUMLU_SN
        } else {
            MOJANG_SKIN_RED_SN
        };
        if z.elapsed().as_secs() < ttl {
            Some(deger.clone())
        } else {
            None
        }
    };
    if let Some(v) = onbellekten() {
        return v;
    }
    if mojang_geri_cekme_var_mi("skin") {
        return None;
    }
    let kilit = mojang_kilidi(&format!("skin:{anahtar}"));
    let _g = kilit.lock().await;
    if let Some(v) = onbellekten() {
        return v;
    }
    if mojang_geri_cekme_var_mi("skin") {
        return None;
    }
    let url = format!("https://sessionserver.mojang.com/session/minecraft/profile/{anahtar}");
    let sonuc: Option<(Vec<u8>, bool)> = 'blok: {
        let resp = match core::http_client().get(&url).send().await {
            Ok(r) => r,
            Err(_) => {
                mojang_geri_cekme_koy("skin", MOJANG_HATA_BEKLEME_MS);
                break 'blok None;
            }
        };
        let durum = resp.status().as_u16();
        if durum == 429 {
            mojang_geri_cekme_koy("skin", mojang_429_sure(mojang_retry_after_sn(&resp)));
            return None;
        }
        if durum >= 500 {
            mojang_geri_cekme_koy("skin", MOJANG_HATA_BEKLEME_MS);
            return None;
        }
        if !resp.status().is_success() {
            break 'blok None;
        }
        let Ok(p) = resp.json::<serde_json::Value>().await else {
            break 'blok None;
        };
        let Some(tex_prop) = p["properties"]
            .as_array()
            .and_then(|a| a.iter().find(|k| k["name"] == "textures"))
            .and_then(|k| k.get("value"))
            .and_then(|v| v.as_str())
        else {
            break 'blok None;
        };
        let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(tex_prop) else {
            break 'blok None;
        };
        let Ok(tex) = serde_json::from_slice::<serde_json::Value>(&decoded) else {
            break 'blok None;
        };
        let Some(skin_url) = tex["textures"]["SKIN"]["url"].as_str() else {
            break 'blok None;
        };
        let slim = tex["textures"]["SKIN"]["metadata"]["model"].as_str() == Some("slim");
        let bayt = match core::http_client().get(skin_url).send().await {
            Ok(r) => r.bytes().await.ok(),
            Err(_) => None,
        };
        match bayt {
            Some(b) if b.len() >= 64 => Some((b.to_vec(), slim)),
            _ => None,
        }
    };
    if let Ok(mut h) = mojang_skin_onbellek().lock() {
        h.insert(anahtar, (sonuc.clone(), std::time::Instant::now()));
        if h.len() > 300 {
            h.retain(|_, (_, z)| z.elapsed().as_secs() < MOJANG_SKIN_OLUMLU_SN);
        }
    }
    sonuc
}

/// Seçili hesabın skin'ini çözer, cache'ler; {dosya, slim} döner.
/// - Microsoft: uuid ile profil.
/// - Offline: isim gerçek bir Mojang hesabına aitse o hesabın skini (isimle çözülür).
/// - Bulunamazsa: gömülü Steve (klasik) varsayılanı — gri manken yok.
/// - Cache varsa ağa hiç çıkılmaz (internetsiz açılışta da skin görünür).
#[tauri::command]
pub async fn cmd_get_account_skin(id: String) -> Result<serde_json::Value, String> {
    let list = load_accounts();
    let acc = match list.iter().find(|a| a.id == id) {
        Some(a) => a.clone(),
        None => return Ok(varsayilan_skin(false)),
    };

    // Cache anahtarı: microsoft → hesap uuid'si; offline → offline uuid'si
    // (isimden türetilmiş, dosya adı güvenli). AĞA ÇIKMADAN önce cache denenir:
    // internet yokken de son bilinen skin görünmeli.
    let mikro = acc.kind == "microsoft";
    let anahtar = if mikro {
        if acc.uuid.trim().is_empty() {
            return Ok(varsayilan_skin(false));
        }
        acc.uuid.replace('-', "")
    } else if acc.kind == "offline" && !acc.name.trim().is_empty() {
        acc.uuid.replace('-', "")
    } else {
        return Ok(varsayilan_skin(false));
    };

    let cache = core::app_dir().join("cache");
    std::fs::create_dir_all(&cache).map_err(|z| z.to_string())?;
    let png = cache.join(format!("skin-{anahtar}.png"));
    let meta = cache.join(format!("skin-{anahtar}.json"));
    // Aktif pelerin (varsa) — ağa çıkmadan, son bilinen.
    let pelerin_yol = cache.join(format!("cape-aktif-{anahtar}.png"));
    let pelerin = || -> Option<String> {
        std::fs::metadata(&pelerin_yol)
            .ok()
            .filter(|m| m.len() > 0)
            .map(|_| pelerin_yol.to_string_lossy().to_string())
    };

    let oku_slim = || -> bool {
        std::fs::read_to_string(&meta)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|j| j["slim"].as_bool())
            .unwrap_or(false)
    };

    if std::fs::metadata(&png).map(|m| m.len() > 0).unwrap_or(false) {
        return Ok(serde_json::json!({ "dosya": png.to_string_lossy(), "slim": oku_slim(), "pelerin": pelerin() }));
    }

    // Cache yok: Mojang kimliğini çöz (offline hesap gerçek bir premium hesaba aitse isimle)
    let mojang_kimlik = if mikro {
        anahtar.clone()
    } else {
        match mojang_uuid(acc.name.trim()).await {
            Some(u) => u,
            None => return Ok(varsayilan_skin(false)),
        }
    };
    let Some((bayt, slim)) = mojang_skin(&mojang_kimlik).await else {
        return Ok(varsayilan_skin(false));
    };
    std::fs::write(&png, &bayt).map_err(|z| z.to_string())?;
    let yari = cache.join(format!("skin-{anahtar}.json.yari"));
    std::fs::write(&yari, serde_json::json!({ "slim": slim }).to_string())
        .map_err(|z| z.to_string())?;
    let _ = std::fs::rename(&yari, &meta);

    Ok(serde_json::json!({ "dosya": png.to_string_lossy(), "slim": slim, "pelerin": pelerin() }))
}

#[tauri::command]
pub async fn cmd_add_offline_account(name: String) -> Result<SanitizedAccount, String> {
    let name = name.trim().to_string();
    if name.len() < 3 {
        return Err("isim en az 3 karakter olmalı".into());
    }
    // Minecraft kullanıcı adı kuralı: 3-16 karakter, yalnız ASCII harf/rakam/_.
    // Arayüz hesap adını HTML şablonlarına basıyor; kural hem oyun uyumu hem
    // de HTML enjeksiyonunu kaynağında engeller.
    if name.len() > 16 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err("İsim 3-16 karakter olmalı; yalnız harf, sayı ve _ kullanılabilir".into());
    }
    let acc = auth::offline_account(&name);
    let mut list = load_accounts();
    list.retain(|a| a.id != acc.id);
    list.push(acc.clone());
    save_accounts(&list)?;
    let mut cfg = YikimConfig::load_or_default();
    cfg.last_selected_account = acc.id.clone();
    cfg.save()?;
    // Yeni hesap = kullanıcının açık SEÇİMİ → süreç-içi geçersiz kılma kalkar.
    hesap_geversiz_kilma_temizle();
    crate::hesap_kopru::tum_kurulumlara_yaz();
    // C maddesi: yeni hesap eklendi → AÇIK OYUN anında tazelensin.
    crate::guvenlik::degisim_isareti_yaz("hesap", &crate::hesap_kopru::anahtar_hesap(&acc));
    Ok(sanitize(&acc))
}

#[tauri::command]
pub async fn cmd_ms_login_begin(app: AppHandle) -> Result<SanitizedAccount, String> {
    // Gömülü pencereyle giriş; hesap diske yazılır, temiz hesap döner
    let acc = auth::ms_login_interactive(app).await?;
    let mut list = load_accounts();
    list.retain(|a| a.id != acc.id);
    list.push(acc.clone());
    save_accounts(&list)?;
    let mut cfg = YikimConfig::load_or_default();
    cfg.last_selected_account = acc.id.clone();
    cfg.save()?;
    // Yeni giriş = kullanıcının açık SEÇİMİ → süreç-içi geçersiz kılma kalkar.
    hesap_geversiz_kilma_temizle();
    crate::hesap_kopru::tum_kurulumlara_yaz();
    // C maddesi: Microsoft ile giriş → AÇIK OYUN anında tazelensin.
    crate::guvenlik::degisim_isareti_yaz("hesap", &crate::hesap_kopru::anahtar_hesap(&acc));
    Ok(sanitize(&acc))
}

#[tauri::command]
pub async fn cmd_ms_login_cancel(app: AppHandle) -> Result<(), String> {
    auth::close_login_window(&app);
    Ok(())
}

#[tauri::command]
pub async fn cmd_select_account(account_id: String) -> Result<(), String> {
    let mut cfg = YikimConfig::load_or_default();
    cfg.last_selected_account = account_id;
    cfg.save()?;
    // Kullanıcı bu pencerede açıkça hesap seçti → `--hesap` geçersiz kılması
    // artık geçerli değil (aksi halde seçim "takılıp" kalırdı).
    hesap_geversiz_kilma_temizle();
    crate::hesap_kopru::tum_kurulumlara_yaz();
    // Hesap bazlı kozmetik: eski hesabın pelerin/elitrası kurulumlardan
    // temizlenir, seçilen hesabın KENDİ seçili kozmetiği (katalog/Mojang
    // pelerini → yoksa hesabın kendi tasarımı) + aç/kapa durumu uygulanır.
    // Tasarımı da yoksa kurulumda dosya kalmaz: mod gömülü varsayılan YIKIM
    // tasarımını gösterir (oyun içi köprü `kozmetik_gecisi_tek` ile AYNI sıra).
    if let Ok(acc) = selected_account() {
        // Başka cihazda yüklenen hesap tasarımı bu cihazda yoksa Worker'dan
        // geri yükle (yalnız rol izni varsa ve depoda eksikse). Geçişten ÖNCE
        // çağrılır ki geri yüklenen tasarım da uygulanır.
        let _ = crate::kozmetik::sunucudan_geri_yukle(&acc).await;
        crate::hesap_kopru::kozmetik_gecisi_tum(&acc);
        crate::guvenlik::aktif_hesap_yaz(&crate::hesap_kopru::anahtar_hesap(&acc));
        // C maddesi: launcher'da hesap değiştirmek OYUN AÇIKKEN de anında
        // görünmeli. Kozmetik dosyaları zaten yeniden yazıldı
        // (`kozmetik_gecisi_tum` → `kozmetik::tum_kurulumlara_yaz` →
        // `degisim.json`); burada hesap DEĞİŞİMİ esas işaretini yazıyoruz:
        // mod yeni hesabın kozmetiğini, doğrulama durumunu ve ad rozetini
        // hemen tazeler — menüyü kapatıp açmak gerekmez.
        crate::guvenlik::degisim_isareti_yaz("hesap", &crate::hesap_kopru::anahtar_hesap(&acc));
    }
    Ok(())
}

/// İKİNCİ launcher'ı VERİLEN hesap ile aç (`--hesap <id>`).
///
/// Kullanıcı testi: iki launcher (YKSAMI1 ve zurna) aynı anda açık, farklı
/// hesaplarla. İkinci süreç AYNI veri klasörünü paylaşır ama hesap seçimi
/// süreç-içi geçersiz kılmayla ayrışır (config.json'a dokunulmaz).
#[tauri::command]
pub async fn cmd_ikinci_launcher_ac(account_id: String) -> Result<(), String> {
    let id = account_id.trim();
    if id.is_empty() {
        return Err("hesap kimliği boş".into());
    }
    let exe = std::env::current_exe().map_err(|e| format!("çalıştırılabilir bulunamadı: {e}"))?;
    std::process::Command::new(&exe)
        .arg("--hesap")
        .arg(id)
        .spawn()
        .map_err(|e| format!("ikinci launcher açılamadı: {e}"))?;
    core::yikim_log(format!("ikinci launcher açıldı: --hesap {id}"));
    Ok(())
}

#[tauri::command]
pub async fn cmd_remove_account(account_id: String) -> Result<(), String> {
    let mut list = load_accounts();
    list.retain(|a| a.id != account_id);
    save_accounts(&list)?;
    let mut cfg = YikimConfig::load_or_default();
    if cfg.last_selected_account == account_id {
        cfg.last_selected_account = list.first().map(|a| a.id.clone()).unwrap_or_default();
        cfg.save()?;
    }
    crate::hesap_kopru::tum_kurulumlara_yaz();
    // C maddesi: hesap kaldırıldı → AÇIK OYUN anında tazelensin.
    crate::guvenlik::degisim_isareti_yaz("hesap", "");
    Ok(())
}

// ---------- instance'lar ----------

#[derive(Serialize)]
pub struct CreateInstanceResponse {
    pub instance: Instance,
    pub standard_mods_started: bool,
}

/// Bir mod loader'ın KENDİ sürümleri (Forge/NeoForge build'leri gibi).
/// Kurulum sihirbazında "Loader sürümü" kutusunu doldurur; liste boşsa
/// arayüz "en güncel"i kullanmaya devam eder.
#[derive(Serialize)]
pub struct LoaderSurumler {
    /// En güncel kararlı sürüm (varsa) — kutunun "En güncel (önerilen)" satırı.
    pub latest: String,
    /// Yeni → eski sıralı sürümler.
    pub versions: Vec<String>,
}

#[tauri::command]
pub async fn cmd_list_loader_versions(
    loader: String,
    mc_version: String,
) -> Result<LoaderSurumler, String> {
    match loader.trim().to_ascii_lowercase().as_str() {
        "forge" => {
            let versions = launcher::forge_versions(&mc_version).await.unwrap_or_default();
            let latest = launcher::forge_latest_build(&mc_version)
                .await
                .map(|v| launcher::forge_surum_ayikla(&mc_version, &v))
                .unwrap_or_default();
            // latest listede yoksa (ağ yarıştaysa) en baştakini göster
            let latest = if !latest.is_empty() {
                latest
            } else {
                versions.first().cloned().unwrap_or_default()
            };
            Ok(LoaderSurumler { latest, versions })
        }
        "neoforge" => {
            let versions = launcher::neoforge_versions(&mc_version).await.unwrap_or_default();
            let latest = launcher::neoforge_latest_build(&mc_version)
                .await
                .unwrap_or_default();
            let latest = latest
                .strip_prefix("neoforge-")
                .or_else(|| latest.strip_prefix(&format!("{mc_version}-")))
                .unwrap_or(&latest)
                .to_string();
            let latest = if !latest.is_empty() {
                latest
            } else {
                versions.first().cloned().unwrap_or_default()
            };
            Ok(LoaderSurumler { latest, versions })
        }
        _ => Ok(LoaderSurumler {
            latest: String::new(),
            versions: Vec::new(),
        }),
    }
}

#[tauri::command]
pub async fn cmd_create_instance(
    app: AppHandle,
    mut instance: Instance,
) -> Result<CreateInstanceResponse, String> {
    if instance.name.trim().is_empty() {
        instance.name = "Yeni Kurulum".into();
    }
    if instance.mc_version.trim().is_empty() {
        return Err("Minecraft sürümü seçilmeli".into());
    }
    // Loader–sürüm uyumu: eski sürümlerde Fabric/NeoForge yoktur
    // (Fabric meta 1.14 öncesine HTTP 400 döndürür).
    if instance.mod_loader == "fabric" && !launcher::fabric_destekli_mi(&instance.mc_version) {
        return Err(format!(
            "Fabric Minecraft 1.14 ve sonrasını destekler; {} için Fabric seçilemez. Forge veya Vanilla seçin.",
            instance.mc_version
        ));
    }
    if instance.mod_loader == "neoforge" && !launcher::neoforge_destekli_mi(&instance.mc_version) {
        return Err(format!(
            "NeoForge Minecraft 1.20.1 ve sonrasını destekler; {} için NeoForge seçilemez. Forge veya Vanilla seçin.",
            instance.mc_version
        ));
    }
    // fabric loader sürümü boşsa en günceli al
    if instance.mod_loader == "fabric" && instance.loader_version.trim().is_empty() {
        instance.loader_version = launcher::fabric_latest_loader().await.unwrap_or_default();
    }
    // forge build'i boşsa en günceli al (launch'ta da garanti edilir)
    if instance.mod_loader == "forge" && instance.loader_version.trim().is_empty() {
        instance.loader_version = launcher::forge_latest_build(&instance.mc_version).await.unwrap_or_default();
    }
    // neoforge build'i boşsa en günceli al
    if instance.mod_loader == "neoforge" && instance.loader_version.trim().is_empty() {
        instance.loader_version = launcher::neoforge_latest_build(&instance.mc_version).await.unwrap_or_default();
    }
    let created = instances::create(instance)?;

    // YIKIM çekirdeği — her kurulumda otomatik (yalnız Fabric + 1.21.x/26.x)
    // SICAK KANAL ÖNCE: yeni oluşturulan kurulum da EN YENİ jar'ı alsın.
    // (Eskiden burada tazeleme yoktu; mod paketi kurulumunda eski gömülü
    // sürüm kurulabiliyordu.)
    crate::yikim_sicak::tazele_bekle(app.clone(), Some(created.mc_version.as_str())).await;
    if let Err(e) = yikim_mod::ensure_installed(&app, &created) {
        core::yikim_log(format!("YIKIM modu kurulamadı (kurulum engellenmedi): {e}"));
    }

    let mut started = false;
    if created.mod_loader == "fabric" {
        let handle = app.clone();
        let inst = created.clone();
        started = true;
        tauri::async_runtime::spawn(async move {
            // standard_mods=false: modlar yine indirilir ama kapali (.disabled) gelir;
            // YIKIM'in zorunlu bagimliliklari etkin kalir.
            if let Err(e) = install_standard_mods_inner(&handle, &inst).await {
                core::yikim_log(format!("standart modlar: {e}"));
            }
            ensure_yikim_dependencies(&handle, &inst).await;
        });
    }
    Ok(CreateInstanceResponse { instance: created, standard_mods_started: started })
}

/// Standart modları kur (enabled → mods/, kapalı → mods/x.jar.disabled).
/// TEK mekanizma: toggle, oyun içi panel, perde — hepsi `.jar.disabled` kullanır.
async fn install_standard_mods_inner(
    handle: &AppHandle,
    inst: &Instance,
) -> Result<(), String> {
    #[derive(Serialize)]
    struct SmProgress {
        instance_id: String,
        done: u32,
        total: u32,
        current: String,
    }
    let mods = modpacks::standard_mods();
    let total = mods.len() as u32;
    let mods_dir = inst.mods_dir();
    let _ = std::fs::create_dir_all(&mods_dir);
    if total > 0 {
        core::kurulum_log(
            handle,
            &inst.id,
            format!("Yeni sürümlü modlar indiriliyor ({total} mod)"),
        );
    }
    for (i, m) in mods.iter().enumerate() {
        let _ = handle.emit(
            "standard-mods-progress",
            &SmProgress {
                instance_id: inst.id.clone(),
                done: i as u32,
                total,
                current: m.name.clone(),
            },
        );
        // HER MOD mods/'a iner — kapalıysa .disabled son ekiyle (toggle'la birebir aynı)
        match repos::install_mod_into(handle, "modrinth", &m.id, None, inst, &mods_dir).await {
            Ok(file) => {
                let etkin = modpacks::is_yikim_dependency(&m.id)
                    || (inst.standard_mods && m.enabled_by_default);
                if !etkin {
                    let from = mods_dir.join(&file);
                    let to = mods_dir.join(format!("{file}.disabled"));
                    if to.exists() {
                        let _ = std::fs::remove_file(&to);
                    }
                    let _ = std::fs::rename(&from, &to);
                }
            }
            Err(e) => {
                core::yikim_log(format!("standart mod atlandı ({}): {e}", m.name));
            }
        }
    }
    // "Hazır mod paketi kapalı" (standard_mods=false): modlar indirilir ama
    // etkin gelmez. Bağımlılık çözücü, kapalı bir modun zorunlu bağımlılıklarını
    // etkin .jar olarak indirmiş olabilir; YIKIM ve kendi zorunlu bağımlılıkları
    // dışındakileri kapat (tekrar açmak kullanıcının elinde).
    if !inst.standard_mods {
        let dep_keys: Vec<String> = modpacks::yikim_dependencies()
            .iter()
            .map(|m| mod_key_norm(&m.slug))
            .collect();
        if let Ok(rd) = std::fs::read_dir(&mods_dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if !name.ends_with(".jar") {
                    continue;
                }
                let lower = name.to_lowercase();
                if lower.starts_with("yikimlient-")
                    || lower.starts_with("yikimplus-")
                    || lower.starts_with("yikimconfig-")
                    || lower.starts_with("yikimcompose-")
                {
                    continue;
                }
                let key = mod_key_norm(name.trim_end_matches(".jar"));
                let id_key = jar_mod_id(&e.path()).map(|i| mod_key_norm(&i)).unwrap_or_default();
                if dep_keys.iter().any(|d| key.starts_with(d) || id_key == *d) {
                    continue;
                }
                let to = mods_dir.join(format!("{name}.disabled"));
                if to.exists() {
                    let _ = std::fs::remove_file(&to);
                }
                let _ = std::fs::rename(e.path(), &to);
            }
        }
    }
    let _ = handle.emit(
        "standard-mods-progress",
        &SmProgress { instance_id: inst.id.clone(), done: total, total, current: String::new() },
    );
    Ok(())
}

/// YIKIM modlarının (çekirdek/Plus/Config/Compose) fabric.mod.json içindeki
/// zorunlu bağımlılıklarını (fabric-api, fabric-language-kotlin) her Fabric
/// kurulumunda garanti eder. Standart mod paketi kapalıyken de oyunun "eksik
/// bağımlılık" hatasıyla açılmaması için: kuruluysa ağa çıkmaz, kapalıysa
/// etkinleştirir, eksikse Modrinth'ten kurar.
async fn ensure_yikim_dependencies(handle: &AppHandle, inst: &Instance) {
    if inst.mod_loader != "fabric" {
        return;
    }
    if !(inst.mc_version.starts_with("1.21") || inst.mc_version.starts_with("26.")) {
        return;
    }
    let mods_dir = inst.mods_dir();
    let _ = std::fs::create_dir_all(&mods_dir);
    for m in modpacks::yikim_dependencies() {
        let slug_key = mod_key_norm(&m.slug);
        let mut enabled = false;
        let mut disabled: Option<std::path::PathBuf> = None;
        if let Ok(rd) = std::fs::read_dir(&mods_dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                let kapali = name.ends_with(".jar.disabled");
                if !kapali && !name.ends_with(".jar") {
                    continue;
                }
                let base = name.trim_end_matches(".disabled").trim_end_matches(".jar");
                let key = mod_key_norm(base);
                let id_eslesir = jar_mod_id(&e.path())
                    .map(|id| mod_key_norm(&id) == slug_key)
                    .unwrap_or(false);
                if key.starts_with(&slug_key) || id_eslesir {
                    if kapali {
                        disabled = Some(e.path());
                    } else {
                        enabled = true;
                    }
                }
            }
        }
        if enabled {
            continue;
        }
        if let Some(dp) = disabled {
            let hedef_str = dp.to_string_lossy().trim_end_matches(".disabled").to_string();
            let hedef = std::path::PathBuf::from(hedef_str);
            if hedef.exists() || std::fs::rename(&dp, &hedef).is_ok() {
                core::yikim_log(format!("YIKIM bağımlılığı etkinleştirildi: {}", m.name));
                continue;
            }
        }
        core::yikim_log(format!("YIKIM bağımlılığı eksik, kuruluyor: {}", m.name));
        match repos::install_mod_into(handle, "modrinth", &m.id, None, inst, &mods_dir).await {
            Ok(file) => core::yikim_log(format!("YIKIM bağımlılığı kuruldu: {file}")),
            Err(e) => core::yikim_log(format!("YIKIM bağımlılığı kurulamadı ({}): {e}", m.name)),
        }
    }
}

// ---------- Mod paketi tamamlama (mevcut kurulumlar yeni modları otomatik alır) ----------

/// Dosya adı/slug karşılaştırması için normalize: '-', '_', '.' atılır, küçük harf.
pub(crate) fn mod_key_norm(s: &str) -> String {
    crate::modpacks::mod_key_norm(s)
}

/// Jar'ın fabric.mod.json içindeki "id" alanı (varlık tespitinde ikinci kanıt).
pub(crate) fn jar_mod_id(path: &std::path::Path) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    let mut zip = zip::ZipArchive::new(file).ok()?;
    let mut entry = zip.by_name("fabric.mod.json").ok()?;
    let mut text = String::new();
    std::io::Read::read_to_string(&mut entry, &mut text).ok()?;
    let js: serde_json::Value = serde_json::from_str(&text).ok()?;
    js.get("id").and_then(|v| v.as_str()).map(|s| s.to_string())
}

/// Mevcut KURULUMDA standart paketin eksik modlarını tamamla ve emekli modları ayır.
/// Her başlatmada çalışır: paket listesine yeni eklenen mod (ör. ukulib) eski
/// kurulumlara da otomatik düşer; listeden emekliye ayrılan modlar retired_mods/'a taşınır.
/// Dönüş: kurulan mod sayısı.
pub async fn complete_standard_mods(handle: &AppHandle, inst: &Instance) -> u32 {
    let mods_dir = inst.mods_dir();
    // 1) envanter: normalize dosya adları + fabric id'ler
    let mut present: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut names: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&mods_dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.ends_with(".jar") && !name.ends_with(".jar.disabled") {
                continue;
            }
            let base = name
                .trim_end_matches(".disabled")
                .trim_end_matches(".jar")
                .to_string();
            present.insert(mod_key_norm(&base));
            // fabric mod ID — okunamazsa dosya adı eşleşmesi zaten yukarıda eklendi
            if let Some(id) = jar_mod_id(&e.path()) {
                present.insert(mod_key_norm(&id));
            }
            names.push(name);
        }
    }
    // HATA AYIKLAMA: envanterin ne bulduğunu yaz — tekrar kurma sorununu izleriz
    core::yikim_log(format!(
        "paket envanteri: {} dosya, {} benzersiz anahtar",
        names.len(),
        present.len()
    ));
    // 2) eksikleri kur (varsayılan kapalı modlar .jar.disabled olarak kurulur)
    // NOT: slug yerine hem slug hem dosya-adı önekiyle kontrol — çünkü dosya adları
    // "sodium-fabric-0.6.13-mc1.21.11" gibi sürüm ekleri taşır ve birebir slug
    // eşleşmesi yapılamaz. Öneki normalize edip karşılaştır.
    let mut added = 0u32;
    for m in modpacks::standard_mods() {
        let slug_norm = mod_key_norm(&m.slug);
        // yöntem 1: fabric id veya dosya adı normalize birebir eşleşir
        if present.contains(&slug_norm) {
            continue;
        }
        // yöntem 2: dosya adı öneki slug'ı İÇERİR (ör: "sodiumfabric..." starts_with "sodium")
        let found_by_prefix = names.iter().any(|n| {
            let base = n
                .trim_end_matches(".disabled")
                .trim_end_matches(".jar");
            let bn = mod_key_norm(base);
            bn.starts_with(&slug_norm) || slug_norm.starts_with(&bn.split(|c: char| c.is_ascii_digit()).next().unwrap_or(""))
        });
        if found_by_prefix {
            continue; // kurulu — kullanıcı tercihi bozulmaz
        }
        core::yikim_log(format!("paket eksik: {} (slug={}, anahtar={})", m.name, m.slug, slug_norm));
        core::kurulum_log(
            handle,
            &inst.id,
            format!("Yeni sürümlü modlar indiriliyor: {}", m.name),
        );
        match repos::install_mod_into(handle, "modrinth", &m.id, None, inst, &mods_dir).await {
            Ok(file) => {
                if !m.enabled_by_default {
                    let from = mods_dir.join(&file);
                    let to = mods_dir.join(format!("{file}.disabled"));
                    let _ = std::fs::rename(&from, &to);
                }
                added += 1;
                core::yikim_log(format!(
                    "paket tamamlandı: {} kuruldu ({})",
                    m.name,
                    if m.enabled_by_default { "açık" } else { "kapalı" }
                ));
                present.insert(slug_norm);
            }
            Err(e) => core::yikim_log(format!("paket tamamlama atlandı ({}): {e}", m.name)),
        }
    }
    // 3) emekli modları ayır (silme yok — retired_mods/ klasörüne taşı)
    let retired = crate::yikim_mod::emekli_modlari_ayir(inst);
    if added > 0 || retired > 0 {
        core::yikim_log(format!(
            "mod paketi güncellendi: {} kuruldu, {} emekliye ayrıldı",
            added, retired
        ));
    }
    added
}

#[tauri::command]
pub async fn cmd_delete_instance(id: String) -> Result<(), String> {
    instances::delete(&id)
}

#[tauri::command]
pub async fn cmd_rename_instance(id: String, name: String) -> Result<Instance, String> {
    instances::update(&id, |i| i.name = name)
}

#[tauri::command]
pub async fn cmd_duplicate_instance(id: String) -> Result<Instance, String> {
    instances::duplicate(&id)
}

#[tauri::command]
pub async fn cmd_get_instance(id: String) -> Result<Instance, String> {
    Instance::load(&id).ok_or_else(|| "kurulum bulunamadı".into())
}

#[tauri::command]
pub async fn cmd_set_instance_icon(id: String, icon: String) -> Result<Instance, String> {
    instances::update(&id, |i| i.icon = icon)
}

/// Kapak fotoğrafını kaldır.
#[tauri::command]
pub async fn cmd_set_instance_cover(id: String, cover: Option<String>) -> Result<Instance, String> {
    instances::update(&id, |i| i.cover = cover)
}

/// Dosya seçici: kurulum ikonu (png/jpg/ico/webp).
#[tauri::command]
pub async fn cmd_pick_instance_icon(app: AppHandle, instance_id: String) -> Result<Instance, String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = std::sync::mpsc::channel::<Option<String>>();
    app.dialog()
        .file()
        .set_title("Kurulum ikonu seç")
        .add_filter("Görsel", &["png", "jpg", "jpeg", "webp", "ico"])
        .pick_file(move |path| {
            let _ = tx.send(path.map(|p| p.to_string()));
        });
    let picked = rx.recv().ok().flatten().ok_or("seçim iptal edildi")?;
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    let dest = core::ensure_subdir(&inst.dir(), "media").join("icon.png");
    copy_image_to(&picked, &dest, 256)?;
    instances::update(&instance_id, |i| i.icon = dest.to_string_lossy().to_string())
}

/// Dosya seçici: kurulum kapak fotoğrafı.
#[tauri::command]
pub async fn cmd_pick_instance_cover(app: AppHandle, instance_id: String) -> Result<Instance, String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = std::sync::mpsc::channel::<Option<String>>();
    app.dialog()
        .file()
        .set_title("Kapak seç (PNG/JPG/GIF/MP4)")
        .add_filter("Görsel & Video", &["png", "jpg", "jpeg", "webp", "gif", "mp4", "webm"])
        .pick_file(move |path| {
            let _ = tx.send(path.map(|p| p.to_string()));
        });
    let picked = rx.recv().ok().flatten().ok_or("seçim iptal edildi")?;
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    let lower = picked.to_lowercase();
    let is_video = lower.ends_with(".mp4") || lower.ends_with(".webm");
    let is_gif = lower.ends_with(".gif");
    if is_video || is_gif {
        // Animasyonlu kapak: dosyayı olduğu gibi kopyala (dönüştürme YOK — animasyon korunur)
        let ext = if is_video { "mp4" } else { "gif" };
        let dest = core::ensure_subdir(&inst.dir(), "media").join(format!("cover.{}", ext));
        std::fs::copy(&picked, &dest).map_err(|e| format!("kapak kopyalanamadı: {e}"))?;
        instances::update(&instance_id, |i| i.cover = Some(dest.to_string_lossy().to_string()))
    } else {
        // Statik görsel: mevcut akış (JPG'ye dönüştür + optimize)
        let dest = core::ensure_subdir(&inst.dir(), "media").join("cover.jpg");
        copy_image_to(&picked, &dest, 1280)?;
        instances::update(&instance_id, |i| i.cover = Some(dest.to_string_lossy().to_string()))
    }
}

/// Sahne arka planı için kullanıcının kendi fotoğrafını seç (herkes için açık).
/// Dosya <app>/sahne/kaynak.<ext> altına OLDUĞU GİBİ kopyalanır (kalite düşmez);
/// kullanıcı ardından kırpma penceresinde istediği bölgeyi seçer.
#[tauri::command]
pub async fn cmd_pick_scene_image(app: AppHandle) -> Result<YikimConfig, String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = std::sync::mpsc::channel::<Option<String>>();
    app.dialog()
        .file()
        .set_title("Sahne fotoğrafı seç (PNG/JPG)")
        .add_filter("Görsel", &["png", "jpg", "jpeg", "webp"])
        .pick_file(move |path| {
            let _ = tx.send(path.map(|p| p.to_string()));
        });
    let picked = rx.recv().ok().flatten().ok_or("seçim iptal edildi")?;
    let ext = std::path::Path::new(&picked)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp"))
        .unwrap_or_else(|| "png".into());
    // KALİTE: yeniden sıkıştırma/yeniden boyutlandırma YOK — dosya birebir kopyalanır.
    let dest = crate::core::ensure_subdir(&crate::core::app_dir(), "sahne").join(format!("kaynak.{}", ext));
    std::fs::copy(&picked, &dest).map_err(|e| format!("fotoğraf kopyalanamadı: {e}"))?;
    let mut cfg = YikimConfig::load_or_default();
    cfg.sahne_arka_kaynak = Some(dest.to_string_lossy().to_string());
    cfg.save()?;
    Ok(cfg)
}

/// Seçilen bölgeyi kaynak fotoğraftan tam çözünürlükte kes → ozel-arka.png.
/// Kırpma Rust'ta yapılır: tarayıcı canvas'ı asset protokolünde "tainted"
/// olduğu için oradan piksel okumak güvenilir değildi.
#[tauri::command]
pub async fn cmd_crop_scene_image(x: u32, y: u32, w: u32, h: u32) -> Result<YikimConfig, String> {
    let mut cfg = YikimConfig::load_or_default();
    let kaynak = cfg
        .sahne_arka_kaynak
        .clone()
        .ok_or_else(|| "önce bir fotoğraf seç".to_string())?;
    // EXIF yönü: tarayıcı fotoğrafı yönüne göre döndürüp gösterir, ancak
    // `image::open` ham piksel matrisini olduğu gibi okur. Telefonların dikey
    // çekimlerinde (EXIF 6/8) bu yüzden yanlış bölge kesiliyordu. Kırpmadan
    // ÖNCE yönü uygula ki seçim koordinatları tarayıcıdaki görüntüyle birebir
    // örtüşsün.
    let mut okuyucu = image::ImageReader::open(&kaynak)
        .map_err(|e| format!("fotoğraf açılamadı: {e}"))?
        .with_guessed_format()
        .map_err(|e| format!("fotoğraf okunamadı: {e}"))?;
    let mut cozucu = okuyucu
        .into_decoder()
        .map_err(|e| format!("fotoğraf açılamadı: {e}"))?;
    let yon = cozucu
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(cozucu)
        .map_err(|e| format!("fotoğraf açılamadı: {e}"))?;
    img.apply_orientation(yon);
    let (iw, ih) = (img.width(), img.height());
    if iw == 0 || ih == 0 {
        return Err("fotoğraf boş".into());
    }
    // Sınırları kırp: seçim her zaman fotoğrafın içinde kalır.
    let x = x.min(iw.saturating_sub(1));
    let y = y.min(ih.saturating_sub(1));
    let w = w.clamp(1, iw - x);
    let h = h.clamp(1, ih - y);
    let kirp = img.crop_imm(x, y, w, h);
    let dest = crate::core::ensure_subdir(&crate::core::app_dir(), "sahne").join("ozel-arka.png");
    kirp.save_with_format(&dest, image::ImageFormat::Png)
        .map_err(|e| format!("kaydedilemedi: {e}"))?;
    cfg.sahne_arka = "ozel".into();
    cfg.sahne_arka_elle = true;
    cfg.sahne_arka_ozel = Some(dest.to_string_lossy().to_string());
    cfg.save()?;
    Ok(cfg)
}

/// Sahne fotoğrafını kaldır → piksel manzaralardan birine dön.
#[tauri::command]
pub async fn cmd_clear_scene_image() -> Result<YikimConfig, String> {
    let mut cfg = YikimConfig::load_or_default();
    if let Some(p) = cfg.sahne_arka_ozel.take() {
        let _ = std::fs::remove_file(p);
    }
    cfg.sahne_arka_ozel = None;
    if cfg.sahne_arka == "ozel" {
        cfg.sahne_arka = "kiraz".into();
    }
    cfg.save()?;
    Ok(cfg)
}

/// Paket logosunu (URL) kurulum klasörüne media/icon.png (256px) olarak indir;
/// ayrıca kart kapağı media/cover.png (960px) üretir. (ikon yolu, kapak yolu) döner.
async fn download_pack_icon(
    url: &str,
    inst_dir: &std::path::Path,
) -> Result<(String, String), String> {
    let resp = crate::core::http_client()
        .get(url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
    let media = core::ensure_subdir(inst_dir, "media");
    let ikon = if img.width().max(img.height()) > 256 {
        img.resize(256, 256, image::imageops::FilterType::Lanczos3)
    } else {
        img.clone()
    };
    let icon_dest = media.join("icon.png");
    ikon.save_with_format(&icon_dest, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    // Kapak: kart arka planı için daha büyük kopya (küçük ikon bulanık kalmasın).
    let kapak = if img.width().max(img.height()) > 960 {
        img.resize(960, 960, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    let cover_dest = media.join("cover.png");
    kapak.save_with_format(&cover_dest, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok((
        icon_dest.to_string_lossy().to_string(),
        cover_dest.to_string_lossy().to_string(),
    ))
}

/// Görseli hedefe kopyala; jpg/png dışıysa PNG'ye çevir, max_side üstü yeniden boyutlandır.
fn copy_image_to(src: &str, dest: &std::path::Path, max_side: u32) -> Result<(), String> {
    let img = image::open(src).map_err(|e| format!("görsel açılamadı: {e}"))?;
    let img = if img.width().max(img.height()) > max_side {
        img.resize(max_side, max_side, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if dest.extension().map(|x| x == "jpg").unwrap_or(false) {
        img.to_rgb8()
            .save_with_format(dest, image::ImageFormat::Jpeg)
            .map_err(|e| e.to_string())?;
    } else {
        img.save_with_format(dest, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Modlar sekmesi için: jar dosya adlarından Modrinth logo URL'leri çöz.
/// `instance_id` verilirse jar'ların SHA-1'i ile Modrinth'te kesin eşleşme
/// aranır (dosya adı ne olursa olsun doğru ikon) ve sonuç önbelleğe yazılır.
#[tauri::command]
pub async fn cmd_resolve_mod_icons(
    filenames: Vec<String>,
    instance_id: Option<String>,
) -> Result<std::collections::HashMap<String, String>, String> {
    let mods_dir = instance_id
        .as_deref()
        .and_then(|id| Instance::load(id))
        .map(|inst| inst.mods_dir());
    Ok(repos::resolve_mod_icon_urls_for(&filenames, mods_dir.as_deref()).await)
}

/// Kurulumdaki modların güncellemelerini Modrinth'ten sor (hash ile).
#[tauri::command]
pub async fn cmd_check_mod_updates(instance_id: String) -> Result<Vec<repos::ModGuncelleme>, String> {
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    Ok(repos::mod_guncellemeleri(&inst).await)
}

/// Tek tıkla güncelleme: yeni sürümü indirir, eski jar'ı siler.
#[tauri::command]
pub async fn cmd_update_mod(
    handle: AppHandle,
    instance_id: String,
    filename: String,
    url: String,
    yeni_ad: String,
) -> Result<String, String> {
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    core::kurulum_log(
        &handle,
        &inst.id,
        format!("Yeni sürümlü modlar indiriliyor: {filename}"),
    );
    repos::mod_guncelle(&inst, &filename, &url, &yeni_ad).await
}

/// TÜM modları güncelle (tek tık): önce güncelleme listesini Modrinth'ten
/// alır, sonra sırayla uygular. Her adım için `mod-duello` olayı yayınlanır
/// (kullanıcı "3/12 güncelleniyor..." görür). Bir mod hata verirse diğerleri
/// yine denenir; sonuçta kaç tanesinin başarıldığı döner.
#[tauri::command]
pub async fn cmd_update_all_mods(handle: AppHandle, instance_id: String) -> Result<serde_json::Value, String> {
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    let liste = repos::mod_guncellemeleri(&inst).await;
    if liste.is_empty() {
        return Ok(serde_json::json!({ "toplam": 0, "basarili": 0, "hata": 0, "bos": true }));
    }

    let toplam = liste.len();
    core::kurulum_log(
        &handle,
        &inst.id,
        format!("Yeni sürümlü modlar indiriliyor ({toplam} mod)"),
    );
    let mut basarili = 0usize;
    let mut hatalar: Vec<serde_json::Value> = Vec::new();
    // Aynı hedef dosya adına giden birden fazla eski jar olabilir (ör. mods
    // klasöründe iki sürüm birden kalmışsa): ilki yeni sürümü kurar, sonrakiler
    // yalnızca eski kopyayı siler; yeni sürümün üzerine tekrar yazılmaz.
    let mut kurulanlar: std::collections::HashSet<String> = std::collections::HashSet::new();

    for (i, g) in liste.iter().enumerate() {
        // Her adımda arayüzü tazele: "3/12 güncelleniyor… sodium"
        let _ = handle.emit(
            "mod-updates-progress",
            &serde_json::json!({
                "instance_id": inst.id,
                "done": i,
                "total": toplam,
                "current": g.filename,
                "surum": g.surum,
            }),
        );
        let hedef_ad = repos::guncelleme_hedef_ad(&g.filename, &g.yeni_ad);
        let sonuc = if kurulanlar.contains(&hedef_ad) {
            repos::mod_eski_kopyayi_guncelle(&inst, &g.filename).map(|()| hedef_ad.clone())
        } else {
            repos::mod_guncelle(&inst, &g.filename, &g.url, &g.yeni_ad).await
        };
        match sonuc {
            Ok(yeni) => {
                kurulanlar.insert(yeni.clone());
                basarili += 1;
                crate::core::yikim_log(format!("tümü güncellendi: {} → {yeni}", g.filename));
            }
            Err(e) => {
                hatalar.push(serde_json::json!({ "mod": g.filename, "hata": e }));
            }
        }
    }
    let _ = handle.emit(
        "mod-updates-progress",
        &serde_json::json!({
            "instance_id": inst.id,
            "done": toplam,
            "total": toplam,
            "current": "",
            "bitti": true,
        }),
    );

    Ok(serde_json::json!({
        "toplam": toplam,
        "basarili": basarili,
        "hata": hatalar.len(),
        "hatalar": hatalar,
        "bos": false,
    }))
}

#[tauri::command]
pub async fn cmd_set_instance_java_preset(id: String, preset_id: String) -> Result<Instance, String> {
    instances::update(&id, |i| i.java_preset_id = preset_id)
}

#[tauri::command]
pub async fn cmd_set_instance_ram(id: String, ram_mb: u32) -> Result<Instance, String> {
    instances::update(&id, |i| {
        i.ram_mb = ram_mb.clamp(1024, 32768);
        // preset arg'ları {ram_mb} kullanıyor; anında yeniden yazmaya gerek yok
    })
}

/// "Özel" preset (v0.3.15): oyuncu chunk mesafesi + JVM argümanlarını kendisi
/// yazar. Launcher clamp yamaz — yazılan geçer (boş değer = alanı kapat).
#[tauri::command]
pub async fn cmd_set_instance_custom(
    id: String,
    view_distance: Option<u32>,
    custom_vm_args: Option<String>,
) -> Result<Instance, String> {
    instances::update(&id, |i| {
        i.view_distance = view_distance;
        i.custom_vm_args = custom_vm_args
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
    })
}

// ---------- preset & standart modlar ----------

#[tauri::command]
pub async fn cmd_list_java_arg_presets() -> Result<Vec<modpacks::JavaPreset>, String> {
    Ok(modpacks::java_presets())
}

#[tauri::command]
pub async fn cmd_list_standard_mods() -> Result<Vec<modpacks::StandardMod>, String> {
    Ok(modpacks::standard_mods())
}

#[tauri::command]
pub async fn cmd_list_versions() -> Result<serde_json::Value, String> {
    // Manifest tam sürüm listesini verir: release + snapshot + eski sürümler
    // (ara sürümler de burada; bir sürüm release etiketi taşımasa da indirilebilir).
    let tum = launcher::list_all_versions().await.unwrap_or_default();
    let release = launcher::list_release_versions().await.unwrap_or_default();
    let featured = modpacks::featured_versions();
    // featured hep listede olsun (çevrimdışı/boş manifest durumunda da)
    let mut all: Vec<String> = tum;
    for f in &featured {
        if !all.contains(f) {
            all.push(f.clone());
        }
    }
    Ok(serde_json::json!({
        "featured": featured,
        "all": all,
        "releases": release,
    }))
}

// ---------- mod yönetimi ----------

#[derive(Serialize)]
pub struct UiMod {
    pub filename: String,
    pub enabled: bool,
    pub size: u64,
    pub modified: i64,
}

#[tauri::command]
pub async fn cmd_list_mods(instance_id: String) -> Result<Vec<UiMod>, String> {
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    let mut out = Vec::new();
    let scan = |dir: &std::path::Path, enabled: bool| -> Vec<UiMod> {
        let mut v = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.extension().map(|x| x == "jar").unwrap_or(false) {
                    let meta = e.metadata().ok();
                    v.push(UiMod {
                        filename: e.file_name().to_string_lossy().to_string(),
                        enabled,
                        size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
                        modified: meta
                            .as_ref()
                            .and_then(|m| m.modified().ok())
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .map(|d| d.as_millis() as i64)
                            .unwrap_or(0),
                    });
                }
            }
        }
        v
    };
    // aktif modlar + TEK kapalı mekanizması: mods/<ad>.jar.disabled (oyun içi köprüyle birebir)
    out.extend(scan(&inst.mods_dir(), true));
    if let Ok(entries) = std::fs::read_dir(inst.mods_dir()) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.ends_with(".jar.disabled") {
                continue;
            }
            let meta = e.metadata().ok();
            out.push(UiMod {
                filename: name,
                enabled: false,
                size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
                modified: meta
                    .as_ref()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0),
            });
        }
    }
    // eski yerleşim kalıntısı (disabled_mods/) — geçiş süpürmesi taşımadan önce açılırsa
    out.extend(scan(&inst.dir().join("disabled_mods"), false));
    out.sort_by(|a, b| a.filename.cmp(&b.filename));
    Ok(out)
}

/// Eski `disabled_mods/` klasörünü TEK mekanizmaya taşır: `mods/<ad>.jar.disabled`.
/// Böylece oyun içi mod listesi launcher'dan kapatılan modları da gösterir.
pub fn migrate_disabled_mods(inst: &Instance) {
    let legacy = inst.dir().join("disabled_mods");
    let Ok(entries) = std::fs::read_dir(&legacy) else { return };
    let mut moved = 0usize;
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.ends_with(".jar") {
            continue;
        }
        let target = inst.mods_dir().join(format!("{name}.disabled"));
        if target.exists() {
            continue;
        }
        if std::fs::rename(e.path(), &target).is_ok() {
            moved += 1;
        }
    }
    if moved > 0 {
        core::yikim_log(format!(
            "{moved} kapalı mod tek düzene taşındı (mods/*.jar.disabled — oyun içi listede görünür)"
        ));
    }
}

/// Oyun içi mod listesi için ikon manifesti: `.yikim/mod-icons.txt` (dosyaAdı<TAB>url)
/// VE ikon PNG'leri önceden `.yikim/icons/` altına iner. Mod oyun içinde AĞ KULLANMAZ;
/// yalnızca yerel dosyadan doku kurar — bozuk/eksik ikon durumu kökten ortadan kalkar.
/// YIKIM çekirdeğinin ikonu data: URI'dir ve atlanır — mod kendi "Y" rozetini çizer.
pub async fn write_mod_icons(inst: &Instance) {
    let mut filenames: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(inst.mods_dir()) {
        for e in entries.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.ends_with(".jar") || n.ends_with(".jar.disabled") {
                filenames.push(n);
            }
        }
    }
    if filenames.is_empty() {
        return;
    }
    let icons = repos::resolve_mod_icon_urls(&filenames).await;
    let dir = inst.dir().join(".yikim");
    let icons_dir = dir.join("icons");
    let _ = std::fs::create_dir_all(&icons_dir);
    let mut manifest = String::new();
    let mut jobs = Vec::new();
    for (name, url) in &icons {
        if url.starts_with("data:") {
            continue;
        }
        manifest.push_str(name);
        manifest.push('\t');
        manifest.push_str(url);
        manifest.push('\n');
        // PNG'yi önden indir (mod ile aynı dosya adı şablonu: java-hash-uzunluk.png) — paralel.
        // DİKKAT: Modrinth ikonları sık sık .webp gelir; modun NativeImage'ı yalnız PNG okur.
        // Bu yüzden indirilen her görsel PNG'ye ÇEVRİLİR ve ancak PNG sihirli baytalarıyla
        // cache geçerli sayılır (eski webp-content cache yeniden indirilir).
        let url = url.clone();
        let icons_dir = icons_dir.clone();
        jobs.push(tokio::spawn(async move {
            download_icon_png(&url, &icons_dir).await;
        }));
    }
    for j in jobs {
        let _ = j.await;
    }
    let _ = std::fs::write(dir.join("mod-icons.txt"), manifest);
    core::yikim_log("mod ikonları hazır (.yikim/mod-icons.txt + icons/)".into());
}

/// Tek icon indirir: webp/gif/jpeg → PNG çevirir, modun hash şablonuyla `.yikim/icons/`'a yazar.
/// Catalog arama sonuçlarının ikonları da bununla iner (mod ağa dokunmaz, yerelden okur).
pub async fn download_icon_png(url: &str, icons_dir: &std::path::Path) {
    let file = icons_dir.join(icon_cache_name(url));
    let cached_ok = std::fs::read(&file)
        .ok()
        .and_then(|b| b.first_chunk::<8>().map(|m| m[..] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]))
        .unwrap_or(false);
    if cached_ok {
        return;
    }
    let Ok(resp) = crate::core::http_client().get(url).send().await else { return };
    if !resp.status().is_success() {
        return;
    }
    let Ok(bytes) = resp.bytes().await else { return };
    // WebP/GIF/JPEG → PNG (mod tarafı yalnız PNG decode eder)
    let img = match image::load_from_memory(&bytes) {
        Ok(img) => img,
        Err(_) => return,
    };
    let mut png = Vec::new();
    if img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).is_err() {
        return;
    }
    let _ = std::fs::write(&file, &png);
}

/// Java `String.hashCode()` — mod aynı karmayı üretir, dosya adları birebir eşleşir.
fn java_hash(s: &str) -> i32 {
    let mut h: i32 = 0;
    for b in s.as_bytes() {
        h = h.wrapping_mul(31).wrapping_add(*b as i32);
    }
    h
}

/// Modun (YikimIcons) cache dosya adı şablonu: toHexString(hash) + "-" + toHexString(len) + ".png"
fn icon_cache_name(url: &str) -> String {
    format!("{:x}-{:x}.png", java_hash(url) as u32, url.len())
}

#[tauri::command]
pub async fn cmd_toggle_mod(instance_id: String, filename: String, enabled: bool) -> Result<(), String> {
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    // TEK mekanizma: mods/<ad>.jar ↔ mods/<ad>.jar.disabled
    // filename UI'dan gelir: "ad.jar" (açık) veya "ad.jar.disabled" (kapalı)
    // ÖNCE .jar.disabled, SONRA .jar suffix'ini temizle → base = "ad" (uzantısız)
    let base = filename
        .strip_suffix(".jar.disabled")
        .or_else(|| filename.strip_suffix(".jar"))
        .or_else(|| filename.strip_suffix(".disabled"))
        .map(str::to_string)
        .unwrap_or_else(|| filename.clone());
    let mods = inst.mods_dir();
    let active_path = mods.join(format!("{base}.jar"));
    let disabled_path = mods.join(format!("{base}.jar.disabled"));
    let (from, to) = if enabled {
        (disabled_path, active_path)
    } else {
        (active_path, disabled_path)
    };
    if from.exists() {
        std::fs::rename(&from, &to).map_err(|e| e.to_string())?;
        return Ok(());
    }
    // eski yerleşim: disabled_mods klasöründen doğrudan mods/'a taşı
    if enabled {
        let legacy = inst.dir().join("disabled_mods").join(format!("{base}.jar"));
        if legacy.exists() {
            std::fs::rename(&legacy, &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn cmd_delete_mod(instance_id: String, filename: String) -> Result<(), String> {
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    let base = filename
        .strip_suffix(".disabled")
        .map(str::to_string)
        .unwrap_or_else(|| filename.clone());
    for p in [
        inst.mods_dir().join(&filename),
        inst.mods_dir().join(format!("{base}.jar.disabled")),
        inst.dir().join("disabled_mods").join(&filename),
        inst.dir().join("disabled_mods").join(format!("{base}.jar")),
    ] {
        if p.exists() {
            std::fs::remove_file(&p).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn cmd_open_mods_folder(instance_id: String) -> Result<(), String> {
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    open::that(inst.mods_dir()).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn cmd_open_instance_folder(instance_id: String) -> Result<(), String> {
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    open::that(inst.dir()).map_err(|e| e.to_string())
}

// ---------- içerik: doku paketi / shader / dünya ----------

/// İçerik türü → kurulum alt klasörü.
fn content_dir(inst: &Instance, kind: &str) -> Result<std::path::PathBuf, String> {
    match kind {
        "resourcepacks" => Ok(inst.dir().join("resourcepacks")),
        "shaderpacks" => Ok(inst.dir().join("shaderpacks")),
        "saves" => Ok(inst.dir().join("saves")),
        _ => Err("geçersiz içerik türü".into()),
    }
}

#[derive(Serialize)]
pub struct UiContentFile {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: i64,
    /// Dünyalar için kapak: <dünya>/icon.png (Minecraft bu dosyayı kendi kaydeder).
    pub icon: Option<String>,
}

/// Kurulumun içerik dosyalarını listele (doku paketi / shader / dünya).
#[tauri::command]
pub async fn cmd_list_content_files(
    instance_id: String,
    kind: String,
) -> Result<Vec<UiContentFile>, String> {
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    let dir = content_dir(&inst, &kind)?;
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let is_dir = p.is_dir();
            // resourcepacks/shaderpacks → zip dosyaları; saves → klasörler (level.dat'lı)
            match kind.as_str() {
                "saves" => {
                    if !is_dir || !p.join("level.dat").exists() {
                        continue;
                    }
                }
                _ => {
                    if is_dir || !p.extension().map(|x| x == "zip").unwrap_or(false) {
                        continue;
                    }
                }
            }
            let meta = e.metadata().ok();
            let icon: Option<String> = match kind.as_str() {
                // dünya kapağı: Minecraft'ın kendi kaydettiği icon.png
                "saves" => {
                    if p.join("icon.png").is_file() {
                        Some(p.join("icon.png").to_string_lossy().to_string())
                    } else {
                        None
                    }
                }
                // doku/shader: zip kökündeki pack.png (yoksa kökteki ilk png) →
                // gizli önbellek dosyasına çıkarılıp gösterilir
                "resourcepacks" | "shaderpacks" => {
                    let raw = dir.join(format!(".yikim-icon-{}.png", name));
                    if !raw.exists() {
                        try_extract_pack_icon(&p, &raw);
                    }
                    raw.exists().then(|| raw.to_string_lossy().to_string())
                }
                _ => None,
            };
            out.push(UiContentFile {
                name,
                is_dir,
                size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
                modified: meta
                    .as_ref()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0),
                icon,
            });
        }
    }
    Ok(out)
}

/// Doku/shader zip'inin kökü kendi kapak resmini taşıyorsa (pack.png ya da
/// iç kökteki ilk png) söylenen yola çıkarır. Hata — sessizce yutulur.
fn try_extract_pack_icon(zip_path: &std::path::Path, out: &std::path::Path) {
    fn inner(zip_path: &std::path::Path, out: &std::path::Path) -> Result<(), String> {
        use std::io::Read;
        let f = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
        let mut archive = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
        let mut found: Option<usize> = None;
        for i in 0..archive.len() {
            let fname = archive
                .by_index(i)
                .map(|z| z.name().to_string())
                .unwrap_or_default();
            if fname.ends_with('/') {
                continue;
            }
            // kökteki pack.png idealdir; yoksa kök seviyedeki ilk png
            if fname == "pack.png" {
                found = Some(i);
                break;
            }
            // Kök seviyedeki png: byte dilimi yerine karakter güvenli kontrol
            // (çok baytlı UTF-8 ilk karakterde `fname[1..]` panikletirdi).
            if found.is_none() && !fname.contains('/') && fname.to_lowercase().ends_with(".png") {
                found = Some(i);
            }
        }
        let Some(i) = found else {
            return Err("kapak resmi yok".into());
        };
        let mut z = archive.by_index(i).map_err(|e| e.to_string())?;
        let mut buf = Vec::new();
        z.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        std::fs::write(out, buf).map_err(|e| e.to_string())?;
        Ok(())
    }
    let _ = inner(zip_path, out);
}

/// İçerik dosyası ekle: zip seç (doku/shader) veya klasör seç (dünya) → kurulum klasörüne kopyala.
#[tauri::command]
pub async fn cmd_add_content_file(
    app: AppHandle,
    instance_id: String,
    kind: String,
) -> Result<(), String> {
    use tauri_plugin_dialog::DialogExt;
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    let dir = content_dir(&inst, &kind)?;
    let _ = std::fs::create_dir_all(&dir);
    let is_world = kind == "saves";
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let d = app.dialog().file();
        let d = if is_world {
            d.add_filter("Minecraft Dünyası (klasör)", &[])
        } else {
            d.add_filter("Paket (.zip)", &["zip"])
        };
        if is_world {
            d.blocking_pick_folder()
        } else {
            d.blocking_pick_file()
        }
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(picked) = picked else { return Ok(()) };
    let src = picked.to_string();
    let src_path = std::path::PathBuf::from(&src);
    let file_name = src_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "paket.zip".into());
    let dest = dir.join(&file_name);
    if src_path.is_dir() {
        crate::launcher::copy_dir_recursive(&src_path, &dest)?;
    } else {
        std::fs::copy(&src_path, &dest).map_err(|e| format!("kopyalanamadı: {e}"))?;
    }
    Ok(())
}

/// Hedef klasörde çakışmayan benzersiz bir ad üret ("deneme.zip" → "deneme (2).zip").
fn unique_target_name(dir: &std::path::Path, file_name: &str) -> String {
    let stem = std::path::Path::new(file_name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| file_name.to_string());
    let ext = std::path::Path::new(file_name)
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    let mut name = file_name.to_string();
    let mut n = 2u32;
    while dir.join(&name).exists() {
        name = format!("{} ({}){}", stem, n, ext);
        n += 1;
    }
    name
}

/// Sürükle-bırak: dışarıdan atılan dosyayı kural (mod/doku/shader/dünya/zip-dünya).
/// Sürükleme akışı için cmd_add_content_file'ın (dialoglu) doğrudan bildirim hâli.
#[tauri::command]
pub async fn cmd_add_content_path(
    instance_id: String,
    kind: String,
    path: String,
) -> Result<(), String> {
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    let src = std::path::PathBuf::from(&path);
    if !src.exists() {
        return Err("dosya bulunamadı".into());
    }
    let dir = match kind.as_str() {
        "mods" => inst.dir().join("mods"),
        "resourcepacks" | "shaderpacks" => content_dir(&inst, &kind)?,
        "saves" => inst.dir().join("saves"),
        "saves_zip" => inst.dir().join("saves"),
        _ => return Err("geçersiz içerik türü".into()),
    };
    let _ = std::fs::create_dir_all(&dir);
    match kind.as_str() {
        "saves" => {
            // klasör dünya → doğrudan kopyala (klasör <name>'i hedef)
            let file_name = src
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "Dunya".into());
            let target = dir.join(unique_target_name(&dir, &file_name));
            crate::launcher::copy_dir_recursive(&src, &target)?;
        }
        "saves_zip" => {
            // zip dünya → aç, kök düzleme indir (repos dünya kurulumuyla aynı davranış)
            let file_name = src
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "Dunya".into());
            let target = dir.join(unique_target_name(&dir, &format!("{}.zip", file_name)));
            let dest = target.with_extension(""); // .zip soneksiz klasör adı
            unzip_to_dir(&src, &dest)?;
        }
        _ => {
            // mod / doku / shader → tek dosya kopyası (jar & zip)
            let file_name = src
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "paket.zip".into());
            let dest = dir.join(unique_target_name(&dir, &file_name));
            std::fs::copy(&src, &dest).map_err(|e| format!("kopyalanamadı: {e}"))?;
        }
    }
    Ok(())
}

/// Sürüklenen dosyanın ne olduğunu ayırt et (sürükle-bırak yönlendirmesi).
/// Sonuç: "jar" | "modpack" | "world" | "zip" (belirsiz zip → kullanıcıya sorulur) | "unknown"
#[tauri::command]
pub async fn cmd_route_dropped(path: String) -> Result<String, String> {
    let src = std::path::PathBuf::from(&path);
    if !src.exists() {
        return Err("dosya bulunamadı".into());
    }
    if src.is_dir() {
        return Ok(if src.join("level.dat").exists() {
            "world".into()
        } else {
            "unknown".into()
        });
    }
    let ext = src
        .extension()
        .map(|x| x.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "jar" => return Ok("jar".into()),
        "mrpack" | "yikimpack" => return Ok("modpack".into()),
        "emotecraft" => return Ok("emote".into()),
        "zip" => {
            // içinde ne var? paket indeksleri / dünya verisi
            if let Ok(f) = std::fs::File::open(&src) {
                if let Ok(archive) = zip::ZipArchive::new(f) {
                    let paket = archive.file_names().any(|n| {
                        let n = n.replace('\\', "/");
                        n == "modrinth.index.json"
                            || n == "manifest.json"
                            || n.ends_with("/modrinth.index.json")
                            || n.ends_with("/manifest.json")
                    });
                    if paket {
                        return Ok("modpack".into());
                    }
                    let mut names: Vec<String> = archive
                        .file_names()
                        .take(50)
                        .map(|s| s.to_string())
                        .collect();
                    names.sort();
                    if names.iter().any(|n| n.trim_end_matches('/').ends_with("level.dat")
                        || n.trim_end_matches('/').ends_with("/level.dat")
                        || n == "level.dat")
                    {
                        return Ok("world".into());
                    }
                }
            }
            return Ok("zip".into());
        }
        _ => return Ok("unknown".into()),
    }
}

/// İçerik dosyasını sil (dosya veya klasör).
#[tauri::command]pub async fn cmd_delete_content_file(
    instance_id: String,
    kind: String,
    name: String,
) -> Result<(), String> {
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    let dir = content_dir(&inst, &kind)?;
    // isim kaçışını engelle: tek dosya adı, "." / ".." yok
    if name == "." || name == ".." || core::guvenli_dosya_adi(&name).is_none() {
        return Err("geçersiz dosya adı".into());
    }
    let p = dir.join(&name);
    if p.is_dir() {
        std::fs::remove_dir_all(&p).map_err(|e| e.to_string())
    } else {
        std::fs::remove_file(&p).map_err(|e| e.to_string())
    }
}

/// İçerik klasörünü dosya yöneticisinde aç.
#[tauri::command]
pub async fn cmd_open_content_folder(instance_id: String, kind: String) -> Result<(), String> {
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    let dir = content_dir(&inst, &kind)?;
    let _ = std::fs::create_dir_all(&dir);
    open::that(dir).map_err(|e| e.to_string())
}

// ---------- repos (modrinth / curseforge) ----------

#[tauri::command]
pub async fn cmd_repos_search(
    query: String,
    kind: String,
    versions: Vec<String>,
    loader: String,
    offset: usize,
    limit: usize,
) -> Result<serde_json::Value, String> {
    let (results, cf) = repos::search_all(&query, &kind, &versions, &loader, offset, limit).await?;
    Ok(serde_json::json!({ "results": results, "curseforge": cf }))
}

/// Keşfet açılışı: en çok indirilen mod/paketler (sayfa sayfa).
/// `versions`: hedef kurulumun MC sürümü — verilirse Modrinth sorgusuna
/// zorunlu `versions:` süzgeci olarak eklenir ("mod ekle" akışı).
#[tauri::command]
pub async fn cmd_repos_popular(
    kind: String,
    loader: String,
    versions: Option<Vec<String>>,
    page: Option<usize>,
) -> Result<Vec<repos::RepoSearchResult>, String> {
    let page = page.unwrap_or(0);
    let surumler = versions.unwrap_or_default();
    repos::popular(&kind, &loader, &surumler, page * 24, 24).await
}

/// Keşfet proje sayfası: açıklama/gövde, galeri, bağlantılar, yazar.
#[tauri::command]
pub async fn cmd_repos_project(
    source: String,
    project_id: String,
    kind: String,
) -> Result<repos::RepoProject, String> {
    repos::project_detail(&source, &project_id, &kind).await
}

#[tauri::command]
pub async fn cmd_repos_get_versions(
    source: String,
    project_id: String,
    kind: String,
    loader: String,
    game_version: String,
) -> Result<Vec<repos::RepoVersion>, String> {
    repos::versions_for(&source, &project_id, &kind, &loader, &game_version).await
}

#[tauri::command]
pub async fn cmd_repos_install(
    app: AppHandle,
    instance_id: String,
    source: String,
    project_id: String,
    version_id: Option<String>,
) -> Result<String, String> {
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    repos::install_mod_into(&app, &source, &project_id, version_id.as_deref(), &inst, &inst.mods_dir()).await
}

/// Aynı anda ÇALIŞAN paket kurulumları (aynı paket iki kez başlamasın diye).
/// Anahtar: `modrinth:<project>` / `curseforge:<project>` / `dosya:<tam-yol>`.
/// Kurulum bitince (başarılı ya da hatalı) kilit kalkar.
static KURULUM_KILIDI: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<String>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashSet::new()));

/// Kilit bekçisi: fonksiyon `?` ile erken dönse ya da paniklese bile kilit
/// `Drop` ile bırakılır (elle `kilidi_birak` unutulmaz).
struct KilitBekcisi(String);

impl Drop for KilitBekcisi {
    fn drop(&mut self) {
        if let Ok(mut k) = KURULUM_KILIDI.lock() {
            k.remove(&self.0);
        }
    }
}

fn kilidi_al(anahtar: &str) -> Result<KilitBekcisi, String> {
    let mut k = KURULUM_KILIDI.lock().map_err(|_| "kurulum kilidi kilitli kaldı".to_string())?;
    if !k.insert(anahtar.to_string()) {
        return Err("Bu paket zaten kuruluyor — lütfen bitmesini bekle.".into());
    }
    Ok(KilitBekcisi(anahtar.to_string()))
}

/// Mod paketi kur: yeni instance üretir, paketi açar, dosyaları indirir.
/// Kaynağın (Modrinth/CF) logosunu indirip kurulum ikonu yapar — kartlarda foto görünür.
#[tauri::command]
pub async fn cmd_install_pack_files(
    app: AppHandle,
    source: String,
    project_id: String,
    version_id: String,
    pack_name: String,
    icon: Option<String>,
    icon_url: Option<String>,
) -> Result<Instance, String> {
    let mut inst = Instance {
        // klasör adı = paket adının slug'ı (artık zaman damgası değil)
        id: if pack_name.trim().is_empty() {
            "mod-paketi".into()
        } else {
            crate::instances::slug(pack_name.trim())
        },
        name: if pack_name.trim().is_empty() { "Mod Paketi".into() } else { pack_name },
        icon: icon.unwrap_or_else(|| "\u{1f4e6}".into()),
        source_pack: Some(format!("{source}:{project_id}")),
        source_version_id: if version_id.trim().is_empty() { None } else { Some(version_id.clone()) },
        ..Default::default()
    };
    // aynı paket aynı anda iki kez kurulmasın (farklı paketler serbest)
    let kilit = format!("{source}:{project_id}");
    let _kilit_bekcisi = kilidi_al(&kilit)?;
    // önce dizinleri oluştur ki installer yazabilsin
    instances::create(inst.clone())?;
    // paket logosunu media/icon.png'ye indir (aranabilirse)
    if let Some(url) = icon_url.as_deref().filter(|s| !s.is_empty()) {
        match download_pack_icon(url, &inst.dir()).await {
            Ok((p, kapak)) => {
                inst.icon = p;
                if inst.cover.is_none() {
                    inst.cover = Some(kapak);
                }
            }
            Err(e) => core::yikim_log(format!("paket ikonu indirilemedi: {e}")),
        }
    }
    let kimlik = inst.id.clone();
    // Launcher penceresi oyunun arkasındayken/minimize iken Windows ön
    // plandaki sürece (oyun) daha fazla CPU dilimi veriyor → kurulum "aşırı
    // yavaşlıyor"du. Kurulum boyunca süreci öne çıkar (RAIR: hatta/erken
    // dönüşte de geri alınır).
    let _oncelik = core::OncelikMuafiyeti::yukselt();
    let sonuc = async {
        let t_toplam = std::time::Instant::now();
        let t_paket = std::time::Instant::now();
        let paket = repos::install_modpack(&app, &kimlik, &source, &project_id, &version_id, &mut inst).await;
        let paket_sn = t_paket.elapsed().as_secs_f64();
        if let Err(e) = &paket {
            core::yikim_log(format!("paket kurulumu durdu ({paket_sn:.1} sn): {e}"));
        }
        match paket {
            Ok(()) => {
                // Yükleyici profili + oyun dosyaları + Java + YIKIM modu — adım adım
                // canlı ilerleme (pack-step olayları). "Yarım kalmış gibi" hissinin
                // nedeni buydu: paket açıldıktan sonra sessizce uzun indirmeler
                // sürdürüyordu ve kullanıcı hiçbir ilerleme görmeden bekliyordu.
                let t_hazirla = std::time::Instant::now();
                let hazir = paket_sonrasi_hazirla(&app, &kimlik, &mut inst).await;
                let hazir_sn = t_hazirla.elapsed().as_secs_f64();
                if let Err(e) = hazir {
                    core::yikim_log(format!("kurulum hazırlığı durdu ({hazir_sn:.1} sn): {e}"));
                    let _ = repos::pack_adim_k(
                        &app,
                        &kimlik,
                        repos::ADIM_SURUM,
                        "hata",
                        0,
                        0,
                        &format!("kurulum hazırlığı durdu: {e}"),
                    );
                    inst.save().ok();
                    return Err(e);
                }
                inst.save()?;
                // ÖLÇÜM (tek satır — log spam'i değil): kurulumun nerede zaman
                // geçtiğini görmek için. Arka planda yavaşlama şikâyetinde
                // bu satır hangi adımın uzadığını söyler.
                core::yikim_log(format!(
                    "paket kurulumu tamam: {} — paket {paket_sn:.1} sn + hazırlık {hazir_sn:.1} sn (toplam {:.1} sn)",
                    inst.name,
                    t_toplam.elapsed().as_secs_f64()
                ));
                // Paket hazır: arayüz kendi kurulumunun LOG sayfasını açsın.
                let _ = app.emit(
                    "pack-hazir",
                    &serde_json::json!({ "instance_id": inst.id, "ad": inst.name }),
                );
                Ok(inst.clone())
            }
            Err(e) => {
                let _ = instances::delete(&inst.id);
                Err(e)
            }
        }
    }
    .await;
    sonuc
}

/// Kurulu bir mod paketini yeni bir sürüme güncelle (yeni kurulum AÇMAZ).
///
/// Explore sayfası "sürüm karşılaştır" akışının arka ucu: kayıtlı
/// `source_version_id` istenen sürümle aynıysa bu komut hiç çağrılmaz
/// (doğrudan açılır). Farklıysa mevcut kurulumun dizininde paket manifesti
/// uygulanır; sha1'i eşleşen dosyalar atlanır, yalnız değişen/eksik dosyalar
/// iner. Hata olursa kurulum SİLİNMEZ — kullanıcının mevcut paketi yerinde kalır.
#[tauri::command]
pub async fn cmd_update_pack(
    app: AppHandle,
    instance_id: String,
    source: String,
    project_id: String,
    version_id: String,
) -> Result<Instance, String> {
    let mut inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    let beklenen = format!("{source}:{project_id}");
    if inst.source_pack.as_deref() != Some(beklenen.as_str()) {
        return Err("bu kurulum seçilen mod paketine ait değil".into());
    }
    let kilit = beklenen;
    let _kilit_bekcisi = kilidi_al(&kilit)?;
    let _oncelik = core::OncelikMuafiyeti::yukselt();
    let sonuc = async {
        repos::install_modpack(&app, &instance_id, &source, &project_id, &version_id, &mut inst).await?;
        inst.source_version_id = Some(version_id.clone());
        inst.save().ok();
        paket_sonrasi_hazirla(&app, &instance_id, &mut inst).await?;
        inst.save()?;
        let _ = app.emit(
            "pack-hazir",
            &serde_json::json!({ "instance_id": inst.id, "ad": inst.name }),
        );
        Ok(inst.clone())
    }
    .await;
    sonuc
}

// ---------- haberler & istatistik & sistem ----------

/// Kullanıcıdan .yikimpack / .mrpack / .zip paket dosyası seçmesini iste.
#[tauri::command]
pub async fn cmd_pick_pack_file(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .add_filter("Mod Paketi (.yikimpack / .mrpack / .zip)", &["yikimpack", "mrpack", "zip"])
            .blocking_pick_file()
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(picked.map(|p| p.to_string()))
}

/// Yerel paket dosyasını (.yikimpack / .mrpack / CurseForge .zip) yeni kurulum
/// olarak içe aktar. Format dosya içeriğinden algılanır:
/// yikimpack.json → yikimpack, modrinth.index.json → mrpack, manifest.json → cfpack.
#[tauri::command]
pub async fn cmd_import_pack_file(
    app: AppHandle,
    path: String,
    name: Option<String>,
) -> Result<Instance, String> {
    let p = std::path::PathBuf::from(&path);
    if !p.is_file() {
        return Err("dosya bulunamadı".into());
    }
    let zipf = std::fs::File::open(&p).map_err(|e| format!("paket okunamadı: {e}"))?;
    let mut archive = zip::ZipArchive::new(zipf).map_err(|e| format!("paket açılamadı: {e}"))?;
    // İndeks dosyası kökte ya da (elle yeniden sıkıştırılmış zip'lerde) bir alt
    // klasörde olabilir — ikisini de tara.
    let adlar: Vec<String> = archive
        .file_names()
        .map(|s| s.replace('\\', "/"))
        .collect();
    let bul = |hedef: &str| {
        adlar
            .iter()
            .find(|n| n.as_str() == hedef || n.ends_with(&format!("/{hedef}")))
            .cloned()
    };
    let (fmt, inner_name): (String, String) = if crate::yikimpack::uzanti_mi(&p) {
        // YIKIMPACK: manifest + logo ayrı okunur (cfpack/mrpack akışından farklı)
        let oku = crate::yikimpack::oku(&p)?;
        ("yikimpack".into(), oku.manifest.name)
    } else if let Some(ad) = bul("modrinth.index.json") {
        use std::io::Read;
        let idx = archive.by_name(&ad).map_err(|e| e.to_string())?;
        let mut s = String::new();
        idx.take(1024 * 1024 + 1)
            .read_to_string(&mut s)
            .map_err(|e| e.to_string())?;
        if s.len() > 1024 * 1024 {
            return Err("paket indeksi çok büyük".into());
        }
        let index: serde_json::Value = serde_json::from_str(&s).map_err(|e| e.to_string())?;
        ("modrinth".into(), index["name"].as_str().unwrap_or("").to_string())
    } else if let Some(ad) = bul("manifest.json") {
        use std::io::Read;
        let m = archive.by_name(&ad).map_err(|e| e.to_string())?;
        let mut s = String::new();
        m.take(1024 * 1024 + 1)
            .read_to_string(&mut s)
            .map_err(|e| e.to_string())?;
        if s.len() > 1024 * 1024 {
            return Err("paket manifesti çok büyük".into());
        }
        let mf: serde_json::Value = serde_json::from_str(&s).map_err(|e| e.to_string())?;
        ("curseforge".into(), mf["name"].as_str().unwrap_or("").to_string())
    } else {
        return Err("geçersiz paket (modrinth.index.json veya manifest.json bulunamadı)".into());
    };
    let inst_name = name
        .filter(|n| !n.trim().is_empty())
        .or_else(|| Some(inner_name).filter(|n| !n.trim().is_empty()))
        .unwrap_or_else(|| {
            p.file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "Mod Paketi".into())
        });
    let mut inst = Instance {
        // klasör adı = paket adının slug'ı (artık zaman damgası değil)
        id: crate::instances::slug(inst_name.trim()),
        name: inst_name,
        icon: "📦".into(),
        source_pack: Some(format!("{fmt}:local")),
        ..Default::default()
    };
    // aynı paket dosyası aynı anda iki kez açılmasın
    let kilit = format!("dosya:{}", p.display());
    let _kilit_bekcisi = kilidi_al(&kilit)?;
    instances::create(inst.clone())?;
    let kimlik = inst.id.clone();
    // Yerel paket kurulumu da arka planda aynı CPU açlığına uğruyor — öne çıkar.
    let _oncelik = core::OncelikMuafiyeti::yukselt();
    let result = if crate::yikimpack::uzanti_mi(&p) {
        crate::commands::yikimpack_yukle(&app, &p, &kimlik, &mut inst).await
    } else if fmt.as_str() == "modrinth" {
        // Yerel mrpack: sürüm kaydı yok — yedek MC sürümü boş (index'ten okunur)
        repos::install_mrpack(&app, &kimlik, &p, &mut inst, "").await
    } else {
        repos::install_cfpack(&app, &kimlik, &p, &mut inst, "").await
    };
    let sonuc = async {
        match result {
            Ok(()) => {
                // yerel zip: kurulum adımları 5-8 (yükleyici, oyun dosyaları, YIKIM modu)
                if let Err(e) = paket_sonrasi_hazirla(&app, &kimlik, &mut inst).await {
                    core::yikim_log(format!("yerel paket hazırlığı durdu: {e}"));
                    let _ = repos::pack_adim_k(
                        &app,
                        &kimlik,
                        repos::ADIM_SURUM,
                        "hata",
                        0,
                        0,
                        &format!("kurulum hazırlığı durdu: {e}"),
                    );
                    inst.save().ok();
                    return Err(e);
                }
                inst.save()?;
                core::yikim_log(format!("yerel paket kurulumu tamam: {}", inst.name));
                // Paket hazır: arayüz bu kurulumun LOG sayfasını açsın.
                let _ = app.emit(
                    "pack-hazir",
                    &serde_json::json!({ "instance_id": inst.id, "ad": inst.name }),
                );
                Ok(inst.clone())
            }
            Err(e) => {
                let _ = instances::delete(&inst.id);
                Err(e)
            }
        }
    }
    .await;
    sonuc
}

/// Keşfet'ten içerik indirme: doku paketi / shader / datapack / dünya.
#[tauri::command]
pub async fn cmd_repos_install_content(
    app: AppHandle,
    instance_id: String,
    source: String,
    project_id: String,
    version_id: String,
    kind: String,
) -> Result<(), String> {
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    let versions = repos::versions_for(&source, &project_id, &kind, "", &inst.mc_version).await?;
    let version = if version_id.is_empty() {
        versions.first().ok_or("paket sürümü yok")?
    } else {
        versions.iter().find(|v| v.id == version_id).ok_or("paket sürümü yok")?
    };
    let file = version.files.first().ok_or("paket dosyası yok")?;
    // API'den gelen dosya adı güvenli tek bileşen olmalı (yol kaçışı yok).
    let dosya_adi = core::guvenli_dosya_adi(&file.filename)
        .ok_or_else(|| "paket dosya adı geçersiz".to_string())?;
    if !matches!(kind.as_str(), "resourcepack" | "shader" | "datapack" | "world") {
        return Err("geçersiz içerik türü".into());
    }
    // Çağrı başına benzersiz geçici klasör (eşzamanlı kurulumlar birbirini bozmasın).
    let tmp = crate::core::app_dir().join(format!(
        "tmp-content-{}-{}",
        std::process::id(),
        crate::core::now_millis()
    ));
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let dest_file = tmp.join(&dosya_adi);
    repos::download_file(&file.url, &dest_file, "content").await?;
    let inst_dir = inst.dir();
    let result: Result<(), String> = match kind.as_str() {
        "resourcepack" => {
            let d = inst_dir.join("resourcepacks");
            std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            std::fs::copy(&dest_file, d.join(&dosya_adi)).map(|_| ()).map_err(|e| e.to_string())
        }
        "shader" => {
            let d = inst_dir.join("shaderpacks");
            std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            std::fs::copy(&dest_file, d.join(&dosya_adi)).map(|_| ()).map_err(|e| e.to_string())
        }
        "datapack" => {
            let d = inst_dir.join("datapacks");
            std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            std::fs::copy(&dest_file, d.join(&dosya_adi)).map(|_| ()).map_err(|e| e.to_string())
        }
        "world" => {
            // dünya zip'i (level.dat kökte) → saves/<ad>/ altına aç
            let world_name = dosya_adi.trim_end_matches(".zip").to_string();
            if world_name.is_empty() || core::guvenli_dosya_adi(&world_name).is_none() {
                Err("dünya adı geçersiz".into())
            } else {
                let d = inst_dir.join("saves").join(&world_name);
                std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
                unzip_to_dir(&dest_file, &d)
            }
        }
        _ => Err("geçersiz içerik türü".into()),
    };
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

#[tauri::command]
pub async fn cmd_get_app_dir() -> Result<String, String> {
    Ok(core::app_dir().to_string_lossy().to_string())
}

#[tauri::command]
pub async fn cmd_list_news() -> Result<Vec<stats::NewsItem>, String> {
    stats::fetch_news().await
}

/// YIKIM özel duyurular (imzalı feed). İmza doğrulanamazsa boş döner — hata UI'ya
/// taşınmaz, kullanıcı haberleri normal görmeye devam eder.
#[tauri::command]
pub async fn cmd_list_yikim_news() -> Result<Vec<stats::YikimAnnouncement>, String> {
    match stats::fetch_yikim_news().await {
        Ok(items) => Ok(items),
        Err(e) => {
            core::yikim_log(format!("duyuru feed: {e}"));
            Ok(vec![])
        }
    }
}

#[derive(Serialize)]
pub struct StatsResponse {
    pub snapshot: stats::StatsSnapshot,
    pub instance_names: Vec<(String, String)>, // id → name
}

#[tauri::command]
pub async fn cmd_get_stats() -> Result<StatsResponse, String> {
    let snap = stats::snapshot();
    let names = instances::list()
        .into_iter()
        .map(|i| (i.id, i.name))
        .collect();
    Ok(StatsResponse { snapshot: snap, instance_names: names })
}

#[derive(Serialize, Clone)]
pub struct SystemInfo {
    pub os: String,
    pub arch: String,
    pub cpu: String,
    pub cores: usize,
    pub total_ram_mb: u64,
    pub java_count: u32,
}

async fn system_info_inner() -> SystemInfo {
    // Donanım bilgisi süreç boyunca değişmez: bir kez hesapla, sonra önbellekten
    // dön (her `cmd_get_state` çağrısında sysinfo taraması açılışı geciktiriyordu).
    static CACHE: std::sync::OnceLock<SystemInfo> = std::sync::OnceLock::new();
    if let Some(mevcut) = CACHE.get() {
        return mevcut.clone();
    }
    // sysinfo çağrısı bloklayıcı; task havuzuna at
    let bilgi = tokio::task::spawn_blocking(|| {
        use sysinfo::System;
        let mut sys = System::new();
        sys.refresh_cpu_all();
        sys.refresh_memory();
        let cpu = sys
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .unwrap_or_default();
        SystemInfo {
            os: format!("{} {}", System::long_os_version().unwrap_or_default(), std::env::consts::OS),
            arch: core::arch_name().into(),
            cpu,
            cores: sys.cpus().len(),
            total_ram_mb: sys.total_memory() / 1024 / 1024,
            java_count: 0,
        }
    })
    .await
    .unwrap_or_else(|_| SystemInfo {
        os: String::new(),
        arch: core::arch_name().into(),
        cpu: String::new(),
        cores: 0,
        total_ram_mb: 0,
        java_count: 0,
    });
    CACHE.get_or_init(|| bilgi).clone()
}

#[tauri::command]
pub async fn cmd_get_system_info() -> Result<SystemInfo, String> {
    Ok(system_info_inner().await)
}

// ---------- java ----------

#[tauri::command]
pub async fn cmd_resolve_java(version_id: String) -> Result<String, String> {
    let vj = launcher::load_version_json_merged(&version_id).await?;
    // Birleştirilmiş json'un "id"si kök vanilla json'dan gelir (ör. "1.12.2").
    // Eski sürümlerde javaVersion yok → MC sürümünden türetilir.
    let mc = vj["id"].as_str().unwrap_or(&version_id).to_string();
    let (component, major) = launcher::java_gereksinimi(&vj, &mc);
    let cfg = YikimConfig::load_or_default();
    let dir = launcher::resolve_java_dirs(&component, major, cfg.java_dir.clone()).await?;
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn cmd_pick_java(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = std::sync::mpsc::channel::<Option<String>>();
    app.dialog()
        .file()
        .set_title("Java bin klasörünü seç (java.exe içeren)")
        .pick_folder(move |path| {
            let _ = tx.send(path.map(|p| p.to_string()));
        });
    Ok(rx.recv().ok().flatten())
}

// ---------- başlatma ----------

/// Kurulumun sürüm kimliğini çöz (profil json'u gerekirse kurar).
/// Hem `cmd_launch_instance` hem paket kurulumu sonrası hazırlık kullanır —
/// başlatma ile kurulum ARASINDA fark olmasın (aynı kimlik, aynı profil).
pub(crate) async fn surum_kimligi_coz(inst: &mut Instance) -> Result<String, String> {
    match inst.mod_loader.as_str() {
        "vanilla" => Ok(inst.mc_version.clone()),
        "fabric" => {
            if !launcher::fabric_destekli_mi(&inst.mc_version) {
                return Err(format!(
                    "Fabric Minecraft 1.14 ve sonrasını destekler; {} için Fabric kullanılamaz. Bu kurulumda Forge veya Vanilla seçin.",
                    inst.mc_version
                ));
            }
            if inst.loader_version.is_empty() {
                inst.loader_version = launcher::fabric_latest_loader().await?;
                inst.save()?;
            } else if let Ok(latest) = launcher::fabric_latest_loader().await {
                // eski kayıtlı loader, güncel stable'dan küçükse yükselt (modlar
                // yeni loader istiyor — aksi halde FabricLoader uyumsuzluk hatası)
                if launcher::loader_version_lt(&inst.loader_version, &latest) {
                    core::yikim_log(format!(
                        "fabric loader yükseltiliyor: {} -> {latest}",
                        inst.loader_version
                    ));
                    inst.loader_version = latest;
                    inst.save()?;
                }
            }
            let vid = format!("fabric-loader-{}-{}", inst.loader_version, inst.mc_version);
            if !crate::core::versions_dir().join(&vid).join(format!("{vid}.json")).exists() {
                launcher::install_fabric_profile(&inst.mc_version, &inst.loader_version).await?;
            }
            Ok(vid)
        }
        "forge" => {
            if inst.loader_version.is_empty() {
                inst.loader_version = launcher::forge_latest_build(&inst.mc_version).await?;
                inst.save()?;
            }
            // mrpack/import bazen tam id ("1.21.1-forge-52.0.24") yazar — ayıkla
            // mrpack/import bazen tam id ("1.21.1-forge-52.0.24") ya da mc önekli
            // build ("1.21.1-52.0.24") yazar — ikisi de tek biçime indirilir.
            let forge_ver = launcher::forge_surum_ayikla(&inst.mc_version, &inst.loader_version);
            if forge_ver != inst.loader_version.trim() {
                inst.loader_version = forge_ver.clone();
                inst.save()?;
            }
            let vid = format!("{}-forge-{}", inst.mc_version, forge_ver);
            if !crate::core::versions_dir().join(&vid).join(format!("{vid}.json")).exists() {
                launcher::install_forge_profile(&inst.mc_version, &forge_ver).await?;
            }
            Ok(vid)
        }
        "neoforge" => {
            if !launcher::neoforge_destekli_mi(&inst.mc_version) {
                return Err(format!(
                    "NeoForge Minecraft 1.20.1 ve sonrasını destekler; {} için NeoForge kullanılamaz. Bu kurulumda Forge veya Vanilla seçin.",
                    inst.mc_version
                ));
            }
            if inst.loader_version.is_empty() {
                inst.loader_version = launcher::neoforge_latest_build(&inst.mc_version).await?;
                inst.save()?;
            }
            // paket bazen "neoforge-21.1.80" ya da tam kimlik yazar — ayıkla
            let nf_ver = inst
                .loader_version
                .strip_prefix("neoforge-")
                .map(|s| s.to_string())
                .unwrap_or_else(|| inst.loader_version.clone());
            let vid = launcher::neoforge_version_id(&inst.mc_version, &nf_ver);
            if !crate::core::versions_dir().join(&vid).join(format!("{vid}.json")).exists() {
                launcher::install_neoforge_profile(&inst.mc_version, &nf_ver).await?;
            }
            Ok(vid)
        }
        other => Err(format!("bilinmeyen loader: {other}")),
    }
}

/// Paket kurulumu SONRASI hazırlık — adım adım ilerleme yayınlar:
///   5 yükleyici profili · 6 oyun dosyaları (client jar, kütüphaneler, assetler,
///   java) · 7 YIKIM modu · 8 hazır.
/// Böylece paket kurulunca oyun "ilk açılışta" dakikalarca sessiz indirmede
/// kalmaz; sürüm kurulumu kurulum ekranında canlı görünür.
/// Hata veren adımlar (profil hariç) kurulumu düşürür; profil hatası yalnız
/// not edilir çünkü başlatma yolunda tekrar denenir.
pub async fn paket_sonrasi_hazirla(app: &AppHandle, kimlik: &str, inst: &mut Instance) -> Result<(), String> {
    use repos::{pack_adim_k, ADIM_HAZIR, ADIM_LOADER, ADIM_MOD, ADIM_SURUM};
    // ÖNEMLİ (v0.9.12): paket içe aktarma loader/mc_version'ı bellekte değiştiriyor
    // ama kurulum diske YAZILMIYOR. Aşağıdaki sıcak kanal tazelemesi kurulumları
    // diskten yeniden yüklediği için hepsini varsayılan "fabric" sanıp Fabric
    // modunu (yikimlient-*.jar) NeoForge kurulumuna kopyalıyordu. Önce diske yaz.
    inst.save()?;
    // ---- 5) yükleyici ----
    let yukleyici_adi = match inst.mod_loader.as_str() {
        "fabric" => "Fabric",
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        _ => "Vanilla",
    };
    pack_adim_k(app, kimlik,
        ADIM_LOADER,
        "aktif",
        0,
        0,
        &format!("{yukleyici_adi} profili kuruluyor"),
    );
    let vid = match surum_kimligi_coz(inst).await {
        Ok(vid) => {
            pack_adim_k(app, kimlik,
                ADIM_LOADER,
                "bitti",
                1,
                1,
                &format!("{yukleyici_adi} hazır ({vid})"),
            );
            vid
        }
        Err(e) => {
            // profil kurulamazsa oyun ilk açılışta yeniden dener — kurulumu düşürme
            core::yikim_log(format!("yükleyici profili kurulamadı (başlatmada tekrar denenir): {e}"));
            pack_adim_k(app, kimlik,
                ADIM_LOADER,
                "hata",
                0,
                0,
                &format!("{yukleyici_adi} profili kurulamadı, ilk açılışta tekrar denenir"),
            );
            inst.save()?;
            return Ok(());
        }
    };

    // ---- 6) oyun dosyaları (sürüm kurulumu) ----
    pack_adim_k(app, kimlik,
        ADIM_SURUM,
        "aktif",
        0,
        0,
        "Sürüm bilgisi alınıyor",
    );
    let vj = launcher::load_version_json_merged(&vid).await?;
    pack_adim_k(app, kimlik,
        ADIM_SURUM,
        "aktif",
        0,
        0,
        "Oyun dosyaları indiriliyor (kütüphaneler + assetler)",
    );
    launcher::download_all_for_version(&vj, app, 84, 11, Some(repos::ADIM_SURUM)).await?;

    // java (pak kurulumunda da hazır — ilk açılışta bekleme olmasın)
    // Eski sürüm json'larında javaVersion yok → MC sürümünden türetilir.
    let (component, major) = launcher::java_gereksinimi(&vj, &inst.mc_version);
    let cfg = YikimConfig::load_or_default();
    pack_adim_k(app, kimlik, ADIM_SURUM, "aktif", 0, 0, "Java hazırlanıyor");
    match launcher::resolve_java_dirs(&component, major, cfg.java_dir.clone()).await {
        Ok(_) => pack_adim_k(app, kimlik, ADIM_SURUM, "bitti", 1, 1, "Oyun dosyaları ve Java hazır"),
        Err(e) => {
            core::yikim_log(format!("java paket kurulumunda hazırlanamadı (başlatmada denenir): {e}"));
            pack_adim_k(app, kimlik,
                ADIM_SURUM,
                "bitti",
                1,
                1,
                "Oyun dosyaları hazır (Java başlatmada kurulacak)",
            );
        }
    }

    // ---- 7) YIKIM modu ----
    pack_adim_k(app, kimlik, ADIM_MOD, "aktif", 0, 0, "YIKIM çekirdeği kuruluyor");
    // SICAK KANAL ÖNCE (v0.9.6): paket kurulumu da en yeni jar'ı görsün.
    crate::yikim_sicak::tazele_bekle(app.clone(), Some(inst.mc_version.as_str())).await;
    match yikim_mod::ensure_installed(app, inst) {
        Ok(_) => pack_adim_k(app, kimlik, ADIM_MOD, "bitti", 1, 1, "YIKIM çekirdeği hazır"),
        Err(e) => {
            core::yikim_log(format!("YIKIM modu kurulamadı (kurulum engellenmedi): {e}"));
            pack_adim_k(app, kimlik,
                ADIM_MOD,
                "hata",
                0,
                0,
                &format!("YIKIM modu kurulamadı (ilk açılışta denenir): {e}"),
            );
        }
    }
    // YIKIM'ın zorunlu bağımlılıkları (fabric-api, fabric-language-kotlin)
    // standart paket kapalı olsa da kurulu/etkin olsun.
    ensure_yikim_dependencies(app, inst).await;

    // ---- 8) hazır ----
    pack_adim_k(app, kimlik, ADIM_HAZIR, "bitti", 1, 1, "Kurulum tamamlandı");
    Ok(())
}

/// .yikimpack dosyasını kurulum olarak al.
/// Manifest'ten MC sürümü + yükleyici okunur, içerik kurulum dizinine açılır,
/// sonra paket kurulumu adımları (yükleyici → oyun dosyaları → YIKIM modu)
/// yayınlanır (pack-step kartı canlı akar).
pub async fn yikimpack_yukle(
    app: &AppHandle,
    paket: &std::path::Path,
    kimlik: &str,
    inst: &mut Instance,
) -> Result<(), String> {
    use repos::{pack_adim_k, ADIM_ACMA, ADIM_MODLAR, ADIM_OVERRIDE};
    // 1) manifest
    let okuyucu = crate::yikimpack::oku(paket)?;
    let mf = okuyucu.manifest;
    inst.name = if mf.name.trim().is_empty() {
        inst.name.clone()
    } else {
        mf.name.trim().to_string()
    };
    inst.mc_version = mf.minecraft.clone();
    if !mf.loader.trim().is_empty() {
        // KANONİK kimlik: manifest'teki ham metin ("Fabric" / "fabric-loader")
        // olduğu gibi yazılırsa "mod ekle" kataloğunun süzgeci (Modrinth
        // Kategoriler + CurseForge modLoaderType) bunu tanımaz → liste BOŞ gelir.
        inst.mod_loader = instances::loader_normalize(&mf.loader);
        inst.loader_version = mf.loader_version.trim().to_string();
    }
    inst.save()?;

    // 2) logo (varsa) kurulumun ikonu olsun
    if let Some(ikon) = crate::yikimpack::logoyu_koy(paket, &inst.dir()) {
        inst.icon = ikon;
    } else {
        inst.icon = "📦".into();
    }

    // 3) içeriği aç (adım adım)
    pack_adim_k(app, kimlik, ADIM_ACMA, "bitti", 1, 1, &format!("{} · MC {}", inst.name, inst.mc_version));
    let inst_dir = inst.dir();
    let _ = inst_dir.join("mods");
    let kopyalanan = crate::yikimpack::ac(paket, &inst_dir, |n, toplam, ad| {
        pack_adim_k(app, kimlik, ADIM_OVERRIDE, "bitti", 0, 0, "paket içeriği yazılıyor");
        pack_adim_k(app, kimlik,
            ADIM_MODLAR,
            "bitti",
            n as u32,
            toplam as u32,
            &format!("{n} / {toplam} dosya yazıldı ({ad})"),
        );
    })
    .map_err(|e| {
        let _ = pack_adim_k(app, kimlik, ADIM_MODLAR, "hata", 0, 0, &e);
        e
    })?;
    crate::core::yikim_log(format!(
        "yikimpack kuruldu: {} ({} dosya)",
        inst.name, kopyalanan
    ));
    Ok(())
}

/// Kurulumu `.yikimpack` olarak dışa aktar (paylaşım paketi).
/// `secenek` JSON: {"mods":bool,"config":bool,"saves":bool,"resourcepacks":bool,"shaderpacks":bool,"options":bool}
#[derive(serde::Deserialize)]
pub struct ExportSecenekJson {
    #[serde(default = "v_true")]
    pub config: bool,
    #[serde(default)]
    pub saves: bool,
    #[serde(default)]
    pub resourcepacks: bool,
    #[serde(default)]
    pub shaderpacks: bool,
    #[serde(default)]
    pub options: bool,
    /// Küçük paket: modlar gömülmez, Modrinth SHA-1 eşleşmesinden indirme
    /// bağlantısı yazılır (birkaç MB — mrpack/CurseForge gibi).
    #[serde(default)]
    pub ultraHafif: bool,
}

fn v_true() -> bool {
    true
}

#[tauri::command]
pub async fn cmd_export_yikimpack(
    app: AppHandle,
    instance_id: String,
    secenek: Option<ExportSecenekJson>,
) -> Result<String, String> {
    use repos::{pack_adim_k, ADIM_MODLAR, ADIM_OVERRIDE, ADIM_HAZIR};
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    // Paylaşım/aktarma da bir kurulum gibi ilerleme gösterir: kimlik = kurulum.
    let kimlik = format!("aktar:{}", inst.id);
    let s = secenek.unwrap_or(ExportSecenekJson {
        config: true,
        saves: false,
        resourcepacks: false,
        shaderpacks: false,
        options: false,
        ultraHafif: false,
    });
    let secenek = crate::yikimpack::ExportSecenek {
        mods: true, // paketin özü: her zaman
        config: s.config,
        saves: s.saves,
        resourcepacks: s.resourcepacks,
        shaderpacks: s.shaderpacks,
        options: s.options,
        ultra_hafif: s.ultraHafif,
    };
    // hedef: Masaüstü (bulunamazsa app_dir)
    let hedef = dirs::desktop_dir()
        .or_else(|| dirs::download_dir())
        .map(|d| d.to_string_lossy().to_string())
        .unwrap_or_else(|| crate::core::app_dir().to_string_lossy().to_string());
    let bilgi = crate::yikimpack::PaketBilgi {
        name: inst.name.clone(),
        version: String::new(),
        description: String::new(),
        author: String::new(),
        minecraft: inst.mc_version.clone(),
        loader: inst.mod_loader.clone(),
        loader_version: inst.loader_version.clone(),
        hedef_klasor: hedef,
    };
    pack_adim_k(&app, &kimlik, ADIM_MODLAR, "aktif", 0, 0, "paket hazırlanıyor");
    let yol = crate::yikimpack::yaz(&inst.dir(), bilgi, &secenek, |n, toplam, _ad| {
        pack_adim_k(&app, &kimlik,
            ADIM_MODLAR,
            "aktif",
            n as u32,
            toplam as u32,
            &format!("{n} / {toplam} dosya paketleniyor"),
        );
    })
    .await?;
    let _ = pack_adim_k(&app, &kimlik, ADIM_OVERRIDE, "bitti", 1, 1, "paket oluşturuldu");
    let _ = pack_adim_k(&app, &kimlik,
        ADIM_HAZIR,
        "bitti",
        1,
        1,
        &format!("{} · Masaüstüne kaydedildi", std::path::Path::new(&yol).file_name().unwrap_or_default().to_string_lossy()),
    );
    Ok(yol.to_string_lossy().to_string())
}

#[derive(Serialize)]
pub struct LaunchResponse {
    pub pid: u32,
    /// Açılan kurulumun kimliği (kopya akışında arayüz hangi kopya açıldığını
    /// bilsin diye döner).
    pub instance_id: String,
}

#[tauri::command]
pub async fn cmd_launch_instance(
    app: AppHandle,
    instance_id: String,
    // Hızlı giriş (v1.38.0): bazı durumlarda doğrudan sunucuya gir
    server: Option<String>,
) -> Result<LaunchResponse, String> {
    launch_instance_ici(app, instance_id, server, true).await
}

/// AYNI mod paketini AYNI ANDA ikinci kez aç ("ikinci kopya").
///
/// Kaynak kurulumun birebir kopyasını üretir (kaynak AÇIK kalır, engel yok),
/// kopyayı kurulum listesine ekler ve NORMAL başlatma akışıyla açar. Hesap
/// seçimi bu süreçte ne ise o (A maddesi: `--hesap` geçersiz kılması).
///
/// Kopya açılışında launcher penceresi GİZLENMEZ — kullanıcı iki oyunu
/// birlikte izleyeceği için.
#[tauri::command]
pub async fn cmd_open_instance_copy(
    app: AppHandle,
    instance_id: String,
    // Hızlı giriş: kopya da doğrudan sunucuya girebilir
    server: Option<String>,
) -> Result<LaunchResponse, String> {
    let kopya = instances::kopya_olustur(&instance_id)?;
    core::yikim_log(format!(
        "ikinci kopya açılıyor: {} → {}",
        instance_id, kopya.id
    ));
    // Açılış öncesi pid kümesi: hata sonrası "oyun gerçekten başlamadı mı?"
    // sorusunu yanıtlamak için (başlamış oyunun kopyasını SİLMEYELİM).
    let once: std::collections::HashSet<u32> = match app.try_state::<crate::AppState>() {
        Some(state) => state.game_pids.read().await.iter().copied().collect(),
        None => std::collections::HashSet::new(),
    };
    let _ = app.emit(
        "launch-progress",
        &launcher::LaunchProgress {
            stage: "copy".into(),
            percent: 1,
            detail: format!("{} (kopya) hazırlanıyor", kopya.name),
        },
    );
    let sonuc = launch_instance_ici(app.clone(), kopya.id.clone(), server, false).await;
    if sonuc.is_err() {
        let yeni_oyun = match app.try_state::<crate::AppState>() {
            Some(state) => state
                .game_pids
                .read()
                .await
                .iter()
                .any(|p| !once.contains(p)),
            None => false,
        };
        if !yeni_oyun {
            // Kopya oluşturuldu ama oyun hiç açılmadı: yarım kopya listede kalmasın.
            let _ = instances::delete(&kopya.id);
            core::yikim_log(format!("kopya başlatılamadı, temizlendi: {}", kopya.id));
        }
    }
    sonuc
}

/// Başlatma akışının gövdesi (normal açılış + ikinci kopya).
///
/// `pencereyi_gizle`: kopya açılışında `false` — iki oyun birlikte
/// izleneceği için launcher açık kalır.
pub(crate) async fn launch_instance_ici(
    app: AppHandle,
    instance_id: String,
    server: Option<String>,
    pencereyi_gizle: bool,
) -> Result<LaunchResponse, String> {
    let mut inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    // MERKEZİ seçili hesap (süreç-içi `--hesap` geçersiz kılması dahil)
    let account = secili_hesap()?;

    // Microsoft token tazele (süresi < 5 dk kaldıysa)
    let account = if account.kind == "microsoft" {
        if account.expires_at - core::now_millis() < 5 * 60 * 1000 {
            let refreshed = auth::refresh_account(&account).await?;
            let mut list = load_accounts();
            list.retain(|a| a.id != refreshed.id);
            list.push(refreshed.clone());
            save_accounts(&list)?;
            refreshed
        } else {
            account
        }
    } else {
        account
    };

    // sürüm kimliği (profil kurulumu dahil) — kurulum yoluyla AYNI yardımcı
    let version_id = surum_kimligi_coz(&mut inst).await?;

    let _ = app.emit(
        "launch-progress",
        &launcher::LaunchProgress { stage: "manifest".into(), percent: 2, detail: "Sürüm bilgisi alınıyor".into() },
    );

    let vj = launcher::load_version_json_merged(&version_id).await?;
    launcher::download_all_for_version(&vj, &app, 5, 60, None).await?;

    // java — eski sürümlerde javaVersion yok, MC sürümünden türetilir
    let (component, major) = launcher::java_gereksinimi(&vj, &inst.mc_version);
    let cfg = YikimConfig::load_or_default();
    let java_dir = launcher::resolve_java_dirs(&component, major, cfg.java_dir.clone()).await?;

    // Oyun içi ikonlar: YALNIZCA İLK kurulumda (mods boşken) indirilir.
    // Sonraki açılışlarda ASLA — 50+ API çağrısı interneti doyuruyor ve FPS düşürüyor.
    // İkonlar zaten cache'li, mod yerel dosyadan okur.
    if inst.standard_mods && inst.mod_loader == "fabric" {
        let mods_empty = inst
            .mods_dir()
            .read_dir()
            .map(|mut d| d.next().is_none())
            .unwrap_or(true);
        if mods_empty {
            install_standard_mods_inner(&app, &inst).await?;
            // İkonları SADECE ilk kurulumda indir
            write_mod_icons(&inst).await;
        }
    }

    // YIKIM çekirdeği — her başlatmada garanti (eski kurulumlar da bu yolla kavrıyor)
    // SICAK KANAL ÖNCE: mod paketi açan/eski kurulumdaki kullanıcı eski sürümle
    // oynuyordu çünkü açılıştaki eşzamansız indirme henüz bitmemişti (v0.9.6).
    // Artık başlatmadan hemen önce senkron tazeleme yapılır: mod kurulumu her
    // zaman mevcut EN YENİ jar'ı görür. Yalnızca BU kurulumun MC sürümü için
    // indirilir; dosyalar zaten güncelse ağ dışında iş yapılmaz.
    let _ = app.emit(
        "launch-progress",
        &launcher::LaunchProgress {
            stage: "mods".into(),
            percent: 78,
            detail: "Mod sürümü kontrol ediliyor".into(),
        },
    );
    crate::yikim_sicak::tazele_bekle(app.clone(), Some(inst.mc_version.as_str())).await;
    if let Err(e) = yikim_mod::ensure_installed(&app, &inst) {
        core::yikim_log(format!("YIKIM modu doğrulanamadı (başlatma engellenmedi): {e}"));
    }
    // Standart paket kapalı/eski kurulumlarda da YIKIM'ın zorunlu
    // bağımlılıklarını (fabric-api, fabric-language-kotlin) tamamla.
    ensure_yikim_dependencies(&app, &inst).await;
    // Artık kullanılmayan ağır mod önbellekleri (eski bobby, MinecraftCapes,
    // 30 günden eski Fabric remap dosyaları) oyun açılmadan temizlenir.
    crate::modpacks::eski_onbellekleri_temizle(&inst.dir(), &inst.mods_dir());

    // (İkonlar zaten ilk kurulumda indirildi - her açılışta 50+ API çağrısı YOK)

    // Köprü: tema + kurulum kimliğini modla paylaş (mod .yikim/theme.json'u okur)
    crate::curtain::write_theme_json(&inst, &cfg);
    // ROZET (v1.41.1): ana kopyadaki rozet.png her başlatmada kurulumun
    // .yikim/klasörüne doğrulanır. KOK NEDEN: kuruluma_dogrula HIC
    // çağrılmıyordu - çizim ANINDA var olan kurulumlara yazılıyordu;
    // sonradan açılan/eklenen kurulum rozetsiz açııyor ve kendi rozetimiz
    // o kurulumda (sunucuda) default Y olarak gorunuyordu.
    crate::rozet::kuruluma_dogrula(&inst.dir());
    // Atölye yetkisi: hesap adı + türü launcher'da bilinir → mod güvenle okur
    crate::curtain::write_atolye_yetki(&inst, &cfg, &account.name, &account.kind);
    // Hesabın Worker'daki kozmetik kaydı bu cihazda yoksa geri yükle
    // (yalnız rol izni varsa, depoda eksik dosyalar için, en fazla 15 sn).
    let _ = crate::kozmetik::sunucudan_geri_yukle(&account).await;
    // Oyun içi hesap değiştirme: ana menüdeki liste için hesap özetleri
    // (jeton YOK — jeton yalnız mod istediğinde hesap-oturum.json ile verilir)
    crate::hesap_kopru::write_hesaplar_aktif(&inst, Some(&account.id));
    // Oyun içi "sade" ana menü karakteri: aktif hesabın derisi yerel olarak
    // kopyalanır (mod ağa dokunmaz, internet yokken de doğru görünür).
    write_oyun_derisi(&inst, &account);
    // Oyun içi deri/pelerin/elitra seçicisi: bu hesabın katalog/seçim/depo
    // durumu tutarlı sırayla uygulanır (başka hesabın dokusu sızmasın).
    crate::hesap_kopru::kozmetik_gecisi_tek(&inst, &account);

    // Ayar profili: her açılışta yeniden zorlanır (dil TR, sınırsız FPS, VSync kapalı,
    // ölçek 2, erişilebilirlik sarsıntıları kapalı) — başlangıç ekranı atlanır.
    // "Özel" preset: oyuncunun seçtiği chunk mesafesi de burada zorlanır (v0.3.15).
    let mut profil_ekstra: Vec<(&str, String)> = Vec::new();
    if let Some(vd) = inst.view_distance {
        profil_ekstra.push(("renderDistance", vd.to_string()));
    }
    crate::game_options::ensure_profile_with(&inst.dir(), &profil_ekstra);
    // FPS teşhisi: kare sınırlayıcı gerçek değerleri log'a yaz (kullanıcı
    // "FPS tavanda kaldı" dediğinde nereden bakılacağını bilmek için).
    crate::game_options::fps_teshis_yaz(&inst.dir(), &inst.mc_version);
    // Sunucu listesi: YIKIMDARA (yikimdara.com.tr) her kurulumda hazır dursun.
    crate::server_list::ensure_default(&inst.dir());

    // İLETİŞİM jetonu: başlatma anında bu kurulumun kendi oturumunu tazele.
    // Kopya kurulumda bunu yapmazsak oyun "giriş yapılmamış" açılırdı (12
    // dakikalık döngüyü beklemek kullanıcıya "mesajlar çalışmıyor" dedirtirdi).
    // Hata/durak: oyun akışı ENGELENMEZ — sessizce geçilir.
    if let Err(e) = crate::iletisim::oturum_tazele_tek(&inst).await {
        crate::core::yikim_log(format!("iletişim jtonu hazır değil (oyun açılıyor): {e}"));
    }

    let _ = app.emit(
        "launch-progress",
        &launcher::LaunchProgress { stage: "starting".into(), percent: 92, detail: "Oyun başlatılıyor".into() },
    );

    // canlı oturum (istatistik)
    let session = Arc::new(stats::LiveSession::new(&inst.id, &version_id));
    // Hesap kimliği launch_game'a TAŞINIR; işaretleme için önce kopyalanır.
    let hesap_id = account.id.clone();
    let hesap_ad = account.name.clone();
    let pid = launcher::launch_game(app.clone(), inst.clone(), &version_id, account, &java_dir, session, server).await?;

    // NOT: Normal açılışta perde YOK. Perde yalnızca oyun içi YIKIM modundan gelen
    // mod değişikliği (restart) akışında açılır — bkz. cmd_restart_curtain_open.

    // oyun sürecini takip et — ÇOK OYUNLU: pid bir KÜMEYE eklenir (aynı anda
    // ikinci kopya / iki ayrı kurulum açık olabilir; engel yok).
    if let Some(state) = app.try_state::<crate::AppState>() {
        state.oyun_acildi(pid).await;
    }
    // Künye: bu kurulumda HANGİ hesapla bir oyun açık? (diğer launcher'ın
    // jeton yazımı bu oyunun oturumunu ezmesin diye diske işaretlenir)
    crate::curtain::oyun_acik_isaretle(&inst, &hesap_id, &hesap_ad, pid);

    // instance'ı "son oynanan" yap
    instances::update(&inst.id, |i| i.last_played = core::now_millis())?;

    // Oyun süreci doğdu: launcher penceresini gizle (RAM tasarrufu + masaüstü
    // temizliği). Oyun kapanınca curtain::handle_game_exit geri gösterir;
    // restart akışında perde altında tekrar hazır olur.
    // KOPYA açılışında gizleme YOK (kullanıcı iki oyunu birlikte izler).
    if pencereyi_gizle && cfg.hide_on_launch {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.hide();
        }
    }

    Ok(LaunchResponse { pid, instance_id: inst.id.clone() })
}

/// TÜM açık oyun süreçlerini kapat (çok oyunlu senaryoda tek düğme).
#[tauri::command]
pub async fn cmd_kill_game(app: AppHandle) -> Result<(), String> {
    let pidler: Vec<u32> = if let Some(state) = app.try_state::<crate::AppState>() {
        let mut kume = state.game_pids.write().await;
        let liste: Vec<u32> = kume.iter().copied().collect();
        kume.clear();
        liste
    } else {
        Vec::new()
    };
    if pidler.is_empty() {
        return Ok(());
    }
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let mut sys = System::new();
    let pid_listesi: Vec<Pid> = pidler.iter().map(|p| Pid::from_u32(*p)).collect();
    sys.refresh_processes(ProcessesToUpdate::Some(&pid_listesi), true);
    for pid in pid_listesi {
        if let Some(proc) = sys.process(pid) {
            proc.kill();
        }
    }
    Ok(())
}

/// Bu launcher'ın SÜREÇ-İÇİ hesap seçimini raporla (ayarlar sayfası bilgi
/// amacıyla gösterir: "bu pencere X olarak açıldı").
#[tauri::command]
pub async fn cmd_aktif_hesap_secimi() -> Result<String, String> {
    secili_hesap().map(|h| h.name).map_err(|e| e)
}

#[tauri::command]
pub async fn cmd_cancel_downloads() -> Result<(), String> {
    crate::util::cancel_all_downloads();
    Ok(())
}

#[tauri::command]
pub async fn cmd_check_updates() -> Result<serde_json::Value, String> {
    let current = env!("CARGO_PKG_VERSION");
    let latest = repos::latest_release_tag("YKSAMI1", "yikimlient").await;
    Ok(serde_json::json!({ "current": current, "latest": latest }))
}

/// Guncelleme teshisi: updater eklentisi "platform bulunamadi" derse, ayni
/// yayin dosyasini bizim HTTP istemcimizle indirip ne gordugumuzu raporlar.
/// Hata dondurmez (UI'da bilgi amacli gosterilir).
#[tauri::command]
pub async fn cmd_upd_teshis() -> serde_json::Value {
    const URL: &str =
        "https://github.com/YKSAMI1/yikimlient/releases/latest/download/latest.json";
    let current = env!("CARGO_PKG_VERSION");
    let mut durum: u16 = 0;
    let mut surum = String::new();
    let mut platformlar: Vec<String> = Vec::new();
    let mut hata = String::new();
    match crate::core::http_client()
        .get(URL)
        .header("User-Agent", "YIKIMLient")
        .send()
        .await
    {
        Ok(r) => {
            durum = r.status().as_u16();
            match r.text().await {
                Ok(govde) => match serde_json::from_str::<serde_json::Value>(&govde) {
                    Ok(js) => {
                        surum = js["version"].as_str().unwrap_or("").to_string();
                        if let Some(m) = js["platforms"].as_object() {
                            platformlar = m.keys().cloned().collect();
                            platformlar.sort();
                        }
                        if surum.is_empty() {
                            let kisa: String = govde.chars().take(120).collect();
                            hata = format!("beklenmeyen yanit: {kisa}");
                        }
                    }
                    Err(e) => {
                        let kisa: String = govde.chars().take(120).collect();
                        hata = format!("JSON cozulemedi ({e}) - yanit: {kisa}");
                    }
                },
                Err(e) => hata = format!("yanit okunamadi: {e}"),
            }
        }
        Err(e) => hata = format!("istek basarisiz: {e}"),
    }
    serde_json::json!({
        "current": current,
        "durum": durum,
        "surum": surum,
        "platformlar": platformlar,
        "hata": hata,
    })
}

#[derive(Serialize)]
pub struct CommunityStats {
    pub downloads: u64,
    pub stars: u64,
}

/// Topluluk istatistikleri: BENZERSİZ kurulum sayısı (Worker sayacı) + GitHub
/// yıldızı. GitHub release asset indirme sayısı kullanılmaz (her güncelleme
/// indirmesi sayıyı şişiriyordu). 5 dakika cache'li.
#[tauri::command]
pub async fn cmd_get_community_stats() -> Result<CommunityStats, String> {
    let cache_path = crate::core::app_dir().join("community-stats.json");
    let eski = std::fs::read_to_string(&cache_path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    let eski_downloads = eski.as_ref().and_then(|j| j["downloads"].as_u64()).unwrap_or(0);
    let eski_stars = eski.as_ref().and_then(|j| j["stars"].as_u64()).unwrap_or(0);
    let eski_kayit = eski.as_ref().and_then(|j| j["kurulum_kayit"].as_bool()).unwrap_or(false);
    // cache: 5 dakika
    if let Some(js) = &eski {
        let at = js["at"].as_i64().unwrap_or(0);
        if crate::core::now_millis() - at < 300_000 {
            return Ok(CommunityStats {
                downloads: js["downloads"].as_u64().unwrap_or(0),
                stars: js["stars"].as_u64().unwrap_or(0),
            });
        }
    }
    let cfg = crate::config::YikimConfig::load_or_default();
    let kurulum_id = cfg.kurulum_id.trim().to_string();
    let temel = crate::guvenlik_api::YAYIN_API_ADRESI.trim_end_matches('/');
    let istemci = crate::core::http_client();
    let mut kayit = eski_kayit;
    let mut downloads: Option<u64> = None;
    if !kurulum_id.is_empty() {
        let yanit = if !kayit {
            // İlk kez: kurulum kimliğini Worker'a kaydet (benzersiz satır).
            match istemci
                .post(format!("{temel}/v1/kurulum"))
                .header("User-Agent", "YIKIMLient")
                .json(&serde_json::json!({ "id": kurulum_id }))
                .send()
                .await
            {
                Ok(r) if r.status().is_success() => r.json::<serde_json::Value>().await.ok(),
                _ => None,
            }
        } else {
            match istemci
                .get(format!("{temel}/v1/kurulum"))
                .header("User-Agent", "YIKIMLient")
                .send()
                .await
            {
                Ok(r) if r.status().is_success() => r.json::<serde_json::Value>().await.ok(),
                _ => None,
            }
        };
        if let Some(js) = yanit {
            let sayi = js["kurulum"]
                .as_u64()
                .or_else(|| js["toplam"].as_u64())
                .or_else(|| js["count"].as_u64());
            if let Some(n) = sayi {
                downloads = Some(n);
                if !kayit {
                    // POST başarılıysa bir daha yazma isteği atma.
                    kayit = true;
                }
            }
        }
    }
    let downloads = downloads.unwrap_or(eski_downloads);
    let mut stars = eski_stars;
    if let Ok(js) = istemci
        .get("https://api.github.com/repos/YKSAMI1/yikimlient")
        .header("User-Agent", "YIKIMLient")
        .send()
        .await
    {
        if js.status().is_success() {
            if let Ok(repo) = js.json::<serde_json::Value>().await {
                stars = repo["stargazers_count"].as_u64().unwrap_or(eski_stars);
            }
        }
    }
    let _ = crate::util::write_json(
        &cache_path,
        &serde_json::json!({
            "at": crate::core::now_millis(),
            "downloads": downloads,
            "stars": stars,
            "kurulum_kayit": kayit,
        }),
    );
    Ok(CommunityStats { downloads, stars })
}

// ---------- Perde (oyun içi mod değişikliği akışı) ----------
// Akışın tamamı (perde aç → uygula → yeniden başlat → perdeyi kapat) curtain.rs'te
// Rust çekirdeğinde yürür. Aşağıdaki komutlar yalnızca elle teşhis/arayüz içindir.

/// Teşhis komutu: restart isteğini Rapide uygula (akış normalde bunu kendisi yapar).
#[tauri::command]
pub async fn cmd_restart_curtain_open(
    app: AppHandle,
) -> Result<Option<crate::curtain::CurtainPlanView>, String> {
    Ok(crate::curtain::open_restart_curtain(&app).await)
}

/// Teşhis komutu: restart isteğini uygula (perde event'leri yine canlı basılır).
#[tauri::command]
pub async fn cmd_process_restart_request(
    app: AppHandle,
) -> Result<Option<crate::curtain::CurtainPlan>, String> {
    crate::curtain::process_restart(&app).await
}

/// Perde penceresi yüklenince planı çeker (pencere açılış yarışını önler).
#[tauri::command]
pub async fn cmd_get_curtain_plan(
    app: AppHandle,
) -> Result<Option<crate::curtain::CurtainPlanView>, String> {
    if let Some(state) = app.try_state::<crate::AppState>() {
        Ok(state.curtain_plan.read().await.clone())
    } else {
        Ok(None)
    }
}

/// Perdeyi kapat (yeniden başlatma tamamlandığında frontend bu komutu çağırır).
/// Plan state'ini de temizler (bir sonraki akışta eski liste görünmesin).
#[tauri::command]
pub async fn cmd_curtain_ready(app: AppHandle) -> Result<(), String> {
    crate::curtain::close_curtain(&app).await;
    Ok(())
}

/// Oyun içi katalog isteklerini (catalog-request.json) izleyip yanıtla (catalog-response.txt).
/// Ön planda arka plan görevi olarak çalışır; launcher açık kaldığı sürece canlıdır.
// ---------- katalog arama onbellegi (internet doygunluk korumasi) ----------

type CatalogCache = std::sync::Mutex<std::collections::HashMap<String, (std::time::Instant, Vec<String>, String)>>;

fn catalog_cache() -> &'static CatalogCache {
    static CACHE: std::sync::OnceLock<CatalogCache> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn catalog_cache_get(key: &str) -> Option<(std::time::Instant, Vec<String>, String)> {
    catalog_cache().lock().ok()?.get(key).cloned()
}

fn catalog_cache_put(key: &str, rows: Vec<String>, header_err: String) {
    let mut map = match catalog_cache().lock() {
        Ok(m) => m,
        Err(_) => return,
    };
    // onbellegi sinirli tut (32 arama) — eski girdiler zaten TTL ile eskir
    if map.len() > 32 {
        map.clear();
    }
    map.insert(key.to_string(), (std::time::Instant::now(), rows, header_err));
}

/// Katalog yanitini diske yaz (YikimBridge.readCatalogResponse sozlesmesi):
/// 1. satir JSON baslik (mod `"id"` ANAHTARINI TIRNAKLI arar), 2+ satir sekme ayracli satirlar.
fn write_catalog_response(inst_dir: &std::path::Path, id: i64, source: &str, header_err: &str, rows: &[String]) {
    let resp_path = inst_dir.join(".yikim").join("catalog-response.txt");
    if let Some(parent) = resp_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let err_clean = header_err
        .replace('"', "'")
        .replace(['\n', '\r'], " ");
    let header = format!(
        "{{\"id\": {id}, \"source\": \"{source}\", \"error\": \"{err_clean}\", \"total\": {}}}\n",
        rows.len()
    );
    let mut out = header;
    for row in rows {
        out.push_str(row);
        out.push('\n');
    }
    let _ = std::fs::write(&resp_path, out);
}

pub fn spawn_catalog_watcher(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            // Oyun kapalıyken oyun içi istek dosyası oluşamaz: seyrek tara.
            let oyun = {
                use tauri::Manager;
                app.state::<crate::AppState>().oyun_var().await
            };
            tokio::time::sleep(std::time::Duration::from_millis(if oyun { 700 } else { 4000 })).await;
            let dir = crate::core::instances_dir();
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                // Oyun içi deri/pelerin/elitra seçimi (mod yazar, launcher uygular)
                let koz_istek = entry.path().join(".yikim").join("kozmetik-istek.txt");
                let skin_ekle = entry.path().join(".yikim").join("skin-ekle-istek.txt");
                let koz_katalog = entry.path().join(".yikim").join("kozmetik-katalog.txt");
                if koz_istek.is_file() || skin_ekle.is_file() || (!koz_katalog.is_file()
                    && entry.path().join(".yikim").is_dir()) {
                    if let Some(inst) = crate::instances::Instance::load(
                        &entry.file_name().to_string_lossy(),
                    ) {
                        crate::kozmetik_kopru::istek_isle(&inst);
                    }
                }
                let req_path = entry.path().join(".yikim").join("catalog-request.json");
                if !req_path.is_file() {
                    continue;
                }
                let Ok(content) = std::fs::read_to_string(&req_path) else { continue };
                // isteği hemen sil (tek kullanımlık)
                let _ = std::fs::remove_file(&req_path);
                let Ok(req) = serde_json::from_str::<serde_json::Value>(&content) else { continue };
                let id = req["id"].as_i64().unwrap_or(0);
                let query = req["query"].as_str().unwrap_or("").to_string();
                let source = req["source"].as_str().unwrap_or("all").to_string();
                let limit = req["limit"].as_u64().unwrap_or(20).min(40) as usize;
                // mod v1.3.1 catalog isteğine "instance" YAZMAZ → isteğin bulunduğu
                // kurulum klasörünün adı kimliktir (restart isteğindekiyle aynı tolerans)
                let mut instance_id = req["instance"].as_str().unwrap_or("").to_string();
                if instance_id.is_empty() {
                    instance_id = entry.file_name().to_string_lossy().to_string();
                }

                let inst = crate::instances::Instance::load(&instance_id);
                let loader = inst.as_ref().map(|i| i.mod_loader.clone()).unwrap_or_default();
                let mc = inst.as_ref().map(|i| i.mc_version.clone()).unwrap_or_default();
                // sürüm süzgeci: kurulum çözülemediyse süzmesiz ara (sonuç gelmesin diye boş durma)
                let version_filter: Vec<String> = if mc.is_empty() { vec![] } else { vec![mc.clone()] };

                // INTERNET KORUMASI: ayni arama 10 dk icinde tekrar gelirse AG'A CIKMA -
                // onbellekten yanitla. Oyun sirasinda katalog ayni aramayi tekrarlarsa
                // (log'da 2-3 dk arayla tekrar goruldu) internet doyuyordu.
                let cache_key = format!("{query}|{source}|{limit}|{loader}|{mc}");
                if let Some((at, rows, header_err)) = catalog_cache_get(&cache_key) {
                    if at.elapsed() < std::time::Duration::from_secs(600) {
                        write_catalog_response(&entry.path(), id, &source, &header_err, &rows);
                        core::yikim_log(format!("katalog onbellekten yanitlandi: {instance_id} (id:{id}, ag yok)"));
                        continue;
                    }
                }

                let mut header_err = "".to_string();
                let mut rows: Vec<String> = Vec::new();
                // katalog ikonlarını önden indirmek için URL listesi
                let mut icon_urls: Vec<String> = Vec::new();
                let search_sources: Vec<&str> = if source == "all" {
                    vec!["modrinth", "curseforge"]
                } else {
                    vec![match source.as_str() { "curseforge" => "curseforge", _ => "modrinth" }]
                };
                for src in &search_sources {
                    if *src == "curseforge" && !repos::curseforge_available() {
                        continue;
                    }
                    match repos::search_all(&query, "mod", &version_filter, &loader, 0, limit).await {
                        Ok((results, _)) => {
                            for r in results.into_iter().filter(|r| search_sources.contains(&r.source.as_str())) {
                                // açıklamada sekme/newline olursa satır parse'ı bozulur — temizle
                                let desc = r.description.replace(['\t', '\n', '\r'], " ");
                                let title = r.title.replace(['\t', '\n', '\r'], " ");
                                if !r.icon_url.is_empty() && !r.icon_url.starts_with("data:") {
                                    icon_urls.push(r.icon_url.clone());
                                }
                                rows.push(format!(
                                    "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                                    r.id, title, desc, r.downloads, r.author, r.source, r.icon_url
                                ));
                            }
                        }
                        Err(e) => header_err = e,
                    }
                }

                // yanıtı yaz — YikimBridge.readCatalogResponse sözleşmesi:
                //   1. satır: JSON biçimli başlık. Mod `"id"` ANAHTARINI TIRNAKLI arar
                //   (YikimJson needle = "key"), id kendi istek numarasıyla eşleşmezse
                //   yanıtı reddeder. Metin değerler tırnaklı, sayılar düz.
                //   2+ satır: sekme ayraçlı slug, başlık, açıklama, indirme, yazar…
                catalog_cache_put(&cache_key, rows.clone(), header_err.clone());

                // ÖNCE İKONLAR: mod ilk karede gerçek logoları görsün (yanıt
                // yazıldıktan sonra indirilirse ilk liste harf rozetleriyle açılıyordu).
                // KATALOG İKONLARI: arama sonuçlarının ikonlarını da önden indir.
                // Mod ağa dokunmaz; YikimIcons yalnız yerel PNG'den doku kurar.
                // İndirilmezse katalogda yalnız harf rozetleri görünür (kullanıcı hatası).
                {
                    let icons_dir = entry.path().join(".yikim").join("icons");
                    let _ = std::fs::create_dir_all(&icons_dir);
                    // 40 PARALEL DEGIL — 5'lik gruplar halinde indir (internet doygunluk korumasi)
                    for chunk in icon_urls.chunks(5) {
                        let mut jobs = Vec::new();
                        for r in chunk {
                            let url = r.clone();
                            let dir2 = icons_dir.clone();
                            jobs.push(tokio::spawn(async move {
                                crate::commands::download_icon_png(&url, &dir2).await;
                            }));
                        }
                        for j in jobs {
                            let _ = j.await;
                        }
                    }
                }
                // yanıt (ikonlar hazır olduktan sonra)
                let resp_path = entry.path().join(".yikim").join("catalog-response.txt");
                if let Some(parent) = resp_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let err_clean = header_err
                    .replace('"', "'")
                    .replace(['\n', '\r'], " ");
                let header = format!(
                    "{{\"id\": {id}, \"source\": \"{source}\", \"error\": \"{err_clean}\", \"total\": {}}}\n",
                    rows.len()
                );
                let mut out = header;
                for row in rows {
                    out.push_str(&row);
                    out.push('\n');
                }
                let _ = std::fs::write(&resp_path, out);
                core::yikim_log(format!("oyun içi katalog yanıtı yazıldı: {instance_id} (id:{id})"));
            }
        }
    });
}

// ---------- Loglar ----------

#[derive(Serialize)]
pub struct LogFileInfo {
    /// "live" için rezerve değil; dosya kimliği ("yikimlient-latest.log", "latest.log" veya "2026-10-07-1.log.gz")
    pub id: String,
    pub label: String,
    pub date: String,
    pub time: String,
    pub size: u64,
}

fn push_log_file(
    out: &mut Vec<LogFileInfo>,
    p: &std::path::Path,
    id: String,
    label: String,
    date_override: Option<String>,
) {
    let meta = std::fs::metadata(p).ok();
    let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let (date, time) = match (date_override, meta.and_then(|m| m.modified().ok())) {
        (Some(d), Some(t)) => {
            let dt: chrono::DateTime<chrono::Local> = t.into();
            (d, dt.format("%H:%M").to_string())
        }
        (None, Some(t)) => {
            let dt: chrono::DateTime<chrono::Local> = t.into();
            (dt.format("%Y-%m-%d").to_string(), dt.format("%H:%M").to_string())
        }
        _ => ("-".into(), "-".into()),
    };
    out.push(LogFileInfo { id, label, date, time, size });
}

/// Kurulumun geçmiş log dosyalarını listele: launcher logu + Minecraft'ın
/// döndürdüğü (latest.log + *.log.gz) oturumlar. En yeniden eskiye sıralı.
#[tauri::command]
pub async fn cmd_list_logs(instance_id: String) -> Result<Vec<LogFileInfo>, String> {
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    let dir = inst.dir();
    let mut out: Vec<LogFileInfo> = Vec::new();

    // launcher'ın kendi logu (son oturum)
    let yl = dir.join("yikimlient-latest.log");
    if yl.is_file() {
        push_log_file(&mut out, &yl, "yikimlient-latest.log".into(), "Son oturum (launcher)".into(), None);
    }

    // Minecraft log klasörü
    let mc_logs = dir.join("logs");
    if let Ok(entries) = std::fs::read_dir(&mc_logs) {
        let mut files: Vec<(String, std::path::PathBuf)> = entries
            .flatten()
            .map(|e| (e.file_name().to_string_lossy().to_string(), e.path()))
            .filter(|(name, p)| p.is_file() && (name == "latest.log" || name.ends_with(".log.gz")))
            .collect();
        // dosya adları tarihle başlar → ada göre tersten = en yeni önce
        files.sort_by(|a, b| b.0.cmp(&a.0));
        for (name, p) in files {
            if name == "latest.log" {
                push_log_file(&mut out, &p, name.clone(), "Mevcut oturum (Minecraft)".into(), None);
            } else {
                // "2026-10-07-1.log.gz" → tarih dosya adının ilk 10 karakteri
                let date = name.get(0..10).unwrap_or("-").to_string();
                let label = format!("Oturum {}", name.trim_end_matches(".log.gz"));
                push_log_file(&mut out, &p, name, label, Some(date));
            }
        }
    }
    Ok(out)
}

/// Bir log dosyasının içeriğini oku (.gz olanları açarak).
#[tauri::command]
pub async fn cmd_read_log(instance_id: String, file_id: String) -> Result<String, String> {
    let inst = Instance::load(&instance_id).ok_or("kurulum bulunamadı")?;
    // güvenlik: yalnızca bilinen ad yapısındaki dosyalar, yol geçişi yok
    if file_id.contains('/') || file_id.contains('\\') || file_id.contains("..") {
        return Err("geçersiz log dosyası".into());
    }
    let allowed =
        file_id == "yikimlient-latest.log" || file_id == "latest.log" || file_id.ends_with(".log.gz");
    if !allowed {
        return Err("geçersiz log dosyası".into());
    }
    let path = if file_id == "yikimlient-latest.log" {
        inst.dir().join(&file_id)
    } else {
        inst.dir().join("logs").join(&file_id)
    };
    if !path.is_file() {
        return Err("log dosyası bulunamadı".into());
    }
    let content = if file_id.ends_with(".gz") {
        use std::io::Read;
        let f = std::fs::File::open(&path).map_err(|e| e.to_string())?;
        let mut d = flate2::read::GzDecoder::new(f).take(4_000_000);
        let mut buf = Vec::new();
        d.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        String::from_utf8_lossy(&buf).into_owned()
    } else {
        std::fs::read_to_string(&path).map_err(|e| e.to_string())?
    };
    // aşırı büyük loglar: sondan kırpılmış göster (UI'yi kilitlemesin)
    const MAX: usize = 600_000;
    if content.len() > MAX {
        let mut idx = content.len() - MAX;
        while !content.is_char_boundary(idx) {
            idx += 1;
        }
        return Ok(format!(
            "… dosyanın başı kırpıldı (son {} KB gösteriliyor) …\n{}",
            MAX / 1024,
            &content[idx..]
        ));
    }
    Ok(content)
}

/// Zip arşivini hedef klasöre aç (içinde tek kök klasör varsa onu sadeleştirir).
fn unzip_to_dir(zip_path: &std::path::Path, dest: &std::path::Path) -> Result<(), String> {
    let f = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    // kök klasör tespiti: tüm dosya girişleri aynı "X/" ile başlıyorsa bir seviye sadeleştir
    let mut root: Option<String> = None;
    for i in 0..archive.len() {
        let name = archive.by_index(i).map_err(|e| e.to_string())?.name().to_string();
        if name.is_empty() || name.ends_with('/') { continue; }
        match &root {
            None => { root = name.split('/').next().map(|s| s.to_string()); }
            Some(r) => {
                if !name.starts_with(r.as_str()) { root = None; break; }
            }
        }
    }
    for i in 0..archive.len() {
        let mut zf = archive.by_index(i).map_err(|e| e.to_string())?;
        let rel = match zf.enclosed_name() {
            Some(p) => p.to_path_buf(),
            None => continue,
        };
        // kök klasörü kırpmak saves/<ad>/level.dat yapısını garanti eder
        let rel = match &root {
            Some(r) => match rel.strip_prefix(r) {
                Ok(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
                _ => continue,
            },
            None => rel,
        };
        let out = dest.join(&rel);
        if zf.is_dir() {
            let _ = std::fs::create_dir_all(&out);
            continue;
        }
        if let Some(p) = out.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let mut w = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut zf, &mut w).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod cok_oyunlu_testleri {
    use super::*;

    /// Ortam değişkenini (YIKIM_APP_DIR) izole bir dizine çevirir + test
    /// sonunda geri alır. Kilit: paylaşılan ortam değişkenine dokunan
    /// testler seri koşar (bkz. test_kilit).
    fn izole_dizin() -> (std::path::PathBuf, std::sync::MutexGuard<'static, ()>) {
        let kilit = crate::test_kilit::kilitle();
        let d = std::env::temp_dir().join(format!("yikim-cok-{}", rand::random::<u64>()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("geçici dizin");
        std::env::set_var("YIKIM_APP_DIR", &d);
        (d, kilit)
    }

    fn temizle(d: &std::path::Path) {
        std::env::remove_var("YIKIM_APP_DIR");
        let _ = std::fs::remove_dir_all(d);
    }

    /// `--hesap <id>` / `--account <id>` argüman ayrıştırması.
    #[test]
    fn hesap_argumanlari_ayiklanir() {
        let ayikla = |v: &[&str]| {
            hesap_argumanini_ayikla(
                &v.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            )
        };
        // boşluklu iki yazım da
        assert_eq!(ayikla(&["--hesap", "acc-b"]).as_deref(), Some("acc-b"));
        assert_eq!(ayikla(&["--account", "acc-a"]).as_deref(), Some("acc-a"));
        // eşitlikli yazım
        assert_eq!(ayikla(&["--hesap=acc-c"]).as_deref(), Some("acc-c"));
        assert_eq!(ayikla(&["--account=acc-d"]).as_deref(), Some("acc-d"));
        // başka argümanlar (probe, .yikimpack) hesap sanılmaz
        assert_eq!(ayikla(&["--__yikim_probe", "inst-1"]), None);
        assert_eq!(ayikla(&["paket.yikimpack"]), None);
        assert_eq!(ayikla(&[]), None);
        // eksik/bozuk değer → yok
        assert_eq!(ayikla(&["--hesap"]), None);
        assert_eq!(ayikla(&["--hesap", "   "]), None);
        assert_eq!(ayikla(&["--hesap", "--baska-bayrak"]), None);
        // birden fazla verilirse SON verilen kazanır
        assert_eq!(ayikla(&["--hesap", "1", "--hesap", "2"]).as_deref(), Some("2"));
    }

    #[test]
    fn hesap_gecersiz_kilma_bilinmeyen_id_varsayilana_sessizce_doner() {
        let (d, _kilit) = izole_dizin();
        let hesaplar = vec![
            auth::Account { id: "acc-a".into(), name: "A".into(), kind: "offline".into(), ..Default::default() },
            auth::Account { id: "acc-b".into(), name: "B".into(), kind: "offline".into(), ..Default::default() },
        ];
        save_accounts(&hesaplar).unwrap();
        let mut cfg = YikimConfig::load_or_default();
        cfg.last_selected_account = "acc-a".into();
        cfg.save().unwrap();

        // geçersiz kılma yok → config'teki varsayılan
        hesap_geversiz_kilma_temizle();
        assert_eq!(secili_hesap().unwrap().id, "acc-a");

        // BİLİNMEYEN id → hata fırlatma, sessizce varsayılana dön
        hesap_geversiz_kilma_kur("boyle-bir-hesap-yok");
        assert_eq!(secili_hesap().unwrap().id, "acc-a");
        // eski adlı yardımcı da aynı merkezden okur
        assert_eq!(selected_account().unwrap().id, "acc-a");

        // bilinen id → o hesap (iki launcher = iki hesap)
        hesap_geversiz_kilma_kur("acc-b");
        assert_eq!(secili_hesap().unwrap().id, "acc-b");
        assert_eq!(hesap_geversiz_kilma().as_deref(), Some("acc-b"));

        // süreç sonu: kalıcı yazılmamış olmalı
        assert_eq!(YikimConfig::load_or_default().last_selected_account, "acc-a");

        hesap_geversiz_kilma_temizle();
        temizle(&d);
    }

    /// Çok oyunlu pid kümesi: başlatınca artar, son oyun kapanınca boşalır.
    #[tokio::test]
    async fn cok_oyunlu_pid_kumesi() {
        let state = crate::AppState::new(YikimConfig::default());
        assert!(!state.oyun_var().await, "başlangıçta oyun açık olmamalı");

        state.oyun_acildi(1001).await;
        state.oyun_acildi(1002).await; // ikinci kopya — engel yok
        assert!(state.oyun_var().await);
        assert_eq!(state.game_pids.read().await.len(), 2);

        // bir oyun kapandı: küme boşalmadı → pencere gizli KALIR
        assert!(!state.oyun_kapandi(1001).await);
        assert!(state.oyun_var().await);

        // son oyun kapandı → pencere geri gösterilebilir
        assert!(state.oyun_kapandi(1002).await);
        assert!(!state.oyun_var().await);
        assert_eq!(state.game_pids.read().await.len(), 0);
    }
}

#[cfg(test)]
mod yerlesik_emote_testleri {
    /// Paket animasyonlarının HEPSİ çözülebilmeli ve Türkçe ad taşımalı.
    /// Bozuk bir dosya sessizce listeden düşer → kullanıcı animasyonu hiç görmez.
    #[test]
    fn yerlesik_animasyonlar_cozulur() {
        for (slug, baslik, bayt) in super::YERLESIK_EMOTELER {
            let icerik = super::emote_icerik_coz(bayt)
                .unwrap_or_else(|e| panic!("{slug} çözülemedi: {e}"));
            let js: serde_json::Value =
                serde_json::from_str(&icerik).unwrap_or_else(|e| panic!("{slug} json değil: {e}"));
            assert!(
                js.get("emote").is_some(),
                "{slug} emote alanı yok (beklenen eski Emotecraft biçimi)"
            );
            assert!(!baslik.trim().is_empty(), "{slug} Türkçe adı boş");
            let hareket = js["emote"]["moves"].as_array().map(|m| m.len()).unwrap_or(0);
            assert!(hareket > 0, "{slug} hiç hareket içermiyor");
        }
    }

    /// Rozet PNG'si 64 renkten üretilir, 8×8 olur ve boş pikseller saydamdır.
    #[test]
    fn rozet_png_uretimi() {
        let mut pikseller = vec![String::new(); 64];
        pikseller[0] = "#ff5a24".into();
        pikseller[63] = "#5b9dff".into();
        let png = crate::rozet::pikselleri_png(&pikseller).expect("png üretilemedi");
        let img = image::load_from_memory(&png).expect("png okunamadı").to_rgba8();
        assert_eq!((img.width(), img.height()), (8, 8));
        assert_eq!(img.get_pixel(0, 0).0, [0xff, 0x5a, 0x24, 0xff]);
        assert_eq!(img.get_pixel(7, 7).0, [0x5b, 0x9d, 0xff, 0xff]);
        assert_eq!(img.get_pixel(1, 0).0[3], 0, "boş piksel saydam olmalı");
        // yanlış uzunluk reddedilir
        assert!(crate::rozet::pikselleri_png(&pikseller[..10]).is_err());
    }

    /// Ham RGBA ("x") bayt sırası R,G,B,A — turuncu kalp karşı tarafta mavi
    /// çıkmasın diye kanal sırası sözleşme hâline getirildi.
    #[test]
    fn rozet_px_kanal_sirasi() {
        use base64::Engine as _;
        let mut pikseller = vec![String::new(); 64];
        pikseller[0] = "#ff7a18".into();
        let px = crate::rozet::pikselleri_px(&pikseller).expect("px üretilemedi");
        let bayt = base64::engine::general_purpose::STANDARD
            .decode(px)
            .expect("base64 çözülemedi");
        assert_eq!(bayt.len(), 256, "64 piksel x 4 bayt olmalı");
        assert_eq!(&bayt[0..4], &[0xff, 0x7a, 0x18, 0xff], "R,G,B,A sırası");
        assert_eq!(&bayt[4..8], &[0, 0, 0, 0], "boş piksel saydam olmalı");
    }
}


/// Aktif hesabın deri PNG'sini `.yikim/deri.png`'ye kopyalar; oyun içi sade
/// menü karakteri ve kendi gövdemiz bunu kullanır. Ayrıca gövde varyantını
/// (slim/klasik) `.yikim/skin-slim` olarak yazar.
///
/// Hesap geçişinde de çağrılır (launcher'da hesap seçimi + oyun içi hesap
/// değişimi): eski hesabın derisi yeni hesapta görünmesin. Cache'teki dosya
/// yoksa Microsoft hesabında dosya kaldırılır (oyunun kendi Mojang skini
/// görünsün), çatlak hesapta gömülü varsayılan yazılır.
pub(crate) fn write_oyun_derisi(inst: &Instance, acc: &crate::auth::Account) {
    let dir = inst.dir().join(".yikim");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let hedef = dir.join("deri.png");
    // `skin.png` de aynı deriyi taşır: oyun içi Plus gardırop/gövde kodu ve
    // hesap değişimi bu dosyayı da okur; yalnız `deri.png` yazılınca eski
    // hesabın skini `skin.png`'de kalıyordu.
    let skin_hedef = dir.join("skin.png");
    let slim_hedef = dir.join("skin-slim");
    let anahtar = acc.uuid.replace('-', "");
    let cache_kok = core::app_dir().join("cache");
    let png = if anahtar.is_empty() {
        None
    } else {
        std::fs::read(cache_kok.join(format!("skin-{anahtar}.png")))
            .ok()
            .filter(|b| !b.is_empty())
    };
    match png {
        Some(bayt) => {
            for hedef in [&hedef, &skin_hedef] {
                let ayni = std::fs::read(hedef).map(|m| m == bayt).unwrap_or(false);
                if !ayni {
                    let _ = std::fs::write(hedef, &bayt);
                }
            }
            let slim = std::fs::read_to_string(cache_kok.join(format!("skin-{anahtar}.json")))
                .ok()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                .and_then(|j| j["slim"].as_bool())
                .unwrap_or(false);
            let slim_bayt: &[u8] = if slim { b"1" } else { b"0" };
            if std::fs::read(&slim_hedef).ok().as_deref() != Some(slim_bayt) {
                let _ = std::fs::write(&slim_hedef, slim_bayt);
            }
        }
        None if acc.kind == "microsoft" => {
            let _ = std::fs::remove_file(&hedef);
            let _ = std::fs::remove_file(&skin_hedef);
            let _ = std::fs::remove_file(&slim_hedef);
        }
        None => {
            for hedef in [&hedef, &skin_hedef] {
                let ayni = std::fs::read(hedef)
                    .map(|m| m.as_slice() == VARSAYILAN_STEVE)
                    .unwrap_or(false);
                if !ayni {
                    let _ = std::fs::write(hedef, VARSAYILAN_STEVE);
                }
            }
            if std::fs::read(&slim_hedef).ok().as_deref() != Some(b"0".as_slice()) {
                let _ = std::fs::write(&slim_hedef, b"0");
            }
        }
    }
}


#[cfg(test)]
mod hesap_kalici_testleri {
    use super::*;

    /// Kullanıcı şikâyeti: "kayıtlı hesaplar/şifreler kayboldu".
    /// Bu test o veriyi koruyan zinciri kilitler: diske yazılan `accounts.json`
    /// okunduğunda TÜM hesaplar (çevrimdışı + Microsoft) ve jeton alanları
    /// birebir geri gelmeli. Bir alan kaybı burada patlar.
    #[test]
    fn hesaplar_json_kaybi_olmaz() {
        let (dizin, _kilit) = izole_dizin_hesap();
        let yolum = dizin.join("accounts.json");
        // Gerçek dosyanın biçimi: 3 çevrimdışı + 1 Microsoft (jeton dolu).
        let gercek = r#"[
  {"id":"offline:5778f908-c73b-39fc-8b10-c6b1af474212","name":"zurna","type":"offline","uuid":"5778f908-c73b-39fc-8b10-c6b1af474212","access_token":"","refresh_token":"","expires_at":0},
  {"id":"offline:ff92a81d-3e78-3c93-ada2-f58e54a2fb4e","name":"zunraa","type":"offline","uuid":"ff92a81d-3e78-3c93-ada2-f58e54a2fb4e","access_token":"","refresh_token":"","expires_at":0},
  {"id":"offline:25a2e9d1-9af8-3c09-86b9-5e8d72985e30","name":"niger","type":"offline","uuid":"25a2e9d1-9af8-3c09-86b9-5e8d72985e30","access_token":"","refresh_token":"","expires_at":0},
  {"id":"ms:d5088ed17280466b8baaa369a6693054","name":"YKSAMI1","type":"microsoft","uuid":"d5088ed1-7280-466b-8baa-a669a6693054","access_token":"JETON-A","refresh_token":"YENILE-B","expires_at":1797359869370}
]"#;
        std::fs::write(&yolum, gercek).expect("accounts.json yazılamadı");

        // 1) OKUMA: dört hesap de gerçek biçimde ayrışmalı
        let list = load_accounts();
        assert_eq!(list.len(), 4, "dört kayıtlı hesap okunmalı");
        assert_eq!(list.iter().filter(|a| a.kind == "offline").count(), 3);
        assert_eq!(list.iter().filter(|a| a.kind == "microsoft").count(), 1);
        let ms = list.iter().find(|a| a.kind == "microsoft").expect("ms hesap yok");
        assert_eq!(ms.access_token, "JETON-A", "Microsoft jetonu korunmalı");
        assert_eq!(ms.refresh_token, "YENILE-B", "yenileme jetonu korunmalı");
        assert_eq!(ms.expires_at, 1797359869370);

        // 2) YAZMA: yeni hesap ekle (cmd_add_offline_account akışı) - eskiler düşmemeli
        let yeni = auth::offline_account("yenihesap");
        let yeni_id = yeni.id.clone();
        assert!(yeni_id.starts_with("offline:"), "çevrimdışı kimlik öneki");
        let mut list2 = list.clone();
        list2.retain(|a| a.id != yeni_id);
        list2.push(yeni);
        save_accounts(&list2).expect("kaydetme başarısız");

        // 3) YENİDEN OKUMA: 5 hesap, jetonlar hâlâ yerinde
        let son = load_accounts();
        assert_eq!(son.len(), 5, "yeni hesap eklendikten sonra 5 olmalı");
        let ms2 = son.iter().find(|a| a.kind == "microsoft").expect("ms hesap kayboldu");
        assert_eq!(ms2.access_token, "JETON-A", "kaydetme Microsoft jetonunu yememeli");
        assert_eq!(ms2.refresh_token, "YENILE-B");
        assert!(son.iter().any(|a| a.name == "zurna"), "çevrimdışı hesap düşmemeli");

        // 4) Silme yalnızca istenen hesabı alsın
        let mut list3 = son.clone();
        list3.retain(|a| a.id != yeni_id);
        save_accounts(&list3).expect("kaydetme başarısız");
        assert_eq!(load_accounts().len(), 4, "silme sonrası 4 kalmali");

        temizle_hesap(&dizin);
    }

    /// Bozuk/yarım dosyada panic DEĞİL, boş liste: kullanıcı oyunu açabilmeli.
    #[test]
    fn bozuk_hesaplar_json_panik_etmez() {
        let (dizin, _kilit) = izole_dizin_hesap();
        std::fs::write(dizin.join("accounts.json"), "{[bozuk").expect("yazma");
        assert_eq!(load_accounts().len(), 0, "bozuk dosya boş liste dönmeli");
        temizle_hesap(&dizin);
    }

    /// Oyun köprüsü dosyası (.yikim/hesaplar.json) TÜM hesapları taşımalı:
    /// oyun içi hesap değiştiricide 4 hesap görünmeli.
    #[test]
    fn oyun_koprusu_tum_hesaplari_yazar() {
        let (dizin, _kilit) = izole_dizin_hesap();
        std::fs::write(
            dizin.join("accounts.json"),
            r#"[{"id":"offline:aaa","name":"bir","type":"offline","uuid":"aaa","access_token":"","refresh_token":"","expires_at":0},
                {"id":"ms:bbb","name":"iki","type":"microsoft","uuid":"bbb","access_token":"T","refresh_token":"R","expires_at":1}]"#,
        )
        .expect("yazma");
        let inst = Instance { id: "test".into(), name: "Test".into(), ..Default::default() };
        crate::hesap_kopru::write_hesaplar(&inst);
        let okunan: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(inst.dir().join(".yikim").join("hesaplar.json")).expect("okunamadı"))
                .expect("json değil");
        let hesaplar = okunan["hesaplar"].as_array().expect("hesaplar dizisi yok");
        assert_eq!(hesaplar.len(), 2, "köprüde iki hesap olmalı");
        assert_eq!(hesaplar[0]["ad"], "bir");
        assert_eq!(hesaplar[1]["ad"], "iki");
        assert_eq!(okunan["aktif"], "offline:aaa", "varsayılan aktif hesap");
        temizle_hesap(&dizin);
    }

    fn izole_dizin_hesap() -> (std::path::PathBuf, std::sync::MutexGuard<'static, ()>) {
        let kilit = crate::test_kilit::kilitle();
        let d = std::env::temp_dir().join(format!("yikim-hesap-{}", rand::random::<u64>()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("geçici dizin");
        std::env::set_var("YIKIM_APP_DIR", &d);
        (d, kilit)
    }

    fn temizle_hesap(d: &std::path::Path) {
        std::env::remove_var("YIKIM_APP_DIR");
        let _ = std::fs::remove_dir_all(d);
    }
}