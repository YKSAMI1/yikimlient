// İLETİŞİM KATMANI — tek kapı adresi + oyun/launcher arası dosya köprüsü.
//
// Kural (tasarım §4): kodda hiçbir adres sabit DEĞİLDİR. Adres yalnız:
//   1) launcher ayarı `iletisim_url`
//   2) yoksa `presence_url` (eski kozmetik adresi — geri uyumluluk)
// Üçüncisi de boşsa iletişim KAPALIDIR: hiçbir istek kurulmaz, hata gösterilmez.

use crate::config::YikimConfig;

/// İletişim uç noktaları — sırayla denenecek adresler.
///
/// `iletisim_url` artık BİRDEN ÇOK adres taşıyabilir: satır ya da virgülle
/// ayrılmış liste (6 Cloudflare hesabı → 6 Worker). İlk adres birincil,
/// hata verince sıradaki denenir. Hiçbiri yoksa `presence_url` (eski ayar).
pub fn api_adresleri(cfg: &YikimConfig) -> Vec<String> {
    let mut liste: Vec<String> = Vec::new();
    for kaynak in [cfg.iletisim_url.as_deref(), cfg.presence_url.as_deref()]
        .into_iter()
        .flatten()
    {
        for ham in kaynak.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
            let u = ham.trim();
            if !(u.starts_with("http://") || u.starts_with("https://")) {
                continue;
            }
            // Launcher adresi PRESENCE ucu olarak yazabilir (…/presence). API
            // tabanı ise sonuna `/api/iletisim/...` ekler; sondaki `/presence`
            // bırakılırsa `…/presence/api/iletisim/...` gibi geçersiz yol çıkar.
            let mut taban = u.trim_end_matches('/');
            if let Some(kok) = taban.strip_suffix("/presence") {
                taban = kok.trim_end_matches('/');
            }
            let temiz = taban.to_string();
            if !temiz.is_empty() && !liste.contains(&temiz) {
                liste.push(temiz);
            }
        }
        if !liste.is_empty() {
            return liste; // iletisim_url doluysa presence_url'a düşülmez
        }
    }
    liste
}

/// İletişim uç noktası (birincil). Öncelik: `iletisim_url` → `presence_url`.
/// İkisi de boş/geçersizse `None` (özellik kapalı).
pub fn api_adresi(cfg: &YikimConfig) -> Option<String> {
    api_adresleri(cfg).into_iter().next()
}

/// Presence (kozmetik/rozet) uç noktası. `presence_url` tam yol olarak
/// korunur (geri uyumluluk); yoksa `iletisim_url` tabanına `/presence`
/// eklenir. İkisi de yoksa `None` — hiç istek kurulmaz, hata gösterilmez.
pub fn presence_ucak(cfg: &YikimConfig) -> Option<String> {
    match cfg.presence_url.as_deref().map(str::trim) {
        Some(u) if u.starts_with("http://") || u.starts_with("https://") => {
            Some(u.trim_end_matches('/').to_string())
        }
        _ => api_adresi(cfg).map(|b| format!("{b}/presence")),
    }
}

#[cfg(test)]
mod test {
    use super::*;

    /// /social/snapshot yanitini launcher modeline cevirmek: arayuzun
    /// kullandigi alanlar (arkadaslar, davetler, parti, grup) dogru okunmali.
    /// Yanitta TUM alanlar varsayilan degerle tamamlanir; eksik alan hata
    /// VERMEZ (bos deger) — boylece sunucu yeni alan eklediginde launcher
    /// kapanmaz.
    #[test]
    fn sosyal_anlik_yaniti_ayristirilir() {
        let yanit = serde_json::json!({
            "aktif": "aaa",
            "arkadaslar": [{
                "uuid": "bbb", "ad": "Ayse", "cevrimici": true,
                "okunmamis": true, "son": "sifreli-govde"
            }],
            "bekleyenler": [{ "uuid": "ccc", "ad": "Can" }],
            "engeller": [],
            "susturulanlar": [],
            "sohbetler": { "bbb": [{ "id": 1, "gonderen": "bbb", "icerik": "x", "zaman": 1 }] },
            "parti": {
                "var": true, "parti": "p1", "kod": "AB12", "kanal": "parti:p1",
                "lider": "aaa", "liderMi": true, "dunyaAdres": "1.2.3.4:25565",
                "uyeler": [{ "uuid": "aaa", "ad": "Ben", "onay": 1 }],
                "davetler": [{ "parti": "p2", "kod": "CD34", "gonderen": "ddd", "gonderenAd": "Deniz" }],
                "mesajlar": []
            },
            "grup": {
                "gruplar": [{ "id": "g1", "ad": "Ek1", "sahibi": "aaa", "kod": "GR01" }],
                "davetler": [],
                "secili": "g1", "kanalSecili": "genel", "liderMi": true,
                "kanallar": [{ "id": "genel", "ad": "Genel" }],
                "uyeler": [], "mesajlar": []
            },
            "dunya": { "adres": "1.2.3.4", "lider": "aaa" }
        });
        let anlik: SosyalAnlik = serde_json::from_value(yanit).expect("yanit ayrıştirilamadi");

        assert_eq!(anlik.aktif, "aaa");
        let ark = &anlik.arkadaslar[0];
        assert_eq!(ark.uuid, "bbb");
        assert_eq!(ark.ad, "Ayse");
        assert!(ark.cevrimici);
        assert!(ark.okunmamis);
        assert_eq!(ark.son, "sifreli-govde");
        assert_eq!(anlik.bekleyenler.len(), 1);
        assert_eq!(anlik.bekleyenler[0].ad, "Can");
        assert!(anlik.parti.var);
        assert_eq!(anlik.parti.kod, "AB12");
        assert_eq!(anlik.parti.uyeler.as_array().map(|a| a.len()), Some(1));
        assert_eq!(anlik.parti.davetler[0].gonderen_ad, "Deniz");
        assert_eq!(anlik.grup.gruplar.len(), 1);
        assert_eq!(anlik.grup.secili, "g1");
        assert_eq!(anlik.grup.kanal_secili, "genel");
        assert!(anlik.grup.lider_mi);
        assert_eq!(anlik.dunya.adres, "1.2.3.4");
    }

