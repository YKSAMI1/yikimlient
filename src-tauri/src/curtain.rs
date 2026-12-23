use crate::core::{instances_dir, yikim_log};
use serde::Deserialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager};

/// Perde (curtain) yalnızca RESTART akışında açılır: oyun içi YIKIM modundan
/// mod aç/kapa sonrası oyun kapanınca, değişiklikler canlı uygulanırken.
/// Normal oyun açılışında perde YOKTUR — oyun direkt görünür.
///
/// Sözleşme (yikim-mod YikimBridge ile birebir):
///   .yikim/restart-request.json  → mod yazar: mod aç/kapat + katalog kurulum istekleri
///   .yikim/catalog-request.json  → mod yazar: "şunu ara"
///   .yikim/catalog-response.txt  → launcher yazar: arama sonucu
///   .yikim/ready                 → mod yazar: oyun ana menüsü hazır (bilgi amaçlı)

#[derive(Debug, Deserialize)]
pub struct RestartRequest {
    #[allow(dead_code)]
    pub at: Option<i64>,
    #[allow(dead_code)]
    pub reason: Option<String>,
    #[serde(default)]
    pub instance: String,
    #[serde(default)]
    pub mods: Vec<ModDecision>,
    #[serde(default)]
    pub installs: Vec<InstallRequest>,
}

#[derive(Debug, Deserialize)]
pub struct ModDecision {
    pub id: String,
    pub file: String,
    #[serde(rename = "on")]
    pub on: bool,
}

#[derive(Debug, Deserialize)]
pub struct InstallRequest {
    pub source: String,
    pub id: String,
    #[allow(dead_code)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct CurtainPlan {
    pub instance_id: String,
    pub toggles: u32,
    pub installs: u32,
}

pub fn state_dir(inst: &crate::instances::Instance) -> PathBuf {
    inst.dir().join(".yikim")
}

pub fn restart_request_path(inst: &crate::instances::Instance) -> PathBuf {
    state_dir(inst).join("restart-request.json")
}

pub fn ready_path(inst: &crate::instances::Instance) -> PathBuf {
    state_dir(inst).join("ready")
}

pub fn catalog_request_path(inst: &crate::instances::Instance) -> PathBuf {
    state_dir(inst).join("catalog-request.json")
}

pub fn catalog_response_path(inst: &crate::instances::Instance) -> PathBuf {
    state_dir(inst).join("catalog-response.txt")
}

/// ÇOK OYUNLU: kurulumda şu an oynanan bir oyunun künyesi.
/// `.yikim/oyun.acik` = {"hesap","ad","pid","at"} — başlatılırken yazılır,
/// oyun kapanınca silinir. Amaç: BAŞKA launcher'ın (farklı hesapla) açtığı
/// oyunun `oturum.json` jetonunu ezmemek (mod her istekte bu dosyayı okur).
pub fn oyun_acik_path(inst: &crate::instances::Instance) -> PathBuf {
    state_dir(inst).join("oyun.acik")
}

/// Oyun doğdu: künyeyi yaz (hangi hesabın, hangi pid ile açtığı).
pub fn oyun_acik_isaretle(
    inst: &crate::instances::Instance,
    hesap_id: &str,
    hesap_ad: &str,
    pid: u32,
) {
    let yol = oyun_acik_path(inst);
    let govde = format!(
        "{{\"hesap\": {:?}, \"ad\": {:?}, \"pid\": {}, \"at\": {}}}\n",
        hesap_id,
        hesap_ad,
        pid,
        crate::core::now_millis()
    );
    if let Some(parent) = yol.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(e) = std::fs::write(&yol, govde) {
        yikim_log(format!("oyun.acik yazılamadı: {e}"));
    }
}

/// Oyun kapandı: künyeyi sil.
pub fn oyun_acik_sil(inst: &crate::instances::Instance) {
    let _ = std::fs::remove_file(oyun_acik_path(inst));
}

/// OYUN İÇİ HESAP DEĞİŞTİRME: kurulumdaki açık-oyun könyesinin hesabını
/// güncelle (pid korunur).
///
/// NEDEN: könye eski hesapta kalırsa periyodik jeton yazımı
/// (`iletisim::oturum_tazele`) "başka hesabın oyunu açık" deyip bu kurulumun
/// `oturum.json`'unu yazmaz → yeni hesabın iletişim jetonu süresi dolunca
/// bağlantı düşer ("giriş yapılmamış" ekranı).
pub fn oyun_acik_hesap_degistir(inst: &crate::instances::Instance, yeni_id: &str, yeni_ad: &str) {
    let yol = oyun_acik_path(inst);
    let Ok(metin) = std::fs::read_to_string(&yol) else {
        return; // könye yok: açık oyun işareti de yok — yazılacak bir şey yok
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&metin) else {
        return;
    };
    let pid = v["pid"].as_u64().unwrap_or(0) as u32;
    let sahip = v["hesap"].as_str().unwrap_or("");
    if pid == 0 || sahip == yeni_id {
        return;
    }
    oyun_acik_isaretle(inst, yeni_id, yeni_ad, pid);
}

