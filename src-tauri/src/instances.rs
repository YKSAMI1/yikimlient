pub use crate::core::{instances_dir, yikim_log};
use crate::util::{read_json, write_json};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Bir oyun kurulumu (instance) = bağımsız bir "profil".
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub icon: String,           // emoji veya kısa kod
    pub mc_version: String,     // "1.21.1" vs
    pub mod_loader: String,     // "vanilla" | "fabric" | "forge"
    pub loader_version: String, // fabric sürümü; forge şimdilik vanilla-fabric odak
    pub ram_mb: u32,
    pub java_preset_id: String, // hangi java arg preset'i
    pub standard_mods: bool,    // performans/pvp/görünüm otomatik modlar
    pub java_args_extra: Vec<String>,
    pub created_at: i64,
    pub last_played: i64,
    pub playtime_ms: i64,
    pub source_pack: Option<String>, // modrinth/curseforge pack'ten geldiyse
    /// Kurulu mod paketinin sürüm kimliği. Explore sayfası "en son sürüm mü?"
    /// kararını bununla verir: eşitse indirmeden doğrudan aç, farklıysa güncelle.
    pub source_version_id: Option<String>,
    pub cover: Option<String>,       // kurulum kapak fotoğrafı (dosya yolu, opsiyonel)
    // "Özel" preset (v0.3.15): her şeyi oyuncu ayarlar, launcher değerlere karışmaz.
    pub view_distance: Option<u32>,     // doğrudan options.txt renderDistance (None = dokunma)
    pub custom_vm_args: Option<String>, // boşluk/satır ile ayrılmış JVM argümanları (None = yok)
    /// Son girilen sunucu adresi (mod yazar) — hızlı giriş için. Kalıcı DEĞİL:
    /// her okumada `.yikim/son-sunucu.txt` dosyasından tazelenir.
    pub last_server: Option<String>,
}

impl Default for Instance {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "Yeni Kurulum".into(),
            icon: "\u{1f525}".into(),
            mc_version: "1.21.1".into(),
            mod_loader: "fabric".into(),
            loader_version: String::new(), // latest alınır
            ram_mb: 4096,
            java_preset_id: "balanced".into(),
            standard_mods: true,
            java_args_extra: vec![],
            created_at: 0,
            last_played: 0,
            playtime_ms: 0,
            source_pack: None,
            source_version_id: None,
            cover: None,
            view_distance: None,
            custom_vm_args: None,
            last_server: None,
        }
    }
}

impl Instance {
    /// Hızlı giriş: mod'un yazdığı son sunucu adresini oku (yoksa None).
    pub fn son_sunucu_oku(&mut self) {
        let dosya = self.dir().join(".yikim").join("son-sunucu.txt");
        self.last_server = std::fs::read_to_string(&dosya)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
    }

    pub fn dir(&self) -> PathBuf {
        instances_dir().join(&self.id)
    }
    pub fn mods_dir(&self) -> PathBuf {
        crate::core::ensure_subdir(&self.dir(), "mods")
    }
    pub fn meta_path(&self) -> PathBuf {
        self.dir().join("yikimlient.json")
    }
    pub fn save(&self) -> Result<(), String> {
        write_json(&self.meta_path(), self)
    }
    pub fn load(id: &str) -> Option<Instance> {
        kimlik_dogrula(id).ok()?;
        read_json(&instances_dir().join(id).join("yikimlient.json"))
            .map(|mut i: Instance| {
                i.son_sunucu_oku();
                i
            })
    }
}

/// Kurulum kimliği doğrulaması: tek klasör adı olmalı; `.`, `..`, ayırıcı,
/// sürücü ve kaçış denemeleri reddedilir. Kimlik aynı zamanda klasör adıdır.
pub fn kimlik_dogrula(id: &str) -> Result<(), String> {
    if id == "." || id == ".." || crate::core::guvenli_dosya_adi(id).is_none() {
        return Err("geçersiz kurulum kimliği".into());
    }
    Ok(())
}

