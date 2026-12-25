// GÜVENLİK — cihaz kimliği, imza doğrulama, yerel güvenlik deposu.
//
// Neden var: launcher açık kaynak olacağı için istemcide PAYLAŞILAN bir sır
// tutmak güvenliği anlamsız kılar (herkes sırayı çıkarıp istek üretebilir).
// Bunun yerine her cihaz kendi Ed25519 anahtar çiftini üretir; özel anahtar
// yalnızca o cihazda kalır, sunucu yalnızca genel anahtarı bilir.
// Böylece: istemcide kırılabilecek bir sır yoktur; yetki sunucudadır.
//
// Yerleşim: %APPDATA%\.yikimlient\guvenlik\
//   cihaz.json    → {"cihaz_id","gizli_b64","pub_b64","olusturma"}
//   hesaplar.json → son bilinen hesap yetki durumları (fail-open play için)
//   izin.json     → çevrimdışı izin belgesi önbelleği

use std::path::{Path, PathBuf};

use base64::Engine;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};

// ---------- yerler ----------

/// Güvenlik deposu kökü.
pub fn guvenlik_dir() -> PathBuf {
    crate::core::ensure_subdir(&crate::core::app_dir(), "guvenlik")
}

pub fn cihaz_yolu() -> PathBuf {
    guvenlik_dir().join("cihaz.json")
}

// ---------- cihaz kimliği ----------

/// Cihazın kalıcı kimliği + imzalama anahtarı.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CihazKimlik {
    pub cihaz_id: String,
    /// gizli anahtar (base64, 32 bayt) — YALNIZCA bu cihazda
    pub gizli_b64: String,
    /// genel anahtar (base64, 32 bayt) — sunucuya gönderilir
    pub pub_b64: String,
    pub olusturma: i64,
}

impl CihazKimlik {
    /// Gizli anahtarı çöz.
    pub fn gizli(&self) -> Option<SigningKey> {
        let bayt = base64::engine::general_purpose::STANDARD
            .decode(&self.gizli_b64)
            .ok()?;
        let dizi: [u8; 32] = bayt.try_into().ok()?;
        Some(SigningKey::from_bytes(&dizi))
    }

    /// Gömülü genel anahtarı çöz.
    pub fn pub_anahtar(&self) -> Option<VerifyingKey> {
        let bayt = base64::engine::general_purpose::STANDARD
            .decode(&self.pub_b64)
            .ok()?;
        let dizi: [u8; 32] = bayt.try_into().ok()?;
        VerifyingKey::from_bytes(&dizi).ok()
    }
}

/// Cihaz kimliğini oku; yoksa (ve `olustur` doğruysa) üret ve diske yaz.
/// Dosya bozuksa SIFIRDAN üretilir (eski imzalar geçersiz sayılır — sunucu
/// kaydı da yeniden gerekir; bu kasıtlı: bozuk anahtarla istek atılmaz).
pub fn cihaz_kimligi_al(olustur: bool) -> Option<CihazKimlik> {
    let yol = cihaz_yolu();
    if let Ok(metin) = std::fs::read_to_string(&yol) {
        if let Ok(c) = serde_json::from_str::<CihazKimlik>(&metin) {
            // anahtarlar gerçekten çözülebiliyor mu? bozuk kayıt güvenliksizdir
            if c.gizli().is_some() && c.pub_anahtar().is_some() {
                return Some(c);
            }
        }
    }
    if !olustur {
        return None;
    }
    let c = yeni_cihaz();
    let _ = std::fs::create_dir_all(guvenlik_dir());
    // önce yaz, sonra izin: yarım dosya asla imza üretmesin
    if let Ok(json) = serde_json::to_string_pretty(&c) {
        let _ = std::fs::write(&yol, json);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&yol, std::fs::Permissions::from_mode(0o600));
        }
    }
    Some(c)
}

/// Yeni cihaz üret.
pub fn yeni_cihaz() -> CihazKimlik {
    use rand::RngCore;
    let mut tohum = [0u8; 32];
    let mut kimlik = [0u8; 16];
    let mut rng = rand::thread_rng();
    rng.fill_bytes(&mut tohum);
    rng.fill_bytes(&mut kimlik);
    let gizli = SigningKey::from_bytes(&tohum);
    let acik = gizli.verifying_key();
    CihazKimlik {
        cihaz_id: format!("cihaz-{}", hex::encode(kimlik)),
        gizli_b64: base64::engine::general_purpose::STANDARD.encode(gizli.to_bytes()),
        pub_b64: base64::engine::general_purpose::STANDARD.encode(acik.to_bytes()),
        olusturma: crate::core::now_millis(),
    }
}

// ---------- sır deposu (DPAPI / 0600) ----------
//
// Parola özetleri ve orijinal hesap anahtarları düz metin dosyada tutulmaz.
// Windows'ta kullanıcı hesabına bağlı DPAPI (CryptProtectData) ile şifrelenir;
// Unix'te dosya izni 0600. Eski düz metin dosyalar okunabilir (geriye uyum).