    /// Bos / eksik yanit (onceki uclarin 404 govdesi gibi) hata degil,
    /// bos liste uretir — arayuz "kapali" penceresine duser.
    #[test]
    fn sosyal_anlik_eksik_alanlarla_acilir() {
        let anlik: SosyalAnlik = serde_json::from_value(serde_json::json!({})).expect("acilmali");
        assert!(anlik.aktif.is_empty());
        assert!(anlik.arkadaslar.is_empty());
        assert!(anlik.parti.davetler.is_empty());
        assert!(anlik.grup.gruplar.is_empty());
    }

    #[test]
    fn presence_adresi_bosken_hic_istek_atilmaz() {
        let mut cfg = YikimConfig::default();
        // Varsayılan yapılandırmada iletişim adresi AÇIKTır; bu test "adres
        // yoksa hiçbir uç kurulmaz" davranışını sınar (tasarım §4).
        cfg.iletisim_url = None;
        cfg.presence_url = None;
        assert!(presence_ucak(&cfg).is_none());
    }

    #[test]
    fn presence_url_tam_yol_korunur() {
        let mut cfg = YikimConfig::default();
        cfg.presence_url = Some("http://vds:8787/presence".into());
        assert_eq!(
            presence_ucak(&cfg),
            Some("http://vds:8787/presence".into())
        );
    }

    #[test]
    fn iletisim_url_presence_yolu_eklenir() {
        let mut cfg = YikimConfig::default();
        cfg.iletisim_url = Some("https://kapim.example.com/".into());
        assert_eq!(
            presence_ucak(&cfg),
            Some("https://kapim.example.com/presence".into())
        );
    }

    #[test]
    fn adres_bosken_hic_bir_istek_kurulmaz() {
        let mut cfg = YikimConfig::default();
        cfg.iletisim_url = None;
        cfg.presence_url = None;
        assert!(api_adresi(&cfg).is_none());
    }

    #[test]
    fn adres_http_degilse_reddedilir() {
        let mut cfg = YikimConfig::default();
        cfg.iletisim_url = Some("javascript:alert(1)".into());
        assert!(api_adresi(&cfg).is_none());
    }

    #[test]
    fn iletisim_url_presence_url_dan_oncelee() {
        let mut cfg = YikimConfig::default();
        cfg.iletisim_url = Some("https://kapim.example.com".into());
        cfg.presence_url = Some("https://presence.example.com".into());
        assert_eq!(api_adresi(&cfg), Some("https://kapim.example.com".into()));
    }

    #[test]
    fn presence_url_eski_ayar_olarak_calisir() {
        let mut cfg = YikimConfig::default();
        cfg.iletisim_url = None;
        cfg.presence_url = Some(" https://presence.example.com/ ".into());
        assert_eq!(api_adresi(&cfg), Some("https://presence.example.com".into()));
    }

    #[test]
    fn iletisim_url_presence_son_eki_api_tabanindan_kirpilir() {
        let mut cfg = YikimConfig::default();
        cfg.iletisim_url = Some("https://kapim.example.com/presence".into());
        assert_eq!(api_adresi(&cfg), Some("https://kapim.example.com".into()));
        // aynı ayarla presence ucu ÇİFT `/presence` üretmez
        assert_eq!(
            presence_ucak(&cfg),
            Some("https://kapim.example.com/presence".into())
        );
    }
}
/// Oturum jtonunu modun okudugu `.yikim/oturum.json` dosyasina yaz.
/// Yazilan alanlar: jeton, bitis (ms epoch), ad.
fn orijinal_parola_yolu() -> std::path::PathBuf {
    crate::guvenlik::guvenlik_dir().join("orijinal-parola.json")
}

/// Orijinal hesap ismiyle cracked giris icin dogrulanmis YIKIMLient parola
/// ozeti (hesap kimligi -> parola_hash). Duz parola saklanmaz.
pub fn orijinal_parola_oku(hesap_id: &str) -> Option<String> {
    let metin = crate::guvenlik::gizli_oku("orijinal-parola.json")?;
    let v: serde_json::Value = serde_json::from_str(&metin).ok()?;
    v.get(hesap_id)?.as_str().map(|s| s.to_string())
}

pub fn orijinal_parola_yaz(hesap_id: &str, hash: &str) {
    let mut v: serde_json::Map<String, serde_json::Value> =
        crate::guvenlik::gizli_oku("orijinal-parola.json")
            .and_then(|m| serde_json::from_str(&m).ok())
            .unwrap_or_default();
    v.insert(hesap_id.to_string(), serde_json::Value::String(hash.to_string()));
    if let Ok(metin) = serde_json::to_string(&v) {
        crate::guvenlik::gizli_yaz("orijinal-parola.json", &metin);
    }
}

pub fn orijinal_parola_sil(hesap_id: &str) {
    let Some(metin) = crate::guvenlik::gizli_oku("orijinal-parola.json") else { return };
    let Ok(mut v) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&metin) else {
        return;
    };
    if v.remove(hesap_id).is_some() {
        if let Ok(yeni) = serde_json::to_string(&v) {
            crate::guvenlik::gizli_yaz("orijinal-parola.json", &yeni);
        }
    }
}

/// Hesaba ait YIKIMLient parola özetinin güvenli deposu (hesap kimliği -> hash).
/// Microsoft hesapta da cracked hesapta da giriş/şifre kurma sonrası saklanır;
/// böylece yeni cihazda veya cihaz bağı düştüğünde oturum kanıtı kaybolmaz.
pub fn hesap_parola_hash_oku(hesap_id: &str) -> Option<String> {
    let metin = crate::guvenlik::gizli_oku("hesap-parola.json")?;
    let v: serde_json::Value = serde_json::from_str(&metin).ok()?;
    v.get(hesap_id)?.as_str().map(|s| s.to_string())
}

pub fn hesap_parola_hash_yaz(hesap_id: &str, hash: &str) {
    let hash = hash.trim();
    if hesap_id.trim().is_empty() || hash.is_empty() {
        return;
    }
    let mut v: serde_json::Map<String, serde_json::Value> =
        crate::guvenlik::gizli_oku("hesap-parola.json")
            .and_then(|m| serde_json::from_str(&m).ok())
            .unwrap_or_default();
    v.insert(hesap_id.to_string(), serde_json::Value::String(hash.to_string()));
    if let Ok(metin) = serde_json::to_string(&v) {
        crate::guvenlik::gizli_yaz("hesap-parola.json", &metin);
    }
}

pub fn hesap_parola_hash_sil(hesap_id: &str) {
    let Some(metin) = crate::guvenlik::gizli_oku("hesap-parola.json") else { return };
    let Ok(mut v) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&metin) else {
        return;
    };
    if v.remove(hesap_id).is_some() {
        if let Ok(yeni) = serde_json::to_string(&v) {
            crate::guvenlik::gizli_yaz("hesap-parola.json", &yeni);
        }
    }
}

