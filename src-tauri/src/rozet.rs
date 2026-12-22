//! ROZET (isim başı logosu) — launcher tarafı.
//!
//! Modun okuduğu tek şey `.yikim/rozet.png` (8×8 ARGB) + presence sunucusu:
//!   1) Launcher'da çizilen logo TÜM kurulumların `.yikim/rozet.png` dosyasına
//!      yazılır → oyun açılınca mod onu kendi rozet glifine basar (yeniden
//!      başlatma bile gerekmez, heartbeat her 30 sn'de yeniden uygular).
//!   2) Aynı PNG presence sunucusuna yüklenir → aynı sunucudaki diğer
//!      YIKIMLient oyuncuları da o çizimi görür.
//!   3) Beyaz liste (izinli isimler) sunucuya yazılır; izni geri alınan
//!      oyuncunun çizimi sunucudan düşer.
//!
//! Tek doğruluk kaynağı launcher'dır: mod yalnızca okur, hiçbir isim
//! kendiliğinden listeye giremez.

use base64::Engine as _;
use image::ImageEncoder as _;

/// Rozet kanvası 8×8 — modun glif dokusuyla birebir aynı.
pub const BOY: u32 = 8;

/// Rozet KAYDET uc noktası (tek adres politikası — kodda sabit adres YOK).
/// `None` = iletişim kapalı: sunucuya hiç istek atılmaz.
///
/// v1.40: eski `presence` ucu Worker'dan kaldırıldığı için rozet artık
/// `/social/rozet/kaydet` ucuna yazılır (jetonlu). Mod bu çizimi GLOBAL
/// listeden çeker → sunucunun eklentisi olmasa da her sunucuda görünür.
pub fn ucak(cfg: &crate::config::YikimConfig) -> Option<String> {
    crate::iletisim::api_adresi(cfg).map(|b| format!("{b}/social/rozet/kaydet"))
}

/// Atölye izin listesi ucu (eski presence "izinler" alanının yeni yeri).
pub fn izin_ucagi(cfg: &crate::config::YikimConfig) -> Option<String> {
    crate::iletisim::api_adresi(cfg).map(|b| format!("{b}/social/rozet/izin"))
}

/// Verilen ucun YOLUNU cikar (`https://host/social/rozet/kaydet` -> `/social/rozet/kaydet`).
fn ucak_yolu(ucak: Option<&str>, varsayilan: &str) -> String {
    if let Some(u) = ucak {
        if let Some(pos) = u.find("://") {
            let rest = &u[pos + 3..];
            if let Some(slash) = rest.find('/') {
                let yol = rest[slash..].trim_end_matches('/');
                if !yol.is_empty() {
                    return yol.to_string();
                }
            }
        }
    }
    varsayilan.to_string()
}

/// Ayni ucu TUM iletisim adreslerine gore ver (birincil Worker kapaliysa
/// diger 5 Cloudflare Worker'ina sirayla duser). Hic adres yoksa bos dizi.
fn ucak_adresleri(ucak: Option<&str>, varsayilan_yol: &str) -> Vec<String> {
    let yol = ucak_yolu(ucak, varsayilan_yol);
    let cfg = crate::config::YikimConfig::load_or_default();
    let mut liste: Vec<String> = crate::iletisim::api_adresleri(&cfg)
        .into_iter()
        .map(|b| format!("{b}{yol}"))
        .collect();
    // YEDEK ZİNCİR: launcher ayarında tek adres olsa bile gömülü 6 Worker
    // adresi de denenir (biri devre dışıysa rozet yüklemesi/roster okumasi
    // yine çalışsın). Aynı adres iki kez eklenmez.
    for b in crate::guvenlik_api::api_adresleri() {
        let adres = format!("{b}{yol}");
        if !liste.contains(&adres) {
            liste.push(adres);
        }
    }
    if liste.is_empty() {
        if let Some(u) = ucak {
            liste.push(u.to_string());
        }
    }
    liste
}

