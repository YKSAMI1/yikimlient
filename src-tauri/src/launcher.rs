use crate::core::{
    app_dir, assets_dir, http_client, libraries_dir, os_name, runtimes_dir, versions_dir,
    yikim_log,
};
use crate::util::{download_many, verify_sha1, DlOpts};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::Emitter;

/// Mojang sürüm manifest'i ve version json'u üzerinden oyun indirme + başlatma motoru.

#[derive(Debug, Clone, Serialize)]
pub struct LaunchProgress {
    pub stage: String,
    pub percent: u8,
    pub detail: String,
}

pub async fn emit_launch(handle: &tauri::AppHandle, p: LaunchProgress) {
    let _ = handle.emit("launch-progress", &p);
}

/// Mojang `version_manifest_v2.json` TAM biçimi.
///
/// `latest` alanı eski sürümlerde yoktu; `#[serde(default)]` ile hem eski
/// önbellek hem yaman format birlikte yüklenebilir (kısmi önbellek sessizce
/// "eksik sürüm listesi" olarak kullanılmıyor artık).
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Manifest {
    #[serde(default)]
    pub latest: Option<ManifestLatest>,
    #[serde(default)]
    pub versions: Vec<ManifestEntry>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ManifestLatest {
    #[serde(default)]
    pub release: String,
    #[serde(default = "vars_snapshot")]
    pub snapshot: String,
}

fn vars_snapshot() -> String {
    String::new()
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct ManifestEntry {
    /// "1.21.4", "26.4", "b1.7.3" gibi sürüm kimliği
    #[serde(default)]
    pub id: String,
    /// "release" | "snapshot" | "old_beta" | "old_alpha"
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub url: String,
}

// ---------- Manifest ----------

/// Önbellekteki manifest TAM sayılır mı?
///
/// Eski launcher sürümleri önbelleğe yalnızca süzülmüş parça yazabiliyordu;
/// kısmi önbellek "1.21.4/1.21.6 gibi ara sürümler yok" şikâyetinin nedeniyor.
/// Bu eşik aşağıdaysa önbellek kullanılmaz, manifest yenilenir.
fn manifest_tam(m: &Manifest) -> bool {
    let toplam = m.versions.len();
    let release = m.versions.iter().filter(|v| v.kind == "release").count();
    toplam >= 40 && release >= 25
}

/// Ağdan manifest çek ve önbelleğe yaz.
async fn manifest_indir() -> Result<Manifest, String> {
    let resp = http_client()
        .get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let manifest: Manifest = resp.json().await.map_err(|e| e.to_string())?;
    let _ = crate::util::write_json(&crate::core::app_dir().join("version_manifest.json"), &manifest);
    Ok(manifest)
}

pub async fn fetch_manifest() -> Result<Manifest, String> {
    manifest_getir(false).await
}

/// Önbelleği ATLAYIP manifest'i tazeler (arayan sürüm listede yoksa bir kez daha).
pub async fn fetch_manifest_taze() -> Result<Manifest, String> {
    manifest_getir(true).await
}

async fn manifest_getir(zorla: bool) -> Result<Manifest, String> {
    let cache = crate::core::app_dir().join("version_manifest.json");
    if !zorla {
        if let Some(m) = cached_manifest(&cache) {
            return Ok(m);
        }
    }
    match manifest_indir().await {
        Ok(m) => Ok(m),
        Err(e) => {
            // AĞ YOK: yaşına bakmadan eldeki önbellekle devam et (boş liste
            // vermek yerine). Eski sürümlü paket kurulumu çevrimdışında da en
            // azından bilinen sürümlerle çalışmaya devam eder.
            if let Some(m) = crate::util::read_json::<Manifest>(&cache) {
                return Ok(m);
            }
            Err(format!(
                "sürüm listesi alınamadı ({e}) — internet bağlantını kontrol et"
            ))
        }
    }
}

/// Önbellekten oku: 1 saatten yeniyse kabul et; daha eskiyse yalnız TAM ve
/// 24 saatten gençse kullanılır.
///
/// Eskiden "tam" önbellek yaşına bakılmadan SONSUZA KADAR kabul ediliyordu →
/// bir kez yazılmış eski manifest yeni çıkan sürümleri (26.1, 26.1.2, 26.2 …)
/// hiç göstermiyordu. Artık tam önbelleğin de bir yaş sınırı var.
fn cached_manifest(cache: &std::path::Path) -> Option<Manifest> {
    let m = crate::util::read_json::<Manifest>(cache)?;
    let yas = std::fs::metadata(cache)
        .ok()
        .and_then(|x| x.modified().ok())
        .and_then(|t| t.elapsed().ok())
        .map(|y| y.as_secs());
    match yas {
        Some(s) if s < 3600 => Some(m),
        Some(s) if s < 24 * 3600 && manifest_tam(&m) => Some(m),
        _ => None,
    }
}

pub async fn manifest_version_url(version: &str) -> Result<String, String> {
    let manifest = fetch_manifest().await?;
    if let Some(v) = manifest.versions.iter().find(|v| v.id == version) {
        return Ok(v.url.clone());
    }
    // Önbellekte yok: manifest bir kez daha tazelenir (eski sürümlü paket
    // kurulumunda -kısmi önbellek- "sürüm bulunamadı" hatasının kök nedeni buydu).
    if let Ok(taze) = fetch_manifest_taze().await {
        if let Some(v) = taze.versions.iter().find(|v| v.id == version) {
            return Ok(v.url.clone());
        }
    }
    Err(format!(
        "sürüm bulunamadı: {version} — geçerli bir Minecraft sürümü seç (sürüm listesi yenilendi)"
    ))
}

pub async fn manifest_latest_release() -> Result<String, String> {
    let manifest = fetch_manifest().await?;
    manifest
        .versions
        .iter()
        .find(|v| v.kind == "release")
        .map(|v| v.id.clone())
        .ok_or("sürüm yok".into())
}

/// Tüm yayınlanan release sürümleri (yeni → eski).
pub async fn list_release_versions() -> Result<Vec<String>, String> {
    let manifest = fetch_manifest().await?;
    Ok(manifest
        .versions
        .iter()
        .filter(|v| v.kind == "release")
        .take(300)
        .map(|v| v.id.clone())
        .collect())
}

/// İNDİRİLEBİLEN TÜM sürümler (yeni → eski): release + snapshot + eski
/// sürümler (old_beta/old_alpha).
///
/// Ara sürümler (ör. 1.21.4, 1.21.6) ve tarihsel beta/alpha sürümleri bu
/// listeden gelir; bir sürümün indirilebilir olması için release olması
/// şart değildir.
pub async fn list_all_versions() -> Result<Vec<String>, String> {
    Ok(list_versions_ayrik().await?.all)
}

/// Sürüm süzgeçleri için AYRILMIŞ listeler.
///
/// `all` düz liste iken sürümün türü (release mi snapshot mı) kayboluyordu;
/// Keşfet'in "Oyun sürümü" kutusu bu yüzden yeni stabil sürümleri (26.1,
/// 26.1.2, 26.2, 26.3, 26.4 …) başta gösteremiyor, snapshot'ları da
/// gizleyemiyordu.
#[derive(Debug, Clone, Default, Serialize)]
pub struct VersionLists {
    /// release + snapshot + old_beta + old_alpha (grup sırasıyla, tekil)
    pub all: Vec<String>,
    /// Yalnız stabil sürümler (yeni → eski).
    pub release: Vec<String>,
    /// snapshot + old_beta + old_alpha (manifest sırası = yeni → eski).
    pub snapshot: Vec<String>,
}

/// Manifest girdilerini türlerine göre ayırır (saf fonksiyon — test edilebilir).
///
/// Release listesi sayısal olarak yeni → eski sıralanır (26.4 > 26.3 > … >
/// 1.21.11 > 1.21.9 …); snapshot/eski sürümler manifest sırasını korur çünkü
/// "25w45a", "b1.7.3", "rd-132211" gibi kimlikler sayısal sıralamaya uymaz.
pub fn surum_listeleri(versions: &[ManifestEntry]) -> VersionLists {
    let mut out = VersionLists::default();
    for grup in ["release", "snapshot", "old_beta", "old_alpha"] {
        for v in versions.iter().filter(|v| v.kind == grup) {
            if v.id.is_empty() {
                continue;
            }
            if !out.all.iter().any(|x| x == &v.id) {
                out.all.push(v.id.clone());
            }
            let hedef = if grup == "release" {
                &mut out.release
            } else {
                &mut out.snapshot
            };
            if !hedef.iter().any(|x| x == &v.id) {
                hedef.push(v.id.clone());
            }
        }
    }
    out.release.sort_by(|a, b| surum_karsilastir(b, a));
    out
}

/// Sürüm kimliğini sayı parçalarına ayırır ("1.21.11" → [1, 21, 11]).
fn surum_parcalari(s: &str) -> Vec<u64> {
    s.split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .map(|p| p.parse::<u64>().unwrap_or(0))
        .collect()
}

/// Sayısal sürüm karşılaştırması ("26.4" > "1.21.11", "1.21.11" > "1.21.9").
pub fn surum_karsilastir(a: &str, b: &str) -> std::cmp::Ordering {
    let (va, vb) = (surum_parcalari(a), surum_parcalari(b));
    for i in 0..va.len().max(vb.len()) {
        let (x, y) = (
            va.get(i).copied().unwrap_or(0),
            vb.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x.cmp(&y);
        }
    }
    a.cmp(b)
}

/// Minecraft sürümünden gereken Java major sürümü.
/// Eski version json'larında (1.12.2 vb.) `javaVersion` alanı YOKTUR; bu
/// yüzden MC sürümünden türetilir:
///   1.16.5 ve öncesi → 8 · 1.17 → 16 · 1.18–1.20.4 → 17
///   1.20.5+ / 1.21.x → 21 · 26.x → 21
pub fn mc_java_major(mc: &str) -> u32 {
    let p = surum_parcalari(mc);
    let Some(&ana) = p.first() else {
        return 21; // sayısal olmayan snapshot kimliği
    };
    if ana > 1 {
        return 21; // 26.x ve sonrası
    }
    if ana != 1 {
        return 8;
    }
    match p.get(1).copied().unwrap_or(0) {
        0..=16 => 8,
        17 => 16,
        18..=19 => 17,
        20 => {
            if p.get(2).copied().unwrap_or(0) >= 5 {
                21
            } else {
                17
            }
        }
        _ => 21,
    }
}

/// Version json'dan Java gereksinimi: `(component, major)`.
/// `javaVersion` yoksa/eksikse Minecraft sürümünden türetilir (1.12.2 → jre-legacy/8).
pub fn java_gereksinimi(vj: &serde_json::Value, mc: &str) -> (String, u32) {
    let turetilen = mc_java_major(mc);
    let major = vj["javaVersion"]["majorVersion"]
        .as_u64()
        .map(|m| m as u32)
        .unwrap_or(turetilen);
    let component = vj["javaVersion"]["component"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| component_for_major(major).to_string());
    (component, major)
}

/// Fabric 1.14 ve sonrasını destekler (modern snapshot'lar ve 26.x dahil).
/// 1.12.2 gibi eski sürümlerde Fabric meta HTTP 400 döndürür.
pub fn fabric_destekli_mi(mc: &str) -> bool {
    let p = surum_parcalari(mc);
    let Some(&ana) = p.first() else {
        return true;
    };
    if ana > 1 {
        return true;
    }
    if ana != 1 {
        return false;
    }
    p.get(1).copied().unwrap_or(0) >= 14
}

/// NeoForge 1.20.1 ve sonrasını destekler (1.20.1 eski `forge` serisi dahil).
pub fn neoforge_destekli_mi(mc: &str) -> bool {
    let p = surum_parcalari(mc);
    let Some(&ana) = p.first() else {
        return true;
    };
    if ana > 1 {
        return true;
    }
    if ana != 1 {
        return false;
    }
    let yan = p.get(1).copied().unwrap_or(0);
    let yama = p.get(2).copied().unwrap_or(0);
    yan > 20 || (yan == 20 && yama >= 1)
}

/// Forge/NeoForge installer'ından ÖNCE vanilla sürüm json'u + client jar'ını
/// hazırlar. Eski installer'lar (1.12.2) `versions/<mc>/<mc>.jar` yoksa
/// kurulumu reddeder. Dönüş: birleştirilmiş vanilla version json.
async fn vanilla_istemci_hazirla(mc: &str) -> Result<serde_json::Value, String> {
    let vj = load_version_json_merged(mc).await?;
    let url = vj["downloads"]["client"]["url"].as_str().unwrap_or("");
    let sha = vj["downloads"]["client"]["sha1"].as_str().unwrap_or("");
    if !url.is_empty() {
        let dest = versions_dir().join(mc).join(format!("{mc}.jar"));
        if !verify_sha1(&dest, sha) {
            yikim_log(format!("vanilla client jar hazırlanıyor (installer öncesi): {mc}"));
            if let Some(parent) = dest.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            download_many(
                vec![(
                    url.to_string(),
                    dest,
                    if sha.is_empty() { None } else { Some(sha.to_string()) },
                )],
                DlOpts { concurrency: 2, retries: 3 },
                |_| {},
            )
            .await?;
        }
    }
    Ok(vj)
}

/// Ayrılmış sürüm listelerini manifest'ten üretir.
pub async fn list_versions_ayrik() -> Result<VersionLists, String> {
    let manifest = fetch_manifest().await?;
    Ok(surum_listeleri(&manifest.versions))
}

/// Açılış için HIZLI sürüm listeleri: yalnızca yerel `version_manifest.json`
/// önbelleğinden okur, ağ beklemez. Önbellek yoksa `None` döner (çağıran o
/// zaman ağdan çeker). Böylece saatlik/24 saatlik önbellek bayatladığında
/// launcher açılışı Mojang yanıtını beklemiyor; `warm_caches` arka planda
/// tazeler.
pub fn list_versions_yerel() -> Option<VersionLists> {
    let cache = crate::core::app_dir().join("version_manifest.json");
    let manifest = crate::util::read_json::<Manifest>(&cache)?;
    Some(surum_listeleri(&manifest.versions))
}

// ---------- Fabric ----------

pub async fn fabric_latest_loader() -> Result<String, String> {
    let resp = http_client()
        .get("https://meta.fabricmc.net/v2/versions/loader")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let js: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    // meta v2 artık düz dizi: { version, stable, maven, ... } — eski iç içe
    // { loader: { version, stable } } formatına da uyumlu çöz (iki formatı da destekle).
    let entries = js.as_array().ok_or("fabric meta bozuk")?;
    for entry in entries {
        let ver = entry["version"]
            .as_str()
            .or_else(|| entry["loader"]["version"].as_str());
        let stable = entry["stable"]
            .as_bool()
            .or_else(|| entry["loader"]["stable"].as_bool())
            .unwrap_or(false);
        if stable {
            if let Some(v) = ver {
                return Ok(v.to_string());
            }
        }
    }
    entries
        .first()
        .and_then(|e| {
            e["version"]
                .as_str()
                .or_else(|| e["loader"]["version"].as_str())
        })
        .map(|v| v.to_string())
        .ok_or_else(|| "fabric loader sürümü okunamadı".into())
}

/// Nokta-ayrıklı sürüm karşılaştırma: a < b ise true ("0.16.9" < "0.19.5").
pub fn loader_version_lt(a: &str, b: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.split('.')
            .map(|p| p.chars().take_while(|c| c.is_ascii_digit()).collect::<String>())
            .filter(|p| !p.is_empty())
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    };
    let (va, vb) = (parse(a), parse(b));
    let n = va.len().max(vb.len());
    for i in 0..n {
        let (x, y) = (
            va.get(i).copied().unwrap_or(0),
            vb.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x < y;
        }
    }
    false
}

/// Fabric'in ürettiği "fabric-loader-<loader>-<mc>" profil json'unu indir.
pub async fn install_fabric_profile(mc: &str, loader: &str) -> Result<String, String> {
    if !fabric_destekli_mi(mc) {
        return Err(format!(
            "Fabric Minecraft 1.14 ve sonrasını destekler; {mc} için Fabric kurulamaz. Bu sürümde Forge veya Vanilla seçin."
        ));
    }
    let url = format!("https://meta.fabricmc.net/v2/versions/loader/{mc}/{loader}/profile/json");
    let resp = http_client()
        .get(&url)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("fabric meta hatası: {}", resp.status()));
    }
    let body: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let id = body["id"].as_str().unwrap_or_default().to_string();
    if id.is_empty() {
        return Err("fabric profil id alınamadı".into());
    }
    let dest = versions_dir().join(&id).join(format!("{id}.json"));
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = crate::util::write_json(&dest, &body);
    yikim_log(format!("fabric profili hazır: {id}"));

    // Vanilla client jar'ı önden garantiye al: fabric profili kendi klasörüne
    // jar indirmez; launch'taki indirme planı (merged json üzerinden) jar'ı
    // vanilla sürüm klasörüne koyar ama orası boşsa launch "client jar eksik" der.
    // Burada önden tetiklemek, ilk başlatmada hatayı kökten kaldırır.
    vanilla_istemci_hazirla(mc).await?;
    Ok(id)
}