const SIR_ONEK: &str = "YKS1:";

#[cfg(windows)]
#[repr(C)]
struct DpapiBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

#[cfg(windows)]
#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        p_data_in: *const DpapiBlob,
        sz_data_descr: *const u16,
        p_optional_entropy: *const DpapiBlob,
        pv_reserved: *mut std::ffi::c_void,
        p_prompt_struct: *mut std::ffi::c_void,
        dw_flags: u32,
        p_data_out: *mut DpapiBlob,
    ) -> i32;
    fn CryptUnprotectData(
        p_data_in: *const DpapiBlob,
        ppsz_data_descr: *mut *mut u16,
        p_optional_entropy: *const DpapiBlob,
        pv_reserved: *mut std::ffi::c_void,
        p_prompt_struct: *mut std::ffi::c_void,
        dw_flags: u32,
        p_data_out: *mut DpapiBlob,
    ) -> i32;
}

#[cfg(windows)]
fn dpapi_sifrele(veri: &[u8]) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    let giris = DpapiBlob {
        cb_data: veri.len() as u32,
        pb_data: veri.as_ptr() as *mut u8,
    };
    let mut cikis = DpapiBlob { cb_data: 0, pb_data: std::ptr::null_mut() };
    let ok = unsafe {
        CryptProtectData(
            &giris,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0x1, // CRYPTPROTECT_UI_FORBIDDEN
            &mut cikis,
        )
    };
    if ok == 0 || cikis.pb_data.is_null() {
        return None;
    }
    let sonuc = unsafe { std::slice::from_raw_parts(cikis.pb_data, cikis.cb_data as usize) }.to_vec();
    unsafe {
        LocalFree(cikis.pb_data as *mut std::ffi::c_void);
    }
    Some(sonuc)
}

#[cfg(windows)]
fn dpapi_coz(veri: &[u8]) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    let giris = DpapiBlob {
        cb_data: veri.len() as u32,
        pb_data: veri.as_ptr() as *mut u8,
    };
    let mut cikis = DpapiBlob { cb_data: 0, pb_data: std::ptr::null_mut() };
    let ok = unsafe {
        CryptUnprotectData(
            &giris,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0x1,
            &mut cikis,
        )
    };
    if ok == 0 || cikis.pb_data.is_null() {
        return None;
    }
    let sonuc = unsafe { std::slice::from_raw_parts(cikis.pb_data, cikis.cb_data as usize) }.to_vec();
    unsafe {
        LocalFree(cikis.pb_data as *mut std::ffi::c_void);
    }
    Some(sonuc)
}

/// Güvenlik klasöründeki bir sır dosyasını oku. Eski düz metin dosyalar da
/// okunur; şifreli içerik çözülemezse None döner.
pub fn gizli_oku(ad: &str) -> Option<String> {
    let yol = guvenlik_dir().join(ad);
    let ham = std::fs::read_to_string(&yol).ok()?;
    let Some(kodlu) = ham.strip_prefix(SIR_ONEK) else {
        return Some(ham);
    };
    let bayt = base64::engine::general_purpose::STANDARD
        .decode(kodlu.trim())
        .ok()?;
    #[cfg(windows)]
    let duz = dpapi_coz(&bayt)?;
    #[cfg(not(windows))]
    let duz = bayt;
    String::from_utf8(duz).ok()
}

/// Sır dosyasını atomik ve korumalı yaz (Windows DPAPI; Unix 0600).
pub fn gizli_yaz(ad: &str, icerik: &str) {
    let dir = guvenlik_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let yol = dir.join(ad);
    let tmp = dir.join(format!("{ad}.yari"));
    #[cfg(windows)]
    let govde = {
        let sifreli = match dpapi_sifrele(icerik.as_bytes()) {
            Some(s) => s,
            None => return,
        };
        format!(
            "{SIR_ONEK}{}",
            base64::engine::general_purpose::STANDARD.encode(&sifreli)
        )
    };
    #[cfg(not(windows))]
    let govde = icerik.to_string();
    if std::fs::write(&tmp, govde).is_err() {
        return;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    let _ = std::fs::rename(&tmp, &yol);
}

// ---------- Discord adı (oyun içi panel için) ----------

fn discord_ad_yolu() -> PathBuf {
    guvenlik_dir().join("discord-ad.json")
}

/// Bir hesabın bağlı Discord adını yaz (launcher `cmd_guvenlik_durum`
/// API'den öğrenince çağırır). Mod bu dosyayı okumaz; launcher
/// `hesaplar.json`'a kopyalar.
pub fn discord_ad_yaz(anahtar: &str, ad: &str) {
    let yol = discord_ad_yolu();
    let mut harita: serde_json::Map<String, serde_json::Value> = std::fs::read_to_string(&yol)
        .ok()
        .and_then(|m| serde_json::from_str(&m).ok())
        .unwrap_or_default();
    harita.insert(anahtar.to_string(), serde_json::Value::String(ad.to_string()));
    let _ = std::fs::write(yol, serde_json::to_string_pretty(&harita).unwrap_or_default());
}

/// Kayıtlı Discord adı (yoksa None).
pub fn discord_ad_oku(anahtar: &str) -> Option<String> {
    let metin = std::fs::read_to_string(discord_ad_yolu()).ok()?;
    let harita: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&metin).ok()?;
    harita
        .get(anahtar)
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .filter(|s| !s.trim().is_empty())
}