/// Açık oyunun künyesindeki hesap kimliği — yani BU oyunu hangi launcher
/// hesabı açtı. Yoksa `None` (oyun açık değil / künye silinmiş).
///
/// Oyun içi hesap değiştirmede kimin seçimini güncelleyeceğimizi buna bakarak
/// kararlarız: iki launcher açıkken B'nin penceresinde görünen istek, A'nın
/// oyunundan gelmiş olabilir — B'nin kendi seçimi değişmemeli.
pub fn oyun_acik_hesap(inst: &crate::instances::Instance) -> Option<String> {
    let metin = std::fs::read_to_string(oyun_acik_path(inst)).ok()?;
    let v: serde_json::Value = serde_json::from_str(&metin).ok()?;
    v.get("hesap")
        .and_then(|h| h.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Süreç yaşıyor mu? (künyedeki pid; çökmüş launcher'ın künyesi geçersiz sayılır)
fn pid_canli(pid: u32) -> bool {
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), true);
    sys.process(Pid::from_u32(pid)).is_some()
}

/// Bu kurulumda ŞU AN başka bir hesabın oyunu açık mı?
///
/// Çok launcher senaryosu: launcher A hesabı A ile, launcher B hesabı B ile
/// açıldığında B'nin periyodik jeton yazımı A'nın oynadığı kurulumun
/// `oturum.json`'unu ezmesin. Aynı hesapsa yazım serbest (zararsız tazeleme).
pub fn baska_hesabin_oyunu_acik(inst: &crate::instances::Instance, hesap_id: &str) -> bool {
    let yol = oyun_acik_path(inst);
    let Ok(metin) = std::fs::read_to_string(&yol) else {
        return false; // işaret yok → yazım serbest
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&metin) else {
        return false; // bozuk künye → yok say
    };
    let sahip = v["hesap"].as_str().unwrap_or("");
    let pid = v["pid"].as_u64().unwrap_or(0) as u32;
    if sahip.is_empty() || pid == 0 {
        return false;
    }
    // aynı hesap: yazım serbest
    if sahip == hesap_id {
        return false;
    }
    // farklı hesap ama süreç ölmüşse (çökmüş launcher) künye geçersiz
    pid_canli(pid)
}

/// Aktif dünyanın köprü renkleri. Mod YikimJson.color ile ayrıştırır:
/// `"#rrggbb"` biçimi kabul, ARGB int'e çevrilir (tema motorundaki değerlerle birebir).
pub fn theme_colors(cfg: &crate::config::YikimConfig) -> (String, String, String) {
    match cfg.theme.as_str() {
        "sokum" => ("#ff5a24".into(), "#ff8a5c".into(), "#14100c".into()),
        "anons" => ("#ffc247".into(), "#ffd97a".into(), "#0d0c09".into()),
        "standart" | "dark" => ("#6e8bff".into(), "#93a8ff".into(), "#0e1016".into()),
        "custom" => (cfg.custom_accent.clone(), cfg.custom_accent.clone(), "#0b0b0d".into()),
        _ => ("#ff7a18".into(), "#ff9a4d".into(), "#0b0b0d".into()), // pano / varsayılan
    }
}

/// Launcher temasını modun canlı okuduğu `.yikim/theme.json`'a yaz.
/// YikimTheme.sync() dosya mtime'ını izler: oyun AÇIKKEN tema değişse bile
/// anında oyuna yansır (oyun içi "renk.ozel" seçilmediyse).
pub fn write_theme_json(inst: &crate::instances::Instance, cfg: &crate::config::YikimConfig) {
    let (accent, accent2, backdrop) = theme_colors(cfg);
    let dir = state_dir(inst);
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let json = format!(
        "{{\"accent\": \"{accent}\", \"accent2\": \"{accent2}\", \"backdrop\": \"{backdrop}\"}}\n"
    );
    if let Err(e) = std::fs::write(dir.join("theme.json"), json) {
        yikim_log(format!("theme.json yazılamadı: {e}"));
    }
    write_presence_url(inst, cfg);
}

/// İletişim/presence uç noktasını modun okuduğu dosyalara yaz (tasarım §4):
///   .yikim/iletisim-url.txt  (yeni, öncelikli)
///   .yikim/presence-url.txt (geri uyumluluk — aynı adres)
/// Adres yoksa iki dosya da SİLİNİR → mod iletişimi KAPALI sayar.
pub fn write_presence_url(inst: &crate::instances::Instance, cfg: &crate::config::YikimConfig) {
    let dir = state_dir(inst);
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    // Mod (Plus) adresin SONUNA `/v1/...` ekler. Bu yüzden buraya kök
    // adres yazılır; eskiden `/presence` yazılıyordu ve istekler
    // `.../presence/v1/oc/poll` olup 404 alıyordu (parti kur da 404 →
    // "Bir partide değilsin" hatası veriyordu).
    let mut urls = crate::iletisim::api_adresleri(cfg);
    // YEDEK ZİNCİR: launcher ayarında tek adres olsa bile gömülü 6 Worker
    // adresini de modun okuyabileceği listeye ekle (biri kapaliysa mod
    // sıradakine düşsün). Aynı adres tekrar eklenmez.
    for ek in crate::guvenlik_api::api_adresleri() {
        let temiz = ek.trim_end_matches('/').to_string();
        if !temiz.is_empty() && !urls.contains(&temiz) {
            urls.push(temiz);
        }
    }
    match urls.first() {
        Some(u) => {
            if let Err(e) = std::fs::write(dir.join("iletisim-url.txt"), format!("{u}\n")) {
                yikim_log(format!("iletisim-url.txt yazılamadı: {e}"));
            }
            // ESKI PRESENCE DONGUSU: mod `presence-url.txt` varsa oraya kalp
            // atisi atiyordu (saniyede ~2 POST -> Worker koku). Yeni sosyal
            // yigin `/v1/oc/poll` kullandigi icin dosya HER ZAMAN silinir.
            let _ = std::fs::remove_file(dir.join("presence-url.txt"));
            // ÇOKLU HESAP: mod sıradaki Worker'a geçebilsin diye TÜM liste.
            let liste = urls.join("\n");
            if let Err(e) = std::fs::write(dir.join("iletisim-urls.txt"), format!("{liste}\n")) {
                yikim_log(format!("iletisim-urls.txt yazılamadı: {e}"));
            }
        }
        None => {
            for ad in ["iletisim-url.txt", "presence-url.txt", "iletisim-urls.txt"] {
                let _ = std::fs::remove_file(dir.join(ad));
            }
        }
    }
}

/// Piksel Atölyesi yetkisini modun okuduğu `.yikim/yetki.json`'a yaz.
///
/// Düzeyler:
///   2 = admin  (atolye_admin listesinde + MICROSOFT hesap — güvenli kanal)
///   1 = izinli (atolye_izinli listesinde — her hesap türü olabilir)
///   0 = yok    (menü açılamaz)
///
/// Yalnız launcher yazar; mod sadece okur. Offline hesap asla admin olamaz.
pub fn write_atolye_yetki(
    inst: &crate::instances::Instance,
    cfg: &crate::config::YikimConfig,
    hesap_isim: &str,
    hesap_tur: &str,
) {
    let dir = state_dir(inst);
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let yol = dir.join("yetki.json");
    let microsoft = hesap_tur == "microsoft";
    let admin = microsoft && cfg.atolye_admin.iter().any(|a| a.eq_ignore_ascii_case(hesap_isim));
    let izinli = cfg.atolye_izinli.iter().any(|a| a.eq_ignore_ascii_case(hesap_isim));
    let duzey = if admin { 2 } else if izinli { 1 } else { 0 };
    let json = format!(
        "{{\"duzey\": {}, \"isim\": {:?}, \"hesap\": {:?}}}\n",
        duzey, hesap_isim, hesap_tur
    );
    if let Err(e) = std::fs::write(&yol, json) {
        yikim_log(format!("yetki.json yazılamadı: {e}"));
    }
}

/// restart-request.json'ı oku (yoksa None). Okunduktan SONRA çağıran silmelidir.
pub fn read_restart_request(inst: &crate::instances::Instance) -> Option<RestartRequest> {
    let path = restart_request_path(inst);
    let content = restart_govdesi_oku(&path)?;
    // modun JSON'u elle yazılıyor; ama gerçek parser birkaç toleranssız alan hariç çalışır
    match serde_json::from_str::<RestartRequest>(&content) {
        Ok(req) => Some(req),
        Err(e) => {
            yikim_log(format!("restart-request okunamadı: {e}"));
            None
        }
    }
}

/// Tek bir mod kararını uygula: `.jar` ↔ `.jar.disabled` yeniden adlandırma.
/// DİKKAT: d.file oyun içi moddan gelir — ".jar" (açık) veya ".jar.disabled" (kapalı).
/// Önce suffix temizle, sonra doğru kaynak/hedef oluştur.
/// Ok(true) = uygulandı · Ok(false) = kaynak dosya yok · Err = I/O hatası.
pub fn toggle_one(inst: &crate::instances::Instance, d: &ModDecision) -> Result<bool, String> {
    let mods_dir = inst.mods_dir();
    // 1) isimden: yalnız tek güvenli jar dosya adı kabul edilir
    let full_name = crate::core::guvenli_dosya_adi(&d.file).unwrap_or_default();
    let base = full_name
        .strip_suffix(".jar.disabled")
        .or_else(|| full_name.strip_suffix(".jar"))
        .or_else(|| full_name.strip_suffix(".disabled"))
        .map(str::to_string)
        .unwrap_or_default();
    if !base.is_empty() && crate::core::guvenli_dosya_adi(&base).is_some() {
        if let Some(sonuc) = cevir(&mods_dir, &base, d.on) {
            return sonuc;
        }
    }
    // 2) YEDEK YOL (v0.7.13) — oyun içi panel dosya adını boş/yanlış
    // gönderebiliyor (bazı modlarda root path jar değil). O zaman jar'ı
    // fabric kimliğiyle bulup çevir; aksi hâlde "aç/kapa hiçbir şey yapmıyor"
    // oluyordu.
    if d.id.is_empty() {
        return Ok(false);
    }
    let istenen = crate::commands::mod_key_norm(&d.id);
    let mut adaylar: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&mods_dir) {
        for giris in rd.flatten() {
            let ad = giris.file_name().to_string_lossy().to_string();
            if !ad.ends_with(".jar") && !ad.ends_with(".jar.disabled") {
                continue;
            }
            let anahtar = crate::commands::mod_key_norm(
                ad.trim_end_matches(".disabled").trim_end_matches(".jar"),
            );
            let jar_id = crate::commands::jar_mod_id(&giris.path())
                .map(|i| crate::commands::mod_key_norm(&i))
                .unwrap_or_default();
            if anahtar == istenen || jar_id == istenen {
                adaylar.push(giris.path());
            }
        }
    }
    for yol in adaylar {
        let ad = yol
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let b = ad
            .strip_suffix(".jar.disabled")
            .or_else(|| ad.strip_suffix(".jar"))
            .unwrap_or(ad.as_str())
            .to_string();
        if let Some(sonuc) = cevir(&mods_dir, &b, d.on) {
            return sonuc;
        }
    }
    Ok(false)
}