// ---------- Forge ----------

/// Forge build sorgusu: promotions_slim.json ("{mc}-latest" / "-recommended").
/// Dönüş: tam sürüm kimliği ("1.21.11-forge-54.x.x" biçimi; promos değerinin
/// mc önekli olup olmamasına göre normalize edilir).
pub async fn forge_latest_build(mc: &str) -> Result<String, String> {
    let resp = http_client()
        .get("https://files.minecraftforge.net/maven/net/minecraftforge/forge/promotions_slim.json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("forge promos hatası: {}", resp.status()));
    }
    let js: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let promos = js["promos"].as_object().ok_or("forge promos bozuk")?;
    let ham = promos
        .get(&format!("{mc}-latest"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| {
            promos
                .get(&format!("{mc}-recommended"))
                .and_then(|v| v.as_str().map(|s| s.to_string()))
        })
        .ok_or_else(|| format!("forge promos'ta {mc} bulunamadı"))?;
    // doğru/yarım önekleri birleştirilir
    if ham.starts_with(&format!("{mc}-")) {
        Ok(ham)
    } else {
        Ok(format!("{mc}-{ham}"))
    }
}

/// Forge sürüm metnini saf sürüme indirger.
/// Girdiler: "52.0.24", "1.21.1-52.0.24", "1.21.1-forge-52.0.24",
/// "forge-52.0.24" → hepsi "52.0.24".
pub fn forge_surum_ayikla(mc: &str, ham: &str) -> String {
    let s = ham.trim();
    if let Some(r) = s.strip_prefix(&format!("{mc}-forge-")) {
        return r.to_string();
    }
    let s = s.strip_prefix("forge-").unwrap_or(s);
    if let Some(r) = s.strip_prefix(&format!("{mc}-")) {
        return r.to_string();
    }
    s.to_string()
}

/// Forge Maven koordinatı: "{mc}-{ver}" (installer URL'i ve dosya adı bu biçimi ister).
pub fn forge_koordinat(mc: &str, ham: &str) -> String {
    format!("{mc}-{}", forge_surum_ayikla(mc, ham))
}

/// Maven `maven-metadata.xml` içinden `<version>` listesini okur (sıra korunur).
fn maven_versions(xml: &str) -> Vec<String> {
    let mut cikti: Vec<String> = Vec::new();
    for parca in xml.split("<version>").skip(1) {
        let Some(son) = parca.split("</version>").next() else {
            continue;
        };
        let v = son.trim();
        if v.is_empty() || cikti.iter().any(|x| x == v) {
            continue;
        }
        cikti.push(v.to_string());
    }
    cikti
}

/// Forge: bir MC sürümü için yayınlanmış build'ler (YENİ → ESKİ).
/// Değerler saf build no'sudur ("52.0.20"); koordinata çevirme `forge_koordinat`'te.
pub async fn forge_versions(mc: &str) -> Result<Vec<String>, String> {
    let resp = http_client()
        .get("https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("forge metadata hatası: {}", resp.status()));
    }
    let xml = resp.text().await.map_err(|e| e.to_string())?;
    let onek = format!("{mc}-");
    let mut cikti: Vec<String> = maven_versions(&xml)
        .into_iter()
        .filter_map(|v| {
            v.strip_prefix(&onek)
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty())
        })
        .collect();
    // maven metadata küçükten büyüğe sıralı gelir; kullanıcıya en yeni üstte
    // görünsün diye ters çeviriyoruz (sayı karşılaştırmasıyla, "9" > "10" tuzağı
    // yaşanmaması için).
    cikti.sort_by(|a, b| {
        if loader_version_lt(a, b) {
            std::cmp::Ordering::Greater
        } else if loader_version_lt(b, a) {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    });
    Ok(cikti)
}

/// Forge/NeoForge installer'ı hedef klasörde `launcher_profiles.json` arıyor
/// ("There is no minecraft launcher profile ... you need to run the launcher first!").
/// Launcher böyle bir dosya yazmadığı için installer 1 koduyla düşüyordu.
/// Var olan dosyaya dokunulmaz.
fn launcher_profili_hazirla() -> Result<(), String> {
    let p = app_dir().join("launcher_profiles.json");
    if p.exists() {
        return Ok(());
    }
    let icerik = r#"{"profiles":{},"settings":{},"version":3,"clientToken":""}"#;
    std::fs::write(&p, icerik).map_err(|e| format!("launcher_profiles.json yazılamadı: {e}"))
}

/// Forge/NeoForge installer'ını çalıştırır.
/// İki tuzak: (1) `launcher_profiles.json` yoksa installer hiç kurmaz;
/// (2) sebebi stderr'e değil **stdout**'a yazar. Bu yüzden iki akış birlikte
/// okunur, tam çıktı `logs/installer-<vid>.log` dosyasına yazılır ve hata
/// mesajında kullanıcıya gerçek satır gösterilir.
fn installer_calistir(java: &Path, installer: &Path, tur: &str, vid: &str) -> Result<(), String> {
    launcher_profili_hazirla()?;
    let cikti = std::process::Command::new(java)
        .arg("-jar")
        .arg(installer)
        .arg("--installClient")
        .arg(app_dir())
        .output()
        .map_err(|e| format!("{tur} installer başlatılamadı: {e}"))?;
    if cikti.status.success() {
        return Ok(());
    }
    let tam = format!(
        "{}\n{}",
        String::from_utf8_lossy(&cikti.stdout),
        String::from_utf8_lossy(&cikti.stderr)
    );
    let log_dizin = app_dir().join("logs");
    let _ = std::fs::create_dir_all(&log_dizin);
    let log_yolu = log_dizin.join(format!("installer-{vid}.log"));
    let _ = std::fs::write(&log_yolu, &tam);
    yikim_log(format!(
        "{tur} installer başarısız (kod {:?}) — tam çıktı: {}",
        cikti.status.code(),
        log_yolu.display()
    ));
    let neden = tam
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .rev()
        .find(|l| {
            l.contains("There is no")
                || l.contains("Exception")
                || l.contains("error")
                || l.contains("Error")
                || l.contains("failed")
        })
        .unwrap_or("ayrıntı yok");
    Err(format!(
        "{tur} installer başarısız (kod {:?}): {neden} · tam çıktı: {}",
        cikti.status.code(),
        log_yolu.display()
    ))
}

/// Forge kurulumu: resmî installer jar + `--installClient <oyun_dizini>`.
/// Installer kendi libraries'lerini ve versions/<id>.json'u yazar; burada
/// saver ayarlar. Dönüş: sürüm kimliği (forge-<ver> id'si).
pub async fn install_forge_profile(mc: &str, forge_ver: &str) -> Result<String, String> {
    // Girdi "52.0.24", "1.21.1-52.0.24" ya da "1.21.1-forge-52.0.24" olabilir.
    // Maven koordinatı HER ZAMAN "{mc}-{ver}" — çıplak sürümle URL 404 verir.
    let forge_ver = forge_surum_ayikla(mc, forge_ver);
    let koord = format!("{mc}-{forge_ver}");
    let vid = format!("{mc}-forge-{forge_ver}");
    let vers = versions_dir();
    let profil = vers.join(&vid).join(format!("{vid}.json"));
    if profil.exists() {
        yikim_log(format!("forge profili hazır: {vid}"));
        return Ok(vid);
    }

    // installer öncesi vanilla json + client jar garantisi (1.12.2 installer'ı ister)
    let vj = vanilla_istemci_hazirla(mc).await?;
    // kurulum için java: vanilla sürümün javaVersion'ından; yoksa MC sürümünden türetilir
    let (component, major) = java_gereksinimi(&vj, mc);
    let java_dir = resolve_java_dirs(&component, major, None).await?;
    let java = java_exe(&java_dir);

    // installer jar: maven.minecraftforge.net (kayıt: app_dir/cache)
    let cache = app_dir().join("cache");
    std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let installer = cache.join(format!("forge-{koord}-installer.jar"));
    if !installer.exists() {
        let url = format!(
            "https://maven.minecraftforge.net/net/minecraftforge/forge/{koord}/forge-{koord}-installer.jar"
        );
        yikim_log(format!("forge installer indiriliyor: {url}"));
        let resp = http_client()
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("forge installer indirilemedi: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("forge installer hatası: {}", resp.status()));
        }
        let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
        std::fs::write(&installer, &bytes).map_err(|e| e.to_string())?;
    }

    // kurulum: java -jar installer --installClient <app_dir>
    // (installer kendi libraries + versions altına yazar; 1-3 dk sürebilir)
    yikim_log(format!("forge kurulumu başlıyor: {vid}"));
    installer_calistir(&java, &installer, "Forge", &vid)?;
    if !profil.exists() {
        return Err(format!("forge installer sürüm json'u yazmaydı: {vid}"));
    }
    yikim_log(format!("forge profili kuruldu: {vid}"));
    Ok(vid)
}

// ---------- NeoForge ----------

/// NeoForge maven sürüm serisi: MC 1.21.1 → "21.1", 1.21 → "21.0".
/// 1.20.1 ve öncesi, NeoForge'un eski `net.neoforged:forge` biçimini kullanır
/// (bu yüzden `None`).
pub fn neoforge_series(mc: &str) -> Option<String> {
    let p: Vec<&str> = mc.split('.').collect();
    if p.first() != Some(&"1") || p.len() < 2 {
        return None;
    }
    if p.get(2) == Some(&"1") && p[1] == "20" {
        // 1.20.1 → NeoForge'un eski `net.neoforged:forge` biçimi
        return None;
    }
    Some(format!("{}.{}", p[1], p.get(2).copied().unwrap_or("0")))
}

/// Kurulu sürüm kimliği: modern → "neoforge-21.1.80",
/// eski (1.20.1) → "1.20.1-forge-47.1.106".
pub fn neoforge_version_id(mc: &str, ver: &str) -> String {
    let ver = ver.trim();
    let ver = ver.strip_prefix("neoforge-").unwrap_or(ver);
    match neoforge_series(mc) {
        Some(_) => format!("neoforge-{ver}"),
        None => {
            let v = ver.strip_prefix(&format!("{mc}-")).unwrap_or(ver);
            format!("{mc}-forge-{v}")
        }
    }
}

/// NeoForge'un en güncel kararlı build'i (beta/rc atlanır).
pub async fn neoforge_latest_build(mc: &str) -> Result<String, String> {
    let (url, onek) = match neoforge_series(mc) {
        Some(seri) => (
            "https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml",
            format!("{seri}."),
        ),
        None => (
            "https://maven.neoforged.net/releases/net/neoforged/forge/maven-metadata.xml",
            format!("{mc}-"),
        ),
    };
    let resp = http_client().get(url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("neoforge metadata hatası: {}", resp.status()));
    }
    let xml = resp.text().await.map_err(|e| e.to_string())?;
    let mut en_iyi: Option<String> = None;
    for parca in xml.split("<version>").skip(1) {
        let Some(son) = parca.split("</version>").next() else {
            continue;
        };
        let v = son.trim();
        if !v.starts_with(&onek) || v.contains("-beta") || v.contains("-rc") || v.contains("-alpha") {
            continue;
        }
        if en_iyi
            .as_deref()
            .map(|e| loader_version_lt(e, v))
            .unwrap_or(true)
        {
            en_iyi = Some(v.to_string());
        }
    }
    en_iyi.ok_or_else(|| format!("NeoForge {mc} için build bulunamadı"))
}