// ---------- imzalama / doğrulama ----------

/// Mesajı cihazın gizli anahtarıyla imzala → base64.
pub fn imzola(mesaj: &[u8]) -> Option<String> {
    let c = cihaz_kimligi_al(false)?;
    let gizli = c.gizli()?;
    let imza: Signature = gizli.sign(mesaj);
    Some(base64::engine::general_purpose::STANDARD.encode(imza.to_bytes()))
}

/// Base64 imzayı genel anahtarla doğrula.
pub fn imza_dogrula(pub_b64: &str, mesaj: &[u8], imza_b64: &str) -> bool {
    let Ok(pub_bayt) = base64::engine::general_purpose::STANDARD.decode(pub_b64) else {
        return false;
    };
    let Ok(pub_dizi) = <[u8; 32]>::try_from(pub_bayt.as_slice()) else {
        return false;
    };
    let Ok(acik) = VerifyingKey::from_bytes(&pub_dizi) else {
        return false;
    };
    let Ok(bayt) = base64::engine::general_purpose::STANDARD.decode(imza_b64) else {
        return false;
    };
    let Ok(dizi) = <[u8; 64]>::try_from(bayt.as_slice()) else {
        return false;
    };
    acik.verify(mesaj, &Signature::from_bytes(&dizi)).is_ok()
}

/// İstek gövdesi için imza metnini üret (sunucuyla birebir aynı formül).
/// `cihaz_id|ts|nonce|body_hex`
pub fn istek_imza_metni(cihaz_id: &str, ts: u64, nonce: &str, govde: &str) -> String {
    format!("{}|{}|{}|{}", cihaz_id, ts, nonce, govde)
}

// ---------- hesap bazlı yerel kayıtlar ----------

/// Bir hesabın son bilinen yetki durumu (API kapalıyken fail-open play).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HesapYetkiKayit {
    pub anahtar: String,
    pub ad: String,
    pub tur: String,
    pub dogrulandi: bool,
    pub rol_yol: bool,
    /// Kozmetik menüsü açık mı (doğrulandıysa)
    pub kozmetik_serbest: bool,
    /// Sahip tarafından kilitli mi (hesap bazlı)
    #[serde(default)]
    pub sahip_kilidi: bool,
    pub offline_izin_bitis: i64,
    pub guncellendi: i64,
}

pub fn hesaplar_yolu() -> PathBuf {
    guvenlik_dir().join("hesaplar.json")
}