/// `mods/<base>.jar` ↔ `mods/<base>.jar.disabled` çevir.
/// None = kaynak dosya yok (başka bir aday denenmeli).
fn cevir(mods_dir: &std::path::Path, base: &str, on: bool) -> Option<Result<bool, String>> {
    let active = mods_dir.join(format!("{base}.jar"));
    let disabled = mods_dir.join(format!("{base}.jar.disabled"));
    let (from, to) = if on { (disabled, active) } else { (active, disabled) };
    if !from.exists() {
        return None;
    }
    Some(
        std::fs::rename(&from, &to)
            .map(|_| true)
            .map_err(|e| format!("{base}: {e}")),
    )
}

// ---------- Perde planı (pencere bunu çizer; Rust state'te tutar) ----------

#[derive(Debug, Clone, serde::Serialize)]
pub struct CurtainToggleView {
    pub id: String,
    pub file: String,
    pub on: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct CurtainInstallView {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct CurtainPlanView {
    pub instance_id: String,
    pub instance_name: String,
    pub label: String,
    pub toggles: Vec<CurtainToggleView>,
    pub installs: Vec<CurtainInstallView>,
    /// Oyun içi menülerle AYNI vurgu renkleri (perde teması bunları kullanır).
    pub accent: String,
    pub accent2: String,
}

const RESTART_MAX_BAYT: u64 = 1024 * 1024;

/// restart-request.json'u boyut sınırıyla oku.
fn restart_govdesi_oku(yol: &std::path::Path) -> Option<String> {
    use std::io::Read as _;
    let dosya = std::fs::File::open(yol).ok()?;
    if dosya.metadata().ok()?.len() > RESTART_MAX_BAYT {
        yikim_log("restart-request.json çok büyük — yok sayıldı".into());
        return None;
    }
    let mut s = String::new();
    dosya
        .take(RESTART_MAX_BAYT + 1)
        .read_to_string(&mut s)
        .ok()?;
    if s.len() as u64 > RESTART_MAX_BAYT {
        return None;
    }
    Some(s)
}

/// Kurulum kimliği tek güvenli klasör adı mı?
fn instance_kimligi_gecerli(id: &str) -> bool {
    !id.is_empty() && crate::core::guvenli_dosya_adi(id).as_deref() == Some(id)
}

/// Oyun içi kurulum isteği yalnız bilinen kaynaklardan ve güvenli kimlikten.
fn install_gecerli(i: &InstallRequest) -> bool {
    let kaynak = i.source == "modrinth" || i.source == "curseforge";
    let id = !i.id.is_empty()
        && i.id.len() <= 128
        && i.id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        && i.id != "."
        && i.id != "..";
    kaynak && id
}

/// restart-request.json var mı BAK (silmeksizin). Dönüş: (instance_id, istek).
/// Perde açılıp açılmayacağına bu karar verir; uygulama cmd_process_restart_request'te.
///
/// Tek oyun / arayüz komutu için TÜM kurulumlara bakar.
pub fn peek_restart_request() -> Option<(String, RestartRequest)> {
    let dir = instances_dir();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let inst_dir = entry.path();
            let req = inst_dir.join(".yikim").join("restart-request.json");
            if !req.is_file() {
                continue;
            }
            let Some(content) = restart_govdesi_oku(&req) else {
                continue;
            };
            let Ok(parsed) = serde_json::from_str::<RestartRequest>(&content) else {
                continue;
            };
            let instance_id = if parsed.instance.is_empty() {
                entry.file_name().to_string_lossy().to_string()
            } else {
                parsed.instance.clone()
            };
            if !instance_kimligi_gecerli(&instance_id) {
                yikim_log("restart-request: geçersiz kurulum kimliği — yok sayıldı".into());
                continue;
            }
            return Some((instance_id, parsed));
        }
    }
    None
}

