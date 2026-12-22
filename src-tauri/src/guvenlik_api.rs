// GÜVENLİK API İSTEMCİSİ — imzalı istek, imzalı yanıt.
//
// Kurallar (tasarım §6-v2 / §21):
//   * Her istek cihazın Ed25519 anahtarıyla imzalıdır: `cihaz_id|ts|nonce|body`.
//   * Her yanıt sunucu imzalıdır (`yanit_imza`); launcher'da gömülü genel anahtarla
//     doğrulanır — imzasız/bozuk yanıt reddedilir.
//   * API'ye ulaşılamazsa çağrı `Err("api_kapali")` döner; arayüz/hareket katmanı
//     bunu "bot kapalı" durumu olarak yorumlar (oyun ve yerel kozmetik çalışmaya
//     devam eder).

use std::time::Duration;

use serde::de::DeserializeOwned;

use crate::guvenlik::{cihaz_kimligi_al, imzola, istek_imza_metni};

/// Yayın API adresi — artık KODDA sabit adres yok (tasarım §4).
///
/// Boş = özellik kapalı: adres `YIKIM_API` ortam değişkeni,
/// `guvenlik/api-url.txt` ya da launcher ayarından gelir. Ölü Vercel/Render
/// adresleri kaldırıldı; bu kanal artık yalnızca Worker üzerinde çalışır.
pub const YAYIN_API_ADRESI: &str = "https://yikim-guvenlik.yikimlient.workers.dev";

/// Launcher'a GOMULU adres listesi: `api-urls.txt` yoksa (temiz kurulum) bunlar
/// kullanilir. Ana hesap once, yedekler sirayla denenir (6 x 100.000 istek/gun).
pub const GOMULU_ADRESLER: [&str; 6] = [
    "https://yikim-guvenlik.yikimlient.workers.dev",
    "https://yikim-guvenlik.yikim-ks1.workers.dev",
    "https://yikim-guvenlik.yikim-ks2.workers.dev",
    "https://yikim-guvenlik.yikim-ks3.workers.dev",
    "https://yikim-guvenlik.yikim-ks4.workers.dev",
    "https://yikim-guvenlik.yikim-ks5.workers.dev",
];

/// Metni adres listesine çevir: satır, virgül veya boşlukla ayrılmış https adresleri.
fn liste_ayristir(metin: &str) -> Vec<String> {
    metin
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .map(str::trim)
        .filter(|s| crate::core::url_https_guvenli(s) || crate::core::yerel_http_url_mi(s))
        .map(|s| s.trim_end_matches('/').to_string())
        .collect()
}

/// API adres LİSTESİ — çoklu Cloudflare hesabı (günlük 100 bin istek/hesap).
///
/// Sıra:
///   1) `YIKIM_API` ortam değişkeni (tek adres ya da virgülle ayrılmış liste)
///   2) `guvenlik/api-urls.txt` (her satır bir adres)
///   3) `guvenlik/api-url.txt` (tek adres, yerel geliştirme)
///   4) gömülü yayın adresi
///
/// İstemci bir adres hata verince sıradakini dener; hepsi aynı gizli
/// anahtarlarla kurulduğu için yanıt imzası her hesapta geçerlidir.
pub fn api_adresleri() -> Vec<String> {
    if let Ok(v) = std::env::var("YIKIM_API") {
        let liste = liste_ayristir(&v);
        if !liste.is_empty() {
            return liste;
        }
    }
    for ad in ["api-urls.txt", "api-url.txt"] {
        let yol = crate::guvenlik::guvenlik_dir().join(ad);
        if let Ok(v) = std::fs::read_to_string(&yol) {
            let liste = liste_ayristir(&v);
            if !liste.is_empty() {
                return liste;
            }
        }
    }
    // Temiz kurulumda (dosya yok) gomulu 6 adresi kullan: kullanici kurulumdan
    // once de 6 hesaplik yedek zincir hazir olsun.
    GOMULU_ADRESLER.iter().map(|s| s.to_string()).collect()
}