/// NeoForge: bir MC sürümü için yayınlanmış build'ler (YENİ → ESKİ).
/// Modern seri → saf build no ("21.1.80"); eski (1.20.1-) → saf build no
/// ("47.1.106"). Beta/RC/alpha atlanır.
pub async fn neoforge_versions(mc: &str) -> Result<Vec<String>, String> {
    let (url, onek) = match neoforge_series(mc) {
        Some(seri) => (
            "https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml",
            format!("{seri}."),
        ),
        None => (
            "https://maven.neoforged.net/releases/net/neoforged/forge/maven-metadata.xml",
            format!("{mc}-"),
        ),
    };
    let resp = http_client().get(url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("neoforge metadata hatası: {}", resp.status()));
    }
    let xml = resp.text().await.map_err(|e| e.to_string())?;
    let mut cikti: Vec<String> = maven_versions(&xml)
        .into_iter()
        .filter(|v| v.starts_with(&onek) && !v.contains("-beta") && !v.contains("-rc") && !v.contains("-alpha"))
        .map(|v| v.strip_prefix(&onek).unwrap_or(&v).to_string())
        .collect();
    cikti.sort_by(|a, b| {
        if loader_version_lt(a, b) {
            std::cmp::Ordering::Greater
        } else if loader_version_lt(b, a) {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    });
    Ok(cikti)
}

/// NeoForge kurulumu: resmî installer jar + `--installClient <oyun_dizini>`.
/// Installer kendi libraries'lerini ve versions/<id>.json'u yazar.
pub async fn install_neoforge_profile(mc: &str, ver: &str) -> Result<String, String> {
    if !neoforge_destekli_mi(mc) {
        return Err(format!(
            "NeoForge Minecraft 1.20.1 ve sonrasını destekler; {mc} için NeoForge kurulamaz. Bu sürümde Forge veya Vanilla seçin."
        ));
    }
    let ver = ver.trim();
    let ver = ver.strip_prefix("neoforge-").unwrap_or(ver);
    let vid = neoforge_version_id(mc, ver);
    let vers = versions_dir();
    let profil = vers.join(&vid).join(format!("{vid}.json"));
    if profil.exists() {
        yikim_log(format!("neoforge profili hazır: {vid}"));
        return Ok(vid);
    }

    // resmî maven: modern → neoforge/<ver>, eski → forge/<mc>-<ver>
    let (url, dosya) = match neoforge_series(mc) {
        Some(_) => (
            format!(
                "https://maven.neoforged.net/releases/net/neoforged/neoforge/{ver}/neoforge-{ver}-installer.jar"
            ),
            format!("neoforge-{ver}-installer.jar"),
        ),
        None => {
            let tam = ver.strip_prefix(&format!("{mc}-")).unwrap_or(ver);
            let tam = format!("{mc}-{tam}");
            (
                format!(
                    "https://maven.neoforged.net/releases/net/neoforged/forge/{tam}/forge-{tam}-installer.jar"
                ),
                format!("forge-{tam}-installer.jar"),
            )
        }
    };

    // installer öncesi vanilla json + client jar garantisi
    let vj = vanilla_istemci_hazirla(mc).await?;
    // kurulum için java: vanilla sürümün javaVersion'ından; yoksa MC sürümünden türetilir
    let (component, major) = java_gereksinimi(&vj, mc);
    let java_dir = resolve_java_dirs(&component, major, None).await?;
    let java = java_exe(&java_dir);

    let cache = app_dir().join("cache");
    std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let installer = cache.join(&dosya);
    if !installer.exists() {
        yikim_log(format!("neoforge installer indiriliyor: {url}"));
        let resp = http_client()
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("neoforge installer indirilemedi: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("neoforge installer hatası: {}", resp.status()));
        }
        let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
        std::fs::write(&installer, &bytes).map_err(|e| e.to_string())?;
    }

    yikim_log(format!("neoforge kurulumu başlıyor: {vid}"));
    installer_calistir(&java, &installer, "NeoForge", &vid)?;
    if !profil.exists() {
        return Err(format!("neoforge installer sürüm json'u yazmadı: {vid}"));
    }
    yikim_log(format!("neoforge profili kuruldu: {vid}"));
    Ok(vid)
}

// ---------- Version json (inheritsFrom birleştirmeli) ----------

pub async fn load_version_json_merged(id: &str) -> Result<serde_json::Value, String> {
    let mut current = id.to_string();
    let mut chain: Vec<serde_json::Value> = Vec::new();
    for _ in 0..4 {
        let vj = load_version_json(&current).await?;
        chain.push(vj.clone());
        let parent = vj["inheritsFrom"].as_str().map(|s| s.to_string());
        match parent {
            Some(p) => current = p,
            None => break,
        }
    }
    // chain: [child, ..., root]. Kökten çocuğa birleştir.
    let mut merged = chain.pop().ok_or("version json yok")?;
    while let Some(child) = chain.pop() {
        merged = merge_version(merged, child);
    }
    Ok(merged)
}