/// Kurulum kimliği (id) ve klasör adı için güvenli metin.
///
/// Türkçe harfler ASCII karşılığına indirilir (ı→i, İ→i, ş→s, ğ→g, ü→u, ö→o,
/// ç→c), boşluk ve geçersiz karakterler `-` yapılır, çoklu `-` tek `-`e iner,
/// en fazla 64 karaktere kırpılır. Sonuç boş/bozuksa `mod-paketi` döner.
///
/// Neden gerekli: eski kimlikler `inst-<epochms>` biçimindeydi; kullanıcı Paketler
/// sayfasında klasör adı yerine anlamsız bir zaman damgası görüyordu.
pub fn slug(ad: &str) -> String {
    let harf: fn(char) -> char = |c| match c {
        'ı' | 'İ' | 'I' | 'i' => 'i',
        'ş' | 'Ş' => 's',
        'ğ' | 'Ğ' => 'g',
        'ü' | 'Ü' => 'u',
        'ö' | 'Ö' => 'o',
        'ç' | 'Ç' => 'c',
        'â' | 'Â' => 'a',
        'î' | 'Î' => 'i',
        'û' | 'Û' => 'u',
        c => c,
    };
    let cevrilen: String = ad.chars().map(harf).collect();
    let temiz: String = cevrilen
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    // çoklu tire → tek tire, baştaki/sondaki tireleri at
    let mut sonuc: String = temiz.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    // uzunluk sınırı: kırpma tire ORTASINDA kalmasın
    if sonuc.len() > 64 {
        sonuc = sonuc.chars().take(64).collect();
        while sonuc.ends_with('-') {
            sonuc.pop();
        }
    }
    if sonuc.is_empty() {
        "mod-paketi".to_string()
    } else {
        sonuc
    }
}

/// `temel` zaten doluysa `-2`, `-3` … eki yerleştirerek boş bir kimlik bulur.
/// (Aynı adlı paket iki kez kurulabilsin diye.)
pub fn bos_kimlik(temel: &str) -> String {
    let mut ad = temel.to_string();
    let mut no = 2u32;
    while instances_dir().join(&ad).exists() {
        ad = format!("{temel}-{no}");
        no += 1;
    }
    ad
}

/// Paket manifest'inden gelen HAM yükleyici metnini kanonik kimliğe indirir:
/// "Fabric" / "FABRIC" / "fabric-loader" → "fabric", "Neo Forge" → "neoforge".
/// "vanilla", boş ya da bilinmeyen → "" (yükleyici süzgeci yok).
///
/// Neden gerekli: `.yikimpack` manifest'indeki yükleyici metni olduğu gibi
/// `mod_loader` alanına yazılıyordu. Ham metin Modrinth `categories:Fabric`
/// süzgecine ve CurseForge `modLoaderType` eşlemesine girince "mod ekle"
/// kataloğu BOŞ dönüyordu (kullanıcı "hiç mod yok" sanıyordu).
pub fn loader_normalize(ham: &str) -> String {
    let t: String = ham
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    if t.starts_with("neoforge") {
        return "neoforge".into();
    }
    if t.starts_with("fabric") {
        return "fabric".into();
    }
    if t.starts_with("quilt") {
        return "quilt".into();
    }
    if t.starts_with("forge") {
        return "forge".into();
    }
    String::new()
}

/// Tüm instance'ları listele.
pub fn list() -> Vec<Instance> {
    let dir = instances_dir();
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                if let Some(inst) = Instance::load(e.file_name().to_string_lossy().as_ref()) {
                    out.push(inst);
                }
            }
        }
    }
    out.sort_by(|a, b| b.last_played.cmp(&a.last_played).then(a.name.cmp(&b.name)));
    out
}

/// Yeni instance oluştur; id üret ve diske yaz.
///
/// Kimlik (id) aynı zamanda klasör adıdır: paket ADINDAN türetilen slug kullanılır
/// ("Kanatların Çağrısı" → `Kanatlarin-Cagrisi`). Eski `inst-<epochms>` zaman
/// damgası kimliği kullanıcıya anlamsız görünüyordu.
pub fn create(mut inst: Instance) -> Result<Instance, String> {
    if inst.id.is_empty() {
        inst.id = bos_kimlik(&slug(&inst.name));
    }
    kimlik_dogrula(&inst.id)?;
    if inst.created_at == 0 {
        inst.created_at = crate::core::now_millis();
    }
    std::fs::create_dir_all(inst.dir()).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(inst.mods_dir()).map_err(|e| e.to_string())?;
    inst.save()?;
    // Kurulum hazır ayarlı gelsin: dil/FPS/VSync/ölçek/erişilebilirlik profili
    crate::game_options::ensure_profile(&inst.dir());
    // Sunucu listesinde YIKIMDARA hazır dursun
    crate::server_list::ensure_default(&inst.dir());
    yikim_log(format!("instance oluşturuldu: {} ({})", inst.name, inst.id));
    Ok(inst)
}