/// Tek (birincil) API adresi — liste varsa ilk eleman.
pub fn api_adresi() -> String {
    api_adresleri()
        .into_iter()
        .next()
        .unwrap_or_else(|| YAYIN_API_ADRESI.to_string())
}

/// `/api/saglik` yanıtı 60 sn önbelleğe alınır.
///
/// Neden: arayüz her açılışta ve her 5 sn'lik yoklamada sağlık soruyordu;
/// ücretsiz planda asıl tüketim bu küçük isteklerden geliyordu. Durum
/// 60 sn'den eski değilse ağa hiç çıkılmaz.
static SAGLIK_ONBELLEK: std::sync::Mutex<Option<(std::time::Instant, serde_json::Value)>> =
    std::sync::Mutex::new(None);
const SAGLIK_OMRU: Duration = Duration::from_secs(60);

/// Yayın API'sinin imza doğrulama anahtarı (GENEL anahtar — gizli değil).
/// Sunucu bunu `guvenlik-api/.env` içindeki `YIKIM_IMZA_GIZLI`den türetir.
/// Her launcher'da gömülü olması, oyuncuların sunucu yanıtlarını
/// doğrulayabilmesi için gerekir (yalnız sunucunun diskinde olan api-pub.txt
/// başka bilgisayarlarda yoktu → yanıtlar "imzasız" sayılıyordu).
pub const YAYIN_API_PUB: &str = "7KQAP+vcD6GLgnAm7xxfcW+azF+QVSH49Gye8h8cQUk=";

/// Sunucu genel anahtarı (base64) — imza doğrulamak için.
/// Sıra: `YIKIM_API_PUB` ortamı → `guvenlik/api-pub.txt` → gömülü yayın anahtarı.
pub fn sunucu_pub_b64() -> Option<String> {
    if let Ok(v) = std::env::var("YIKIM_API_PUB") {
        if !v.trim().is_empty() {
            return Some(v.trim().to_string());
        }
    }
    let yol = crate::guvenlik::guvenlik_dir().join("api-pub.txt");
    if let Ok(v) = std::fs::read_to_string(&yol) {
        let v = v.trim();
        if !v.is_empty() {
            return Some(v.to_string());
        }
    }
    Some(YAYIN_API_PUB.to_string())
}

/// Seçilen API adresi için imza doğrulama anahtarı.
/// Loopback (yerel geliştirme) dışında ortam/dosya anahtarına güvenilmez:
/// yalnız gömülü yayın anahtarı kullanılır.
fn sunucu_pub_b64_icin(adres: &str) -> String {
    if crate::core::yerel_http_url_mi(adres) {
        if let Ok(v) = std::env::var("YIKIM_API_PUB") {
            if !v.trim().is_empty() {
                return v.trim().to_string();
            }
        }
        let yol = crate::guvenlik::guvenlik_dir().join("api-pub.txt");
        if let Ok(v) = std::fs::read_to_string(&yol) {
            let v = v.trim();
            if !v.is_empty() {
                return v.to_string();
            }
        }
    }
    YAYIN_API_PUB.to_string()
}

/// API'nin ayakta olup olmadığını sor (2 sn zaman aşımı).
pub async fn api_saglik() -> bool {
    api_saglik_ayrinti().await.is_ok()
}