fn merge_version(mut parent: serde_json::Value, child: serde_json::Value) -> serde_json::Value {
    // downloads: fabric loader JSON'unda yoktur; vanilla (kök) JSON'unkini koru.
    if child["downloads"].is_null() && !parent["downloads"].is_null() {
        parent["downloads"] = parent["downloads"].clone();
    }
    if let Some(mc) = child["mainClass"].as_str() {
        parent["mainClass"] = serde_json::Value::String(mc.into());
    }
    if let Some(t) = child["type"].as_str() {
        parent["type"] = serde_json::Value::String(t.into());
    }
    // libraries: parent + child, aynı Maven kimliği (`name`) tek kez.
    // Ham birleştirme aynı jar'ı classpath'e iki kez koyuyordu ve NeoForge'un
    // union dosya sistemi "Duplicate key ... gson-2.10.1.jar" ile çöküyordu.
    // Vanilla launcher da çocuk profilin kütüphanesini aynı adla değiştirir
    // (child sonra geldiği için onun tanımı kazanır).
    let mut libs: Vec<serde_json::Value> = Vec::new();
    let mut konum: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let ust = parent["libraries"].as_array().cloned().unwrap_or_default();
    let alt = child["libraries"].as_array().cloned().unwrap_or_default();
    for lib in ust.into_iter().chain(alt) {
        let ad = lib["name"].as_str().unwrap_or("").to_string();
        if ad.is_empty() {
            libs.push(lib);
            continue;
        }
        match konum.get(&ad).copied() {
            Some(i) => libs[i] = lib,
            None => {
                konum.insert(ad, libs.len());
                libs.push(lib);
            }
        }
    }
    parent["libraries"] = serde_json::Value::Array(libs);

    // arguments: parent önce, child sonra
    for key in ["game", "jvm"] {
        let mut args = Vec::new();
        if let Some(arr) = parent["arguments"][key].as_array() {
            args.extend(arr.iter().cloned());
        }
        if let Some(arr) = child["arguments"][key].as_array() {
            args.extend(arr.iter().cloned());
        }
        if !args.is_empty() {
            parent["arguments"][key] = serde_json::Value::Array(args);
        }
    }
    // minecraftArguments (eski format)
    if let Some(ma) = child["minecraftArguments"].as_str() {
        parent["minecraftArguments"] = serde_json::Value::String(ma.into());
    }
    parent
}

async fn load_version_json(id: &str) -> Result<serde_json::Value, String> {
    let path = versions_dir().join(id).join(format!("{id}.json"));
    if path.exists() {
        return crate::util::read_json::<serde_json::Value>(&path)
            .ok_or_else(|| "version json bozuk".to_string());
    }
    let url = manifest_version_url(id).await?;
    let resp = http_client()
        .get(&url)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let js: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = crate::util::write_json(&path, &js);
    Ok(js)
}

/// Tek bir library girdisinin ANA artifact'ini çöz: (url, libraries'e göreli yol, sha1).
/// Yeni format `downloads.artifact` taşır; fabric meta profilleri ise yalnız
/// `name` (maven koordinatı: group:artifact:version) + `url` (repo kökü) verir.
/// Fabric'in jar'ı indirilmezse oyun `KnotClient ClassNotFound` ile çöker.
fn lib_main_artifact(lib: &serde_json::Value) -> Option<(String, String, Option<String>)> {
    if let Some(path) = lib["downloads"]["artifact"]["path"].as_str() {
        let url = lib["downloads"]["artifact"]["url"].as_str().unwrap_or("");
        let sha = lib["downloads"]["artifact"]["sha1"].as_str().unwrap_or("");
        if !url.is_empty() {
            return Some((
                url.to_string(),
                path.to_string(),
                if sha.is_empty() { None } else { Some(sha.to_string()) },
            ));
        }
    }
    // maven koordinatı yedeği (fabric profili buraya düşer)
    let name = lib["name"].as_str()?;
    let mut it = name.split(':');
    let group = it.next()?;
    let art = it.next()?;
    let ver = it.next()?;
    if it.next().is_some() { return None; } // classifier'lı koordinat → atla
    if group.is_empty() || art.is_empty() || ver.is_empty() { return None; }
    let rel = format!("{}/{}/{}/{}-{}.jar", group.replace('.', "/"), art, ver, art, ver);
    let base = lib["url"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("https://libraries.minecraft.net/");
    let base = if base.ends_with('/') { base.to_string() } else { format!("{base}/") };
    Some((format!("{base}{rel}"), rel, None))
}

// ---------- Kurallar ----------

/// Mojang rule değerlendirmesi. Features'lı kurallar eşleşmez (desteklemediğimiz
/// opsiyonel özellikler: demo, resolution, quickplay → bunlar eklenmez).
fn rules_allow(rules: &[serde_json::Value]) -> bool {
    if rules.is_empty() {
        return true;
    }
    let mut allow = false;
    let mut any_applied = false;
    let os = os_name();
    let arch = if cfg!(target_arch = "x86_64") { "x86" } else { "arm64" };
    for r in rules {
        if r.get("features").is_some() {
            continue;
        }
        let os_rule = &r["os"];
        let mut applies = true;
        if !os_rule.is_null() {
            if let Some(name) = os_rule["name"].as_str() {
                applies = applies && name == os;
            }
            if let Some(a) = os_rule["arch"].as_str() {
                applies = applies && a == arch;
            }
        }
        if applies {
            any_applied = true;
            allow = r["action"].as_str().unwrap_or("allow") == "allow";
        }
    }
    if !any_applied {
        return false; // kural var ama hiçbiri uymadı → dahil etme
    }
    allow
}

// ---------- İndirme planı ----------

/// `pack_adim: Some(ADIM_SURUM)` verilirse "pack-step" olayını da yayınlar
/// (paket kurulumu sonrası sürüm kurulumu adımı canlı görünsün diye).
pub async fn download_all_for_version(
    vj: &serde_json::Value,
    handle: &tauri::AppHandle,
    percent_base: u8,
    percent_span: u8,
    pack_adim: Option<u8>,
) -> Result<(), String> {
    let vid = vj["id"].as_str().unwrap_or("unknown").to_string();
    let mut jobs: Vec<(String, PathBuf, Option<String>)> = Vec::new();

    // client jar
    let client_url = vj["downloads"]["client"]["url"].as_str().unwrap_or("");
    let client_sha = vj["downloads"]["client"]["sha1"].as_str().unwrap_or("");
    if !client_url.is_empty() {
        let dest = versions_dir().join(&vid).join(format!("{vid}.jar"));
        if !verify_sha1(&dest, client_sha) {
            jobs.push((client_url.into(), dest, Some(client_sha.into())));
        }
    }

    // libraries + natives
    let natives_key = natives_classifier();
    if let Some(libs) = vj["libraries"].as_array() {
        for lib in libs {
            let empty = Vec::new();
            let rules = lib["rules"].as_array().unwrap_or(&empty);
            if !rules_allow(rules) {
                continue;
            }
            if let Some((url, path, sha)) = lib_main_artifact(lib) {
                let dest = libraries_dir().join(&path);
                let skip = match &sha {
                    Some(s) => verify_sha1(&dest, s),
                    None => dest.is_file(), // sha'sız maven lib: varsa indirme
                };
                if !skip {
                    jobs.push((url, dest, sha));
                }
            }
            if let Some(path) = lib["downloads"]["classifiers"][natives_key]["path"].as_str() {
                let url = lib["downloads"]["classifiers"][natives_key]["url"].as_str().unwrap_or("");
                let sha = lib["downloads"]["classifiers"][natives_key]["sha1"].as_str().unwrap_or("");
                if !url.is_empty() {
                    let dest = libraries_dir().join(path);
                    if !verify_sha1(&dest, sha) {
                        jobs.push((url.into(), dest, if sha.is_empty() { None } else { Some(sha.into()) }));
                    }
                }
            }
        }
    }

    // assets
    let idx_url = vj["assetIndex"]["url"].as_str().unwrap_or("");
    let idx_id = vj["assetIndex"]["id"].as_str().unwrap_or("legacy").to_string();
    if !idx_url.is_empty() {
        let idx_dest = assets_dir().join("indexes").join(format!("{idx_id}.json"));
        if !idx_dest.exists() {
            let resp = http_client()
                .get(idx_url)
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
            std::fs::create_dir_all(idx_dest.parent().unwrap()).map_err(|e| e.to_string())?;
            std::fs::write(&idx_dest, &bytes).map_err(|e| e.to_string())?;
        }
        if let Some(idx) = crate::util::read_json::<serde_json::Value>(&idx_dest) {
            if let Some(objects) = idx["objects"].as_object() {
                for (_k, obj) in objects {
                    let hash = obj["hash"].as_str().unwrap_or("");
                    if hash.len() < 2 {
                        continue;
                    }
                    let subdir = &hash[0..2];
                    let dest = assets_dir().join("objects").join(subdir).join(hash);
                    if dest.exists() {
                        continue; // asset dosya adı = sha1 → varsa geç
                    }
                    let url = format!("https://resources.download.minecraft.net/{subdir}/{hash}");
                    jobs.push((url, dest, Some(hash.into())));
                }
            }
        }
    }

    // aynı hedefe iki indirme = yarış (paralel yazma bozuk dosya üretebilir)
    let mut hedefler: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    jobs.retain(|(_, d, _)| hedefler.insert(d.clone()));

    yikim_log(format!("indirme planı: {} dosya", jobs.len()));

    // Tüm dosyalar yerinde ve doğruysa indirme aşaması hiç yoktur: ilerleme
    // olayı yayılmaz, arayüz "Dosyalar indiriliyor" göstermez.
    if jobs.is_empty() {
        return Ok(());
    }

    let handle2 = handle.clone();
    download_many(
        jobs,
        DlOpts::default(),
        move |p| {
            if p.total_files == 0 {
                return;
            }
            let pct = percent_base
                + ((p.done_files as f32 / p.total_files.max(1) as f32) * percent_span as f32) as u8;
            let pct = pct.min(percent_base + percent_span);
            let detail = if p.bytes_per_sec > 0 {
                format!("{:.1} MB/s", p.bytes_per_sec as f64 / 1_048_576.0)
            } else {
                String::new()
            };
            let _ = handle2.emit(
                "launch-progress",
                &LaunchProgress { stage: "download".into(), percent: pct, detail: detail.clone() },
            );
            if let Some(adim) = pack_adim {
                crate::repos::pack_adim_k(&handle2, "", adim, if p.done_files >= p.total_files { "bitti" } else { "aktif" }, p.done_files, p.total_files, &detail);
            }
        },
    )
    .await
}

fn natives_classifier() -> &'static str {
    match os_name() {
        "windows" => {
            if cfg!(target_arch = "x86_64") { "natives-windows" } else { "natives-windows-arm64" }
        }
        "macos" => {
            if cfg!(target_arch = "aarch64") { "natives-macos-arm64" } else { "natives-macos" }
        }
        _ => {
            if cfg!(target_arch = "aarch64") { "natives-linux-arm64" } else { "natives-linux" }
        }
    }
}

// ---------- Java ----------

/// Mojang java-runtime'ı için platform anahtarı.
fn java_platform_key() -> &'static str {
    match (os_name(), crate::core::arch_name()) {
        ("windows", "x64") => "windows-x64",
        ("windows", "arm64") => "windows-arm64",
        ("osx", "x64") => "mac-os",
        ("osx", "arm64") => "mac-os-arm64",
        ("linux", "x64") => "linux",
        ("linux", "arm64") => "linux",
        _ => "linux",
    }
}

/// major sürüm → Mojang component adı (version json'da component yoksa).
fn component_for_major(major: u32) -> &'static str {
    match major {
        8 => "jre-legacy",
        16 => "java-runtime-alpha",
        17 => "java-runtime-gamma",
        21 => "java-runtime-delta",
        _ => "java-runtime-gamma",
    }
}

