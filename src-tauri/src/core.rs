use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::time::{SystemTime, UNIX_EPOCH};

/// Log açma/kapama (releasede tamamen söner).
pub static DEBUG_LOGS: AtomicBool = AtomicBool::new(true);
/// Toplam yazılan bayt sayacı (istatistik + indirme hız ölçümü).
pub static TOTAL_BYTES_WRITTEN: AtomicU64 = AtomicU64::new(0);

#[inline]
pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Release derlemelerinde hiçbir maliyeti olmayan debug logu.
#[macro_export]
macro_rules! dlog {
    ($($arg:tt)*) => {
        if $crate::core::DEBUG_LOGS.load(std::sync::atomic::Ordering::Relaxed) {
            $crate::core::yikim_log(format!($($arg)*));
        }
    };
}

pub fn yikim_log(msg: String) {
    println!("[YIKIMLient] {msg}");
    // release'de konsol görünmez → dosyaya da yaz (app_dir/logs/yikimlient.log)
    let dir = app_dir().join("logs");
    if std::fs::create_dir_all(&dir).is_ok() {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("yikimlient.log"))
        {
            let _ = writeln!(f, "[{msg}");
        }
    }
}

/// Kurulumun canlı loguna + global loga yaz ve arayüze `game-log` olarak
/// yayınla (Log sekmesi + başlatma modalı).
///
/// Oyun dışı adımlarda (mod paketi indirme, mod güncelleme) kullanıcı ne
/// olduğunu Log sekmesinde görebilsin diye kullanılır (v0.10.53).
pub fn kurulum_log(handle: &tauri::AppHandle, instance_id: &str, msg: impl Into<String>) {
    use tauri::Emitter;
    let msg = msg.into();
    let satir = format!("[YIKIM] {msg}");
    yikim_log(format!("[{instance_id}] {msg}"));
    if let Some(inst) = crate::instances::Instance::load(instance_id) {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(inst.dir().join("yikimlient-latest.log"))
        {
            use std::io::Write;
            let _ = writeln!(f, "{satir}");
        }
    }
    let _ = handle.emit(
        "game-log",
        serde_json::json!({ "instance_id": instance_id, "line": satir }),
    );
}

#[inline]
pub fn msleep(ms: u64) {
    std::thread::sleep(std::time::Duration::from_millis(ms));
}

pub fn os_name() -> &'static str {
    match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "osx",
        _ => "linux",
    }
}

pub fn arch_name() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" | "amd64" => "x64",
        "aarch64" | "arm64" => "arm64",
        _ => "x64",
    }
}

/// Launcher veri kökü:
/// Windows: %APPDATA%/.yikimlient  |  macOS: ~/Library/Application Support/.yikimlient
/// Linux: ~/.local/share/.yikimlient
pub fn app_dir() -> PathBuf {
    // Testler ve özel kurulumlar için geçersiz kılma (yoksa normal yol).
    if let Ok(v) = std::env::var("YIKIM_APP_DIR") {
        if !v.trim().is_empty() {
            let p = PathBuf::from(v);
            let _ = std::fs::create_dir_all(&p);
            return p;
        }
    }
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    let p = base.join(".yikimlient");
    let _ = std::fs::create_dir_all(&p);
    p
}

pub fn ensure_subdir(parent: &std::path::Path, name: &str) -> PathBuf {
    let p = parent.join(name);
    let _ = std::fs::create_dir_all(&p);
    p
}

pub fn instances_dir() -> PathBuf {
    ensure_subdir(&app_dir(), "instances")
}

pub fn assets_dir() -> PathBuf {
    ensure_subdir(&app_dir(), "assets")
}

pub fn libraries_dir() -> PathBuf {
    ensure_subdir(&app_dir(), "libraries")
}

pub fn versions_dir() -> PathBuf {
    ensure_subdir(&app_dir(), "versions")
}