/// API sağlık yanıtının gövdesi (bot açık/kapalı, sunucu anahtarı).
/// Sonuç 60 sn saklanır; adres listesindeki ilk çalışan hesap kullanılır.
pub async fn api_saglik_ayrinti() -> Result<serde_json::Value, String> {
    if let Ok(kilit) = SAGLIK_ONBELLEK.lock() {
        if let Some((zaman, deger)) = kilitsiz_oku(&kilit) {
            if zaman.elapsed() < SAGLIK_OMRU {
                return Ok(deger);
            }
        }
    }
    let client = crate::core::http_client();
    let mut son_hata = String::from("api_kapali: adres yok");
    for adres in api_adresleri() {
        let resp = match client
            .get(format!("{adres}/api/saglik"))
            .timeout(Duration::from_secs(3))
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                son_hata = format!("api_kapali: {e}");
                continue;
            }
        };
        if !resp.status().is_success() {
            son_hata = format!("api_hata {}", resp.status().as_u16());
            continue;
        }
        let deger: serde_json::Value = match resp.json().await {
            Ok(v) => v,
            Err(e) => {
                son_hata = e.to_string();
                continue;
            }
        };
        // Sunucu imzası varsa doğrula (bozuk imzalı yanıt önbelleğe alınmaz).
        if let Some(imza) = deger.get("yanit_imza").and_then(|v| v.as_str()) {
            let govde_str = deger
                .get("govde_metin")
                .and_then(|g| g.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| {
                    deger
                        .get("govde")
                        .map(|g| g.to_string())
                        .unwrap_or_else(|| "null".to_string())
                });
            let pub_b64 = sunucu_pub_b64_icin(&adres);
            if !crate::guvenlik::imza_dogrula(&pub_b64, govde_str.as_bytes(), imza) {
                son_hata = "api_imza_gecersiz: saglik yaniti dogrulanamadi".into();
                continue;
            }
        }
        let govde = deger.get("govde").cloned().unwrap_or(deger);
        if let Ok(mut kilit) = SAGLIK_ONBELLEK.lock() {
            *kilit = Some((std::time::Instant::now(), govde.clone()));
        }
        return Ok(govde);
    }
    Err(son_hata)
}

/// Kilit tutulurken önbelleği oku (kilit zehirlenmişse None).
fn kilitsiz_oku(
    kilit: &Option<(std::time::Instant, serde_json::Value)>,
) -> Option<(std::time::Instant, serde_json::Value)> {
    kilit.clone()
}

/// Genel (dış) IP adresi — giriş kaydı için. Süreç boyunca bir kez sorulur,
/// ulaşılamazsa boş döner (giriş yine çalışır). Yayında Cloudflare Worker
/// bağlantı IP'sini kendisi görür; bu yalnız yerel testte gerekir.
pub async fn genel_ip() -> String {
    use std::sync::OnceLock;
    static ONBELLEK: OnceLock<String> = OnceLock::new();
    if let Some(v) = ONBELLEK.get() {
        return v.clone();
    }
    let mut bulunan = String::new();
    let client = crate::core::http_client();
    for adres in ["https://api.ipify.org", "https://ifconfig.me/ip"] {
        if let Ok(r) = client.get(adres).timeout(Duration::from_secs(3)).send().await {
            if r.status().is_success() {
                if let Ok(t) = r.text().await {
                    let t = t.trim().to_string();
                    if !t.is_empty() && t.len() <= 60 && !t.contains(char::is_whitespace) {
                        bulunan = t;
                        break;
                    }
                }
            }
        }
    }
    let _ = ONBELLEK.set(bulunan.clone());
    bulunan
}