/// Tüm hesap kayıtlarını oku (yoksa boş).
pub fn hesaplari_oku() -> Vec<HesapYetkiKayit> {
    match std::fs::read_to_string(hesaplar_yolu()) {
        Ok(t) => serde_json::from_str(&t).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

/// Hesap kayıtlarını atomik yaz (yarım dosya asla okunmasın).
fn hesaplari_yaz(liste: &[HesapYetkiKayit]) {
    if let Ok(json) = serde_json::to_string_pretty(liste) {
        let _ = std::fs::create_dir_all(guvenlik_dir());
        let yol = hesaplar_yolu();
        let tmp = yol.with_extension("yari");
        if std::fs::write(&tmp, &json).is_ok() {
            let _ = std::fs::rename(&tmp, &yol);
        }
    }
}

/// Bir hesabın kaydını güncelle/ekle (atomik yazma).
///
/// Aynı hesabın farklı yazımdaki (büyük/küçük harf, UUID tireleri) eski
/// kaydı varsa o da temizlenir; aksi hâlde listede iki kayıt oluşup
/// `yerel_yetki` ilk (bayat) kayda takılırdı.
pub fn hesap_kaydet(k: &HesapYetkiKayit) {
    let mut liste = hesaplari_oku();
    liste.retain(|x| !crate::hesap_yetki::anahtar_esit(&x.anahtar, &k.anahtar));
    liste.push(k.clone());
    hesaplari_yaz(&liste);
}

/// Yalnız "Yol Silindiri" rolünü yerel kayda yaz (doğrulama durumu ve
/// kozmetik izni korunur). Kayıt yoksa `false` — rol, hesap bir kez
/// doğrulandıktan/yeniden giriş yaptıktan sonra kaydedilir.
///
/// Rol VERİLİP ALINDIĞINDA da çalışır: hesaplar.json API'dan dönen son
/// bilinen rolü taşıdığı için kapılar (`cizim_izinli`) çevrimdışıyken de
/// doğru çalışır. Değer değiştiyse `true` döner.
pub fn rol_yol_yaz(anahtar: &str, rol: bool) -> bool {
    let mut liste = hesaplari_oku();
    let Some(kayit) = liste
        .iter_mut()
        .find(|k| crate::hesap_yetki::anahtar_esit(&k.anahtar, anahtar))
    else {
        return false;
    };
    if kayit.rol_yol == rol {
        return false;
    }
    kayit.rol_yol = rol;
    kayit.guncellendi = crate::core::now_millis();
    let yeni = liste.clone();
    drop(liste);
    hesaplari_yaz(&yeni);
    true
}

/// Hesabın kozmetik deposu: `.yikim/kosmetik/<anahtar>/`
pub fn kozmetik_yerel_dir(inst_dir: &Path, anahtar: &str) -> PathBuf {
    inst_dir.join(".yikim").join("kosmetik").join(anahtar_dosya(anahtar))
}

/// Hesap anahtarını güvenli dosya adına çevir.
/// Windows dosya adlarında `:` yasaktır; `offline:<uuid>` → `offline_<uuid>`.
pub fn anahtar_dosya(anahtar: &str) -> String {
    anahtar
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Hesabın kendi kozmetik deposu (launcher tarafı, kurulumdan bağımsız).
pub fn hesap_kozmetik_dir(anahtar: &str) -> PathBuf {
    guvenlik_dir().join("kozmetik").join(anahtar_dosya(anahtar))
}

/// Hesabın kozmetik dosyasını sakla (`pelerin.png` / `elytra.png`).
pub fn hesap_kozmetik_yaz(anahtar: &str, ad: &str, png: &[u8]) -> bool {
    let dir = hesap_kozmetik_dir(anahtar);
    if std::fs::create_dir_all(&dir).is_err() {
        return false;
    }
    // Yol bileşeni olarak kullanılan `ad` güvenli olmalı
    let ad = ad.replace(['/', '\\'], "_");
    std::fs::write(dir.join(ad), png).is_ok()
}

/// Hesabın kozmetik dosyasını oku.
pub fn hesap_kozmetik_oku(anahtar: &str, ad: &str) -> Option<Vec<u8>> {
    let ad = ad.replace(['/', '\\'], "_");
    std::fs::read(hesap_kozmetik_dir(anahtar).join(ad)).ok()
}

/// Hesabın kozmetik dosyasını sil.
pub fn hesap_kozmetik_sil(anahtar: &str, ad: &str) {
    let ad = ad.replace(['/', '\\'], "_");
    let _ = std::fs::remove_file(hesap_kozmetik_dir(anahtar).join(ad));
}

/// Hesap bu kozmetiği kapattı mı? (işaret dosyası varsa kapalı)
pub fn hesap_kozmetik_kapali(anahtar: &str, ad: &str) -> bool {
    let ad = ad.replace(['/', '\\'], "_");
    hesap_kozmetik_dir(anahtar)
        .join(format!("{ad}.kapali"))
        .is_file()
}

/// Hesabın kozmetik "kapalı" işaretini yaz/sil.
pub fn hesap_kozmetik_kapali_yaz(anahtar: &str, ad: &str, kapali: bool) {
    let dir = hesap_kozmetik_dir(anahtar);
    let ad = ad.replace(['/', '\\'], "_");
    if kapali {
        if std::fs::create_dir_all(&dir).is_ok() {
            let _ = std::fs::write(dir.join(format!("{ad}.kapali")), b"");
        }
    } else {
        let _ = std::fs::remove_file(dir.join(format!("{ad}.kapali")));
    }
}

/// Aktif hesabı kurulumlara yaz: `<kurulum>/.yikim/aktif-hesap`.
/// Mod bu dosyadan hangi hesabın açık olduğunu öğrenir (hesap bazlı kozmetik).
///
/// Aynı zamanda `<kurulum>/.yikim/dogrulandi` bayrağını da yazar: mod bu
/// bayrağa bakıp oyuncunun adının başındaki ✕ işaretini doğru gösterir
/// (launcher kapalıyken / çevrimdışıyken de doğru çalışır).
pub fn aktif_hesap_yaz(anahtar: &str) -> usize {
    let kayitli = hesaplari_oku()
        .into_iter()
        .find(|h| crate::hesap_yetki::anahtar_esit(&h.anahtar, anahtar))
        .map(|h| h.dogrulandi)
        .unwrap_or(false);
    // `hesaplar.json` kaydı eksik/bayat (ör. başka launcher sürümü tarafından
    // "false" yazılmış) olsa bile gizli depoda parola özeti / orijinal hesap
    // kanıtı varsa hesap doğrulanmıştır: oyunda ✕ görünmez.
    let dogrulandi = kayitli || dogrulama_kaniti_var(anahtar);
    aktif_bayraklari_yaz(anahtar, dogrulandi)
}

/// Gizli depoda (DPAPI / 0600) bu hesabın doğrulama kanıtı var mı?
///
/// Kanıtlar `hesap_id` (`ms:<uuid>` / `offline:<uuid>`) anahtarıyla tutulur;
/// eşleşme büyük/küçük harf ve UUID tirelerine toleranslıdır.
pub fn dogrulama_kaniti_var(anahtar: &str) -> bool {
    use crate::hesap_yetki::anahtar_esit;
    let dolu_deger = |dosya: &str| -> bool {
        let Some(metin) = gizli_oku(dosya) else { return false };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&metin) else { return false };
        let Some(harita) = v.as_object() else { return false };
        harita.iter().any(|(k, deger)| {
            anahtar_esit(k, anahtar)
                && deger
                    .as_str()
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false)
        })
    };
    if dolu_deger("orijinal-parola.json") || dolu_deger("hesap-parola.json") {
        return true;
    }
    let Some(metin) = gizli_oku("orijinal-anahtar.json") else { return false };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&metin) else { return false };
    let Some(harita) = v.as_object() else { return false };
    harita.iter().any(|(k, deger)| {
        let Some(a) = deger.as_str().map(str::trim).filter(|s| !s.is_empty()) else {
            return false;
        };
        anahtar_esit(k, anahtar) || anahtar_esit(a, anahtar)
    })
}