/// YALNIZCA verilen kurulumun restart isteğine bak (çok oyunlu: kapanan oyun
/// hangi kurulumsa onun isteği işlenir — başka açık oyunun isteği değil).
/// Kurulum kaydı silinmiş olabilir (oyun çalışırken silinir) → yolu doğrudan
/// kurulum dizininden üretiriz.
pub fn peek_restart_request_inst(instance_id: &str) -> Option<(String, RestartRequest)> {
    if !instance_kimligi_gecerli(instance_id) {
        return None;
    }
    let req = instances_dir()
        .join(instance_id)
        .join(".yikim")
        .join("restart-request.json");
    if !req.is_file() {
        return None;
    }
    let content = restart_govdesi_oku(&req)?;
    let parsed = match serde_json::from_str::<RestartRequest>(&content) {
        Ok(p) => p,
        Err(e) => {
            yikim_log(format!("restart-request okunamadı ({instance_id}): {e}"));
            return None;
        }
    };
    Some((instance_id.to_string(), parsed))
}

// ---------- Restart akışı (tamamen Rust çekirdeğinde; pencereye bağımlı DEĞİL) ----------

/// Perdeyi kapat + planı temizle (hem komut hem akış sonu çağırır).
pub async fn close_curtain(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("curtain") {
        let _ = win.close();
    }
    if let Some(state) = app.try_state::<crate::AppState>() {
        state.curtain_plan.write().await.take();
    }
    let _ = app.emit("curtain-status", &serde_json::json!({ "phase": "closed" }));
}