/// API çağrısı: cihaz imzalı istek + sunucu imzalı yanıt doğrulaması.
/// Başarısızlıkta `Err` (açık neden metniyle).
pub async fn api_cagir<T: DeserializeOwned>(
    yol: &str,
    govde: serde_json::Value,
) -> Result<T, String> {
    let cihaz = cihaz_kimligi_al(false).ok_or("cihaz kimligi yok")?;
    let govde_metni = serde_json::to_string(&govde).map_err(|e| e.to_string())?;

    let client = crate::core::http_client();
    // ÇOKLU HESAP: bir Worker hata verirse (ağ hatası, 5xx, plan limiti 1027)
    // sıradaki Worker denenir. 4xx yanıtları KESİNDİR (ör. "kod gecersiz",
    // "kod suresi doldu", "cihaz kilitli") — tekrar denemek sonucu değiştirmez.
    //
    // NONCE HER DENEMEDE YENİ ÜRETİLİR (v0.10.39): tüm Worker'lar ortak Turso
    // `nonce` tablosunu kullanıyor. Aynı imzalı isteği ikinci Worker'a tekrar
    // göndermek "nonce kullanilmis" 401'ine yol açıyor ve asıl hatayı
    // maskeliyordu (şifre sıfırlamada "işlem olmadı: api_reddedildi nonce
    // kullanilmis"). Artık her deneme taze ts + nonce + imza ile imzalanır.
    let mut son_hata = String::from("api_kapali: adres yok");
    let mut secilen: Option<reqwest::Response> = None;
    let mut secilen_adres = String::new();
    for adres in api_adresleri() {
        let ts = crate::core::now_millis() as u64;
        let nonce = format!("n{}", rand::random::<u64>());
        let imza_metni = istek_imza_metni(&cihaz.cihaz_id, ts, &nonce, &govde_metni);
        let imza = imzola(imza_metni.as_bytes()).ok_or("istek imzalanamadı")?;
        let istek = serde_json::json!({
            "cihaz_id": &cihaz.cihaz_id,
            "pub_key": &cihaz.pub_b64,
            "ts": ts,
            "nonce": nonce,
            "imza": imza,
            "govde": &govde,
        });
        match client
            .post(format!("{adres}{yol}"))
            .json(&istek)
            .timeout(Duration::from_secs(20))
            .send()
            .await
        {
            Ok(r) => {
                let kod = r.status().as_u16();
                // Geçici hatalar (408/425/429, 5xx) dışındaki her yanıt
                // kesindir; ilk kesin yanıtı döndür.
                let gecici = kod == 408 || kod == 425 || kod == 429 || r.status().is_server_error();
                if !gecici {
                    secilen = Some(r);
                    secilen_adres = adres.clone();
                    break;
                }
                son_hata = format!("api_hata {kod}");
            }
            Err(e) => son_hata = format!("api_kapali: {e}"),
        }
    }
    let resp = secilen.ok_or(son_hata)?;

    let durum = resp.status().as_u16();
    if durum == 401 || durum == 403 {
        // Sunucu nedenini metinde taşı (cihaz iptali / imza reddi).
        let mut neden = resp.text().await.unwrap_or_default();
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&neden) {
            if let Some(h) = v.get("govde").and_then(|g| g.get("hata")).and_then(|h| h.as_str()) {
                neden = h.to_string();
            }
        }
        return Err(format!("api_reddedildi: {neden}"));
    }
    if !resp.status().is_success() {
        let metin = resp.text().await.unwrap_or_default();
        return Err(format!("api_hata {durum}: {}", metin.chars().take(200).collect::<String>()));
    }

    let deger: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;

    // Sunucu imzası ZORUNLU: imzasız veya bozuk yanıt reddedilir.
    let Some(yanit_imza) = deger.get("yanit_imza").and_then(|v| v.as_str()) else {
        return Err("api_imza_gecersiz: sunucu yaniti imzasiz".into());
    };
    let govde_str = deger
        .get("govde_metin")
        .and_then(|g| g.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            deger
                .get("govde")
                .map(|g| g.to_string())
                .unwrap_or_else(|| "null".to_string())
        });
    let pub_b64 = sunucu_pub_b64_icin(&secilen_adres);
    if !crate::guvenlik::imza_dogrula(&pub_b64, govde_str.as_bytes(), yanit_imza) {
        return Err("api_imza_gecersiz: sunucu yaniti dogrulanamadi".into());
    }
    let govde: serde_json::Value = serde_json::from_str(&govde_str)
        .unwrap_or_else(|_| deger.get("govde").cloned().unwrap_or(serde_json::Value::Null));
    serde_json::from_value(govde).map_err(|e| e.to_string())
}