pub async fn resolve_java_dirs(
    component: &str,
    major: u32,
    java_dir_override: Option<String>,
) -> Result<PathBuf, String> {
    // 1. Kullanıcının seçtiği java
    if let Some(dir) = java_dir_override {
        let dir = PathBuf::from(dir);
        if java_exe(&dir).exists() {
            return Ok(dir);
        }
    }
    // 1.5 Microsoft OpenJDK 25 — Java 21+ gerektiren sürümlerde tercih edilir
    // (mod paketleri için optimize JVM; ayar kapatılırsa veya indirme başarısızsa düşülür)
    if major >= 21 {
        if let Some(dir) = ensure_microsoft_java25().await {
            return Ok(dir);
        }
    }
    // 2. Yönetilen runtime zaten var mı
    let rt_dir = runtimes_dir()
        .join(java_platform_key())
        .join(component);
    if java_exe(&rt_dir).exists() {
        return Ok(rt_dir);
    }
    // 3. Sistemde java dene (sürüm uygunsa)
    if let Ok(p) = which_java() {
        let bin_dir = p.parent().map(|x| x.to_path_buf()).unwrap_or(p);
        if java_major_ok(&bin_dir, major) {
            return Ok(bin_dir);
        }
    }
    // 4. Mojang runtime indir
    let all_url = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
    let resp = http_client().get(all_url).send().await.map_err(|e| e.to_string())?;
    let all: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let platform_key = java_platform_key();
    let comp = if all[platform_key][component].is_null() {
        component_for_major(major)
    } else {
        component
    };
    let entry = &all[platform_key][comp][0];
    let manifest_url = entry["manifest"]["url"]
        .as_str()
        .ok_or("java runtime manifest bulunamadı")?;

    let resp = http_client()
        .get(manifest_url)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let manifest: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let mut jobs: Vec<(String, PathBuf, Option<String>)> = Vec::new();
    if let Some(files) = manifest["files"].as_object() {
        for (path, f) in files {
            if f["type"].as_str() != Some("file") {
                continue;
            }
            let url = f["downloads"]["raw"]["url"].as_str().unwrap_or("");
            let sha = f["downloads"]["raw"]["sha1"].as_str().unwrap_or("");
            if url.is_empty() {
                continue;
            }
            let dest = rt_dir.join(path);
            // Doğrulama BLOKLİ: blok havuzunda çalıştır (async iş parçacığını tutmasın).
            if crate::util::verify_sha1_async(dest.clone(), sha.to_string()).await {
                continue;
            }
            jobs.push((url.into(), dest, if sha.is_empty() { None } else { Some(sha.into()) }));
        }
    }
    if jobs.is_empty() && !java_exe(&rt_dir).exists() {
        return Err("java runtime boş görünüyor".into());
    }
    download_many(jobs, DlOpts::default(), |_p| {})
        .await
        .map_err(|e| format!("java indirilemedi: {e}"))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let bin = rt_dir.join("bin");
        if let Ok(entries) = std::fs::read_dir(&bin) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_file() {
                    let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
                }
            }
        }
    }
    if !java_exe(&rt_dir).exists() {
        return Err("java kurulumu tamamlanamadı".into());
    }
    Ok(rt_dir)
}

pub fn java_exe(bin_dir: &Path) -> PathBuf {
    // Windows'ta javaw.exe tercih edilir: Discord'un oyun algılama veritabanı
    // javaw.exe'yi "Minecraft" olarak tanır (java.exe'yi TANIMAZ) → Nitro klip
    // ve Go Live MINECRAFT'ı yakalar, launcher'ı değil. javaw yoksa java'ya düşer.
    if cfg!(windows) {
        let javaw = bin_dir.join("bin").join("javaw.exe");
        if javaw.is_file() {
            return javaw;
        }
        return bin_dir.join("bin").join("java.exe");
    }
    bin_dir.join("bin").join("java")
}

/// rt_dir içinde bin/java olan klasörü bul (bin/ doğrudan altta veya jdk-25.x alt klasöründe).
fn find_java25_dir(rt_dir: &Path) -> Option<PathBuf> {
    if java_exe(rt_dir).exists() {
        return Some(rt_dir.to_path_buf());
    }
    if let Ok(rd) = std::fs::read_dir(rt_dir) {
        for e in rd.flatten() {
            if java_exe(&e.path()).exists() {
                return Some(e.path());
            }
        }
    }
    None
}

/// Microsoft Build of OpenJDK 25 (LTS) — mod paketleri için optimize JVM.
/// Java 21+ isteyen Minecraft sürümlerinde Mojang runtime'ına tercih edilir
/// (config `use_java25` ile açılır/kapanır). Windows: zip, diğer: tar.gz.
/// Herhangi bir adım başarısız olursa None döner → Mojang java-runtime'a düşülür.
pub async fn ensure_microsoft_java25() -> Option<PathBuf> {
    let cfg = crate::config::YikimConfig::load_or_default();
    if !cfg.use_java25 {
        return None;
    }
    let rt_dir = runtimes_dir().join("microsoft-jdk-25");
    // zaten kurulu mu? (bin/ doğrudan altta YA DA jdk-25.x alt klasöründe)
    if let Some(dir) = find_java25_dir(&rt_dir) {
        return Some(dir);
    }
    let arch = crate::core::arch_name();
    let archive_url = if cfg!(windows) {
        if arch == "arm64" {
            "https://aka.ms/download-jdk/microsoft-jdk-25-windows-aarch64.zip"
        } else {
            "https://aka.ms/download-jdk/microsoft-jdk-25-windows-x64.zip"
        }
    } else if os_name() == "osx" {
        if arch == "arm64" {
            "https://aka.ms/download-jdk/microsoft-jdk-25-macOS-aarch64.tar.gz"
        } else {
            "https://aka.ms/download-jdk/microsoft-jdk-25-macOS-x64.tar.gz"
        }
    } else if arch == "arm64" {
        "https://aka.ms/download-jdk/microsoft-jdk-25-linux-aarch64.tar.gz"
    } else {
        "https://aka.ms/download-jdk/microsoft-jdk-25-linux-x64.tar.gz"
    };
    yikim_log(format!("Microsoft OpenJDK 25 indiriliyor: {archive_url}"));
    let tmp = runtimes_dir().join("microsoft-jdk-25.download");
    let _ = std::fs::remove_dir_all(&tmp);
    if std::fs::create_dir_all(&tmp).is_err() {
        return None;
    }
    let resp = match http_client().get(archive_url).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            yikim_log(format!("MS JDK 25 indirme başarısız: HTTP {}", r.status()));
            return None;
        }
        Err(e) => {
            yikim_log(format!("MS JDK 25 indirme hatası: {e}"));
            return None;
        }
    };
    let bytes = match resp.bytes().await {
        Ok(b) => b,
        Err(e) => {
            yikim_log(format!("MS JDK 25 gövde hatası: {e}"));
            return None;
        }
    };
    let xdir = tmp.join("x");
    if cfg!(windows) {
        // zip arşivini aç
        let Ok(mut f) = std::fs::File::create(tmp.join("jdk25.zip")) else { return None };
        use std::io::Write;
        if f.write_all(&bytes).is_err() {
            return None;
        }
        drop(f);
        let Ok(zipf) = std::fs::File::open(tmp.join("jdk25.zip")) else { return None };
        let Ok(mut z) = zip::ZipArchive::new(zipf) else { return None };
        for i in 0..z.len() {
            let Ok(mut zf) = z.by_index(i) else { continue };
            let Some(rel) = zf.enclosed_name().map(|p| p.to_path_buf()) else { continue };
            let out = xdir.join(&rel);
            if zf.is_dir() {
                let _ = std::fs::create_dir_all(&out);
                continue;
            }
            if let Some(p) = out.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            let Ok(mut w) = std::fs::File::create(&out) else { continue };
            let _ = std::io::copy(&mut zf, &mut w);
        }
    } else {
        // tar.gz arşivini aç
        let Ok(mut f) = std::fs::File::create(tmp.join("jdk25.tar.gz")) else { return None };
        use std::io::Write;
        if f.write_all(&bytes).is_err() {
            return None;
        }
        drop(f);
        let Ok(tf) = std::fs::File::open(tmp.join("jdk25.tar.gz")) else { return None };
        let gz = flate2::read::GzDecoder::new(tf);
        let mut tar = tar::Archive::new(gz);
        if tar.unpack(&xdir).is_err() {
            return None;
        }
    }
    // jdk-25.x.y+7 gibi iç klasörü rt_dir'e taşı
    let mut inner = None;
    if let Ok(rd) = std::fs::read_dir(&xdir) {
        for e in rd.flatten() {
            if java_exe(&e.path()).exists() {
                inner = Some(e.path());
                break;
            }
        }
    }
    let inner = inner?;
    let _ = std::fs::remove_dir_all(&rt_dir);
    if std::fs::rename(&inner, &rt_dir).is_err() {
        // rename diskler arası başarısız olabilir → kopyala-yapıştır
        if copy_dir_recursive(&inner, &rt_dir).is_err() {
            return None;
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
    yikim_log("Microsoft OpenJDK 25 hazır".into());
    Some(rt_dir)
}

/// Klasörü özyinelemeli kopyala (rename diskler arası başarısız olursa yedek yol).
pub fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let from = e.path();
        let to = dst.join(e.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            std::fs::copy(&from, &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn which_java() -> Result<PathBuf, String> {
    let (program, arg) = if cfg!(windows) { ("where", "java") } else { ("which", "java") };
    let out = std::process::Command::new(program)
        .arg(arg)
        .output()
        .map_err(|_| "java yok".to_string())?;
    let s = String::from_utf8_lossy(&out.stdout);
    s.lines()
        .next()
        .map(|l| PathBuf::from(l.trim()))
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| "java yok".into())
}

/// `java -version` çıktısından major sürümü al; gerekenden küçükse false.
fn java_major_ok(java_bin_dir: &Path, required: u32) -> bool {
    let exe = java_exe(java_bin_dir);
    let mut cmd = std::process::Command::new(&exe);
    cmd.arg("-version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW — CMD penceresi açılmasın
    }
    let Ok(out) = cmd.output() else {
        return false;
    };
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // örn: openjdk version "21.0.2" ...
    let major = text
        .split('"')
        .nth(1)
        .and_then(|v| v.split('.').next())
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(0);
    if major == 0 {
        return false;
    }
    // Java 8 isteyen eski sürümlere sistemdeki Java 25 SEÇİLMEMELİ (major 8 → yalnız 8).
    // 1.17/1.18–1.20.4 (16/17) için üst sınır 17; 21+ isteyenlerde 21 ve üstü.
    if required == 8 {
        major == 8
    } else if required < 21 {
        major >= required && major <= 17
    } else {
        major >= 21
    }
}

// ---------- Natives ----------

fn extract_natives(vj: &serde_json::Value, natives_dir: &Path) -> Result<(), String> {
    let natives_key = natives_classifier();
    let _ = std::fs::create_dir_all(natives_dir);
    if let Some(libs) = vj["libraries"].as_array() {
        for lib in libs {
            let empty = Vec::new();
            let rules = lib["rules"].as_array().unwrap_or(&empty);
            if !rules_allow(rules) {
                continue;
            }
            let Some(path) = lib["downloads"]["classifiers"][natives_key]["path"].as_str() else {
                continue;
            };
            let jar_path = libraries_dir().join(path);
            if !jar_path.exists() {
                continue;
            }
            let file = std::fs::File::open(&jar_path).map_err(|e| e.to_string())?;
            let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
            for i in 0..archive.len() {
                let mut f = archive.by_index(i).map_err(|e| e.to_string())?;
                let name = f.name().to_string();
                if name.ends_with('/') {
                    continue;
                }
                if !(name.ends_with(".dll") || name.ends_with(".so") || name.ends_with(".jnilib")) {
                    continue;
                }
                let base = name.rsplit('/').next().unwrap_or(&name).to_string();
                // MACOSX meta klasörlerini atla
                if base.starts_with("._") || base.contains("META-INF") {
                    continue;
                }
                let out_path = natives_dir.join(base);
                let mut out = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
                std::io::copy(&mut f, &mut out).map_err(|e| e.to_string())?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(
                        &out_path,
                        std::fs::Permissions::from_mode(0o755),
                    );
                }
            }
        }
    }
    Ok(())
}

// ---------- Başlatma ----------

fn subst_vars(s: &str, vars: &[(String, String)]) -> String {
    let mut out = s.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("${{{k}}}"), v);
    }
    out
}