// ---------- canlı değişim işareti (oyun açıkken anında yansıma) ----------

/// `.yikim/degisim.json` — launcher'da hesap/doğrulama/rozet/kozmetik
/// değiştiğinde AÇIK OYUNA anında yansıması için yazılan işaret dosyası.
///
/// BİÇİM (kurulumun `.yikim/` klasöründe):
/// ```json
/// { "zamani": 1796686188897, "tur": "hesap", "hesap": "offline:abc" }
/// ```
/// * `zamani` — epoch ms (artıqlık kontrolü için; eski işaret yok sayılır)
/// * `tur`    — `hesap` | `dogrulama` | `rozet` | `kozmetik` | `cikis`
/// * `hesap`  — değişimin ait olduğu hesap ANAHTARI (bos olabilir)
///
/// NEDEN DOSYA: mod oyun açıkken API'ye çıkmaz; launcherın yazdığı yerel
/// dosyaları (aktif-hesap, dogrulandi, rozet.png, pelerin.png) okur. Bu
/// dosyaların çoğu yeniden yazıldığında mod zaten tazelenir; ANCAK hesap
/// değişimi / doğrulama bayrağı gibi durumlarda modun kendi önbelleği eski
/// kalabiliyordu. `degisim.json` TEK ve AÇIK bir "bunu yeniden oku" emri
/// verir; mod dosyanın mtime'ını izler.
pub fn degisim_yolu(inst_dir: &Path) -> PathBuf {
    inst_dir.join(".yikim").join("degisim.json")
}

/// Değişim işaretini TÜM kurulumlara yaz. Kaç kuruluma yazıldığını döner.
///
/// `tur` değeri yalnız bilinen küçük harfli bir etiket olmalı (dosya adına
/// yazılmaz; yalnız gövdeye girer — yine de kısaltılır).
pub fn degisim_isareti_yaz(tur: &str, anahtar: &str) -> usize {
    let tur: String = tur
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(24)
        .collect();
    let tur = if tur.is_empty() { "degisim".to_string() } else { tur };
    let govde = serde_json::json!({
        "zamani": crate::core::now_millis(),
        "tur": tur,
        "hesap": anahtar,
    });
    let metin = format!("{govde}\n");
    let mut yazilan = 0usize;
    for inst in crate::instances::list() {
        let dir = inst.dir().join(".yikim");
        if std::fs::create_dir_all(&dir).is_err() {
            continue;
        }
        // Atomik yaz: mod yarım JSON okumasın (önce geçici, sonra taşı).
        let yol = degisim_yolu(&inst.dir());
        let gecici = yol.with_extension("json.yari");
        if std::fs::write(&gecici, &metin).is_ok() && std::fs::rename(&gecici, &yol).is_ok() {
            yazilan += 1;
        }
    }
    yazilan
}

/// Doğrulama durumu değişti (doğrulama / şifre / hesap / çıkış) hem yerel
/// bayrağı hem de canlı değişim işaretini yaz.
pub fn durum_degisti(anahtar: &str, tur: &str) -> usize {
    let n = aktif_hesap_yaz(anahtar);
    degisim_isareti_yaz(tur, anahtar);
    n
}