/// "#rrggbb" / "rrggbb" / "" (boş piksel) listesini 8×8 PNG'ye çevir.
pub fn pikselleri_png(pikseller: &[String]) -> Result<Vec<u8>, String> {
    if pikseller.len() != (BOY * BOY) as usize {
        return Err(format!("64 piksel bekleniyordu, {} geldi", pikseller.len()));
    }
    let mut resim = image::RgbaImage::new(BOY, BOY);
    for (i, ham) in pikseller.iter().enumerate() {
        let (x, y) = ((i as u32) % BOY, (i as u32) / BOY);
        let metin = ham.trim().trim_start_matches('#');
        if metin.is_empty() {
            resim.put_pixel(x, y, image::Rgba([0, 0, 0, 0]));
            continue;
        }
        if metin.len() != 6 {
            return Err(format!("geçersiz renk: {ham}"));
        }
        let oku = |s: &str| u8::from_str_radix(s, 16).map_err(|_| format!("geçersiz renk: {ham}"));
        let r = oku(&metin[0..2])?;
        let g = oku(&metin[2..4])?;
        let b = oku(&metin[4..6])?;
        resim.put_pixel(x, y, image::Rgba([r, g, b, 255]));
    }
    let mut cikti: Vec<u8> = Vec::new();
    image::codecs::png::PngEncoder::new(&mut cikti)
        .write_image(resim.as_raw(), BOY, BOY, image::ExtendedColorType::Rgba8)
        .map_err(|e| format!("png yazılamadı: {e}"))?;
    Ok(cikti)
}

/// Aynı 64 rengi presence sunucusunun `"x"` alanı için HAM RGBA base64'e çevir.
///
/// Neden PNG değil: PNG'yi oyun tarafında çözen API platforma göre kanal
/// sırasını (ABGR/ARGB) farklı yorumlayabiliyordu ve kırmızı↔mavi takas
/// ediliyordu — turuncu kalp karşı tarafta MAVİ çıkıyordu. Ham baytta
/// yorum yoktur: bayt sırası protokolün parçasıdır (R,G,B,A).
pub fn pikselleri_px(pikseller: &[String]) -> Result<String, String> {
    if pikseller.len() != (BOY * BOY) as usize {
        return Err(format!("64 piksel bekleniyordu, {} geldi", pikseller.len()));
    }
    let mut bayt = Vec::with_capacity((BOY * BOY * 4) as usize);
    for ham in pikseller {
        let metin = ham.trim().trim_start_matches('#');
        if metin.is_empty() {
            bayt.extend_from_slice(&[0, 0, 0, 0]);
            continue;
        }
        if metin.len() != 6 {
            return Err(format!("geçersiz renk: {ham}"));
        }
        let oku = |s: &str| u8::from_str_radix(s, 16).map_err(|_| format!("geçersiz renk: {ham}"));
        bayt.extend_from_slice(&[oku(&metin[0..2])?, oku(&metin[2..4])?, oku(&metin[4..6])?, 255]);
    }
    Ok(base64::engine::general_purpose::STANDARD.encode(bayt))
}

/// Launcher'ın kendi ana kopyası: uygulama klasöründe `rozet.png`.
///
/// Kurulum sayısı 0 olsa bile çizim burada durur → editör her açılışta
/// çizimi geri yükler ve sonradan oluşturulan kurulumlara da dağıtılır.
pub fn ana_yol() -> std::path::PathBuf {
    crate::core::app_dir().join("rozet.png")
}

/// Kurulumun `.yikim` klasörü (modun okuduğu yer).
pub fn kurulum_yolu(inst: &crate::instances::Instance) -> std::path::PathBuf {
    inst.dir().join(".yikim").join("rozet.png")
}

/// ANA kopyayı bir kurulumun `.yikim/rozet.png`'sine taşı (kurulum yeni
/// açıldıysa rozeti yoktu — kök neden buydu: eskiden rozet yalnızca
/// çizim ANINDA var olan kurulumlara yazılıyordu; sonradan açılan mod
/// paketleri rozeti hiç görmezdi). Şimdi her kurulum başlatmada/ilk
/// açılışta ana kopyadan doğrulanır — "ilk pakette görünüyor, yeni
/// pakette görünmüyor" sorunu kökten biter.
/// Dönen: true → dosya yazıldı/doğrulandı.
pub fn kuruluma_dogrula(inst_dir: &std::path::Path) -> bool {
    let ana = ana_yol();
    if !ana.is_file() {
        return false; // kullanıcı rozet çizmemiş — standart Y
    }
    let hedef = inst_dir.join(".yikim").join("rozet.png");
    let kaynak = match std::fs::read(&ana) {
        Ok(b) => b,
        Err(_) => return false,
    };
    // aynı içerikse yazma (gereksiz disk yazımı + mtime değişimi yok)
    if let Ok(mevcut) = std::fs::read(&hedef) {
        if mevcut == kaynak {
            return false;
        }
    }
    let _ = std::fs::create_dir_all(inst_dir.join(".yikim"));
    std::fs::write(&hedef, &kaynak).is_ok()
}