pub fn runtimes_dir() -> PathBuf {
    ensure_subdir(&app_dir(), "runtimes")
}

pub fn news_dir() -> PathBuf {
    ensure_subdir(&app_dir(), "news")
}

pub fn stats_dir() -> PathBuf {
    ensure_subdir(&app_dir(), "stats")
}

pub fn accounts_path() -> PathBuf {
    app_dir().join("accounts.json")
}

pub fn config_path() -> PathBuf {
    app_dir().join("config.json")
}

// ---------- süreç önceliği (arka planda kurulum yavaşlamasın) ----------

/// Kurulum/indirme boyunca launcher'ı öne çıkaran RAIR koruma.
///
/// NEDEN VAR (kullanıcı şikâyeti: "launcher arka plandayken mod paketi
/// açılıyorsa aşırı yavaşlıyor"): launcher penceresi oyunun arkasına
/// alındığında/minimize olduğunda Windows zamanlayıcı ÖN PLANDAKİ sürece
/// (oyun) daha uzun CPU dilimleri verir. Launcher NORMAL öncelikte
/// kaldığı sürece paket kurulumu — özellikle tek iş parçacığında zip açımı
/// ve SHA-1 doğrulama — CPU açlığında kalıp "aşırı yavaşlıyor".
///
/// Çözüm: kurulum başında süreci `ABOVE_NORMAL_PRIORITY_CLASS`'a çıkar,
/// bitince (hatada/erken dönüşte de — RAIR) ESKİ önceliğe döndür. Zaten
/// ABOVE_NORMAL/HIGH/REALTIME'ta olan sürece dokunulmaz (çift yükseltme
/// gardı). İndirme yöneticilerinin standart davranışı.
pub struct OncelikMuafiyeti(Option<u32>);

impl OncelikMuafiyeti {
    /// Launcher'ı kurulum önceliğine çıkar. Dönüş değeri korumayı taşır;
    /// düşürüldüğünde öncelik otomatik geri alınır.
    pub fn yukselt() -> Self {
        Self(oncelik_yukselt())
    }

    /// Test/teşhis: garda olmadan önceliği bir kere yükselt (geri alma çağrının).
    #[cfg(test)]
    pub(crate) fn yukselt_bare() -> Option<u32> {
        oncelik_yukselt()
    }
}

impl Drop for OncelikMuafiyeti {
    fn drop(&mut self) {
        oncelik_geri_al(self.0);
    }
}

#[cfg(windows)]
fn oncelik_yukselt() -> Option<u32> {
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetPriorityClass, SetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS,
    };
    // SAFETY: kendi sürecimizin sahte tutamağı — hata yolu yok.
    unsafe {
        let proc = GetCurrentProcess();
        let onceki = GetPriorityClass(proc);
        // 0 → öncelik okunamadı (dokunmayalım); zaten yüksek/gerçek zamanlıysa
        // ÇIFTLTIRME yapma (REALTIME'a çıkmak sistemi kilitleyebilir).
        if onceki == 0 || onceki >= ABOVE_NORMAL_PRIORITY_CLASS {
            return None;
        }
        if SetPriorityClass(proc, ABOVE_NORMAL_PRIORITY_CLASS) == 0 {
            return None; // izin yok → sessizce normal öncelikte devam
        }
        Some(onceki)
    }
}

#[cfg(windows)]
fn oncelik_geri_al(onceki: Option<u32>) {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetPriorityClass};
    let Some(sinif) = onceki else { return };
    // SAFETY: aynı — kendi sürecimiz.
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), sinif);
    }
}

#[cfg(not(windows))]
fn oncelik_yukselt() -> Option<u32> {
    None
}

#[cfg(not(windows))]
fn oncelik_geri_al(_onceki: Option<u32>) {}