/// Tüm java argümanlarını oluştur (preset + instance + version jvm).
fn build_jvm_args(
    vj: &serde_json::Value,
    inst: &crate::instances::Instance,
    natives_dir: &Path,
    classpath_str: &str,
    vars: &[(String, String)],
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();

    // preset + instance özel argümanları (önce; sonra version arg'ları override edebilir)
    let preset = crate::modpacks::java_preset_by_id(&inst.java_preset_id)
        .unwrap_or_else(|| crate::modpacks::java_preset_by_id("balanced").unwrap());
    if inst.java_preset_id == "ozel" {
        // "Özel" (v0.3.15): launcher HİÇBİR JVM bayrağı eklemez — oyuncunun
        // yazdığı geçer ({ram_mb} yer tutucusu RAM sürgüsünden akar).
        if let Some(ozel) = inst.custom_vm_args.as_deref() {
            for a in ozel.split_whitespace() {
                let a = a.replace("{ram_mb}", &inst.ram_mb.to_string());
                if !a.trim().is_empty() {
                    out.push(a);
                }
            }
        }
        for a in inst.java_args_extra.iter() {
            let a = a.replace("{ram_mb}", &inst.ram_mb.to_string());
            if !a.trim().is_empty() {
                out.push(a);
            }
        }
    } else {
        for a in preset.args.iter().chain(inst.java_args_extra.iter()) {
            let a = a.replace("{ram_mb}", &inst.ram_mb.to_string());
            if !a.trim().is_empty() {
                out.push(a);
            }
        }
    }

    // YIKIM köprüsü: mod (YikimBridge) kurulum kimliğini buradan okur; restart
    // isteklerine ve ready işaretine yazar — launcher böylece hangi kurulumun
    // istek attığını dosya adından değil bu kimlikten bilir.
    out.push(format!("-Dyikimlient.instance={}", inst.id));
    // Mod paketinin ADI: Discord presence ("YIKIMLient ile oynuyor" detayı)
    // kurulum adını göstersin diye — boşluksuz base yok, isim JVM argümanına
    // zararsızdır (tırnak gerekmez; JVM boşluklu -D değerlerini destekler).
    out.push(format!("-Dyikimlient.instanceName={}", inst.name.replace(['\n', '\r'], " ")));
    // Launcher surumu: Discord presence ("YIKIMLient <surum> ile oynuyor")
    // mod tarafinda da ayni surum yazsin.
    out.push(format!("-Dyikimlient.launcherVersion={}", crate::APP_VERSION));

    // version json jvm args
    let natives_str = natives_dir.to_string_lossy().replace('\\', "/");
    let mut version_vars: Vec<(String, String)> = vars.to_vec();
    version_vars.push(("natives_directory".into(), natives_str.clone()));
    version_vars.push(("launcher_name".into(), "YIKIMLient".into()));
    version_vars.push(("launcher_version".into(), "0.1.0".into()));
    version_vars.push(("classpath".into(), classpath_str.into()));
    version_vars.push(("classpath_separator".into(), if cfg!(windows) { ";".into() } else { ":".into() }));
    version_vars.push(("library_directory".into(), libraries_dir().to_string_lossy().replace('\\', "/")));

    let push_arg_value = |v: &serde_json::Value, out: &mut Vec<String>| {
        if let Some(s) = v.as_str() {
            out.push(subst_vars(s, &version_vars));
        } else if let Some(arr) = v.as_array() {
            for x in arr {
                if let Some(s) = x.as_str() {
                    out.push(subst_vars(s, &version_vars));
                }
            }
        }
    };

    if let Some(args) = vj["arguments"]["jvm"].as_array() {
        for a in args {
            if let Some(s) = a.as_str() {
                out.push(subst_vars(s, &version_vars));
            } else {
                let empty = Vec::new();
                let rules = a["rules"].as_array().unwrap_or(&empty);
                if rules_allow(rules) {
                    push_arg_value(&a["value"], &mut out);
                }
            }
        }
    } else if let Some(ma) = vj["minecraftArguments"].as_str() {
        // eski format: -Djava.library.path + cp + args
        out.push(format!("-Djava.library.path={}", natives_str));
        out.push("-cp".into());
        out.push(classpath_str.to_string());
        out.push(ma.to_string());
    }
    out
}

/// Forge/NeoForge (BootstrapLauncher) FML, classpath'e konan HAM vanilla jar'ı da
/// mod gibi yüklemeye kalkıyor ve şu hatayla çöküyor:
/// `ResolutionException: Modules minecraft and _1._21._1 export package
/// net.minecraft.obfuscate to module borderlesswindow`.
/// Profil JSON'undaki `${version_name}` bizim sürüm kimliğimize
/// ("neoforge-21.1.229") çözüldüğü için gerçek jar adını (`1.21.1.jar`) tutmuyor.
/// Bu yüzden ignoreList'i classpath'e eklediğimiz vanilla jar'ın DOSYA ADIYLA
/// birlikte yeniden yazıyoruz (NeoForge PR #1718'in yaptığı iş).
/// Yalnızca profil gerçekten bir ignoreList tanımlıyorsa dokunur (Forge eski
/// sürümleri / vanilla / Fabric etkilenmez).
fn ignore_list_duzelt(jvm_args: &mut Vec<String>, client_jar_adi: &str, kok_id: &str) {
    // Ham MC jar'ı olmayan bir dosya (ör. birleşik profil jar'ı) classpath'teyse
    // onu yok saymak Forge'un kendi sınıflarını gizler — dokunma.
    if client_jar_adi.is_empty() || client_jar_adi != format!("{kok_id}.jar") {
        return;
    }
    let mut liste: Vec<String> = Vec::new();
    let mut tanimli = false;
    for a in jvm_args.iter() {
        if let Some(v) = a.strip_prefix("-DignoreList=") {
            tanimli = true;
            for p in v.split(',') {
                let p = p.trim();
                if !p.is_empty() && !liste.iter().any(|x| x == p) {
                    liste.push(p.to_string());
                }
            }
        }
    }
    if !tanimli {
        return;
    }
    if !liste.iter().any(|x| x == client_jar_adi) {
        liste.push(client_jar_adi.to_string());
    }
    let yeni = format!("-DignoreList={}", liste.join(","));
    jvm_args.retain(|a| !a.starts_with("-DignoreList="));
    // JVM'de aynı -D iki kez geçerse SONUNCUSU geçerli; yine de tek bırakıyoruz.
    jvm_args.push(yeni);
}

/// Forge/NeoForge kurulumunda YIKIM modu (Fabric) ASLA yüklenmemeli.
/// jar `fabric.mod.json` taşır; FML onu mod saymaz ama yüklemeye çalışıp
/// uyarı/çökme üretebiliyor. Paket içe aktarılırken kurulum HENÜZ DİSKE
/// YAZILMAMIŞKEN sıcak kanal eski "fabric" varsayımıyla jar'ı kopyalayabiliyordu
/// (v0.9.11 ve öncesi) — her başlatmada temizle, kurulum kendini onarsın.
fn fabric_olmayan_temizle(inst: &crate::instances::Instance) {
    // Yalnızca FML yükleyicileri: Quilt Fabric modlarını yükleyebildiği için
    // oraya (ve vanilla'ya) dokunmuyoruz — hata NeoForge/Forge'da çıkıyor.
    if inst.mod_loader != "forge" && inst.mod_loader != "neoforge" {
        return;
    }
    let mods = inst.mods_dir();
    let Ok(rd) = std::fs::read_dir(&mods) else {
        return;
    };
    for e in rd.flatten() {
        let ad = e.file_name().to_string_lossy().to_string();
        let kucuk = ad.to_lowercase();
        if kucuk.starts_with("yikimlient-") && kucuk.ends_with(".jar") && std::fs::remove_file(e.path()).is_ok() {
            yikim_log(format!(
                "YIKIM modu (Fabric) kaldırıldı: {ad} — {} kurulumu",
                inst.mod_loader
            ));
        }
    }
}

/// Client jar konum adayları: (1) inheritsFrom kökü — vanilla sürümün jar'ı,
/// (2) profil klasörü — paketle gelen jar'lar burada olabilir.
fn client_jar_adaylari(kok_id: &str, profil_id: &str) -> Vec<PathBuf> {
    vec![
        versions_dir().join(kok_id).join(format!("{kok_id}.jar")),
        versions_dir().join(profil_id).join(format!("{profil_id}.jar")),
    ]
}