/// PNG'yi ana kopyaya + tüm kurulumların `.yikim/rozet.png` dosyasına yaz.
/// Dönen sayı: yazılan yer adedi (ana kopya dahil; kurulum yoksa 1).
pub fn tum_kurulumlara_yaz(png: &[u8]) -> usize {
    let mut sayi = 0usize;
    if std::fs::write(ana_yol(), png).is_ok() {
        sayi += 1;
    }
    for inst in crate::instances::list() {
        let dir = inst.dir().join(".yikim");
        if std::fs::create_dir_all(&dir).is_err() {
            continue;
        }
        if std::fs::write(dir.join("rozet.png"), png).is_ok() {
            sayi += 1;
        }
    }
    sayi
}

/// Ana kopyayı ve tüm kurulumlardaki rozet dosyasını sil (standart Y'ye dön).
pub fn tum_kurulumlardan_sil() -> usize {
    let mut sayi = 0usize;
    if std::fs::remove_file(ana_yol()).is_ok() {
        sayi += 1;
    }
    for inst in crate::instances::list() {
        if std::fs::remove_file(kurulum_yolu(&inst)).is_ok() {
            sayi += 1;
        }
    }
    sayi
}

fn png_oku(yol: &std::path::Path) -> Option<Vec<String>> {
    let img = image::open(yol).ok()?.to_rgba8();
    if img.width() != BOY || img.height() != BOY {
        return None;
    }
    let mut out = Vec::with_capacity(64);
    for y in 0..BOY {
        for x in 0..BOY {
            let p = img.get_pixel(x, y);
            out.push(if p[3] < 8 {
                String::new()
            } else {
                format!("#{:02x}{:02x}{:02x}", p[0], p[1], p[2])
            });
        }
    }
    Some(out)
}

/// Kayıtlı rozeti oku: önce ana kopya, sonra kurulumlar. 64 renk döner.
pub fn yerel_rozet() -> Option<Vec<String>> {
    if let Some(pikseller) = png_oku(&ana_yol()) {
        return Some(pikseller);
    }
    for inst in crate::instances::list() {
        if let Some(pikseller) = png_oku(&kurulum_yolu(&inst)) {
            return Some(pikseller);
        }
    }
    None
}

/// Çizimi GLOBAL rozet deposuna yükle (jetonlu).
///
/// `n` ŞART: sunucu çizimi hesap adıyla eşleştirir (roster'da "kimin logosu"
/// bilgisi bu ad üzerinden gider). `u` yalnız geri uyumluluk için gönderilir;
/// yeni uç kimliği Bearer jetonun UUID'sinden alır — başkasının rozeti
/// yazılamaz.
///
/// Jeton/iletişim yoksa sessizce `Ok(())` döner — yerel rozet yine geçerlidir
/// ve hiçbir istek atılmaz.
pub async fn sunucuya_yukle(
    png: &[u8],
    px: &str,
    uuid: &str,
    isim: &str,
    ucak: Option<&str>,
) -> Result<(), String> {
    let ucaklar = ucak_adresleri(ucak, "/social/rozet/kaydet");
    if ucaklar.is_empty() {
        return Ok(()); // iletişim kapalı: sunucuya hiç istek atılmaz
    }
    if uuid.trim().is_empty() {
        return Err("hesap uuid yok".into());
    }
    let Some(jeton) = crate::iletisim::jeton_hazirla().await else {
        return Ok(()); // oturum yok: rozet yerel kalır, istek atılmaz
    };
    // `x`: ham RGBA (yeni istemciler), `png`: eski istemciler için yedek.
    let govde = serde_json::json!({
        "u": uuid.trim(),
        "n": isim.trim(),
        "x": px,
        "png": base64::engine::general_purpose::STANDARD.encode(png),
    });
    let mut son_hata: Option<String> = None;
    for adres in ucaklar {
        let yanit = crate::core::http_client()
            .post(&adres)
            .bearer_auth(&jeton)
            .json(&govde)
            .timeout(std::time::Duration::from_secs(8))
            .send()
            .await
            .map_err(|e| format!("sunucuya ulaşılamadı: {e}"));
        match yanit {
            Ok(r) => {
                if r.status().is_success() {
                    return Ok(());
                }
                son_hata = Some(format!("sunucu {} döndü", r.status()));
            }
            Err(e) => son_hata = Some(e),
        }
    }
    Err(son_hata.unwrap_or_else(|| "sunucuya ulaşılamadı".into()))
}