/// Orijinal hesap ismiyle cracked giris yapan hesabin dogrulandigi orijinal
/// (ms:) hesabin güvenlik anahtari. Baglanti/rol sorgulari bu anahtarla
/// yapilir; boylece sifreyle giris yaptiktan sonra `/bagla` tekrar istenmez.
fn orijinal_anahtar_yolu() -> std::path::PathBuf {
    crate::guvenlik::guvenlik_dir().join("orijinal-anahtar.json")
}

pub fn orijinal_anahtar_oku(hesap_id: &str) -> Option<String> {
    let metin = crate::guvenlik::gizli_oku("orijinal-anahtar.json")?;
    let v: serde_json::Value = serde_json::from_str(&metin).ok()?;
    let s = v.get(hesap_id)?.as_str()?.trim();
    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

pub fn orijinal_anahtar_yaz(hesap_id: &str, anahtar: &str) {
    let anahtar = anahtar.trim();
    if hesap_id.trim().is_empty() || anahtar.is_empty() {
        return;
    }
    let mut v: serde_json::Map<String, serde_json::Value> =
        crate::guvenlik::gizli_oku("orijinal-anahtar.json")
            .and_then(|m| serde_json::from_str(&m).ok())
            .unwrap_or_default();
    v.insert(hesap_id.to_string(), serde_json::Value::String(anahtar.to_string()));
    if let Ok(metin) = serde_json::to_string(&v) {
        crate::guvenlik::gizli_yaz("orijinal-anahtar.json", &metin);
    }
}

pub fn orijinal_anahtar_sil(hesap_id: &str) {
    let Some(metin) = crate::guvenlik::gizli_oku("orijinal-anahtar.json") else { return };
    let Ok(mut v) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&metin) else {
        return;
    };
    if v.remove(hesap_id).is_some() {
        if let Ok(yeni) = serde_json::to_string(&v) {
            crate::guvenlik::gizli_yaz("orijinal-anahtar.json", &yeni);
        }
    }
}

/// Anahtar eslemesi icin normal bicim: kucuk harf, tireler atilir.
fn anahtar_normal(anahtar: &str) -> String {
    anahtar.trim().replace('-', "").to_lowercase()
}

/// Microsoft hesabinin daha once dogrulanmis YIKIMLient parola ozeti.
///
/// YKSAMI1 gibi MS hesaplarinda parola kaniti bazen orijinal isimle cracked
/// giris yapilirken `orijinal-parola.json` icine offline hesap kimligi
/// (`offline:...`) altinda yazilir; `orijinal-anahtar.json` ise o kimligi
/// `ms:<uuid>` ile esler. Worker Mojang profil dogrulamasini yapamadigi
/// durumda (ornek: Cloudflare cikis IP'sine 403) bu ozetle `parola_hash`
/// kanitini kabul eder. Dogrudan `ms:` kimligi altinda kayit varsa o once
/// kullanilir.
pub fn ms_parola_ozeti_oku(hesap_id: &str, hesap_uuid: &str) -> Option<String> {
    if let Some(h) = orijinal_parola_oku(hesap_id) {
        return Some(h);
    }
    if let Some(h) = hesap_parola_hash_oku(hesap_id) {
        return Some(h);
    }
    let uuid = if hesap_uuid.trim().is_empty() {
        hesap_id.trim_start_matches("ms:")
    } else {
        hesap_uuid
    };
    let hedef = format!("ms:{}", anahtar_normal(uuid));
    let metin = crate::guvenlik::gizli_oku("orijinal-anahtar.json")?;
    let v: serde_json::Value = serde_json::from_str(&metin).ok()?;
    let harita = v.as_object()?;
    for (offline_id, deger) in harita {
        let Some(anahtar) = deger.as_str() else { continue };
        if anahtar_normal(anahtar) == hedef {
            if let Some(h) = orijinal_parola_oku(offline_id) {
                return Some(h);
            }
        }
    }
    None
}