/// Launcher ana penceresini öne getir (oyun sırasında küçültülmüş/gizlenmişse).
fn show_main(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
    }
}

/// Restart isteği varsa: planı state'e koy + perde penceresini AÇ.
/// İstek yoksa/boşsa hiçbir pencere açılmaz → None.
pub async fn open_restart_curtain(app: &AppHandle) -> Option<CurtainPlanView> {
    let hedef = peek_restart_request();
    open_restart_curtain_icin(app, hedef).await
}

/// `open_restart_curtain`'ın kurulum-kapsamlı türevi (çok oyunlu kapatma).
pub async fn open_restart_curtain_inst(
    app: &AppHandle,
    instance_id: &str,
) -> Option<CurtainPlanView> {
    let hedef = peek_restart_request_inst(instance_id);
    open_restart_curtain_icin(app, hedef).await
}

async fn open_restart_curtain_icin(
    app: &AppHandle,
    hedef: Option<(String, RestartRequest)>,
) -> Option<CurtainPlanView> {
    use serde_json::json;
    use tauri::{WebviewUrl, WebviewWindowBuilder};
    let Some((instance_id, request)) = hedef else {
        return None;
    };
    // perde listesi: çekirdek korumalı modlar ve boş dosyalar listede görünmez
    let toggles: Vec<CurtainToggleView> = request
        .mods
        .iter()
        // v0.7.13 — "id VAR ama dosya adı YOK" kararı da geçerli: jar fabric
        // kimliğinden bulunur (eskiden bu kararlar sessizce düşüyordu.
        .filter(|d| d.id != "yikimlient" && d.id != "fabric-api" && (!d.id.is_empty() || !d.file.is_empty()))
        .map(|d| CurtainToggleView {
            id: if d.id.is_empty() {
                d.file.trim_end_matches(".jar").to_string()
            } else {
                d.id.clone()
            },
            file: d.file.clone(),
            on: d.on,
        })
        .collect();
    let installs: Vec<CurtainInstallView> = request
        .installs
        .iter()
        .filter(|i| install_gecerli(i))
        .map(|i| CurtainInstallView {
            id: i.id.clone(),
            name: i.name.clone().unwrap_or_else(|| i.id.clone()),
        })
        .collect();
    // uygulanacak iş yoksa perde açma; istek dosyası da temizlenir (tekrar tetiklenmesin)
    if toggles.is_empty() && installs.is_empty() {
        yikim_log(format!(
            "restart isteği uygulanacak iş içermiyor (mods={}, installs={})",
            request.mods.len(),
            request.installs.len()
        ));
        if let Some(inst) = crate::instances::Instance::load(&instance_id) {
            let _ = std::fs::remove_file(restart_request_path(&inst));
        }
        return None;
    }
    let instance_name = crate::instances::Instance::load(&instance_id)
        .map(|i| i.name)
        .unwrap_or_else(|| instance_id.clone());
    let (accent, accent2, _) = theme_colors(&crate::config::YikimConfig::load_or_default());
    let view = CurtainPlanView {
        instance_id: instance_id.clone(),
        instance_name,
        label: "Değişiklikler uygulanıyor".into(),
        toggles,
        installs,
        accent,
        accent2,
    };
    if let Some(state) = app.try_state::<crate::AppState>() {
        *state.curtain_plan.write().await = Some(view.clone());
    }
    if app.get_webview_window("curtain").is_none() {
        // pencere açılamazsa akış yine sürsün: değişiklikler uygulanır + oyun döner;
        // sadece perde görünmez. Abort yok.
        if let Err(e) = WebviewWindowBuilder::new(
            app,
            "curtain",
            WebviewUrl::App("curtain.html?restart=1".into()),
        )
        .title("YIKIMLient")
        .fullscreen(true)
        .decorations(false)
        .resizable(false)
        .focused(true)
        .always_on_top(true)
        .build()
        {
            yikim_log(format!("perde penceresi açılamadı (akış sürüyor): {e}"));
        }
    }
    let _ = app.emit("curtain-status", &json!({ "phase": "started" }));
    yikim_log(format!(
        "restart perdesi açıldı: {} değişiklik, {} kurulum ({instance_id})",
        view.toggles.len(),
        view.installs.len()
    ));
    Some(view)
}