/// Dengeli eşzamanlı indirme sayısı.
///
/// Eski sabitler (24 mrpack / 32 sürüm dosyaları) arka planda TERS tepiyor:
/// her ek soket bağlantı kurulumu + TLS + zamanlayıcı maliyeti getirir ve
/// CPU açlığındaki (oyun açık) bir süreçte bu yük kazançtan çok zarar
/// veriyor. Aynı anda 4-12 arası: çekirdek sayısına göre büyür, tavana
/// çarpar (aksiyonda 32 soket = bağlantı tıkanıklığı).
pub fn oneri_concurrency() -> usize {
    let cekirdek = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    cekirdek.clamp(4, 12)
}

// ---------- güvenli yol / URL yardımcıları ----------

/// İndirilebilecek / yazılabilecek en büyük tek dosya (512 MB).
pub const MAX_INDIRME_BOYUT: u64 = 512 * 1024 * 1024;

/// Özel/loopback/link-local gibi iç adresler mi? (SSRF koruması)
fn host_ic_adres_mi(host: &url::Host<&str>) -> bool {
    match host {
        url::Host::Ipv4(ip) => {
            let o = ip.octets();
            ip.is_unspecified()
                || ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || ip.is_multicast()
                || ip.is_broadcast()
                || ip.is_documentation()
                || o[0] == 0
                || (o[0] == 100 && (o[1] & 0xc0) == 64) // CGNAT 100.64.0.0/10
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
                || o[0] >= 240
        }
        url::Host::Ipv6(ip) => {
            let s = ip.segments();
            ip.is_unspecified()
                || ip.is_loopback()
                || ip.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // unique local
                || (s[0] & 0xffc0) == 0xfe80 // link-local
                || (s[0] == 0 && s[1] == 0 && s[2] == 0 && s[3] == 0 && s[4] == 0 && s[5] == 0xffff)
        }
        url::Host::Domain(d) => {
            let d = d.to_ascii_lowercase();
            d == "localhost"
                || d.ends_with(".localhost")
                || d.ends_with(".local")
                || d.ends_with(".internal")
                || d == "local"
                || !d.contains('.')
        }
    }
}

/// Dışarı indirme/API için yalnız HTTPS + herkese açık adres.
pub fn url_https_guvenli(adres: &str) -> bool {
    let Ok(u) = url::Url::parse(adres) else {
        return false;
    };
    if u.scheme() != "https" {
        return false;
    }
    if !u.username().is_empty() || u.password().is_some() {
        return false;
    }
    let Some(host) = u.host() else {
        return false;
    };
    if host_ic_adres_mi(&host) {
        return false;
    }
    true
}

/// Yalnız yerel geliştirme/test API'si için loopback HTTP istisnası.
pub fn yerel_http_url_mi(adres: &str) -> bool {
    let Ok(u) = url::Url::parse(adres) else {
        return false;
    };
    if u.scheme() != "http" || !u.username().is_empty() || u.password().is_some() {
        return false;
    }
    match u.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain(d)) => {
            let d = d.to_ascii_lowercase();
            d == "localhost" || d == "127.0.0.1" || d == "::1"
        }
        None => false,
    }
}

/// İndirme URL'si: HTTPS (ya da yerel test ise loopback HTTP).
pub fn indirme_url_guvenli(adres: &str) -> bool {
    url_https_guvenli(adres) || yerel_http_url_mi(adres)
}