pub fn oturum_yaz(
    dizin: &std::path::Path,
    jeton: &str,
    bitis_ms: i64,
    ad: &str,
    oyuncu: &str,
) -> Result<(), String> {
    std::fs::create_dir_all(dizin).map_err(|e| e.to_string())?;
    // `oyuncu`: bu jetonun yazildigi oyun hesabinin kendi UUID'si. Orijinal
    // hesap ismiyle cracked giriste jeton ORIJINAL hesabin UUID'sini tasir;
    // mod bu alan sayesinde jetonun aktif hesapla eslestigini dogrular.
    let govde = serde_json::json!({
        "jeton": jeton,
        "bitis": bitis_ms,
        "ad": ad,
        "oyuncu": oyuncu,
    });
    let metin = format!("{govde}\n");
    let yol = dizin.join("oturum.json");
    let gecici = dizin.join(format!("oturum.json.tmp-{}", std::process::id()));
    // Atomik yaz: mod dosyayı aynı anda okuyabilir; yarım JSON asla görünmesin.
    // Onceden once remove_file + rename yapiliyordu; o pencerede dosya hic
    // yoktu ve mod "oturum yok" goruyordu. Windows'ta rename hedefi zaten
    // atomik olarak degistirir; okuyucu anlik paylasim hatasi verirse kisa
    // araliklarla yeniden denenir.
    std::fs::write(&gecici, &metin).map_err(|e| e.to_string())?;
    let mut son_hata = String::new();
    for deneme in 0..6 {
        match std::fs::rename(&gecici, &yol) {
            Ok(()) => return Ok(()),
            Err(e) => {
                son_hata = e.to_string();
                if deneme < 5 {
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
            }
        }
    }
    // Son care: eski dosyayi kaldirip yeniden adlandir.
    let _ = std::fs::remove_file(&yol);
    std::fs::rename(&gecici, &yol).map_err(|e| {
        let _ = std::fs::remove_file(&gecici);
        format!("{son_hata}; {e}")
    })
}

/// Oturum dosyasini sil (iletişim kapaliyken cagrilir).
pub fn oturum_sil(dizin: &std::path::Path) {
    let _ = std::fs::remove_file(dizin.join("oturum.json"));
}
#[cfg(test)]
mod oturum_test {
    use super::*;

    #[test]
    fn oturum_json_yazilir_ve_okunur() {
        let d = std::env::temp_dir().join(format!("yikim-oturum-{}", rand::random::<u64>()));
        oturum_yaz(&d, "abc.def.ghi", 1796686188897, "Oyuncu", "oyuncu-uuid").expect("yaz");
        let metin = std::fs::read_to_string(d.join("oturum.json")).expect("oku");
        assert!(metin.contains("\"jeton\":\"abc.def.ghi\""));
        assert!(metin.contains("\"bitis\":1796686188897"));
        assert!(metin.contains("\"ad\":\"Oyuncu\""));
        oturum_sil(&d);
        assert!(!d.join("oturum.json").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn oturum_silinmemis_dizin_sessizce_gecer() {
        let d = std::env::temp_dir().join(format!("yikim-yok-{}", rand::random::<u64>()));
        oturum_sil(&d); // hata firlatmaz
    }

    /// KÖK NEDEN (v1.41.1): `jeton_hazirla()` diskteki jetonun SÜRESİNE
    /// bakmıyordu — launcher kapalıyken (~1 saat sonra) rozet yükleme 401
    /// alıyor, modun roster çekimi düşüyordu. Jetonun ömrü artık çözülüp
    /// tazeleniyor; bu testler o çözümü kilitler.
    #[test]
    fn base64_coz_standart_alfabe() {
        // "1796686188897" (bitis ms) base64 STANDARD ile kodlanmış hâli
        let kodli = "MTc5NjY4NjE4ODg5Nw==";
        let cozuldu = base64_coz(kodli).expect("cozumlenir");
        assert_eq!(String::from_utf8_lossy(&cozuldu), "1796686188897");
        // bozuk karakter None
        assert!(base64_coz("!!!").is_none());
    }

    #[test]
    fn jeton_bitisi_parca_okunur() {
        // uuid.bitis.imza — bitis base64url (MTc5...== yerleşik pad hariç)
        let jeton = "MTEx. MTc5NjY4NjE4ODg5Nw.imza";
        let jeton = jeton.replace(' ', "");
        assert_eq!(jeton_bitisi(&jeton), 1796686188897);
        // imza/parça eksikse 0 (tazeleme tetiklenir)
        assert_eq!(jeton_bitisi("tekparca"), 0);
        assert_eq!(jeton_bitisi("abc.bozukbase64.imza"), 0);
    }

    #[test]
    fn jeton_tazelenmeli_eski_ve_yeni_ayrilir() {
        let simdi = crate::core::now_millis();
        // 10 dakika ömrü VAR: tazeleme gerekmez
        let taze = format!("uuid.{}.imza", base64_kodla(&(simdi + 600_000).to_string()));
        assert!(!jeton_tazelenmeli(&taze), "10 dk omru olan jeton tazelenmez");
        // 2 dakika kalmış: tazele (5 dk marj)
        let az = format!("uuid.{}.imza", base64_kodla(&(simdi + 120_000).to_string()));
        assert!(jeton_tazelenmeli(&az), "2 dk kalan jeton tazelenir");
        // süresi geçmiş: tazele
        let gecmis = format!("uuid.{}.imza", base64_kodla(&(simdi - 1).to_string()));
        assert!(jeton_tazelenmeli(&gecmis), "gecmis jeton tazelenir");
    }

    /// Test yardımcısı: metni base64 STANDART ile kodla (jeton biçimi gibi).
    fn base64_kodla(metin: &str) -> String {
        const TABLO: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let bayt = metin.as_bytes();
        let mut cikti = String::new();
        for blok in bayt.chunks(3) {
            let b = [blok[0], *blok.get(1).unwrap_or(&0), *blok.get(2).unwrap_or(&0)];
            cikti.push(TABLO[(b[0] >> 2) as usize] as char);
            cikti.push(TABLO[(((b[0] & 0x03) << 4) | (b[1] >> 4)) as usize] as char);
            if blok.len() > 1 {
                cikti.push(TABLO[(((b[1] & 0x0f) << 2) | (b[2] >> 6)) as usize] as char);
            } else {
                cikti.push('=');
            }
            if blok.len() > 2 {
                cikti.push(TABLO[(b[2] & 0x3f) as usize] as char);
            } else {
                cikti.push('=');
            }
        }
        cikti
    }
}
/// Sunucudan BU sürecin seçili hesabı için kısa ömürlü jeton iste.
/// Dönen: (jeton, bitiş ms, görünen ad). Adres/hesap yoksa hata.
async fn oturum_jetonu_iste() -> Result<(String, i64, String), String> {
    let hesap = crate::commands::secili_hesap().map_err(|_| "hesap yok")?;
    // Offline hesap için açıkça log bas (debug)
    if hesap.kind == "offline" {
        crate::core::yikim_log(format!(
            "Offline hesap için jeton isteniyor: uuid={}, ad={}",
            hesap.uuid, hesap.name
        ));
    }
    oturum_jetonu_iste_hesap(&hesap).await
}

/// Sunucudan VERİLEN hesap için kısa ömürlü jeton iste.
///
/// Oyun içi hesap değiştirmede (hesap köprüsü) MERKEZİ seçim değil, geçiş
/// yapılan hesabın kendi kimliği ister: iki launcher açıkken `--hesap`
/// geçersiz kılması merkezî seçimi ESKİ hesapta tutabilir — jetonu oradan
/// istemek yeni hesabı atlayıp eski UUID'yi sürdürürdü.
/// Microsoft hesabinin jetonlarini yenile ve `accounts.json`'a yaz.
///
/// Herhangi bir nedenle yenilenemezse `None` (eski kayit korunur).
async fn ms_hesabi_tazele(hesap: &crate::auth::Account) -> Option<crate::auth::Account> {
    if hesap.kind != "microsoft" || hesap.refresh_token.trim().is_empty() {
        return None;
    }
    match crate::auth::refresh_account(hesap).await {
        Ok(yeni) => {
            let mut list = crate::commands::load_accounts();
            if let Some(yer) = list.iter_mut().find(|a| a.id == yeni.id) {
                *yer = yeni.clone();
            } else {
                list.push(yeni.clone());
            }
            if let Err(e) = crate::commands::save_accounts(&list) {
                crate::core::yikim_log(format!("MS hesabi kaydedilemedi: {e}"));
            }
            crate::core::yikim_log(format!("MS oturumu tazelendi: {}", yeni.name));
            Some(yeni)
        }
        Err(e) => {
            crate::core::yikim_log(format!("MS oturumu tazelenemedi: {e}"));
            None
        }
    }
}

/// Oturum istegi govdesi: Microsoft hesabinda `ms_token`, cracked hesapta
/// daha once dogrulanmis YIKIMLient sifre ozeti (`parola_hash`) eklenir.
fn oturum_govdesi(hesap: &crate::auth::Account) -> serde_json::Value {
    let mut govde = serde_json::json!({
        "uuid": hesap.uuid.trim(),
        "ad": hesap.name.trim(),
        "omur_sn": 21600
    });
    if hesap.kind == "microsoft" {
        if !hesap.access_token.trim().is_empty() {
            govde["ms_token"] = serde_json::Value::String(hesap.access_token.trim().to_string());
        }
        // Mojang profili Worker'dan dogrulanamazsa (or. Cloudflare cikis
        // IP'sine 403) hesabin YIKIMLient parola ozeti kanit olarak gonderilir.
        if let Some(h) = ms_parola_ozeti_oku(&hesap.id, &hesap.uuid)
            .or_else(|| hesap_parola_hash_oku(&hesap.id))
        {
            govde["parola_hash"] = serde_json::Value::String(h);
        }
    } else if let Some(h) = orijinal_parola_oku(&hesap.id)
        .or_else(|| hesap_parola_hash_oku(&hesap.id))
    {
        // Orijinal hesap ismiyle cracked giris: orijinal hesabin YIKIMLient
        // sifresi kanitlanir (daha once dogrulayip bu hesap icin saklandi).
        govde["parola_hash"] = serde_json::Value::String(h);
    }
    govde
}

/// Basarisiz zorla tazeleme sonrasi hesap basina bekleme (5 dk). Ayni anda
/// gelen 403'lerde tekrar tekrar OAuth/XBL/Minecraft zinciri kurulmaz.
static MS_ZORLA_TAZELEME: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>,
> = std::sync::OnceLock::new();
const MS_ZORLA_BEKLEME: std::time::Duration = std::time::Duration::from_secs(5 * 60);

fn ms_zorla_harita() -> &'static std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>> {
    MS_ZORLA_TAZELEME.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn ms_zorla_tazeleme_uygun(hesap_id: &str) -> bool {
    match ms_zorla_harita().lock() {
        Ok(h) => h
            .get(hesap_id)
            .map(|z| z.elapsed() >= MS_ZORLA_BEKLEME)
            .unwrap_or(true),
        Err(_) => true,
    }
}

fn ms_zorla_tazeleme_isaretle(hesap_id: &str) {
    if let Ok(mut h) = ms_zorla_harita().lock() {
        h.insert(hesap_id.to_string(), std::time::Instant::now());
    }
}

pub async fn oturum_jetonu_iste_hesap(hesap: &crate::auth::Account) -> Result<(String, i64, String), String> {
    let cfg = crate::config::YikimConfig::load_or_default();
    let Some(_adres) = api_adresi(&cfg) else {
        return Err("iletisim kapali".into());
    };
    if hesap.uuid.trim().is_empty() {
        return Err("hesap uuid yok".into());
    }
    let ms_mi = hesap.kind == "microsoft";
    // Microsoft jetonu suresi dolmak uzereyse (ya da bos/suresiz ise) tazele:
    // sunucu orijinal hesap isteklerinde bu jetonu Mojang'a sorarak dogrular.
    let mut secili = hesap.clone();
    let mut tazeleme_denendi = false;
    if ms_mi
        && (secili.access_token.trim().is_empty()
            || secili.expires_at <= 0
            || secili.expires_at - crate::core::now_millis() < 5 * 60 * 1000)
    {
        tazeleme_denendi = true;
        if let Some(yeni) = ms_hesabi_tazele(&secili).await {
            secili = yeni;
        }
        // Sure dolmus/bos jetonla Worker'a gidip Mojang profile istegi
        // tetiklemek bosuna; tazeleme olmadiysa burada dur.
        if secili.access_token.trim().is_empty()
            || secili.expires_at <= crate::core::now_millis()
        {
            return Err("MS oturumu tazelenemedi (oturum suresi doldu)".into());
        }
    }
    let mut yanit: Result<serde_json::Value, String> =
        crate::guvenlik_api::api_cagir("/api/iletisim/oturum", oturum_govdesi(&secili)).await;
    // KOK NEDEN (v0.10.38): Mojang erisim jetonu `expires_at` dolmadan da
    // gecersiz olabiliyor (ayni hesaba baska yerden giris / jeton iptali).
    // Launcher yalnizca sureye baktigi icin olu jetonu gondermeye devam
    // ediyor, Worker `orijinal_parola_gerekli` donuyor ve sosyal menu
    // "Launcher'de giris yap" diyordu. Sunucu jetonu reddettiyse bir kez
    // refresh_token ile zorla tazeleyip yeniden dene.
    //
    // Ayni istekte tazeleme zaten denendiyse ya da yeni tazelenen jeton da
    // reddedildiyse kisa sure icinde tekrar tazeleme (Mojang/Microsoft
    // istek firtinasi) yapma.
    if ms_mi {
        if let Err(e) = &yanit {
            if !tazeleme_denendi
                && (e.contains("orijinal_parola_gerekli") || e.contains("orijinal_parola_yok"))
                && ms_zorla_tazeleme_uygun(&secili.id)
            {
                tazeleme_denendi = true;
                if let Some(yeni) = ms_hesabi_tazele(&secili).await {
                    yanit = crate::guvenlik_api::api_cagir(
                        "/api/iletisim/oturum",
                        oturum_govdesi(&yeni),
                    )
                    .await;
                    secili = yeni;
                    if let Err(e2) = &yanit {
                        if e2.contains("orijinal_parola_gerekli") || e2.contains("orijinal_parola_yok") {
                            ms_zorla_tazeleme_isaretle(&secili.id);
                        }
                    }
                }
            }
        }
    }
    let yanit = yanit?;
    let jeton = yanit
        .get("jeton")
        .and_then(|v| v.as_str())
        .ok_or("jeton yanitta yok")?
        .to_string();
    let bitis = yanit
        .get("bitis")
        .and_then(|v| v.as_i64())
        .unwrap_or_else(|| crate::core::now_millis() + 3600 * 1000);
    let ad = yanit
        .get("ad")
        .and_then(|v| v.as_str())
        .unwrap_or(&secili.name)
        .to_string();
    Ok((jeton, bitis, ad))
}

/// TEK kurulumun oturum jetonunu tazele (BAŞLATMA anında çağrılır — kopya
/// dahil her kurulum kendi jetonunu anında görsün, 12 dakikalık döngüyü
/// beklemesin). Adres kapalıysa/hesap yoksa sessizce geçer.
pub async fn oturum_tazele_tek(inst: &crate::instances::Instance) -> Result<(), String> {
    // Seçili hesabı TEK kez oku: ayrı okumalar arasında hesap değişirse jeton
    // bir hesaba, `oyuncu` alanı başka hesaba yazılırdı (mod uyumsuz sayıp
    // tüm istekleri 401'e düşürür).
    let hesap = crate::commands::secili_hesap().map_err(|_| "hesap yok".to_string())?;
    let (jeton, bitis, ad) = oturum_jetonu_iste_hesap(&hesap).await?;
    let dizin = crate::curtain::state_dir(inst);
    oturum_yaz(&dizin, &jeton, bitis, &ad, &hesap.uuid)
}

/// TEK kurulumun oturum jetonunu VERİLEN hesap için tazele — oyun içi hesap
/// değiştirme köprüsü (`hesap_kopru::degistir`).
///
/// NEDEN: `.yikim/oturum.json` yalnızca BAŞLATMA anında (ve 12 dakikalık
/// döngüde) yazılıyordu. Oyun içinde hesap değişince dosya ESKİ hesabın
/// jetonunu taşımaya devam ediyordu; mod her istekte bu dosyayı okuduğu için
/// DM'ler / eski sohbetler ve arkadaş listesi ESKİ UUID üzerinden görünmeye
/// devam ediyordu (kimlik sızıntısı). Bu fonksiyon köprüde jetonu YENİ
/// hesabın kimliğiyle yeniden yazar.
pub async fn oturum_tazele_hesap(
    inst: &crate::instances::Instance,
    hesap: &crate::auth::Account,
) -> Result<(), String> {
    let (jeton, bitis, ad) = oturum_jetonu_iste_hesap(hesap).await?;
    let dizin = crate::curtain::state_dir(inst);
    oturum_yaz(&dizin, &jeton, bitis, &ad, &hesap.uuid)
}

/// Sunucudan kısa ömürlü oturum jtonu iste ve TÜM kurulumların
/// `.yikim/oturum.json` dosyasına yaz. Adres yoksa ya da hesap yoksa
/// sessizce "iletisim kapalı" döner (hata yayınlanmaz).
///
/// ÇOK LAUNCHER: jeton yalnızca BU sürecin seçili hesabından istenir
/// (A maddesi: `secili_hesap()` önce süreç-içi geçersiz kılmaya bakar).
/// İki launcher farklı hesapla açıksa her biri kendi kurulumlarına kendi
/// jetonunu yazar; hesap adı da aynı şekilde doğru yazılır.
///
/// KORUMA: o an AÇIK bir oyunun (başka launcher'ın, başka hesapla açtığı)
/// `oturum.json`'u EZİLMEZ — mod her istekte bu dosyayı okuduğu için
/// çalışan oyunun kimliği değişirdi (arkadaş/mesaj testi bozulurdu).
pub async fn oturum_tazele() -> Result<String, String> {
    let secili = crate::commands::secili_hesap().ok();
    let hesap_id = secili.as_ref().map(|h| h.id.clone()).unwrap_or_default();
    let oyuncu = secili.as_ref().map(|h| h.uuid.clone()).unwrap_or_default();
    let jeton_sonucu = match secili.as_ref() {
        Some(hesap) => oturum_jetonu_iste_hesap(hesap).await,
        None => oturum_jetonu_iste().await,
    };
    let (jeton, bitis, ad) = jeton_sonucu.map_err(|e| {
        crate::core::yikim_log(format!("oturum_tazele: jeton alinamadi: {e}"));
        e
    })?;
    let mut yazildi = false;
    for inst in crate::instances::list() {
        if crate::curtain::baska_hesabin_oyunu_acik(&inst, &hesap_id) {
            crate::core::yikim_log(format!(
                "oturum.json yazilmadi ({}): baska hesabin oyunu acik - jetonu korundu",
                inst.name
            ));
            continue;
        }
        let dizin = crate::curtain::state_dir(&inst);
        if let Err(e) = oturum_yaz(&dizin, &jeton, bitis, &ad, &oyuncu) {
            crate::core::yikim_log(format!("oturum.json yazilamadi ({}): {e}", inst.id));
        } else {
            yazildi = true;
        }
    }
    if !yazildi {
        return Err("oturum.json hicbir kurulumda yazilamadi".into());
    }
    Ok(jeton)
}

/// Tauri komutu: arayüz ve açılış akışı bunu çağırır.
#[tauri::command]
pub async fn cmd_iletisim_oturum_tazele() -> Result<serde_json::Value, String> {
    match oturum_tazele().await {
        Ok(_) => Ok(serde_json::json!({ "durum": "acik" })),
        Err(e) => Ok(serde_json::json!({ "durum": "kapali", "neden": e })),
    }
}

/// Modun kullandığı oturum jetonunu (`.yikim/oturum.json`) kurulumlardan oku.
pub fn oturum_jetonu() -> Option<String> {
    for inst in crate::instances::list() {
        let yol = crate::curtain::state_dir(&inst).join("oturum.json");
        let Ok(metin) = std::fs::read_to_string(&yol) else { continue };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&metin) else { continue };
        if let Some(j) = v.get("jeton").and_then(|x| x.as_str()) {
            if !j.trim().is_empty() {
                return Some(j.trim().to_string());
            }
        }
    }
    None
}

/// Rozet yazma uclari icin jeton: once kurulumlardaki `.yikim/oturum.json`,
/// yoksa bir kez tazele (launcher acilisinda henuz yazilmamis olabilir).
///
/// `None` = iletisim kapali / hesap yok: cagiran taraf istek ATMAZ.
/// Jetonun ÖMÜR BİTİŞİNİ çöz (biçim: uuid.bitis.imza — base64url parçalar).
/// Okunamazsa 0 (süresi geçmiş kabul et → tazeleme tetiklenir).
fn jeton_bitisi(jeton: &str) -> i64 {
    let parcalar: Vec<&str> = jeton.trim().split('.').collect();
    if parcalar.len() < 2 {
        return 0;
    }
    let ham = parcalar[1].replace('-', "+").replace('_', "/");
    let dolu = ham.clone() + &"=".repeat((4 - ham.len() % 4) % 4);
    // base64 standart kodlayıcı: bağımlılık yok
    let bayt = match base64_coz(&dolu) {
        Some(b) => b,
        None => return 0,
    };
    let metin = String::from_utf8_lossy(&bayt);
    metin.trim().parse::<i64>().unwrap_or(0)
}

/// BASE64 (standart) çözümle — jeton parçası küçüktür, kütüphane bağımlılığı
/// yok.
fn base64_coz(metin: &str) -> Option<Vec<u8>> {
    const TABLO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut cikti: Vec<u8> = Vec::with_capacity(metin.len() * 3 / 4);
    let mut tampon: u32 = 0;
    let mut bit = 0u32;
    for c in metin.bytes() {
        if c == b'=' {
            break;
        }
        let d = TABLO.iter().position(|&x| x == c)? as u32;
        tampon = (tampon << 6) | d;
        bit += 6;
        if bit >= 8 {
            bit -= 8;
            cikti.push((tampon >> bit) as u8);
        }
    }
    Some(cikti)
}

/// Jetonun süresi dolmak üzereyse (`bitis` geçmiş/5 dakikadan az mı?) mi?
///
/// KÖK NEDEN (v1.41.1): `jeton_hazirla()` dosyadaki jetonu SÜRESİNE
/// BAKMAKSIZIN döndürüyordu. Jeton 1 saatlik; launcher kapalıyken
/// (kullanıcı oyunu açık bırakıp launcher'ı kapattığında) ya da 12
/// dakikalık tazeleme döngüsü kaçırıldığında jetonun süresi doluyordu.
/// Böylece `cmd_rozet_ciz` yerel dosyaya yazıp sunucuya YÜKLEYEMİYOR,
/// modun roster çekimi de 401 ile DÜŞÜYORDU — "yerel olarak değişiyo ama
/// karşımdaki YIKIMLient kullanıcısında değişmiyor" şikâyetinin esas kök
/// nedenlerinden biri buydu.
fn jeton_tazelenmeli(jeton: &str) -> bool {
    let bitis = jeton_bitisi(jeton);
    if bitis <= 0 {
        return true; // okunamadı: tazele (garanti)
    }
    bitis - crate::core::now_millis() < 300_000 // 5 dakika marj
}

/// Rozet yazma uçları için jeton: önce kurulumlardaki `.yikim/oturum.json`,
/// yoksa bir kez tazele (launcher açılışında henüz yazılmamış olabilir).
///
/// `None` = iletişim kapalı / hesap yok: çağıran taraf istek ATMAZ.
///
/// v1.41.1: diskteki jetonun SÜRESİNE bakılır; dolmak üzereyse sunucudan
/// yeni jeton istenir (yoksa rozet yükleme 401 alır).
pub async fn jeton_hazirla() -> Option<String> {
    if let Some(jeton) = oturum_jetonu() {
        if !jeton_tazelenmeli(&jeton) {
            return Some(jeton);
        }
    }
    oturum_tazele().await.ok()
}

/// İletişim ucundan jetonla GET; sarmalı çözüp iç gövdeyi döndürür.
async fn iletisim_al(yol: &str) -> Result<serde_json::Value, String> {
    let cfg = YikimConfig::load_or_default();
    let adres = api_adresi(&cfg).ok_or_else(|| "iletisim kapali".to_string())?;
    let jeton = oturum_jetonu().ok_or_else(|| "oturum yok".to_string())?;
    let yanit = crate::core::http_client()
        .get(format!("{adres}{yol}"))
        .header("authorization", format!("Bearer {jeton}"))
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("baglanti: {e}"))?;
    if !yanit.status().is_success() {
        return Err(format!("http {}", yanit.status().as_u16()));
    }
    let govde: serde_json::Value = yanit.json().await.map_err(|e| e.to_string())?;
    Ok(govde.get("govde").cloned().unwrap_or(govde))
}

/// ---------- Social v2 (/social/snapshot) yanit modeli ----------
///
/// Tek cagri (`GET /social/snapshot`) launcher'in ihtiyac duydugu TUM sosyal
/// durumu doner. Alan adlari oyun ici ekranla AYNI: arayuzde kullanilan
/// `arkadaslar`, `bekleyenler`, `davetler` adlari korunur.
///
/// NOT: DM/parti/grup mesaj govdeleri launcher'da COZULMEZ (E2E anahtari
/// yoktur); burada yalniz durum/ozet alanlari ayristirilir.

/// Arkadas satiri: cevrimici durumu, okunmamis isareti ve son mesaj ozeti.
#[derive(serde::Deserialize, serde::Serialize, Default, Clone)]
struct SosyalArkadas {
    #[serde(default)]
    uuid: String,
    #[serde(default)]
    ad: String,
    #[serde(default)]
    cevrimici: bool,
    #[serde(default)]
    okunmamis: bool,
    /// Son mesajin icerigi (launcher'da yalniz ozet olarak gosterilir).
    #[serde(default)]
    son: String,
}

/// Yalniz kimlik + ad tasiyan satir (bekleyen istek, engel, susturulan).
#[derive(serde::Deserialize, serde::Serialize, Default, Clone)]
struct SosyalKisi {
    #[serde(default)]
    uuid: String,
    #[serde(default)]
    ad: String,
}

/// Parti davet satiri (gelen).
#[derive(serde::Deserialize, serde::Serialize, Default, Clone)]
struct SosyalPartiDavet {
    #[serde(default)]
    parti: String,
    #[serde(default)]
    kod: String,
    #[serde(default)]
    gonderen: String,
    #[serde(default, rename = "gonderenAd")]
    gonderen_ad: String,
}

/// Grup ozet satiri.
#[derive(serde::Deserialize, serde::Serialize, Default, Clone)]
struct SosyalGrupOzet {
    #[serde(default)]
    id: String,
    #[serde(default)]
    ad: String,
    #[serde(default)]
    sahibi: String,
    #[serde(default)]
    kod: String,
}

/// Grup davet satiri (gelen).
#[derive(serde::Deserialize, serde::Serialize, Default, Clone)]
struct SosyalGrupDavet {
    #[serde(default)]
    grup: String,
    #[serde(default)]
    ad: String,
    #[serde(default)]
    kod: String,
    #[serde(default)]
    gonderen: String,
    #[serde(default, rename = "gonderenAd")]
    gonderen_ad: String,
}

/// Parti durumu (varsa kod, lider, uyeler ve gelen davetler).
#[derive(serde::Deserialize, serde::Serialize, Default, Clone)]
struct SosyalParti {
    #[serde(default)]
    var: bool,
    #[serde(default)]
    parti: String,
    #[serde(default)]
    kod: String,
    #[serde(default)]
    kanal: String,
    #[serde(default)]
    lider: String,
    #[serde(default, rename = "liderMi")]
    lider_mi: bool,
    #[serde(default, rename = "dunyaAdres")]
    dunya_adres: String,
    /// Uye satirlari (launcher yalniz sayisini kullanir).
    #[serde(default)]
    uyeler: serde_json::Value,
    #[serde(default)]
    davetler: Vec<SosyalPartiDavet>,
    /// Parti mesajlari - launcher'da gosterilmez (cozme anahtari yok).
    #[serde(default)]
    mesajlar: serde_json::Value,
}

/// Grup durumu (grup sayisi, gelen davetler, secili kanal).
#[derive(serde::Deserialize, serde::Serialize, Default, Clone)]
struct SosyalGrup {
    #[serde(default)]
    gruplar: Vec<SosyalGrupOzet>,
    #[serde(default)]
    davetler: Vec<SosyalGrupDavet>,
    #[serde(default)]
    secili: String,
    #[serde(default, rename = "kanalSecili")]
    kanal_secili: String,
    #[serde(default, rename = "liderMi")]
    lider_mi: bool,
    #[serde(default)]
    kanallar: serde_json::Value,
    #[serde(default)]
    uyeler: serde_json::Value,
    /// Kanal mesajlari - launcher'da gosterilmez (cozme anahtari yok).
    #[serde(default)]
    mesajlar: serde_json::Value,
}

/// Paylasilan dunya adresi.
#[derive(serde::Deserialize, serde::Serialize, Default, Clone)]
struct SosyalDunya {
    #[serde(default)]
    adres: String,
    #[serde(default)]
    lider: String,
}

/// `/social/snapshot` yanitinin launcher'in kullandigi bolumu.
#[derive(serde::Deserialize, serde::Serialize, Default, Clone)]
struct SosyalAnlik {
    #[serde(default)]
    aktif: String,
    #[serde(default)]
    arkadaslar: Vec<SosyalArkadas>,
    #[serde(default)]
    bekleyenler: Vec<SosyalKisi>,
    #[serde(default)]
    engeller: Vec<SosyalArkadas>,
    #[serde(default)]
    susturulanlar: Vec<SosyalKisi>,
    /// `uuid -> [mesaj]` haritasi; launcher metni cozmedigi icin kullanmaz.
    #[serde(default)]
    sohbetler: serde_json::Value,
    #[serde(default)]
    parti: SosyalParti,
    #[serde(default)]
    grup: SosyalGrup,
    #[serde(default)]
    dunya: SosyalDunya,
}

/// Launcher "Arkadaslar/Mesajlar" sayfasi: sosyal durum ozeti.
///
/// Tek kaynak: `GET /social/snapshot` (Worker, Social v2). Eskiden uc ayri uct
/// vardi (`/api/iletisim/arkadaslar`, `?bekleyen=1`,
/// `/api/iletisim/parti-davetler`) - kaldirildi: son uct Worker'da hic yoktu
/// (404) ve uc cagri yerine tek cagri yeterli.
///
/// Mesaj govdeleri oyun icinde yazilir; launcher'da E2E anahtari olmadigi icin
/// yalniz `son` (son mesaj ozeti), durum ve sayaclar gosterilir.
#[tauri::command]
pub async fn cmd_iletisim_durum() -> Result<serde_json::Value, String> {
    let cfg = YikimConfig::load_or_default();
    if api_adresi(&cfg).is_none() {
        return Ok(serde_json::json!({
            "acik": false,
            "neden": "İletişim adresi ayarlanmamış (Ayarlar → İletişim)."
        }));
    }
    if oturum_jetonu().is_none() {
        let _ = oturum_tazele().await;
    }
    let has = crate::commands::secili_hesap().ok();
    let ad = has.as_ref().map(|h| h.name.clone()).unwrap_or_default();

    // Tek cagri: tum sosyal durum. Hata sessizce yutulmaz - neden doner.
    let anlik: SosyalAnlik = match iletisim_al("/social/snapshot").await {
        Ok(v) => match serde_json::from_value::<SosyalAnlik>(v) {
            Ok(s) => s,
            // Yanit geldi ama beklenen sekilde degil (eski/bozuk sema).
            Err(e) => {
                return Ok(serde_json::json!({
                    "acik": false,
                    "neden": format!("sosyal yaniti okunamadi: {e}"),
                    "ad": ad
                }));
            }
        },
        Err(neden) => {
            return Ok(serde_json::json!({ "acik": false, "neden": neden, "ad": ad }));
        }
    };

    // Arayuzun kullandigi `davetler` alani parti davetleridir; eski `liderAd`
    // adi geri uyumluluk icin ayni degeri tasir.
    let davetler: Vec<serde_json::Value> = anlik
        .parti
        .davetler
        .iter()
        .map(|d| {
            serde_json::json!({
                "parti": d.parti,
                "kod": d.kod,
                "gonderen": d.gonderen,
                "gonderenAd": d.gonderen_ad,
                "liderAd": d.gonderen_ad,
            })
        })
        .collect();

    Ok(serde_json::json!({
        "acik": true,
        "ad": ad,
        "aktif": anlik.aktif,
        "arkadaslar": anlik.arkadaslar,
        "bekleyenler": anlik.bekleyenler,
        "engeller": anlik.engeller,
        "susturulanlar": anlik.susturulanlar,
        "davetler": davetler,
        "grupDavetleri": anlik.grup.davetler,
        "grupSayisi": anlik.grup.gruplar.len(),
        "parti": anlik.parti,
        "grup": anlik.grup,
        "dunya": anlik.dunya,
    }))
}

/// Açılışta çağrılır: adres varsa jetonu bir kez tazeler.
pub fn basla(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        let cfg = crate::config::YikimConfig::load_or_default();
        if api_adresi(&cfg).is_some() {
            if let Err(e) = oturum_tazele().await {
                crate::core::yikim_log(format!("iletisim oturumu tazelenemedi (oyun akışı etkilenmez): {e}"));
            }
        }
        // Oyuncu ışıkları/presence için periyodik tazeleme (12 dk).
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(12 * 60)).await;
            let cfg = crate::config::YikimConfig::load_or_default();
            if api_adresi(&cfg).is_some() {
                let _ = oturum_tazele().await;
            }
        }
    });
}