/// restart-request.json'ı uygula (tek kullanımlık): mod aç/kapat + katalog kurulumları.
/// Her adımı perdeye canlı event olarak basar. Dönen değer: uygulanan özet.
///
/// TÜM kurulumlara bakar (tek oyun / arayüz teşhis komutu). Çok oyunlu
/// kapatmada `process_restart_inst` kullanılır: yalnız kapanan kurulumun
/// isteği uygulanır — diğer açık oyunun isteği çalınmaz.
pub async fn process_restart(app: &AppHandle) -> Result<Option<CurtainPlan>, String> {
    let hedef = peek_restart_request().and_then(|(id, req)| hedefi_yukle(&id, req));
    process_restart_hedef(app, hedef).await
}

/// `process_restart`'ın kurulum-kapsamlı türevi (çok oyunlu restart).
pub async fn process_restart_inst(
    app: &AppHandle,
    instance_id: &str,
) -> Result<Option<CurtainPlan>, String> {
    let hedef = peek_restart_request_inst(instance_id).and_then(|(id, req)| hedefi_yukle(&id, req));
    process_restart_hedef(app, hedef).await
}

/// İstek dosyasını TEK KULLANIMLIK olarak tüket: kurulumu yükler, dosyayı siler.
fn hedefi_yukle(
    instance_id: &str,
    request: RestartRequest,
) -> Option<(crate::instances::Instance, RestartRequest)> {
    if !instance_kimligi_gecerli(instance_id) {
        return None;
    }
    let inst = crate::instances::Instance::load(instance_id)?;
    let yol = instances_dir()
        .join(instance_id)
        .join(".yikim")
        .join("restart-request.json");
    let _ = std::fs::remove_file(&yol); // tek kullanımlık
    Some((inst, request))
}

async fn process_restart_hedef(
    app: &AppHandle,
    hedef: Option<(crate::instances::Instance, RestartRequest)>,
) -> Result<Option<CurtainPlan>, String> {
    use serde_json::json;
    // perde penceresi webview'i yüklenene kadar bir an tanı (ilk event'leri kaçırmasın)
    tokio::time::sleep(std::time::Duration::from_millis(700)).await;

    let Some((inst, request)) = hedef else {
        return Ok(None);
    };

    // 1) mod aç/kapat — tek tek, perde ekranında canlı
    yikim_log(format!(
        "restart isteği: {} mod, {} kurulum",
        request.mods.len(),
        request.installs.len()
    ));
    let mut toggles = 0u32;
    for d in &request.mods {
        if d.id == "yikimlient" || d.id == "fabric-api"
            || (d.id.is_empty() && d.file.is_empty())
        {
            continue; // çekirdek modlar asla kapatılmaz
        }
        let _ = app.emit(
            "curtain-status",
            &json!({ "phase": "toggle", "state": "start", "id": d.id, "file": d.file, "on": d.on }),
        );
        match toggle_one(&inst, d) {
            Ok(true) => {
                toggles += 1;
                let _ = app.emit(
                    "curtain-status",
                    &json!({ "phase": "toggle", "state": "done", "id": d.id, "file": d.file, "on": d.on, "ok": true }),
                );
            }
            Ok(false) => {
                let _ = app.emit(
                    "curtain-status",
                    &json!({ "phase": "toggle", "state": "done", "id": d.id, "file": d.file, "on": d.on,
                             "ok": false, "note": "bulunamadı" }),
                );
            }
            Err(e) => {
                yikim_log(format!("mod toggle başarısız ({e})"));
                let _ = app.emit(
                    "curtain-status",
                    &json!({ "phase": "toggle", "state": "done", "id": d.id, "file": d.file, "on": d.on,
                             "ok": false, "note": "hata" }),
                );
            }
        }
    }

    // 2) katalog kurulumları (oyun içi "kur" istekleri) — her biri canlı event
    let mut installed = 0u32;
    for install in &request.installs {
        if !install_gecerli(install) {
            yikim_log(format!(
                "oyun içi kurulum isteği reddedildi (kaynak={}, id={})",
                install.source, install.id
            ));
            continue;
        }
        let _ = app.emit(
            "curtain-status",
            &json!({ "phase": "install", "state": "start", "id": install.id,
                     "name": install.name.clone().unwrap_or_else(|| install.id.clone()) }),
        );
        match crate::repos::install_mod_into(app, &install.source, &install.id, None, &inst, &inst.mods_dir()).await {
            Ok(_) => {
                installed += 1;
                let _ = app.emit(
                    "curtain-status",
                    &json!({ "phase": "install", "state": "done", "id": install.id, "ok": true }),
                );
            }
            Err(e) => {
                yikim_log(format!("oyun içi kurulum başarısız ({}): {e}", install.id));
                let _ = app.emit(
                    "curtain-status",
                    &json!({ "phase": "install", "state": "done", "id": install.id, "ok": false, "note": "hata" }),
                );
            }
        }
    }

    let plan = CurtainPlan {
        instance_id: inst.id.clone(),
        toggles,
        installs: installed,
    };
    let _ = app.emit(
        "curtain-status",
        &json!({
            "phase": "applied",
            "instance_id": inst.id,
            "toggles": toggles,
            "installs": installed
        }),
    );
    yikim_log(format!(
        "oyun içi değişiklikler uygulandı: {} toggle, {} kurulum ({})",
        toggles, installed, inst.name
    ));
    Ok(Some(plan))
}