/// Oyunu başlat; stdout/stderr'i canlı loga aktar, çıkışta istatistik kaydet.
/// İstatistik tamamen event-driven: oyun içinde sıfır dosya I/O.
pub async fn launch_game(
    handle: tauri::AppHandle,
    inst: crate::instances::Instance,
    version_id: &str,
    account: crate::auth::Account,
    java_dir: &Path,
    session: std::sync::Arc<crate::stats::LiveSession>,
    quick_play_server: Option<String>,
) -> Result<u32, String> {
    // Forge/NeoForge: Fabric modu (YIKIM) mods/ içinde kalırsa oyun/loader hata
    // verebilir — başlatmadan önce temizle (eski sürümlerin açtığı yarayı kapatır).
    fabric_olmayan_temizle(&inst);
    let vj = load_version_json_merged(version_id).await?;
    let main_class = vj["mainClass"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    if main_class.is_empty() {
        return Err("mainClass yok".into());
    }

    // natives çıkar
    let natives_dir = versions_dir().join(version_id).join("natives");
    extract_natives(&vj, &natives_dir)?;

    // classpath
    let mut classpath: Vec<PathBuf> = Vec::new();
    if let Some(libs) = vj["libraries"].as_array() {
        for lib in libs {
            let empty = Vec::new();
            let rules = lib["rules"].as_array().unwrap_or(&empty);
            if !rules_allow(rules) {
                continue;
            }
            if let Some((url, path, sha)) = lib_main_artifact(lib) {
                let p = libraries_dir().join(&path);
                if p.exists() {
                    classpath.push(p);
                } else {
                    // launch sırasında eksik lib: anında indir (yoksa java CNFE ile -1 çöker)
                    yikim_log(format!("eksik kütüphane launch'ta indiriliyor: {path}"));
                    let locked = std::sync::Arc::new(tokio::sync::Mutex::new(()));
                    let _guard = locked.lock().await;
                    let res = crate::util::download_many(
                        vec![(
                            url,
                            libraries_dir().join(&path),
                            sha,
                        )],
                        crate::util::DlOpts { concurrency: 2, retries: 3 },
                        |_| {},
                    )
                    .await;
                    if let Err(e) = res {
                        return Err(format!("kütüphane indirilemedi ({path}): {e}"));
                    }
                    if libraries_dir().join(&path).exists() {
                        classpath.push(libraries_dir().join(path));
                    }
                }
            }
        }
    }
    // Client jar: adı profil kimliğinden türetmek yanlış yola çıkarıyordu.
    // "1.21.1-forge-52.0.24" → son parça "52.0.24" aranıyor, jar aslında
    // dururken "client jar eksik" hatası veriliyordu. Birleşik JSON'un kendi
    // `id`'si inheritsFrom zincirinin kökü (vanilla) olduğu için jar oradadır.
    let kok_id = vj["id"].as_str().unwrap_or(version_id).to_string();
    let client_jar = client_jar_adaylari(&kok_id, version_id)
        .into_iter()
        .find(|p| p.exists())
        .unwrap_or_else(|| versions_dir().join(&kok_id).join(format!("{kok_id}.jar")));
    // Hiçbiri yoksa JSON'daki adresten indir — eksik jar yüzünden oyun düşmesin.
    if !client_jar.exists() {
        let url = vj["downloads"]["client"]["url"].as_str().unwrap_or("");
        let sha = vj["downloads"]["client"]["sha1"].as_str().unwrap_or("");
        if !url.is_empty() {
            yikim_log(format!("client jar launch'ta indiriliyor: {}", client_jar.display()));
            if let Some(p) = client_jar.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            crate::util::download_many(
                vec![(
                    url.to_string(),
                    client_jar.clone(),
                    if sha.is_empty() { None } else { Some(sha.to_string()) },
                )],
                crate::util::DlOpts { concurrency: 1, retries: 3 },
                |_| {},
            )
            .await
            .map_err(|e| format!("client jar indirilemedi ({url}): {e}"))?;
        }
    }
    if !client_jar.exists() {
        return Err(format!(
            "client jar eksik: {} (JSON'da client indirme adresi yok)",
            client_jar.display()
        ));
    }
    let vanilla_jar_adi = client_jar
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    classpath.push(client_jar);
    // güvenlik ağı: aynı jar iki kez classpath'e girerse NeoForge/Forge'un
    // BootstrapLauncher'ı "Duplicate key" ile çöküyor — tekrarları at.
    let mut gorulen: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    classpath.retain(|p| gorulen.insert(p.clone()));
    // Windows'ta JDK classpath ayırıcı `;` — MAIN_SEPARATOR (`\`) ilgisiz, her zaman `:` üretiyordu.
    let cp_sep = if cfg!(windows) { ";" } else { ":" };
    let classpath_str = classpath
        .iter()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .collect::<Vec<_>>()
        .join(cp_sep);

    // değişkenler
    let asset_id = vj["assetIndex"]["id"].as_str().unwrap_or("legacy").to_string();
    let game_dir = inst.dir();
    let vars: Vec<(String, String)> = vec![
        ("auth_player_name".into(), account.name.clone()),
        ("version_name".into(), version_id.to_string()),
        ("game_directory".into(), game_dir.to_string_lossy().replace('\\', "/")),
        ("assets_root".into(), assets_dir().to_string_lossy().replace('\\', "/")),
        ("game_assets".into(), assets_dir().join("virtual").join(&asset_id).to_string_lossy().replace('\\', "/")),
        ("assets_index_name".into(), asset_id.clone()),
        ("auth_uuid".into(), account.uuid.clone()),
        ("auth_access_token".into(), account.access_token.clone()),
        ("auth_xuid".into(), String::new()),
        ("clientid".into(), "yikimlient".into()),
        ("auth_session".into(), String::new()),
        ("user_type".into(), "msa".into()),
        ("version_type".into(), vj["type"].as_str().unwrap_or("release").into()),
        ("user_properties".into(), "{}".into()),
        ("resolution_width".into(), String::new()),
        ("resolution_height".into(), String::new()),
        ("quickPlayPath".into(), String::new()),
        ("quickPlaySingleplayer".into(), String::new()),
        // Hızlı giriş (v1.38.0): mod'un yazdığı son sunucu adresi. Boşsa
        // placeholder'lar atlanır, oyun normal ana menüde açılır.
        ("quickPlayMultiplayer".into(), quick_play_server.unwrap_or_default()),
        ("quickPlayRealms".into(), String::new()),
    ];

    // game args
    let mut game_args: Vec<String> = Vec::new();
    if let Some(args) = vj["arguments"]["game"].as_array() {
        for a in args {
            if let Some(s) = a.as_str() {
                let s = subst_vars(s, &vars);
                // tamamen boşalan placeholder'ları atla
                if s.trim().is_empty() && s != *a {
                    continue;
                }
                if !s.trim().is_empty() {
                    game_args.push(s);
                }
            } else {
                let empty = Vec::new();
                let rules = a["rules"].as_array().unwrap_or(&empty);
                if rules_allow(rules) {
                    if let Some(v) = a["value"].as_str() {
                        let s = subst_vars(v, &vars);
                        if !s.trim().is_empty() {
                            game_args.push(s);
                        }
                    } else if let Some(vals) = a["value"].as_array() {
                        for v in vals {
                            if let Some(s) = v.as_str() {
                                let s = subst_vars(s, &vars);
                                if !s.trim().is_empty() {
                                    game_args.push(s);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // ---- 26.2+: Vulkan'ı doğrudan seç -------------------------------------
    // Resmî başlatma argümanı (`--graphicsBackend <default|opengl|vulkan>`).
    // Oyun bu argümanı, options.txt'deki "tercih edilen grafik API'si"
    // ayarından ÖNCE okur ve ayarı yok sayar; Vulkan başlatılamazsa kendisi
    // OpenGL'e düşer (yani "seç" deriz, kullanıcı asla siyah ekranda kalmaz).
    // 26.1 ve öncesi bu seçeneği TANIMAZ (bilinmeyen seçenek → oyun açılmaz),
    // bu yüzden sürüm kapısı zorunlu.
    if let Some((mj, mn, _)) = crate::yikim_mod::parse_version(&inst.mc_version) {
        if mj > 26 || (mj == 26 && mn >= 2) {
            game_args.push("--graphicsBackend".into());
            game_args.push("vulkan".into());
        }
    }

    let mut jvm_args = build_jvm_args(&vj, &inst, &natives_dir, &classpath_str, &vars);
    // NeoForge/Forge: ham vanilla jar'ı ignoreList'e ekle (bkz. fonksiyon notu).
    ignore_list_duzelt(&mut jvm_args, &vanilla_jar_adi, &kok_id);

    let _ = std::fs::create_dir_all(&game_dir);
    let java_path = java_exe(java_dir);
    if !java_path.exists() {
        return Err(format!("java bulunamadı: {}", java_path.display()));
    }

    yikim_log(format!("oyun başlatılıyor: {version_id} — pid bekleniyor"));
    // Teşhis: java'ya verilen TÜM komut satırını diske dök (crash analizi)
    {
        let dir = crate::core::app_dir().join("logs");
        let _ = std::fs::create_dir_all(&dir);
        let mut dump = String::new();
        dump.push_str(&java_path.to_string_lossy());
        dump.push('\n');
        for a in &jvm_args {
            dump.push_str(a);
            dump.push('\n');
        }
        dump.push_str(&main_class);
        dump.push('\n');
        for a in &game_args {
            dump.push_str(a);
            dump.push('\n');
        }
        dump.push_str(&format!("--- classpath değil, arg listesi sonu. game_dir: {}\n", game_dir.display()));
        let _ = std::fs::write(dir.join("launch-cmd.txt"), &dump);
    }
    let mut cmd = std::process::Command::new(&java_path);
    cmd.current_dir(&game_dir);
    for a in &jvm_args {
        cmd.arg(a);
    }
    cmd.arg(&main_class);
    for a in &game_args {
        cmd.arg(a);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let mut child = cmd
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("oyun başlatılamadı: {e}"))?;
    let pid = child.id();
    yikim_log(format!("oyun PID: {pid}"));

    // Discord presence (oyun): asil gosterimi oyun icindeki mod (YikimDiscord)
    // gonderir; mod olmayan kurulumlar icin yedek olarak oyun PID'i ile gonder.
    crate::discord_rpc::game_presence(&inst.name, &inst.mc_version, "", pid);


    // canlı log: stdout + stderr → log dosyası + event; sunucu tespiti
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let log_path = game_dir.join("yikimlient-latest.log");
    let h2 = handle.clone();
    let log_instance = inst.id.clone();
    std::thread::spawn(move || {
        use std::io::{BufRead, BufReader, Write};
        let log = std::sync::Arc::new(std::sync::Mutex::new(
            std::fs::File::create(&log_path).ok(),
        ));
        let server_host = session.server.clone();
        let mut readers: Vec<Box<dyn BufRead + Send>> = Vec::new();
        if let Some(s) = stdout {
            readers.push(Box::new(BufReader::new(s)));
        }
        if let Some(s) = stderr {
            readers.push(Box::new(BufReader::new(s)));
        }
        for r in readers {
            let sh = server_host.clone();
            let lg = log.clone();
            let eh = h2.clone();
            let ih = log_instance.clone();
            std::thread::spawn(move || {
                let lines = r.lines();
                for line in lines.map_while(Result::ok) {
                    // canlı log: her satırı frontend'e aktar (Log sekmesi + başlatma modalı).
                    // Hangi kurulumun oyunu olduğu da gider: 26.3 Log sekmesi 1.21.11
                    // logunu göstermesin diye arayüz instance_id ile süzer.
                    let _ = eh.emit(
                        "game-log",
                        serde_json::json!({ "instance_id": ih, "line": line }),
                    );
                    // sunucu bağlantısı tespiti: "Connecting to host:port"
                    if let Some(idx) = line.find("Connecting to ") {
                        let host = line[idx + 14..]
                            .split(|c: char| c.is_whitespace() || c == ',')
                            .next()
                            .unwrap_or("")
                            .to_string();
                        if !host.is_empty() {
                            *sh.lock().unwrap() = host;
                        }
                    }
                    if let Some(f) = lg.lock().unwrap().as_mut() {
                        let _ = f.write_all(format!("{line}\n").as_bytes());
                    }
                }
            });
        }
        // çıkışı bekle → oturumu kaydet (event-driven istatistik)
        let code = child
            .wait()
            .ok()
            .and_then(|s| s.code())
            .unwrap_or(-1);
        let rec = session.finish(code);
        if let Err(e) = crate::stats::record_session(&rec) {
            yikim_log(format!("istatistik kaydedilemedi: {e}"));
        }
        // instance'ın toplam oynanış süresini ve son oynanışını güncelle
        let _ = crate::instances::update(&rec.instance_id, |i| {
            i.playtime_ms += rec.duration_ms;
            i.last_played = rec.started_at + rec.duration_ms;
        });
        let _ = h2.emit("game-exit", &rec);
        // Restart/perde akışı TAMAMEN Rust çekirdeğinde yürür (curtain::handle_game_exit):
        // perde açılır → değişiklikler uygulanır → oyun sessizce geri açılır.
        // Ana pencere gizli/küçültülmüş olsa bile zincir kesintisiz sürer.
        // Not: launch_game future'u Send olmadığından akış, kendi tek-iş-parçacıklı
        // runtime'ında çalışan bağımsız bir thread'de yürür (komut satırı kapatılmış olsa bile).
        {
            let h3 = h2.clone();
            let exited_id = rec.instance_id.clone();
            let exited_pid = pid;
            std::thread::spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                    Ok(rt) => rt,
                    Err(e) => {
                        yikim_log(format!("restart runtime kurulamadı: {e}"));
                        return;
                    }
                };
                rt.block_on(async move {
                    // pid: çok oyunlu kapta bu süreci açık kümeden çıkarmak için
                    crate::curtain::handle_game_exit(&h3, &exited_id, exited_pid).await;
                });
            });
        }
    });

    // (Discord RPC KALDIRILDI — internet bağlantısını etkileyebiliyordu)

    Ok(pid)
}

#[cfg(test)]
mod forge_testler {
    use super::*;

    #[test]
    fn forge_surum_bicimleri_tek_bicime_iner() {
        assert_eq!(forge_surum_ayikla("1.21.1", "52.0.24"), "52.0.24");
        assert_eq!(forge_surum_ayikla("1.21.1", "1.21.1-52.0.24"), "52.0.24");
        assert_eq!(forge_surum_ayikla("1.21.1", "1.21.1-forge-52.0.24"), "52.0.24");
        assert_eq!(forge_surum_ayikla("1.21.1", "forge-52.0.24"), "52.0.24");
        assert_eq!(forge_koordinat("1.21.1", "52.0.24"), "1.21.1-52.0.24");
        assert_eq!(forge_koordinat("1.20.1", "47.2.0"), "1.20.1-47.2.0");
    }

    /// Forge/NeoForge profilinde client jar vanilla kök klasöründedir; ad
    /// profilden türetilince "52.0.24" gibi olmayan bir yol aranıyordu.
    #[test]
    fn client_jar_vanilla_kokunde_aranir() {
        for (kok, profil) in [
            ("1.21.1", "1.21.1-forge-52.0.24"),
            ("1.21.1", "neoforge-21.1.266"),
            ("1.21.11", "fabric-loader-0.17.2-1.21.11"),
        ] {
            let adaylar = client_jar_adaylari(kok, profil);
            let ilk = adaylar[0].to_string_lossy().replace('\\', "/");
            assert!(
                ilk.ends_with(&format!("/{kok}/{kok}.jar")),
                "{profil} → beklenmeyen yol: {ilk}"
            );
            assert!(adaylar[1]
                .to_string_lossy()
                .replace('\\', "/")
                .ends_with(&format!("/{profil}/{profil}.jar")));
        }
    }

    /// NeoForge canlı çökme senaryosu: profil JSON'u `${version_name}` yerine
    /// profil kimliğini yazdığı için ignoreList ham MC jar'ını tutmuyordu →
    /// ResolutionException. Düzeltme jar adını listeye eklemeli.
    #[test]
    fn ignore_list_ham_mc_jarini_kapsar() {
        let mut args = vec![
            "-Xmx2G".to_string(),
            "-DignoreList=client-extra,neoforge-21.1.229.jar".to_string(),
            "-cp".to_string(),
            "a;b".to_string(),
        ];
        ignore_list_duzelt(&mut args, "1.21.1.jar", "1.21.1");
        let il = args
            .iter()
            .filter(|a| a.starts_with("-DignoreList="))
            .collect::<Vec<_>>();
        assert_eq!(il.len(), 1, "tek ignoreList kalmalı");
        assert_eq!(il[0], "-DignoreList=client-extra,neoforge-21.1.229.jar,1.21.1.jar");
        // diğer argümanlar korunur
        assert!(args.contains(&"-Xmx2G".to_string()));
        assert!(args.contains(&"-cp".to_string()));
    }

    /// Birleşik profil jar'ı classpath'teyse (ham MC jar'ı yoksa) ignoreList'e
    /// EKLENMEMELİ — yoksa Forge'un kendi sınıfları yok sayılır.
    #[test]
    fn ignore_list_profil_jarini_yok_saymaz() {
        let mut args = vec!["-DignoreList=client-extra".to_string()];
        ignore_list_duzelt(&mut args, "neoforge-21.1.229.jar", "1.21.1");
        assert_eq!(args, vec!["-DignoreList=client-extra".to_string()]);
    }

    /// ignoreList tanımlamayan sürümler (vanilla/Fabric/eski Forge) değişmez.
    #[test]
    fn ignore_list_yoksa_eklenmez() {
        let mut args = vec!["-Xmx2G".to_string(), "-Dfoo=bar".to_string()];
        ignore_list_duzelt(&mut args, "1.21.1.jar", "1.21.1");
        assert_eq!(args, vec!["-Xmx2G".to_string(), "-Dfoo=bar".to_string()]);
    }

    /// Vanilla 1.21.1 ile NeoForge profilinde 11 kütüphane aynı (gson dahil).
    /// Ham birleştirme aynı jar'ı classpath'e iki kez koyup
    /// "Duplicate key ... gson-2.10.1.jar" hatası veriyordu.
    #[test]
    fn lib_birlestirmede_ayni_jar_tek_kez_ve_cocuk_kazanir() {
        let van = serde_json::json!({
            "id": "1.21.1",
            "libraries": [
                {"name": "com.google.code.gson:gson:2.10.1",
                 "downloads": {"artifact": {"path": "gson-vanilla.jar"}}},
                {"name": "org.ow2.asm:asm:9.7"}
            ]
        });
        let nf = serde_json::json!({
            "id": "neoforge-21.1.266",
            "inheritsFrom": "1.21.1",
            "libraries": [
                {"name": "com.google.code.gson:gson:2.10.1",
                 "downloads": {"artifact": {"path": "gson-profil.jar"}}},
                {"name": "net.neoforged:neoforge:21.1.266:client"}
            ]
        });
        let m = merge_version(van, nf);
        assert_eq!(m["id"], "1.21.1");
        let libs = m["libraries"].as_array().unwrap();
        assert_eq!(libs.len(), 3, "tekrar eden gson tek kayda inmeli");
        let gson: Vec<_> = libs
            .iter()
            .filter(|l| l["name"] == "com.google.code.gson:gson:2.10.1")
            .collect();
        assert_eq!(gson.len(), 1);
        assert_eq!(gson[0]["downloads"]["artifact"]["path"], "gson-profil.jar");
    }
}

#[cfg(test)]
mod surum_listesi_testleri {
    use super::*;

    fn girdi(id: &str, kind: &str) -> ManifestEntry {
        ManifestEntry {
            id: id.into(),
            kind: kind.into(),
            url: String::new(),
        }
    }

    /// Keşfet sürüm süzgecinin kök nedeni: stabil sürümler snapshot'lardan
    /// ayrılmalı ve yeni sürümler (26.x) en üstte olmalı.
    #[test]
    fn release_ve_snapshot_ayrilir_yeni_once() {
        // Manifest sırası = kronolojik (yeni → eski), release/snapshot karışık.
        let manifest = vec![
            girdi("26.4-snapshot-2", "snapshot"),
            girdi("26.4", "release"),
            girdi("26.3-snapshot-1", "snapshot"),
            girdi("26.3", "release"),
            girdi("26.2", "release"),
            girdi("26.1.2", "release"),
            girdi("26.1", "release"),
            girdi("1.21.11", "release"),
            girdi("25w45a", "snapshot"),
            girdi("1.21.9", "release"),
            girdi("b1.7.3", "old_beta"),
            girdi("rd-132211", "old_alpha"),
        ];
        let l = surum_listeleri(&manifest);
        assert_eq!(
            l.release,
            vec![
                "26.4", "26.3", "26.2", "26.1.2", "26.1", "1.21.11", "1.21.9"
            ]
        );
        // Snapshot/eski sürümler manifest sırasını korur.
        assert_eq!(
            l.snapshot,
            vec![
                "26.4-snapshot-2",
                "26.3-snapshot-1",
                "25w45a",
                "b1.7.3",
                "rd-132211"
            ]
        );
        // all: önce release'ler, sonra diğerleri (eski davranış korunur).
        assert_eq!(l.all.len(), 12);
        assert_eq!(l.all[0], "26.4");
        assert_eq!(l.all[7], "26.4-snapshot-2");
        // Hiçbir sürüm iki listede birden olmamalı.
        for s in &l.snapshot {
            assert!(!l.release.contains(s), "{s} iki listede");
        }
    }

    /// Manifest'te aynı kimlik iki kez geçerse liste tekilleşmeli.
    #[test]
    fn tekrarlanan_surum_tek_kez() {
        let manifest = vec![
            girdi("26.4", "release"),
            girdi("26.4", "release"),
            girdi("25w45a", "snapshot"),
            girdi("25w45a", "snapshot"),
        ];
        let l = surum_listeleri(&manifest);
        assert_eq!(l.release, vec!["26.4"]);
        assert_eq!(l.snapshot, vec!["25w45a"]);
        assert_eq!(l.all, vec!["26.4", "25w45a"]);
    }

    /// Sayısal sıralama: 26.x, 1.21.x'in önünde; 1.21.11 > 1.21.9.
    #[test]
    fn surum_karsilastirma_sayisal() {
        assert!(surum_karsilastir("26.4", "1.21.11") == std::cmp::Ordering::Greater);
        assert!(surum_karsilastir("1.21.11", "1.21.9") == std::cmp::Ordering::Greater);
        assert!(surum_karsilastir("1.21.2", "1.21.1") == std::cmp::Ordering::Greater);
        assert!(surum_karsilastir("26.1", "26.1.2") == std::cmp::Ordering::Less);
    }

    #[test]
    fn mc_java_major_eski_surumler() {
        assert_eq!(mc_java_major("1.12.2"), 8);
        assert_eq!(mc_java_major("1.16.5"), 8);
        assert_eq!(mc_java_major("1.17"), 16);
        assert_eq!(mc_java_major("1.18.2"), 17);
        assert_eq!(mc_java_major("1.20.1"), 17);
        assert_eq!(mc_java_major("1.20.4"), 17);
        assert_eq!(mc_java_major("1.20.5"), 21);
        assert_eq!(mc_java_major("1.21.11"), 21);
        assert_eq!(mc_java_major("26.3"), 21);
    }

    #[test]
    fn java_gereksinimi_eski_json_turetir() {
        // 1.12.2 vanilla json'unda javaVersion alanı yoktur
        let vj = serde_json::json!({ "id": "1.12.2" });
        let (comp, major) = java_gereksinimi(&vj, "1.12.2");
        assert_eq!(major, 8);
        assert_eq!(comp, "jre-legacy");
        // Modern json'da kendi değerleri korunur
        let vj2 = serde_json::json!({
            "id": "1.21.11",
            "javaVersion": { "component": "java-runtime-delta", "majorVersion": 21 }
        });
        let (comp2, major2) = java_gereksinimi(&vj2, "1.21.11");
        assert_eq!(major2, 21);
        assert_eq!(comp2, "java-runtime-delta");
    }

    #[test]
    fn loader_surum_uyumu() {
        assert!(!fabric_destekli_mi("1.12.2"));
        assert!(!fabric_destekli_mi("1.13.2"));
        assert!(fabric_destekli_mi("1.14"));
        assert!(fabric_destekli_mi("1.14.4"));
        assert!(fabric_destekli_mi("1.21.11"));
        assert!(fabric_destekli_mi("26.3"));
        assert!(fabric_destekli_mi("25w45a"));

        assert!(!neoforge_destekli_mi("1.12.2"));
        assert!(!neoforge_destekli_mi("1.19.2"));
        assert!(!neoforge_destekli_mi("1.20"));
        assert!(neoforge_destekli_mi("1.20.1"));
        assert!(neoforge_destekli_mi("1.21.1"));
        assert!(neoforge_destekli_mi("26.3"));
    }
}