/// Bozuk/eksik yanıt mı? (arayüzde "güvenilmeyen yanıt" mesajı için)
pub fn kopya_mi(deger: &serde_json::Value) -> bool {
    deger.get("yanit_imza").is_none() && deger.get("govde").is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_adresi_env_ve_yayin_varsayilani() {
        // Bu test YIKIM_APP_DIR'i SİLİYOR; kilit olmadan aynı anda koşan
        // guvenlik testlerinin dizinini uçuruyordu.
        let _kilit = crate::test_kilit::kilitle();
        // Yerel ayar dosyası testi etkilemesin: geçici uygulama klasörü.
        let dir = std::env::temp_dir().join(format!("yikim-api-adres-{}", std::process::id()));
        std::env::set_var("YIKIM_APP_DIR", &dir);
        std::env::remove_var("YIKIM_API");
        assert_eq!(api_adresi(), YAYIN_API_ADRESI);
        std::env::set_var("YIKIM_API", "https://ornek.example.com/");
        assert_eq!(api_adresi(), "https://ornek.example.com");
        // Virgülle ayrılmış liste: ilk adres birincil, tümü sırayla denenir.
        std::env::set_var(
            "YIKIM_API",
            "https://a.example.com/, https://b.example.com",
        );
        assert_eq!(api_adresi(), "https://a.example.com");
        assert_eq!(api_adresleri().len(), 2);
        std::env::remove_var("YIKIM_API");
        std::env::remove_var("YIKIM_APP_DIR");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn kopya_mi_yanit_algiliyor() {
        assert!(kopya_mi(&serde_json::json!({"rastgele": 1})));
        assert!(!kopya_mi(&serde_json::json!({"govde": {"ok": true}})));
    }

    // ---------- CANLI testler (yerel API ayakta iken) ----------
    // `cargo test --lib -- --ignored --test-threads=1` ile koşulur.
    // Testler gerçek API'ye yazar (cihaz, hesap, IP kaydı) — proje kapsamı.

    /// Her canlı test için TERTEMİZ uygulama dizini (cihaz kimliği yeniden üretilir).
    /// Aynı zamanda sunucunun açık anahtarını buraya yazar: böylece test İMZA
    /// DOĞRULAMASINI gerçekten yapar (eskiden anahtar dosyası olmadığı için
    /// kontrol sessizce atlanıyor, bozuk imza yakalanmıyordu).
    fn canli_ortam() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("yk-canli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::env::set_var("YIKIM_APP_DIR", &d);
        let guv = d.join("guvenlik");
        let _ = std::fs::create_dir_all(&guv);
        // sunucunun açık anahtarını node ile sor (senkron, tokio bağlamı yok)
        let adres = format!("{}/api/saglik", api_adresi());
        if let Ok(cikti) = std::process::Command::new("node")
            .args([
                "-e",
                &format!("fetch('{adres}').then(r=>r.json()).then(j=>console.log(JSON.stringify(j.govde)))"),
            ])
            .output()
        {
            let metin = String::from_utf8_lossy(&cikti.stdout).trim().to_string();
            if let Ok(sag) = serde_json::from_str::<serde_json::Value>(&metin) {
                if let Some(p) = sag.get("sunucu_genel_anahtar").and_then(|v| v.as_str()) {
                    let _ = std::fs::write(guv.join("api-pub.txt"), p);
                }
            }
        }
        d
    }

    /// Bot anahtarı (guvenlik-api/.env). Değer loglanmaz.
    fn bot_anahtari() -> String {
        if let Ok(v) = std::env::var("YIKIM_BOT_ANAHTARI") {
            if !v.trim().is_empty() {
                return v.trim().to_string();
            }
        }
        for kok in [std::path::Path::new("."), std::path::Path::new("..")] {
            let yol = kok.join("guvenlik-api/.env");
            if let Ok(metin) = std::fs::read_to_string(&yol) {
                for sat in metin.lines() {
                    if let Some(v) = sat.trim().strip_prefix("YIKIM_BOT_ANAHTARI=") {
                        if !v.trim().is_empty() {
                            return v.trim().to_string();
                        }
                    }
                }
            }
        }
        String::new()
    }

    /// Botun `/api/baglama/dogrula` çağrısını taklit et (Discord'da /bagla KOD).
    async fn bot_kodu_onayla(kod: &str, discord_id: &str, rol_yol: bool) -> Result<u16, String> {
        let govde = serde_json::json!({
            "kod": kod,
            "discord_id": discord_id,
            "discord_ad": "zincir-test",
            "rol_yol": rol_yol,
        });
        let r = crate::core::http_client()
            .post(format!("{}/api/baglama/dogrula", api_adresi()))
            .header("content-type", "application/json")
            .header("x-bot-anahtari", bot_anahtari())
            .json(&govde)
            .timeout(Duration::from_secs(12))
            .send()
            .await
            .map_err(|e| format!("api_kapali: {e}"))?;
        Ok(r.status().as_u16())
    }

    /// İMZA DOĞRULAMASI gerçekten çalışıyor mu?
    /// Sunucunun açık anahtarı BİLİNİYORSA bozuk istek reddedilmeli.
    /// (Eskiden bu yol hiç denenmiyordu — anahtar dosyası olmadığı için
    ///  doğrulama sessizce atlanıyordu; JS/Alfabetik sıra farkı bir süre
    ///  görünmeden kalabilirdi.)
    #[tokio::test]
    #[ignore = "yerel API gerektirir (guvenlik-api)"]
    async fn canli_imza_yolu_calisiyor() {
        canli_ortam(); // sunucu açık anahtarını yazar
        assert!(sunucu_pub_b64().is_some(), "sunucu acik anahtari okunamadi");

        let c = cihaz_kimligi_al(true).expect("cihaz üretilemedi");
        // Geçerli imzalı istek: kabul edilmeli.
        let ok: serde_json::Value = api_cagir(
            "/api/cihaz/kaydet",
            serde_json::json!({ "cihaz_id": c.cihaz_id, "pub_key": c.pub_b64 }),
        )
        .await
        .expect("imzali istek reddedildi (dogru davranis: kabul)");
        assert_eq!(ok["tamam"], true);

        // Aynı cihaz tekrar kaydolabilir (imza yine doğrulanır) — hata değil.
        let ok2: serde_json::Value = api_cagir(
            "/api/cihaz/kaydet",
            serde_json::json!({ "cihaz_id": c.cihaz_id, "pub_key": c.pub_b64 }),
        )
        .await
        .expect("ikinci kayit da kabul edilmeli");
        assert_eq!(ok2["tamam"], true);
    }

    #[tokio::test]
    #[ignore = "yerel API gerektirir (guvenlik-api)"]
    async fn canli_cihaz_kayit_ve_saglik() {
        canli_ortam();
        let sag = api_saglik_ayrinti().await.expect("API ayakta olmali");
        assert_eq!(sag["durum"], "ok", "sağlık yanıtı: {sag}");
        assert!(sag["sunucu_genel_anahtar"].is_string(), "sunucu imza anahtari gelmeli");

        let c = cihaz_kimligi_al(true).expect("cihaz üretilemedi");
        let r: serde_json::Value = api_cagir(
            "/api/cihaz/kaydet",
            serde_json::json!({ "cihaz_id": c.cihaz_id, "pub_key": c.pub_b64 }),
        )
        .await
        .expect("cihaz kaydi reddedildi (imza/anahtar)");
        assert_eq!(r["tamam"], true);
    }

    #[tokio::test]
    #[ignore = "yerel API gerektirir (guvenlik-api)"]
    async fn canli_baglama_kod_ve_sifresiz_giris() {
        canli_ortam();
        let c = cihaz_kimligi_al(true).expect("cihaz üretilemedi");
        api_cagir::<serde_json::Value>(
            "/api/cihaz/kaydet",
            serde_json::json!({ "cihaz_id": c.cihaz_id, "pub_key": c.pub_b64 }),
        )
        .await
        .unwrap();

        // Kod üretme: imzalı istek kabul edilmeli, 8 karakterlik kod dönmeli.
        let anahtar = format!("offline:canli-{}", c.cihaz_id);
        let kod: serde_json::Value = api_cagir(
            "/api/baglama/kod",
            serde_json::json!({ "hesap_anahtar": anahtar, "hesap_ad": "Canli", "tur": "cracked" }),
        )
        .await
        .expect("baglama kodu uretilemedi");
        let k = kod["kod"].as_str().unwrap_or("");
        assert_eq!(k.chars().count(), 8, "kod 8 karakter olmali: {k}");

        // Şifresiz hesapla giriş: API "parola_yok" dönmeli (istemci bunu Err görür).
        let hata = api_cagir::<serde_json::Value>(
            "/api/giris/dogrula",
            serde_json::json!({
                "hesap_anahtar": anahtar,
                "hesap_ad": "Canli",
                "tur": "cracked",
                "parola_hash": "0".repeat(64),
            }),
        )
        .await;
        let m = hata.expect_err("şifresiz hesap giriş onaylanmamalı");
        assert!(m.contains("parola_yok"), "beklenen 'parola_yok', gelen: {m}");
    }

    #[tokio::test]
    #[ignore = "yerel API gerektirir (guvenlik-api)"]
    async fn canli_olay_kayit_ip_yaziyor() {
        canli_ortam();
        let c = cihaz_kimligi_al(true).expect("cihaz üretilemedi");
        api_cagir::<serde_json::Value>(
            "/api/cihaz/kaydet",
            serde_json::json!({ "cihaz_id": c.cihaz_id, "pub_key": c.pub_b64 }),
        )
        .await
        .unwrap();
        let ip = genel_ip().await;
        if !ip.is_empty() {
            assert!(ip.split('.').count() == 4, "IPv4 bekleniyor: {ip}");
        }
        let r: serde_json::Value = api_cagir(
            "/api/olay/kaydet",
            serde_json::json!({ "ip": if ip.is_empty() { "127.0.0.1".to_string() } else { ip } }),
        )
        .await
        .expect("olay kaydi reddedildi");
        assert_eq!(r["tamam"], true, "olay yanıtı: {r}");
    }

    /// TAM ZİNCİR: launcher kod ister → bot /bagla ile onaylar →
    /// ilk parola kurulur → giriş 7 günlük yetki belgesi alır →
    /// IP kaydı yazılır → 5 hatalı parola 24 saat kilitler.
    #[tokio::test]
    #[ignore = "yerel API gerektirir (guvenlik-api)"]
    async fn canli_tam_zincir_kod_parola_giris() {
        canli_ortam();
        let c = cihaz_kimligi_al(true).expect("cihaz üretilemedi");
        api_cagir::<serde_json::Value>(
            "/api/cihaz/kaydet",
            serde_json::json!({ "cihaz_id": c.cihaz_id, "pub_key": c.pub_b64 }),
        )
        .await
        .unwrap();

        // Her koşumda tertemiz hesap (daha önce şifre kurulmuş anahtara denk gelmemek için).
        let anahtar = format!("offline:zincir-{}", c.cihaz_id);
        let giris = |hash: &str| {
            serde_json::json!({
                "hesap_anahtar": anahtar,
                "hesap_ad": "Zincir",
                "tur": "cracked",
                "parola_hash": hash,
            })
        };

        // 1) ŞİFRESİZ giriş: çatlak hesaba parola yok → 409.
        let beklenen_hata = api_cagir::<serde_json::Value>("/api/giris/dogrula", giris(&"a".repeat(64)))
            .await
            .expect_err("şifresiz hesapla giriş onaylanmamalı");
        assert!(beklenen_hata.contains("parola_yok"), "gelen: {beklenen_hata}");

        // 2) Launcher: Discord'da yazılacak bağlama kodu.
        let kod: serde_json::Value = api_cagir(
            "/api/baglama/kod",
            serde_json::json!({ "hesap_anahtar": anahtar, "hesap_ad": "Zincir", "tur": "cracked" }),
        )
        .await
        .expect("bağlama kodu üretilemedi");
        let kod = kod["kod"].as_str().unwrap_or("").to_string();
        assert_eq!(kod.chars().count(), 8, "kod: {kod}");

        // 3) Bot kodu doğrular (Discord'da /bagla KOD) → bağlantı aktif.
        // discord_id her koşumda FARKLI olmalı: aynı hesap 3 çatlak bağlantıdan
        // sonra sunucu 429 (crack limiti) döner ve test bozulur.
        let discord_id = format!("test-{}", c.cihaz_id);
        let durum = bot_kodu_onayla(&kod, &discord_id, true).await.expect("bot onayı başarısız");
        assert_eq!(durum, 200, "bot bağlama onayı {durum} döndürdü");

        // 4) Parola kurulmadan giriş hâlâ kapalı.
        let hala = api_cagir::<serde_json::Value>("/api/giris/dogrula", giris(&"a".repeat(64))).await;
        assert!(hala.is_err(), "bağlantı var ama parola yok: giriş olmamalı");

        // 5) İlk parola (Discord bağı doğrulandıktan sonra kurulur).
        let hash = "b".repeat(64);
        let kur: serde_json::Value = api_cagir(
            "/api/parola/kur",
            serde_json::json!({ "hesap_anahtar": anahtar, "parola_hash": hash }),
        )
        .await
        .expect("parola kurulamadi");
        assert_eq!(kur["tamam"], true);

        // Mevcut parola ezilmez.
        let ez = api_cagir::<serde_json::Value>(
            "/api/parola/kur",
            serde_json::json!({ "hesap_anahtar": anahtar, "parola_hash": hash }),
        )
        .await;
        assert!(ez.is_err(), "mevcut parola ezilmemeli");

        // 6) Giriş → doğrulandı + 7 günlük yetki belgesi.
        let yanit: serde_json::Value = api_cagir("/api/giris/dogrula", giris(&hash))
            .await
            .expect("giris reddedildi");
        assert_eq!(yanit["dogrulandi"], true, "giriş yanıtı: {yanit}");
        let bitis = yanit["yetki_bitis"].as_i64().unwrap_or(0);
        let gun = (bitis - crate::core::now_millis() as i64) / 86_400_000;
        assert!(gun >= 6 && gun <= 7, "yetki suresi ~7 gun olmali: {gun}");

        // 7) IP kaydı.
        let ip = genel_ip().await;
        if !ip.is_empty() {
            let olay: serde_json::Value = api_cagir("/api/olay/kaydet", serde_json::json!({ "ip": ip }))
                .await
                .expect("olay kaydi reddedildi");
            assert_eq!(olay["tamam"], true, "olay: {olay}");
        }

        // 8) 5 hatalı paroladan sonra 24 saat kilit.
        for _ in 0..5 {
            let _ = api_cagir::<serde_json::Value>("/api/giris/dogrula", giris(&"f".repeat(64))).await;
        }
        let kilit = api_cagir::<serde_json::Value>("/api/giris/dogrula", giris(&hash)).await;
        let m = kilit.expect_err("kilitli hesap giriş yapabilmeliydi?");
        assert!(m.contains("kilit") || m.contains("423"), "kilit mesaji beklenir: {m}");
    }
}