/// Zip/arşiv içi göreli yolu güvenle çöz. Mutlak yol, sürücü, `:`, NUL,
/// `.` / `..` ve boş bileşenler reddedilir. Dönüş: normalize göreli PathBuf.
pub fn guvenli_goreli_yol(rel: &str) -> Option<PathBuf> {
    if rel.is_empty() || rel.contains('\0') || rel.contains(':') {
        return None;
    }
    let norm = rel.replace('\\', "/");
    if norm.starts_with('/') {
        return None;
    }
    let mut out = PathBuf::new();
    for parca in norm.split('/') {
        if parca.is_empty() || parca == "." || parca == ".." {
            return None;
        }
        if parca.ends_with('.') || parca.ends_with(' ') {
            return None;
        }
        let buyuk = parca.to_ascii_uppercase();
        let govde = buyuk.split('.').next().unwrap_or("");
        if matches!(
            govde,
            "CON" | "PRN" | "AUX" | "NUL"
                | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9"
                | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
        ) {
            return None;
        }
        out.push(parca);
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Tek dosya adı (klasör ayırıcı/özel karakter içermeyen) güvenli mi?
pub fn guvenli_dosya_adi(ad: &str) -> Option<String> {
    let p = guvenli_goreli_yol(ad)?;
    if p.components().count() != 1 {
        return None;
    }
    Some(ad.to_string())
}

/// Tek seferlik paylaşılan HTTP client (pool'lu, hızlı).
pub fn http_client() -> reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            let politika = reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= 8 {
                    return attempt.error("çok fazla yönlendirme");
                }
                let ilk_yerel = attempt
                    .previous()
                    .first()
                    .map(|u| yerel_http_url_mi(u.as_str()))
                    .unwrap_or(false);
                let hedef = attempt.url().as_str();
                if url_https_guvenli(hedef) || (ilk_yerel && yerel_http_url_mi(hedef)) {
                    attempt.follow()
                } else {
                    attempt.error("güvensiz yönlendirme")
                }
            });
            reqwest::Client::builder()
                .user_agent("YIKIMLient/0.2 (+https://github.com/YKSAMI1)")
                .pool_max_idle_per_host(12)
                .tcp_nodelay(true)
                .redirect(politika)
                // Bağlantı kurulumu 10 sn'yi geçmesin (api çağrıları sonsuz asılmasın).
                // Toplam timeout KOYMADIK — büyük dosya indirmeleri kesilmesin.
                .connect_timeout(std::time::Duration::from_secs(10))
                .build()
                .expect("http client")
        })
        .clone()
}

#[cfg(test)]
mod testler {
    use super::*;

    /// Öncelik koruması YÜKSELTEBİLİR ve her zaman GERİ ALIR (arkaplanda
    /// yüksek öncelikli süreç kalırsa oyun açıkken sistemi yorar).
    #[test]
    fn oncelik_korumasi_geri_alir() {
        {
            let _korum = OncelikMuafiyeti::yukselt();
            // Eşzamanlı iki koruma da çalışır (kurulum üst üste başlarsa).
            let _ikincil = OncelikMuafiyeti::yukselt();
        }
        // Koruma düşürüldü: süreç önceliği normale dönmüş olmalı.
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Threading::{
                GetCurrentProcess, GetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS,
                HIGH_PRIORITY_CLASS,
            };
            let simdi = unsafe { GetPriorityClass(GetCurrentProcess()) };
            // ABOVE_NORMAL/HIGH/REALTIME'ta başladıysak dokunmadık → o değer
            // korunur; normal başladıysak normale dönmüşüz. İkisi de kabul.
            assert!(
                simdi == 0 || simdi < ABOVE_NORMAL_PRIORITY_CLASS || simdi == HIGH_PRIORITY_CLASS,
                "öncelik geri alınamadı: {simdi}"
            );
        }
    }

    /// İkiz kardeş: guard düşürmede `yukselt_bare` + elle geri alma.
    #[test]
    fn oncelik_bare_geri_alir() {
        let onceki = OncelikMuafiyeti::yukselt_bare();
        #[cfg(windows)]
        if let Some(sinif) = onceki {
            use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetPriorityClass};
            unsafe {
                let _ = SetPriorityClass(GetCurrentProcess(), sinif);
            }
        }
    }

    /// Eşzamanlılık önerisi her zaman 4-12 aralığında (arkaplanda soket
    /// taşmasını engelleyen kilit).
    #[test]
    fn oneri_concurrency_dengeli() {
        let n = oneri_concurrency();
        assert!(n >= 4 && n <= 12, "concurrency bandı dışına çıktı: {n}");
    }
}