/// Rozeti GLOBAL roster'dan kaldır (jetonlu): {"sil": true}.
pub async fn sunucudan_sil(uuid: &str, ucak: Option<&str>) -> Result<(), String> {
    let ucaklar = ucak_adresleri(ucak, "/social/rozet/kaydet");
    if ucaklar.is_empty() {
        return Ok(()); // iletişim kapalı: sunucuya hiç istek atılmaz
    }
    let Some(jeton) = crate::iletisim::jeton_hazirla().await else {
        return Ok(()); // oturum yok: sunucuya istek atılmaz
    };
    let govde = serde_json::json!({ "u": uuid.trim(), "sil": true });
    let mut son_hata: Option<String> = None;
    for adres in ucaklar {
        let yanit = crate::core::http_client()
            .post(&adres)
            .bearer_auth(&jeton)
            .json(&govde)
            .timeout(std::time::Duration::from_secs(8))
            .send()
            .await
            .map_err(|e| format!("sunucuya ulaşılamadı: {e}"));
        match yanit {
            Ok(r) => {
                if r.status().is_success() {
                    return Ok(());
                }
                son_hata = Some(format!("sunucu {} döndü", r.status()));
            }
            Err(e) => son_hata = Some(e),
        }
    }
    Err(son_hata.unwrap_or_else(|| "sunucuya ulaşılamadı".into()))
}

/// Sunucudaki izin listesini oku (jetonlu GET) → "izinler" dizisi.
///
/// Neden gerekli: izin listesi sahibin launcher'ında tutulur; başka bir
/// oyuncunun launcher'ı bu listeyi bilmediği için "kendi rozetini çizebilir"
/// düğmesi ona hiç görünmüyordu. Artık yetki sunucudan okunur.
pub async fn izin_listesi_oku(
    uuid: &str,
    isim: &str,
    ucak: Option<&str>,
) -> Result<Vec<String>, String> {
    let _ = (uuid, isim); // kimlik jetonun içinde
    let ucaklar = ucak_adresleri(ucak, "/social/rozet/izin");
    if ucaklar.is_empty() {
        return Err("iletisim kapali".into());
    }
    let jeton = crate::iletisim::jeton_hazirla()
        .await
        .ok_or_else(|| "oturum yok".to_string())?;
    let mut son_hata: Option<String> = None;
    for adres in ucaklar {
        let yanit = crate::core::http_client()
            .get(&adres)
            .bearer_auth(&jeton)
            .timeout(std::time::Duration::from_secs(8))
            .send()
            .await
            .map_err(|e| format!("sunucuya ulaşılamadı: {e}"));
        match yanit {
            Ok(r) if r.status().is_success() => {
                let metin = r.text().await.map_err(|e| format!("yanıt okunamadı: {e}"))?;
                let js: serde_json::Value =
                    serde_json::from_str(&metin).map_err(|e| format!("yanıt bozuk: {e}"))?;
                return Ok(js
                    .get("izinler")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default());
            }
            Ok(r) => son_hata = Some(format!("sunucu {} döndü", r.status())),
            Err(e) => son_hata = Some(e),
        }
    }
    Err(son_hata.unwrap_or_else(|| "sunucuya ulaşılamadı".into()))
}

/// Beyaz listeyi sunucuya yaz (jetonlu POST): {"izinler": ["isim", ...]}.
pub async fn izin_listesi_yaz(
    isimler: &[String],
    ucak: Option<&str>,
) -> Result<(), String> {
    let ucaklar = ucak_adresleri(ucak, "/social/rozet/izin");
    if ucaklar.is_empty() {
        return Ok(()); // iletişim kapalı: yazılacak sunucu yok
    }
    let temiz: Vec<String> = isimler
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s.chars().count() <= 32)
        .collect();
    let Some(jeton) = crate::iletisim::jeton_hazirla().await else {
        return Ok(()); // oturum yok: istek atılmaz
    };
    let govde = serde_json::json!({ "izinler": temiz });
    let mut son_hata: Option<String> = None;
    for adres in ucaklar {
        let yanit = crate::core::http_client()
            .post(&adres)
            .bearer_auth(&jeton)
            .json(&govde)
            .timeout(std::time::Duration::from_secs(8))
            .send()
            .await
            .map_err(|e| format!("sunucuya ulaşılamadı: {e}"));
        match yanit {
            Ok(r) => {
                if r.status().is_success() {
                    return Ok(());
                }
                son_hata = Some(format!("sunucu {} döndü", r.status()));
            }
            Err(e) => son_hata = Some(e),
        }
    }
    Err(son_hata.unwrap_or_else(|| "sunucuya ulaşılamadı".into()))
}