/// Bayrakları kurulumlara yaz (doğrulama durumu ile).
pub fn aktif_bayraklari_yaz(anahtar: &str, dogrulandi: bool) -> usize {
    let mut n = 0;
    let bayrak = if dogrulandi { "1" } else { "0" };
    for inst in crate::instances::list() {
        let dir = inst.dir().join(".yikim");
        if std::fs::create_dir_all(&dir).is_ok()
            && std::fs::write(dir.join("aktif-hesap"), anahtar.as_bytes()).is_ok()
            && std::fs::write(dir.join("dogrulandi"), bayrak.as_bytes()).is_ok()
        {
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Testin KENDİ dizini: iki test aynı yolu kullanırsa biri diğerinin
    /// dizinini siler (belirti: tek başına geçen test, tam pakette düşer).
    fn gecici_dir(ad: &str) -> PathBuf {
        std::env::temp_dir().join(format!("yikim-guvenlik-{ad}-{}", std::process::id()))
    }

    #[test]
    fn cihaz_uretimi_ve_kaliciligi() {
        let _kilit = crate::test_kilit::kilitle();
        let dir = gecici_dir("cihaz");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("YIKIM_APP_DIR", &dir);

        let c = cihaz_kimligi_al(true).expect("cihaz üretilemedi");
        assert_eq!(c.pub_b64.len(), 44, "genel anahtar base64 44 karakter olmalı");
        assert!(c.gizli().is_some());
        assert!(c.pub_anahtar().is_some());

        // ikinci çağrı aynı kaydı döndürmeli
        let c2 = cihaz_kimligi_al(false).expect("kayıt okunamadı");
        assert_eq!(c.cihaz_id, c2.cihaz_id);
        assert_eq!(c.gizli_b64, c2.gizli_b64);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn imza_dogrulama_gecerli_ve_sahte_reddedilir() {
        let tohum = [7u8; 32];
        let gizli = SigningKey::from_bytes(&tohum);
        let pub_b64 = base64::engine::general_purpose::STANDARD.encode(gizli.verifying_key().to_bytes());
        let mesaj = b"cihaz-1|1794000000|nonce123|{}";
        let imza = base64::engine::general_purpose::STANDARD.encode(gizli.sign(mesaj).to_bytes());

        assert!(imza_dogrula(&pub_b64, mesaj, &imza), "geçerli imza kabul edilmeli");
        assert!(!imza_dogrula(&pub_b64, b"baska mesaj", &imza), "mesaj değişmişse reddedilmeli");

        // sahte imza: başka anahtarla imzala
        let sahte = SigningKey::from_bytes(&[9u8; 32]);
        let s_imza = base64::engine::general_purpose::STANDARD.encode(sahte.sign(mesaj).to_bytes());
        assert!(!imza_dogrula(&pub_b64, mesaj, &s_imza), "başka anahtar reddedilmeli");

        // bozuk base64
        assert!(!imza_dogrula(&pub_b64, mesaj, "!!!bozuk!!!"));
    }

    #[test]
    fn istek_imza_metni_bicimi() {
        let m = istek_imza_metni("cihaz-9", 1794000000, "abc123", "{}");
        assert_eq!(m, "cihaz-9|1794000000|abc123|{}");
    }

    #[test]
    fn kozmetik_yerel_yolu() {
        let d = PathBuf::from("C:/kur/inst-1");
        let p = kozmetik_yerel_dir(&d, "offline:abc");
        assert!(p.to_string_lossy().contains(".yikim"));
        assert!(p.to_string_lossy().contains("offline_abc"), "windows'ta ':' dosya adinda olamaz");
    }

    #[test]
    fn hesap_kozmetik_deposu_ayri() {
        let a = anahtar_dosya("offline:abc");
        let b = anahtar_dosya("ms:def");
        assert_eq!(a, "offline_abc");
        assert_eq!(b, "ms_def");
        assert_ne!(a, b);
    }

    /// Kod doğrulandıktan sonra (Discord /bagla → şifre kur → giriş) yerel
    /// kayda yazılmalı ve bu durum kurulumların `.yikim/` altına BAYRAK olarak
    /// inmeli: mod oyun içi ad başındaki ✕ işaretini bu dosyadan okur.
    ///
    /// Kullanıcı şikayeti ("hesabını doğrulayamıyor") çoğu zaman kod alınamamaktan
    /// değil, doğrulandıktan sonra bayrağın kurulumlara yazılmamasındandı.
    #[test]
    fn dogrulama_bayragi_kurulumlara_yazilir() {
        let _kilit = crate::test_kilit::kilitle();
        let dir = gecici_dir("bayrak");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("YIKIM_APP_DIR", &dir);

        // bir kurulum (instance) oluştur — `aktif_hesap_yaz` kurulumları tarar
        let inst = crate::instances::Instance {
            id: "kod-test-kurulum".into(),
            name: "Kod Test".into(),
            ..Default::default()
        };
        crate::instances::create(inst).expect("kurulum oluşturulamadı");
        let yikim = crate::core::instances_dir()
            .join("kod-test-kurulum")
            .join(".yikim");

        let anahtar = "offline:kod-test";
        // 1) doğrulanmamış kayıt: bayrak "0" (oyun içi ✕ görünür)
        hesap_kaydet(&HesapYetkiKayit {
            anahtar: anahtar.to_string(),
            ad: "KodTest".into(),
            tur: "cracked".into(),
            dogrulandi: false,
            rol_yol: false,
            kozmetik_serbest: false,
            sahip_kilidi: false,
            offline_izin_bitis: 0,
            guncellendi: 0,
        });
        let yazilan = aktif_hesap_yaz(anahtar);
        assert_eq!(yazilan, 1, "kurulum sayısı kadar bayrak yazılmalı");
        assert_eq!(
            std::fs::read_to_string(yikim.join("dogrulandi")).unwrap(),
            "0",
            "doğrulanmamış hesapta bayrak 0 olmalı"
        );
        assert_eq!(
            std::fs::read_to_string(yikim.join("aktif-hesap")).unwrap(),
            anahtar
        );

        // 2) kod doğrulandı + şifre kuruldu (giriş akışı aynı yolu kullanır:
        //    yerel_kaydet → hesap_kaydet → aktif_hesap_yaz)
        hesaplari_yaz(
            &[HesapYetkiKayit {
                anahtar: anahtar.to_string(),
                ad: "KodTest".into(),
                tur: "cracked".into(),
                dogrulandi: true,
                rol_yol: false,
                kozmetik_serbest: true,
                sahip_kilidi: false,
                offline_izin_bitis: 0,
                guncellendi: 0,
            }],
        );
        assert_eq!(aktif_hesap_yaz(anahtar), 1);
        assert_eq!(
            std::fs::read_to_string(yikim.join("dogrulandi")).unwrap(),
            "1",
            "kod doğrulandıktan sonra bayrak 1 olmalı — yoksa oyun içi ✕ kalkmaz"
        );

        // 3) aktif_bayraklari_yaz doğrudan da 0/1 yazabilir (hesap koprusu yolu)
        assert_eq!(aktif_bayraklari_yaz(anahtar, false), 1);
        assert_eq!(
            std::fs::read(yikim.join("dogrulandi")).unwrap(),
            b"0".to_vec()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// CANLI OYUN SENKRONU: launcher'da hesap/doğrulama değişince kurulumun
    /// `.yikim/degisim.json` işareti yazılmalı — mod oyun açıkken bunu
    /// izleyip anında tazelenir (kullanıcı şikayeti: "ayarlardan çıkıp
    /// görmek zorunda kaldım").
    #[test]
    fn degisim_isareti_kurulumlara_yazilir() {
        let _kilit = crate::test_kilit::kilitle();
        let dir = gecici_dir("degisim");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("YIKIM_APP_DIR", &dir);

        let inst = crate::instances::Instance {
            id: "degisim-test-kurulum".into(),
            name: "Degisim Test".into(),
            ..Default::default()
        };
        crate::instances::create(inst).expect("kurulum oluşturulamadı");
        let yikim = crate::core::instances_dir()
            .join("degisim-test-kurulum")
            .join(".yikim");

        let anahtar = "offline:degisim-test";
        // 1) doğrulama değişimi: bayrak + işaret birlikte yazılır
        assert_eq!(degisim_isareti_yaz("dogrulama", anahtar), 1, "tek kurulum: 1 yazım");
        let govde: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(yikim.join("degisim.json")).unwrap())
                .expect("degisim.json okunamadı");
        assert_eq!(govde["tur"], "dogrulama", "tür korunmalı");
        assert_eq!(govde["hesap"], anahtar, "hesap anahtarı korunmalı");
        assert!(
            govde["zamani"].as_i64().unwrap_or(0) > 0,
            "zamani epoch ms olmalı: {govde}"
        );

        // 2) hesap değişimi (oyun içi köprü / hesap seçimi) da işaret yazar
        assert_eq!(degisim_isareti_yaz("hesap", anahtar), 1);
        let govde2: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(yikim.join("degisim.json")).unwrap())
                .expect("degisim.json okunamadı");
        assert_eq!(govde2["tur"], "hesap");
        assert!(govde2["zamani"].as_i64().unwrap_or(0) >= govde["zamani"].as_i64().unwrap_or(0));

        // 3) durum_degisti: yerel bayrağı da günceller (✕ işareti için)
        hesaplari_yaz(
            &[HesapYetkiKayit {
                anahtar: anahtar.to_string(),
                ad: "Degisim".into(),
                tur: "cracked".into(),
                dogrulandi: true,
                rol_yol: false,
                kozmetik_serbest: true,
                sahip_kilidi: false,
                offline_izin_bitis: 0,
                guncellendi: 0,
            }],
        );
        assert_eq!(durum_degisti(anahtar, "dogrulama"), 1);
        assert_eq!(
            std::fs::read_to_string(yikim.join("dogrulandi")).unwrap(),
            "1",
            "doğrulama bayrağı da yazılmalı"
        );

        // 4) bilinmeyen/boş tür güvenli bir değere düşer (dosya adına yazılmaz)
        assert_eq!(degisim_isareti_yaz("", ""), 1);
        let govde3: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(yikim.join("degisim.json")).unwrap())
                .expect("degisim.json okunamadı");
        assert_eq!(govde3["tur"], "degisim", "boş tür varsayılan değere düşmeli");

        // 5) yarım dosya asla görünmez: geçici dosya taşınarak yazılır
        assert!(!yikim.join("degisim.json.yari").exists(), "geçici dosya kalıntısı olmamalı");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rol_yol_yaz_yerel_kaydi_gunceller() {
        let _kilit = crate::test_kilit::kilitle();
        let dir = gecici_dir("rol");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("YIKIM_APP_DIR", &dir);

        let anahtar = "offline:rol-test";
        hesap_kaydet(&HesapYetkiKayit {
            anahtar: anahtar.to_string(),
            ad: "Test".into(),
            tur: "cracked".into(),
            dogrulandi: true,
            rol_yol: false,
            kozmetik_serbest: true,
            sahip_kilidi: false,
            offline_izin_bitis: 0,
            guncellendi: 0,
        });
        assert!(
            !crate::hesap_yetki::yerel_yetki(anahtar).rol_yol,
            "başta rol yok"
        );

        assert!(rol_yol_yaz(anahtar, true), "rol eklendi");
        assert!(
            crate::hesap_yetki::yerel_yetki(anahtar).rol_yol,
            "yerel kayda rol yazılmalı — aksi hâlde HD fotoğraf/maske yükleme reddedilir"
        );
        // Doğrulama durumu korunmalı: rol yazmak hesabı doğrulanmamış yapmaz.
        assert!(crate::hesap_yetki::yerel_yetki(anahtar).dogrulandi);
        assert!(crate::hesap_yetki::cizim_izinli(&crate::hesap_yetki::yerel_yetki(anahtar)));

        assert!(!rol_yol_yaz(anahtar, true), "aynı değer tekrar yazılmaz");
        assert!(rol_yol_yaz(anahtar, false), "rol ALINDIĞINDA da yazılmalı");
        assert!(!crate::hesap_yetki::yerel_yetki(anahtar).rol_yol);

        // Kaydı olmayan hesap: sessizce geçilir (hata değil)
        assert!(!rol_yol_yaz("offline:yok", true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Anahtar yazımı farklı olsa da (büyük harf / UUID tireleri) aynı hesap
    /// tek kayıt olarak bulunmalı; kaydı olmayan ama gizli depoda parola
    /// kanıtı olan hesap doğrulanmış bayrağı almalı.
    #[test]
    fn anahtar_eslemesi_toleransli_ve_kanit_dogrulamayi_korur() {
        let _kilit = crate::test_kilit::kilitle();
        let dir = gecici_dir("anahtar");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("YIKIM_APP_DIR", &dir);

        let tasma = "ms:526E86D2-39D3-491E-82E1-23F5F07160A6";
        hesap_kaydet(&HesapYetkiKayit {
            anahtar: tasma.to_string(),
            ad: "Oyuncu".into(),
            tur: "microsoft".into(),
            dogrulandi: true,
            rol_yol: false,
            kozmetik_serbest: true,
            sahip_kilidi: false,
            offline_izin_bitis: 0,
            guncellendi: 0,
        });
        // tireli küçük harf yazımla taranan bölüm bulunur
        let kucuk = "ms:526e86d2-39d3-491e-82e1-23f5f07160a6";
        assert!(crate::hesap_yetki::yerel_yetki(kucuk).dogrulandi);
        assert!(rol_yol_yaz(kucuk, true), "farklı yazımdaki rol yazılır");
        // hesap_kaydet diğer yazımı temizler: tek kayıt kalır
        hesap_kaydet(&HesapYetkiKayit {
            anahtar: kucuk.to_string(),
            ad: "Oyuncu".into(),
            tur: "microsoft".into(),
            dogrulandi: true,
            rol_yol: true,
            kozmetik_serbest: true,
            sahip_kilidi: false,
            offline_izin_bitis: 0,
            guncellendi: 0,
        });
        assert_eq!(hesaplari_oku().len(), 1, "aynı hesap iki kayıt olmamalı");

        // Kaydı yok ama gizli depoda orijinal parola kanıtı var → doğrulanmış
        let inst = crate::instances::Instance {
            id: "kanit-test-kurulum".into(),
            name: "Kanit Test".into(),
            ..Default::default()
        };
        crate::instances::create(inst).expect("kurulum oluşturulamadı");
        let yikim = crate::core::instances_dir()
            .join("kanit-test-kurulum")
            .join(".yikim");
        gizli_yaz(
            "orijinal-parola.json",
            r#"{"offline:11111111-2222-3333-4444-555555555555":"hash"}"#,
        );
        let cracked = "offline:11111111222233334444555555555555";
        assert!(dogrulama_kaniti_var(cracked));
        assert_eq!(aktif_hesap_yaz(cracked), 1);
        assert_eq!(
            std::fs::read_to_string(yikim.join("dogrulandi")).unwrap(),
            "1",
            "kanıt varsa doğrulama bayrağı 1 yazılmalı"
        );
        assert_eq!(
            std::fs::read_to_string(yikim.join("aktif-hesap")).unwrap(),
            cracked
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