pub fn delete(id: &str) -> Result<(), String> {
    kimlik_dogrula(id)?;
    let dir = instances_dir().join(id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Eski `inst-<epochms>` kimliklerini paket ADINDAN türetilen slug'a çevirir.
///
/// Bir kez çalışır (uygulama açılışında). İçindeki `yikimlient.json`'daki `id`
/// alanı da güncellenir ve klasör yeni adına taşınır — kullanıcının kayıtlı
/// dünyaları (saves/), modları (mods/), logları yerinde kalır.
///
/// Çakışma varsa (hedef ad zaten dolu) `-2`, `-3` … eki konur.
/// Dönüş: taşınan (eski → yeni) eşleşmeleri.
pub fn slug_migrate() -> Vec<String> {
    let dir = instances_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut rapor: Vec<String> = Vec::new();
    // Zaten kullanılmış adlar (çakışma denetimi için) — klasörleri bir kez topla.
    let kayitlar: Vec<_> = entries.flatten().collect();
    let mut kullanilan: Vec<String> = kayitlar
        .iter()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();

    for e in &kayitlar {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let eski_id = e.file_name().to_string_lossy().to_string();
        // Sadece ESKİ kimlik deseni taşınır: `inst-<sayı>` (kopyalar: `inst-<sayı>-2`).
        // Zaten slug'lanmış klasörler (ör. `kanatlarin-cagrisi`, `inst-test-zurna2`)
        // ELLEÇLENMEZ — kullanıcı/çakışma yönetimi adları bozmasın.
        if !eski_id.starts_with("inst-") {
            continue;
        }
        let kalan = eski_id.strip_prefix("inst-").unwrap_or_default();
        let ilk = kalan.split('-').next().unwrap_or("");
        if !(ilk.is_empty() || ilk.chars().all(|c| c.is_ascii_digit())) {
            continue;
        }
        let Some(mut inst) = Instance::load(&eski_id) else {
            continue;
        };
        // ad boş/bozuksa klasör adını kullan — kayıt yine de taşınsın
        if inst.name.trim().is_empty() {
            inst.name = eski_id.trim_start_matches("inst-").to_string();
        }
        let temel = slug(&inst.name);
        let mut yeni_id = temel.clone();
        let mut no = 2u32;
        while kullanilan.iter().any(|k| k == &yeni_id) {
            yeni_id = format!("{temel}-{no}");
            no += 1;
        }
        if yeni_id == eski_id {
            kullanilan.push(yeni_id);
            continue;
        }
        let hedef = instances_dir().join(&yeni_id);
        if let Err(e) = std::fs::rename(&p, &hedef) {
            yikim_log(format!(
                "kurulum kimliği taşınamadı ({eski_id} → {yeni_id}): {e}"
            ));
            continue;
        }
        inst.id = yeni_id.clone();
        if let Err(e) = inst.save() {
            yikim_log(format!("kurulum kaydı güncellenemedi ({yeni_id}): {e}"));
        }
        // Oturum kayıtları da yeni kimliğe bağlanır; yoksa "Bu Kurulumda"
        // süresi yalnız taşınmadan sonraki oyunları sayar (playtime_ms ile
        // uyuşmazlık).
        match crate::stats::reassign_instance_id(&eski_id, &yeni_id) {
            Ok(n) if n > 0 => yikim_log(format!(
                "oturum kayıtları yeni kimliğe bağlandı ({eski_id} → {yeni_id}): {n}"
            )),
            Ok(_) => {}
            Err(e) => yikim_log(format!(
                "oturum kayıtları taşınamadı ({eski_id} → {yeni_id}): {e}"
            )),
        }
        kullanilan.push(yeni_id.clone());
        rapor.push(format!("{eski_id} → {yeni_id}"));
        yikim_log(format!("kurulum kimliği taşındı: {eski_id} → {yeni_id}"));
    }
    rapor
}

pub fn duplicate(id: &str) -> Result<Instance, String> {
    let src = Instance::load(id).ok_or("kaynak bulunamadı")?;
    let mut copy = src.clone();
    copy.id = bos_kimlik(&slug(&copy.name));
    copy.name = format!("{} (kopya)", src.name);
    copy.last_played = 0;
    copy.playtime_ms = 0;
    copy.source_pack = None;
    // ÖNCE kopyala, SONRA kaydı yaz: özyineleme kopyalama kaynaktaki
    // `yikimlient.json`'u da getirir ve kaydı EZERSE kopya listede kaynak
    // adıyla çift görünür (kimlik/ad karmaşası). Sıra bu yüzden önemli.
    copy_dir_secerek(&src.dir(), &copy.dir(), KOPYA_ATLA)?;
    copy.save()?;
    // Kopya kendi oturumunu launcher'dan alacak: kaynaktan sızan oturum
    // jetonu silinmezse İKİ oyun aynı jetonla açılır ve hesaplar karışır.
    for rel in KOPYA_SIL {
        let _ = std::fs::remove_file(copy.dir().join(rel));
    }
    Ok(copy)
}

/// Aynı mod paketi aynı anda ikinci kez açılabilsin diye kurulumun kopyası.
/// (`duplicate` ile aynıdır; çağrı tarafında daha açık ad.)
/// Kopya oluşturma `kopya_olustur()` ile yapılır — ikisi de bu yardımcıyı
/// kullanır.
fn copy_dir_secerek(
    src: &std::path::Path,
    dst: &std::path::Path,
    verilecek: &[&str],
) -> Result<(), String> {
    std::fs::create_dir_all(dst)
        .map_err(|e| format!("kopya klasörü oluşturulamadı ({}): {e}", dst.display()))?;
    let entries = std::fs::read_dir(src)
        .map_err(|e| format!("kaynak klasör okunamadı ({}): {e}", src.display()))?;
    for e in entries.flatten() {
        let name = e.file_name();
        let ad = name.to_string_lossy().to_lowercase();
        if verilecek.iter().any(|v| ad == *v) {
            continue;
        }
        let from = e.path();
        let to = dst.join(&name);
        if from.is_dir() {
            copy_dir_secerek(&from, &to, verilecek)?;
        } else {
            // sessiz yutmak yok: büyük saves klasöründe izin/disk hatası
            // kopyanın EKSİK açılmasına yol açar — Türkçe mesajla duralım.
            std::fs::copy(&from, &to).map_err(|e| {
                format!(
                    "kopyalanamadı ({} → {}): {e} — izin/disk sorunu olabilir",
                    from.display(),
                    to.display()
                )
            })?;
        }
    }
    Ok(())
}

fn copy_mods(src: &std::path::Path, dst: &std::path::Path) -> Result<(), String> {
    let s = src.join("mods");
    let d = dst.join("mods");
    let _ = std::fs::create_dir_all(&d);
    if let Ok(entries) = std::fs::read_dir(&s) {
        for e in entries.flatten() {
            let from = e.path();
            if from.is_file() {
                let to = d.join(e.file_name());
                std::fs::copy(&from, &to).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

/// Kopya oluşturulurken ATLANAN gürültü: loglar, çökme raporları ve canlı
/// log dosyası kopyada işe yaramaz (kendi oturumu kendi dosyasına yazılır).
const KOPYA_ATLA: &[&str] = &["logs", "crash-reports", "yikimlient-latest.log"];

/// Kopya oluşturma sonrası silinen köprü dosyaları: kopya kendi oturum
/// jetonunu launcher'dan yeniden alır; kaynak kurulumun (başka hesap bile
/// olabilen) jetonu/isteği ve AÇIK OYUN künyesi kopyada ASLA görünmesin.
const KOPYA_SIL: &[&str] = &[
    ".yikim/oturum.json",
    ".yikim/hesap-oturum.json",
    ".yikim/hesap-istek.json",
    ".yikim/oyun.acik",
    // Kozmetik dosyalari da kopyalanmaz: kopya kurulum KENDI hesabinin
    // pelerin/elitrasini launcher'dan alir. Kopyalanirsa kaynak hesabin
    // kozmetigi (baska bir hesap bile olabilir) yeni oyunda gorunuyordu.
    ".yikim/pelerin.png",
    ".yikim/pelerin.kucuk.png",
    ".yikim/elytra.png",
    ".yikim/elytra.kucuk.png",
    // Katalog goruntuleri de kopyalanmasin: kaynak kurulumun SAHIP OLDUGU
    // hesabin pelerin/elitra kayitlari (.yikim/kozmetik/pelerin/*.png)
    // kopyada kendi katalogi gibi gorunuyordu (herkeste ayni kozmetik).
    ".yikim/kozmetik",
];

/// AYNI ANDA ikinci kopya: kurulumun dosyaları dahil tam kopyasını üretir.
///
/// * yeni kimlik: `<kaynak-id>-2`, doluysa `-3`, `-4` … (aynı paketten
///   üçüncü kopya da açılabilsin),
/// * büyük klasörler (`saves`, `resourcepacks`, `mods`, `config`) birebir
///   kopyalanır; `logs`/`crash-reports`/`yikimlient-latest.log` atlanır,
/// * kopyanın `.yikim/oturum.json`'u SİLİNİR (launcher yeniden yazar),
/// * kopya `list()` ile anında görünür.
/// İzin/disk hatasında ANLAŞILIR Türkçe mesaj döner.
pub fn kopya_olustur(id: &str) -> Result<Instance, String> {
    let src = Instance::load(id).ok_or_else(|| format!("kurulum bulunamadı: {id}"))?;
    let kaynak_dir = src.dir();
    if !kaynak_dir.is_dir() {
        return Err(format!(
            "kaynak kurulum dizini bulunamadı: {}",
            kaynak_dir.display()
        ));
    }

    // boş ilk kimliği bul
    let mut yeni_id = format!("{id}-2");
    let mut no = 2u32;
    while instances_dir().join(&yeni_id).exists() {
        no += 1;
        yeni_id = format!("{id}-{no}");
    }
    // aynı paketten kaçıncı kopya olduğumuzu ada yaz (kullanıcı ayırt etsin)
    let kopya_no = list()
        .iter()
        .filter(|i| i.id != id && i.id.starts_with(&format!("{id}-")))
        .count()
        + 1;

    let mut kopya = src.clone();
    kopya.id = yeni_id.clone();
    kopya.name = format!("{} ({}. kopya)", src.name.trim(), kopya_no);
    kopya.created_at = crate::core::now_millis();
    kopya.last_played = 0;
    kopya.playtime_ms = 0;
    // Kapak dosyası instance klasöründe (media/cover.*) olduğu için özyineleme
    // kopyalamayla birlikte gelir; referans korunur.

    let hedef_dir = kopya.dir();
    if let Err(e) = copy_dir_secerek(&kaynak_dir, &hedef_dir, KOPYA_ATLA) {
        // yarım kopya diske kirlilik yapmasın
        let _ = std::fs::remove_dir_all(&hedef_dir);
        return Err(e);
    }

    // kaydı kopyanın dizinine yaz (kayıt dosyası kopyalamayla da gelir ama
    // kimlik/ad güncellenmeli)
    kopya.save()?;
    // köprü dosyalarını temizle
    for rel in KOPYA_SIL {
        let _ = std::fs::remove_file(hedef_dir.join(rel));
    }
    // hazır ayarlar + sunucu listesi (kopyalamayla gelir; eksikse tamamla)
    crate::game_options::ensure_profile(&hedef_dir);
    crate::server_list::ensure_default(&hedef_dir);
    let _ = crate::core::ensure_subdir(&hedef_dir, "mods");

    yikim_log(format!(
        "kurulum kopyası oluşturuldu: {} → {}",
        src.name, kopya.id
    ));
    Ok(kopya)
}

pub fn update<F: FnOnce(&mut Instance)>(id: &str, f: F) -> Result<Instance, String> {
    let mut inst = Instance::load(id).ok_or("kurulum bulunamadı")?;
    f(&mut inst);
    inst.save()?;
    Ok(inst)
}

#[cfg(test)]
mod slug_testleri {
    use super::*;

    /// Türkçe harfler ASCII'ye iner, boşluk/özel karakterler tire yapılır.
    #[test]
    fn slug_turkce_ve_ozel_karakter() {
        assert_eq!(slug("Kanatların Çağrısı"), "kanatlarin-cagrisi");
        assert_eq!(slug("ŞİMŞEK GÜÇ & ÖLÜM"), "simsek-guc-olum");
        assert_eq!(slug("PvP/Paketi (2024)"), "pvp-paketi-2024");
    }

    /// Çoklu tire tek tireye iner, baş/son tireleri atılır.
    #[test]
    fn slug_tireler_birlesir() {
        assert_eq!(slug("A   ---   B"), "a-b");
        assert_eq!(slug("  ---başık  "), "basik");
        assert_eq!(slug("!!! ???"), "mod-paketi");
    }

    /// Boş ve tamamen özel karakterlik adlar yedeğe düşer.
    #[test]
    fn slug_bos_adsa_yedek() {
        assert_eq!(slug(""), "mod-paketi");
        assert_eq!(slug("   "), "mod-paketi");
        assert_eq!(slug("***"), "mod-paketi");
    }

    /// Uzun adlar 64 karaktere kırpılır (tire ortasında kalmaz).
    #[test]
    fn slug_uzunluk_siniri() {
        let uzun = "k".repeat(200);
        let s = slug(&uzun);
        assert_eq!(s.len(), 64);
        assert!(!s.ends_with('-'));
    }

    /// HAM yükleyici metni kanonik kimliğe iner ("Fabric" → "fabric").
    /// Kök neden: paket manifest'indeki metin olduğu gibi `mod_loader` alanına
    /// yazılıyordu; Modrinth/CurseForge süzgeci büyük harfli kimliği tanımaz.
    #[test]
    fn loader_normalize_kanonik_kimlik() {
        assert_eq!(loader_normalize("Fabric"), "fabric");
        assert_eq!(loader_normalize("FABRIC"), "fabric");
        assert_eq!(loader_normalize(" fabric "), "fabric");
        assert_eq!(loader_normalize("fabric-loader"), "fabric");
        assert_eq!(loader_normalize("Neo Forge"), "neoforge");
        assert_eq!(loader_normalize("neoforge"), "neoforge");
        assert_eq!(loader_normalize("Quilt"), "quilt");
        assert_eq!(loader_normalize("forge"), "forge");
    }

    /// "vanilla", boş ya da bilinmeyen değer süzgeçsüz kalır ("" döner).
    #[test]
    fn loader_normalize_vanilla_ve_bilinmeyen() {
        assert_eq!(loader_normalize("vanilla"), "");
        assert_eq!(loader_normalize(""), "");
        assert_eq!(loader_normalize("   "), "");
        assert_eq!(loader_normalize("liteloader"), "");
    }

    /// Klasör adı gerçekten oluşturuluyor: id = slug, duplicate → `-2`.
    #[test]
    fn slug_kimlik_klasoru_olusturur() {
        let _kilit = crate::test_kilit::kilitle();
        let d = std::env::temp_dir().join(format!("yikim-slug-{}", rand::random::<u64>()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("geçici dizin");
        std::env::set_var("YIKIM_APP_DIR", &d);

        let a = Instance {
            name: "Kanatların Çağrısı".into(),
            ..Default::default()
        };
        create(a).expect("kurulum oluşturulamadı");
        let a = list().into_iter().find(|i| i.name == "Kanatların Çağrısı").unwrap();
        assert_eq!(a.id, "kanatlarin-cagrisi");
        assert!(a.dir().is_dir(), "klasör slug adıyla açılmalı");
        assert!(a.dir().join("yikimlient.json").is_file());

        // AYNI adlı ikinci kurulum → -2 eki
        create(Instance {
            name: "Kanatların Çağrısı".into(),
            ..Default::default()
        })
        .expect("ikinci kurulum oluşturulamadı");
        let ids: Vec<String> = list().into_iter().map(|i| i.id).collect();
        assert!(ids.contains(&"kanatlarin-cagrisi".to_string()));
        assert!(ids.contains(&"kanatlarin-cagrisi-2".to_string()));

        // Migrasyon: eski zaman damgası kimliği taşınır, içerik korunur
        let eski_dir = instances_dir().join("inst-1700000000000");
        std::fs::create_dir_all(eski_dir.join("mods")).unwrap();
        std::fs::write(eski_dir.join("mods").join("a.jar"), b"x").unwrap();
        std::fs::create_dir_all(eski_dir.join("saves").join("Dunya")).unwrap();
        let eski = Instance {
            id: "inst-1700000000000".into(),
            name: "Eski Paket".into(),
            ..Default::default()
        };
        eski.save().unwrap();
        let rapor = slug_migrate();
        assert_eq!(rapor.len(), 1, "bir kurulum taşınmalı: {rapor:?}");
        assert!(rapor[0].contains("inst-1700000000000 → eski-paket"));
        // içerik (modlar + dünya) taşınmaya devam etti
        let yeni = instances_dir().join("eski-paket");
        assert!(yeni.join("mods").join("a.jar").is_file(), "modlar korunmalı");
        assert!(yeni.join("saves").join("Dunya").is_dir(), "dünyalar korunmalı");
        // kayıttaki id güncellendi
        let kayit = Instance::load("eski-paket").expect("taşınan kurulum okunmalı");
        assert_eq!(kayit.id, "eski-paket");
        // eski klasör kalmadı
        assert!(!eski_dir.exists());
        // ikinci çalışta bir şey yapmaz (bir kez migrasyon)
        assert!(slug_migrate().is_empty());

        std::env::remove_var("YIKIM_APP_DIR");
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod kopya_testleri {
    use super::*;

    /// Aynı mod paketinden AYNI ANDA ikinci kopya: kimlik, dosyalar ve
    /// `.yikim/oturum.json` silinmesi.
    #[test]
    fn kopya_kimligi_ve_oturum_silinmesi() {
        let _kilit = crate::test_kilit::kilitle();
        let d = std::env::temp_dir().join(format!("yikim-kopya-{}", rand::random::<u64>()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("geçici dizin");
        std::env::set_var("YIKIM_APP_DIR", &d);

        let src = Instance {
            id: "kaynak".into(),
            name: "Paket".into(),
            ..Default::default()
        };
        create(src).unwrap();
        let kaynak_dir = instances_dir().join("kaynak");
        std::fs::create_dir_all(kaynak_dir.join("mods")).unwrap();
        std::fs::write(kaynak_dir.join("mods").join("a.jar"), b"x").unwrap();
        std::fs::create_dir_all(kaynak_dir.join("logs")).unwrap();
        std::fs::write(kaynak_dir.join("logs").join("old.log"), b"gurultu").unwrap();
        std::fs::write(kaynak_dir.join("yikimlient-latest.log"), b"eski").unwrap();
        std::fs::create_dir_all(kaynak_dir.join(".yikim")).unwrap();
        std::fs::write(
            kaynak_dir.join(".yikim").join("oturum.json"),
            b"{\"jeton\":\"eski\"}",
        )
        .unwrap();

        // ---- ikinci kopya ----
        let kopya = kopya_olustur("kaynak").expect("kopya oluşturulamadı");
        assert_eq!(kopya.id, "kaynak-2");
        assert_ne!(kopya.id, "kaynak");
        assert!(kopya.name.contains("kopya"), "ad kopya olduğunu söylemeli");
        assert_eq!(kopya.last_played, 0);
        // modlar kopyalandı
        assert!(kopya.dir().join("mods").join("a.jar").is_file());
        // gürültü kopyalanMADI
        assert!(!kopya.dir().join("logs").exists(), "logs kopyalanmamalı");
        assert!(
            !kopya.dir().join("yikimlient-latest.log").exists(),
            "canlı log kopyalanmamalı"
        );
        // köprü oturumu SİLİNDİ (kaynak jetonu sızmasın)
        assert!(!kopya.dir().join(".yikim").join("oturum.json").exists());
        // listede görünüyor
        let kimlikler: Vec<String> = list().into_iter().map(|i| i.id).collect();
        assert!(kimlikler.contains(&kopya.id), "kopya listede görünmeli");
        // kaynak kurulum KORUNDU
        assert!(kaynak_dir.join("mods").join("a.jar").is_file());
        assert!(kaynak_dir.join(".yikim").join("oturum.json").is_file());

        // ---- aynı paketten ÜÇÜNCÜ kopya da açılabilir ----
        let ucuncu = kopya_olustur("kaynak").unwrap();
        assert_eq!(ucuncu.id, "kaynak-3");

        std::env::remove_var("YIKIM_APP_DIR");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Kaynak dizini yoksa anlaşılır Türkçe hata.
    #[test]
    fn kopya_kaynak_yoksa_turkce_hata() {
        let _kilit = crate::test_kilit::kilitle();
        let d = std::env::temp_dir().join(format!("yikim-kopya2-{}", rand::random::<u64>()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("geçici dizin");
        std::env::set_var("YIKIM_APP_DIR", &d);

        let hata = kopya_olustur("yok").unwrap_err();
        assert!(hata.contains("kurulum bulunamadı"), "hata: {hata}");

        std::env::remove_var("YIKIM_APP_DIR");
        let _ = std::fs::remove_dir_all(&d);
    }
}