/// Oyun kapandı: restart isteği varsa perdeyi aç, uygula ve oyunu sessizce geri
/// başlat. İstek yoksa sadece launcher penceresini geri göster.
/// Bu akış TAMAMEN Rust çekirdeğinde yürür — ana pencere gizli olsa bile
/// perde açılır ve zincir kesintisiz sürer.
///
/// ÇOK OYUNLU: `pid` AÇIK KÜMEDEN çıkarılır. Launcher penceresi yalnızca SON
/// oyun kapandığında geri gösterilir — başka bir oyun hâlâ açıksa gizli kalır.
/// Tek oyun senaryosundaki davranış birebir aynıdır (küme tek elemanlıdır).
pub async fn handle_game_exit(app: &AppHandle, instance_id: &str, pid: u32) {
    // Discord RPC: oyun kapandı → launcher presence'ine dön ("YIKIMLient açık").
    crate::discord_rpc::launcher_presence();
    // Künyeyi kaldır: kurulum artık "oyun açık" sayılmaz → başka launcher'ın
    // jeton yazımı serbest kalır.
    if let Some(inst) = crate::instances::Instance::load(instance_id) {
        oyun_acik_sil(&inst);
    } else {
        // kayıt silinmiş olabilir: yolu doğrudan kurulum dizininden üret
        let yol = instances_dir()
            .join(instance_id)
            .join(".yikim")
            .join("oyun.acik");
        let _ = std::fs::remove_file(&yol);
    }
    let kume_bos = match app.try_state::<crate::AppState>() {
        Some(state) => state.oyun_kapandi(pid).await,
        None => true,
    };
    // restart isteği YALNIZCA kapanan kurulumunkine bakılır: başka açık
    // oyunun isteği bu kapanışta çalınmasın (çok oyunlu doğruluk).
    if peek_restart_request_inst(instance_id).is_none() {
        if kume_bos {
            show_main(app);
        }
        yikim_log(format!("oyun kapandı (restart isteği yok): {instance_id}"));
        return;
    }
    let Some(view) = open_restart_curtain_inst(app, instance_id).await else {
        if kume_bos {
            show_main(app);
        }
        return;
    };
    if kume_bos {
        // perde altında launcher hazır dursun (oyun dönünce yine gizlenir)
        show_main(app);
    }
    match process_restart_inst(app, &view.instance_id).await {
        Ok(_) => {
            let _ = app.emit(
                "curtain-status",
                &serde_json::json!({ "phase": "relaunching", "instance": view.instance_name }),
            );
            let _ = app.emit("game-started", &view.instance_id);
            // ÇOK OYUNLU: launcher penceresi yalnızca BAŞKA açık oyun yoksa
            // gizlenir. Başka oyun hâlâ açıksa (kopya senaryosu) pencere
            // görünür kalır — kullanıcı iki oyunu birlikte izler.
            match crate::commands::launch_instance_ici(
                app.clone(),
                view.instance_id.clone(),
                None,
                kume_bos,
            )
            .await
            {
                Ok(_) => {
                    // BAYAT "ready" TEMİZLİĞİ: önceki oturumdan kalan dosya varsa
                    // perde açılır açılmaz kapanırdı (kullanıcı "hiçbir şey olmadı"
                    // görüyordu). Yeni oturum kendi ready dosyasını yazacak.
                    if let Some(ref inst_now) = crate::instances::Instance::load(&view.instance_id) {
                        let _ = std::fs::remove_file(ready_path(inst_now));
                    }
                    // PERDE: oyunun ana menüsü gelene kadar açık kal.
                    // Mod ana menü hazır olunca .yikim/ready dosyası yazar.
                    // 500ms'de bir kontrol, 60 sn timeout (mod yoksa veya crash olursa kapanmasın).
                    yikim_log("restart: oyun süreci doğdu, ana menü bekleniyor...".into());
                    let inst = crate::instances::Instance::load(&view.instance_id);
                    let ready_path = inst.map(|i| crate::curtain::ready_path(&i));
                    // İlk 1,2 sn ready dosyası aranmaz: oyun süreci daha yeni
                    // doğdu, eski/erken yazılmış bir dosya perdeyi hemen kapatmasın.
                    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
                    let start = std::time::Instant::now();
                    loop {
                        // ready dosyası var mı? (mod ana menüyü çizince yazar)
                        if let Some(ref rp) = ready_path {
                            if rp.is_file() {
                                yikim_log("restart: ana menü hazır, perde kapanıyor".into());
                                break;
                            }
                        }
                        // timeout: 60 sn sonra zorla kapat
                        if start.elapsed().as_secs() >= 60 {
                            yikim_log("restart: 60 sn timeout, perde kapanıyor".into());
                            break;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    }
                    close_curtain(app).await;
                    yikim_log("restart tamamlandı: perde kapandı".into());
                }
                Err(e) => {
                    yikim_log(format!("oyun yeniden açılamadı: {e}"));
                    let _ = app.emit(
                        "curtain-status",
                        &serde_json::json!({ "phase": "relaunch-failed", "error": e }),
                    );
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    close_curtain(app).await;
                    show_main(app);
                }
            }
        }
        Err(e) => {
            yikim_log(format!("restart isteği uygulanamadı: {e}"));
            let _ = app.emit(
                "curtain-status",
                &serde_json::json!({ "phase": "relaunch-failed", "error": e }),
            );
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            close_curtain(app).await;
            show_main(app);
        }
    }
}

#[cfg(test)]
mod oyun_acik_testleri {
    use super::*;

    /// ÇOK LAUNCHER koruması: başka hesabın AÇIK oyununun jtonu korunur;
    /// aynı hesap / kapalı oyun / ölü süreç durumunda yazım serbest.
    #[test]
    fn baska_hesabin_oyunu_jetonu_korunur() {
        let _kilit = crate::test_kilit::kilitle();
        let d = std::env::temp_dir().join(format!("yikim-oyunacik-{}", rand::random::<u64>()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("geçici dizin");
        std::env::set_var("YIKIM_APP_DIR", &d);

        let inst = crate::instances::Instance {
            id: "oyun-test".into(),
            name: "Test".into(),
            ..Default::default()
        };
        crate::instances::create(inst.clone()).unwrap();
        let yuklenen = crate::instances::Instance::load("oyun-test").unwrap();

        // 1) hiç oyun açık değil → yazım serbest
        assert!(!baska_hesabin_oyunu_acik(&yuklenen, "hesap-A"));

        // 2) başka hesabın CANLI oyunu → JETON KORUNUR (yazma)
        let canli_pid = std::process::id(); // bu test süreci: kesin yaşıyor
        oyun_acik_isaretle(&yuklenen, "hesap-A", "A Oyuncu", canli_pid);
        assert!(baska_hesabin_oyunu_acik(&yuklenen, "hesap-B"));

        // 3) AYNI hesap → yazım serbest (zararsız tazeleme)
        assert!(!baska_hesabin_oyunu_acik(&yuklenen, "hesap-A"));

        // 4) oyun kapandı → künye silinir, yazım serbest
        oyun_acik_sil(&yuklenen);
        assert!(!baska_hesabin_oyunu_acik(&yuklenen, "hesap-B"));

        // 5) çökmüş launcher'ın künyesi (ölü pid) → geçersiz sayılır
        oyun_acik_isaretle(&yuklenen, "hesap-A", "A Oyuncu", 4_294_967_295);
        assert!(!baska_hesabin_oyunu_acik(&yuklenen, "hesap-B"));

        std::env::remove_var("YIKIM_APP_DIR");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Künyedeki "hangi hesap açtı" bilgisi okunabilir (oyun içi hesap
    /// değişiminde kimin seçiminin güncelleneceğini buna bakarız).
    #[test]
    fn acik_oyunun_hesap_kimligi_okunur() {
        let _kilit = crate::test_kilit::kilitle();
        let d = std::env::temp_dir().join(format!("yikim-kunyehesap-{}", rand::random::<u64>()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("geçici dizin");
        std::env::set_var("YIKIM_APP_DIR", &d);

        let inst = crate::instances::Instance {
            id: "kunye-test".into(),
            name: "Test".into(),
            ..Default::default()
        };
        crate::instances::create(inst.clone()).unwrap();
        let yuklenen = crate::instances::Instance::load("kunye-test").unwrap();

        // könye yok → sahip yok
        assert_eq!(oyun_acik_hesap(&yuklenen), None);

        // könye yazıldı mı → hesap kimliği döner
        oyun_acik_isaretle(&yuklenen, "hesap-A", "A Oyuncu", std::process::id());
        assert_eq!(oyun_acik_hesap(&yuklenen).as_deref(), Some("hesap-A"));

        std::env::remove_var("YIKIM_APP_DIR");
        let _ = std::fs::remove_dir_all(&d);
    }
}
