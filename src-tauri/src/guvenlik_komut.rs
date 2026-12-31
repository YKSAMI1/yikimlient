// GÜVENLİK KOMUTLARI — launcher arayüzünün çağırdığı Tauri komutları.
//
// Tüm çağrılar `guvenlik_api` üzerinden imzalı gider. API kapalıysa komutlar
// hata döndürür; arayüz bunu "bot kapalı" olarak gösterir. Oyun açma ve
// mevcut kozmetikler çalışmaya devam eder (fail-open play).

use serde::Serialize;
use serde_json::json;
use std::sync::Mutex;
use tauri::Emitter as _;

use crate::{commands, guvenlik, guvenlik_api, hesap_yetki};

/// Son yayınlanan güvenlik özeti. Aynı özet tekrar yayınlanmaz: arayüz
/// `yikim:guvenlik` → `yikim:yetki` → `cmd_guvenlik_durum` zinciri aksi hâlde
/// sonsuz döngüye girip kozmetik önizlemesini sürekli baştan kuruyordu.
static SON_GUVENLIK_OZETI: Mutex<Option<String>> = Mutex::new(None);

#[derive(Serialize)]
pub struct HesapKimlik {
    pub id: String,
    pub anahtar: String,
    pub ad: String,
    pub tur: String,
    pub uuid: String,
    pub access_token: String,
}

/// Seçili hesabı güvenlik modeli biçimine çevir.
pub fn secili_hesap() -> Option<HesapKimlik> {
    let acc = commands::selected_account().ok()?;
    let tur = if acc.kind == "microsoft" { "microsoft" } else { "cracked" };
    Some(HesapKimlik {
        id: acc.id,
        anahtar: hesap_yetki::hesap_anahtari(&acc.name, tur, &acc.uuid),
        ad: acc.name,
        tur: tur.to_string(),
        uuid: acc.uuid,
        access_token: acc.access_token,
    })
}

/// İsteğe hesap sahipliği kanıtını ekle: Microsoft'ta ms_token + parola
/// özeti, cracked'da orijinal/hesap parola özeti. Yeni cihazda veya cihaz
/// bağı düştüğünde sahiplik kapısının geçmesini sağlar.
fn kanit_ekle(govde: &mut serde_json::Value, h: &HesapKimlik) {
    let Some(obj) = govde.as_object_mut() else { return };
    if h.tur == "microsoft" && !h.access_token.trim().is_empty() {
        obj.insert(
            "ms_token".into(),
            serde_json::Value::String(h.access_token.trim().to_string()),
        );
    }
    let hash = if h.tur == "microsoft" {
        crate::iletisim::ms_parola_ozeti_oku(&h.id, &h.uuid)
            .or_else(|| crate::iletisim::hesap_parola_hash_oku(&h.id))
    } else {
        crate::iletisim::orijinal_parola_oku(&h.id)
            .or_else(|| crate::iletisim::hesap_parola_hash_oku(&h.id))
    };
    if let Some(hash) = hash {
        obj.insert("parola_hash".into(), serde_json::Value::String(hash));
    }
}

/// Cracked hesap orijinal (ms:) hesabin sifresiyle dogrulandi mi?
fn orijinal_parola_dogrulandi(h: &HesapKimlik) -> bool {
    h.tur == "cracked" && crate::iletisim::orijinal_parola_oku(&h.id).is_some()
}

/// Orijinal hesabin (ms:) güvenlik anahtari (eski kayitlarda sunucudan bir kez
/// ogrenilir; 60 sn cooldown ile sinirlandirilir).
static ORIJINAL_ANAHTAR_ARAMA: Mutex<Option<(std::time::Instant, String)>> = Mutex::new(None);

async fn orijinal_anahtar_ogren(h: &HesapKimlik) -> Option<String> {
    if let Ok(k) = ORIJINAL_ANAHTAR_ARAMA.lock() {
        if let Some((zaman, id)) = k.as_ref() {
            if id == &h.id && zaman.elapsed() < std::time::Duration::from_secs(60) {
                return None;
            }
        }
    }
    if let Ok(mut k) = ORIJINAL_ANAHTAR_ARAMA.lock() {
        *k = Some((std::time::Instant::now(), h.id.clone()));
    }
    let v = guvenlik_api::api_cagir::<serde_json::Value>(
        "/api/iletisim/orijinal-durum",
        json!({ "uuid": "", "ad": h.ad }),
    )
    .await
    .ok()?;
    let anahtar = v
        .get("sahip_anahtar")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if anahtar.is_empty() {
        return None;
    }
    crate::iletisim::orijinal_anahtar_yaz(&h.id, &anahtar);
    Some(anahtar)
}

/// Baglanti/rol sorgularinda kullanilacak anahtar: orijinal isimle
/// dogrulanmis cracked hesapta orijinal ms hesabin anahtari.
async fn sorgu_anahtari(h: &HesapKimlik) -> String {
    if h.tur != "cracked" {
        return h.anahtar.clone();
    }
    if let Some(a) = crate::iletisim::orijinal_anahtar_oku(&h.id) {
        return a;
    }
    if orijinal_parola_dogrulandi(h) {
        if let Some(a) = orijinal_anahtar_ogren(h).await {
            return a;
        }
    }
    h.anahtar.clone()
}

/// Çizme/katalog kapısı ÖNCESİ rolü sunucudan tazele.
///
/// Rol Discord'da verilip alınabilir: bot rol değişimini API'ye yazar, ama
/// launcher açıkken bunu duymaz. Bu yüzden HD fotoğraf / maske yükleme ve
/// katalog seçimi gibi kapılar, yerel kayda değil SUNUCUNUN rolüne bakar
/// (ulaşılamazsa yerel kayıt korunur — oyun ve mevcut kozmetik devam eder).
pub async fn rol_tazele() {
    let Some(h) = secili_hesap() else {
        return;
    };
    let anahtar = sorgu_anahtari(&h).await;
    let Ok(v) = guvenlik_api::api_cagir::<serde_json::Value>(
        "/api/baglama/durum",
        json!({ "hesap_anahtar": anahtar }),
    )
    .await
    else {
        return;
    };
    let rol = v.get("rol_yol").and_then(|x| x.as_bool()).unwrap_or(false);
    let _ = guvenlik::rol_yol_yaz(&h.anahtar, rol);
}

/// Arka plan rol kilidi yoklaması.
///
/// NEDEN RUST: launcher penceresi oyunun arkasındayken/minimize iken webview
/// zamanlayıcıları kısıtlanır (Chromium gizli sayfada `setInterval`'ı seyreltir)
/// → "etiket düştü ama kozmetik hâlâ oyunda görünüyor" durumu kalırdı. Rol
/// kontrolü burada yapılır; arayüz `yikim:yetki` olayıyla tazelenir.
pub fn rol_yoklamayi_baslat(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        // Açılışta hesap/oturum otursun; ilk tur 2 sn sonra.
        // Bot rolü/etiketi algıladığı an launcher'a yansısın diye sık yoklama
        // (v0.10.53: 10 sn ilk gecikme + 5 sn döngü "geç geldi" şikâyetiydi).
        // Performans: 1.5 sn'lik sık yoklama (dakikada 40 istek) 60 sn'ye indirildi.
        // Pencere odaklanınca arayüz zaten anında taze soruyor; rol değişimi
        // acil değil. İlk tur 5 sn sonra (açılış/oturum oturması için).
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        loop {
            rol_kilidini_yokla(Some(&app)).await;
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
    });
}

/// Yerel yetki kaydında yalnız doğrulama/rol alanlarını güncelle.
/// Kayıt yoksa `h` bilgileriyle oluşturulur (ad/tur boş kalmaz); sahip kilidi
/// ve offline izin süresi korunur. Anahtar eşleşmesi toleranslıdır
/// (büyük/küçük harf, UUID tireleri) ve yazılan anahtar `h.anahtar` biçimine
/// normalize edilir → listede aynı hesabın iki kaydı oluşmaz.
fn yerel_rol_dogrulama_yaz(h: &HesapKimlik, dogrulandi: bool, rol_yol: bool) {
    let liste = guvenlik::hesaplari_oku();
    let mevcut = liste
        .into_iter()
        .find(|k| hesap_yetki::anahtar_esit(&k.anahtar, &h.anahtar));
    let mut k = mevcut.unwrap_or_else(|| guvenlik::HesapYetkiKayit {
        anahtar: h.anahtar.clone(),
        ad: h.ad.clone(),
        tur: h.tur.clone(),
        dogrulandi: false,
        rol_yol: false,
        kozmetik_serbest: false,
        sahip_kilidi: false,
        offline_izin_bitis: 0,
        guncellendi: 0,
    });
    if k.anahtar == h.anahtar
        && k.dogrulandi == dogrulandi
        && k.rol_yol == rol_yol
        && k.kozmetik_serbest == dogrulandi
    {
        return;
    }
    k.anahtar = h.anahtar.clone();
    k.dogrulandi = dogrulandi;
    k.rol_yol = rol_yol;
    k.kozmetik_serbest = dogrulandi;
    k.guncellendi = crate::core::now_millis();
    guvenlik::hesap_kaydet(&k);
}

/// Tek tur: sunucudan rol/bağlantı durumunu sor; çizim izni değiştiyse
/// kozmetikleri ANINDA uygula ve arayüze haber ver.
///
/// API kapalıysa hiçbir şey yapılmaz (fail-open): sunucuya ulaşamadan
/// kilitlemek, çevrimdışı oyuncunun kozmetiğini haksız yere kaldırırdı.
pub async fn rol_kilidini_yokla(app: Option<&tauri::AppHandle>) {
    let Some(h) = secili_hesap() else {
        return;
    };
    let anahtar = sorgu_anahtari(&h).await;
    let Ok(v) = guvenlik_api::api_cagir::<serde_json::Value>(
        "/api/baglama/durum",
        json!({ "hesap_anahtar": anahtar }),
    )
    .await
    else {
        return;
    };

    let rol_yol = v.get("rol_yol").and_then(|x| x.as_bool()).unwrap_or(false);
    let baglandi = v.get("baglandi").and_then(|x| x.as_bool()).unwrap_or(false);
    let sifre_var = v.get("sifre_var").and_then(|x| x.as_bool()).unwrap_or(false);
    let once = hesap_yetki::yerel_yetki(&h.anahtar);
    // Orijinal isimle sifre dogrulandiysa hesap zaten dogrulanmistir; bot
    // baglantisi tekrar aranmaz (rol sunucudan gelir). Yerel kayıt bir kez
    // doğrulandıysa API geçici olarak `baglandi=false` dönse bile düşürülmez
    // (yapışkan): aksi hâlde oyunda ✕ geri gelir, kozmetik kapanır.
    let orij_parola = orijinal_parola_dogrulandi(&h);
    let dogrulandi =
        orij_parola || once.dogrulandi || (baglandi && sifre_var);
    let rol_degisti = once.rol_yol != rol_yol;
    let dogrulama_degisti = once.dogrulandi != dogrulandi;
    if rol_degisti || dogrulama_degisti {
        // Yerel kaydı da API'nin son bildiği duruma getir: `hesap_durumunu_uygula`
        // ve çevrimdışı fail-open kapısı bu kaydı okur; bayat "doğrulandı"
        // rol düşüşünde özel kozmetiği açık bırakırdı.
        yerel_rol_dogrulama_yaz(&h, dogrulandi, rol_yol);
    }
    if dogrulama_degisti {
        // Kurulum bayrakları + açık oyuna canlı işaret (✕ anında kalkar).
        guvenlik::aktif_hesap_yaz(&h.anahtar);
        guvenlik::degisim_isareti_yaz("dogrulama", &h.anahtar);
    }
    let simdi = hesap_yetki::HesapYetki {
        anahtar: once.anahtar.clone(),
        ad: once.ad.clone(),
        tur: once.tur.clone(),
        dogrulandi,
        rol_yol,
        kozmetik_serbest: dogrulandi,
        offline_izin_bitis: once.offline_izin_bitis,
        sahip_kilidi: once.sahip_kilidi,
    };
    let cizim_serbest = hesap_yetki::cizim_izinli(&simdi);
    let izin_degisti = hesap_yetki::cizim_izinli(&once) != cizim_serbest;
    if !izin_degisti && !rol_degisti && !dogrulama_degisti {
        return; // hiçbir şey değişmedi: dosyalara dokunma
    }
    if izin_degisti {
        guvenlik::aktif_hesap_yaz(&h.anahtar);
        crate::kozmetik::hesap_durumunu_uygula(&h.anahtar);
        // Katalog + kurulum kopyaları + açık oyundaki mod için değişim işareti:
        // etiket kalkınca oyun içi gardırop da yalnız varsayılan YIKIM
        // pelerini/elitrasını görür; etiket gelince özel tasarım geri döner.
        crate::kozmetik_kopru::katalog_yenile_anahtar(
            &h.uuid.replace('-', "").to_lowercase(),
            &h.anahtar,
        );
    }
    if let Some(app) = app {
        let _ = app.emit(
            "yikim:yetki",
            json!({
                "anahtar": h.anahtar,
                "cizim_serbest": cizim_serbest,
                "kozmetik_serbest": hesap_yetki::kozmetik_izinli(&simdi),
                "rol_yol": rol_yol,
                "dogrulandi": dogrulandi,
            }),
        );
    }
}

/// Yerel yetki kaydını API yanıtından güncelle.
fn yerel_kaydet(h: &HesapKimlik, dogrulandi: bool, rol_yol: bool, bitis: i64) {
    guvenlik::hesap_kaydet(&guvenlik::HesapYetkiKayit {
        anahtar: h.anahtar.clone(),
        ad: h.ad.clone(),
        tur: h.tur.clone(),
        dogrulandi,
        rol_yol,
        kozmetik_serbest: dogrulandi,
        sahip_kilidi: false,
        offline_izin_bitis: bitis,
        guncellendi: crate::core::now_millis(),
    });
}

/// Doğrulama/şifre durumu değişti: yerel kayıt + kurulum bayrakları +
/// AÇIK OYUN için canlı değişim işareti (mod anında tazelenir).
///
/// KULLANICI ŞİKAYETİ (B maddesi): Ayarlar'da doğrulama yapılınca ✕ işareti
/// menü değiştirilene kadar duruyordu. `aktif_hesap_yaz` kurulumlara yazsa
/// da arayüz bunu yalnız sayfa yeniden çizilince öğreniyordu. Bu yardımcı
/// tek yerde "yaz + işaret bırak" yapar; çağıran komut arayüze olay yayar.
fn durumu_yansit(h: &HesapKimlik, tur: &str) {
    // `durum_degisti` = aktif bayrak (kurulumlara) + canlı değişim işareti.
    // İkisi birlikte yazılır: arayüz ✕ işaretini yerelden, mod işaretten okur.
    guvenlik::durum_degisti(&h.anahtar, tur);
}

/// API yanıtındaki hata nedenini Türkçe kullanıcı mesajına çevir.
///
/// Worker HTTP durumu yerine gövdedeki kısa neden döner (`parola_yok`,
/// `baglanti_yok`, `parola_var`, `eski_parola_sifirla`, `cihaz 24 saat
/// kilitli`, `parola hatali (N hakki)`, `kod ...`). Bunları arayüzde
/// ham metin göstermemek için burada sadeleyip Türkçeleştiriyoruz.
fn hata_mesaji(ham: &str) -> String {
    let m = ham.trim();
    if m.contains("kilit") || m.contains("423") {
        return "Çok fazla hatalı deneme — bu cihaz 24 saat kilitli. Sonra tekrar dene.".into();
    }
    if m.contains("eski_parola_sifirla") {
        return "Bu şifre eski bir sürümde oluşturulmuş. «Şifremi unuttum» ile yeni şifre belirle.".into();
    }
    if m.contains("parola_var") {
        return "Bu hesabın şifresi zaten var — giriş yapmayı dene.".into();
    }
    if m.contains("parola_yok") {
        return "Bu hesabın şifresi yok — aşağıdan şifreni oluştur.".into();
    }
    if m.contains("baglanti_yok") {
        return "Önce hesabını Discord'da /bagla koduyla bağla.".into();
    }
    if m.contains("baglanti bulunamadi") {
        return "Önce hesabını Discord'da /bagla koduyla bağla.".into();
    }
    if m.contains("parola hatali") {
        return "Şifre hatalı — tekrar dene (5 hatalı denemede cihaz 24 saat kilitlenir).".into();
    }
    if m.contains("hesap baska bir discord") {
        return "Bu hesap başka bir Discord hesabına bağlı.".into();
    }
    if m.contains("discord_id eksik") {
        return "Discord kimliği alınamadı — bot komutunu tekrar dene.".into();
    }
    if m.contains("kod bulunamadi") || m.contains("kod gecersiz") || m.contains("kod bulunamadi") {
        return "Kod geçersiz — kodun doğru ve süresi dolmamış olduğundan emin ol.".into();
    }
    if m.contains("kod kullanilmis") {
        return "Bu kod daha önce kullanılmış — yeni kod al.".into();
    }
    if m.contains("kod suresi doldu") {
        return "Kodun süresi doldu (10 dakika) — yeni kod al.".into();
    }
    if m.contains("hesap bulunamadi") {
        return "Hesap bulunamadı — kullanıcı adını kontrol et.".into();
    }
    if m.starts_with("api_kapali") || m.contains("api_kapali") {
        return "Sunucuya ulaşılamıyor — bağlantını kontrol edip tekrar dene.".into();
    }
    format!("İşlem olmadı: {m}")
}

/// Genel durum: cihaz, API, bot, bağlantı ve kozmetik izinleri.
#[tauri::command]
pub async fn cmd_guvenlik_durum(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    let cihaz = guvenlik::cihaz_kimligi_al(true);
    let hesap = secili_hesap();

    let mut api_acik = false;
    let mut bot_acik = false;
    let mut sunucu_anahtar = String::new();
    if let Ok(saglik) = guvenlik_api::api_saglik_ayrinti().await {
        api_acik = saglik.get("durum").and_then(|v| v.as_str()) == Some("ok");
        bot_acik = saglik.get("bot_acik").and_then(|v| v.as_bool()).unwrap_or(false);
        sunucu_anahtar = saglik
            .get("sunucu_genel_anahtar")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
    }

    let yerel = hesap
        .as_ref()
        .map(|h| hesap_yetki::yerel_yetki(&h.anahtar))
        .unwrap_or_default();

    let mut baglandi = false;
    let mut sifre_var = false;
    let mut discord_ad = String::new();
    // Rol bilgisi API'den UZAKTAN yetkilidir: sunucuya ulaşılıyorsa yerel
    // kayıt "rol var" dese bile, rol oyuncu arasında kaldırılmış olabileceği
    // gibi, API'nin döndürdüğü değer geçerlidir ve diske yazılır (HD fotoğraf /
    // maske yükleme bu kapıya bakıyor — eskiden rol yalnızca girişte
    // kaydedildiği için "rol var ama yükleme reddediliyor" durumu çıkıyordu).
    let mut rol_yol = yerel.rol_yol;
    let mut neden = String::new();

    // Bağlantı/rol durumunu API'den tazele (ulaşılamazsa yerel kayıt korunur)
    if api_acik {
        if let Some(h) = hesap.as_ref() {
            if let Ok(v) = cmd_guvenlik_baglama_durum().await {
                baglandi = v.get("baglandi").and_then(|x| x.as_bool()).unwrap_or(false);
                sifre_var = v.get("sifre_var").and_then(|x| x.as_bool()).unwrap_or(false);
                rol_yol = v.get("rol_yol").and_then(|x| x.as_bool()).unwrap_or(false);
                discord_ad = v
                    .get("discord_ad")
                    .and_then(|x| x.as_str())
                    .unwrap_or_default()
                    .to_string();
                // Discord adı oyun içi "Hesaplar" panelinde gösterilir.
                if !discord_ad.trim().is_empty() {
                    guvenlik::discord_ad_yaz(&h.anahtar, discord_ad.trim());
                }
            }
        }
    }

    // Bağlantı varsa ama şifre yoksa kozmetik kapalı kalır: giriş yapılmadıysa
    // `dogrulandi` yalnızca yerel kayıttan gelir.
    //
    // Orijinal hesap ismiyle cracked girişte kullanıcı orijinal hesabın
    // YIKIMLient şifresini doğruladıysa hesap doğrulanmış sayılır; Discord
    // `/bagla` adımı tekrar istenmez (rol bilgisi orijinal ms hesaptan gelir).
    let orij_parola = hesap.as_ref().map(orijinal_parola_dogrulandi).unwrap_or(false);
    // Gizli depodaki parola özeti/orijinal anahtar kanıtı da doğrulama sayılır:
    // `hesaplar.json` kaydı bir noktada `false` yazılmış olsa bile hesap
    // doğrulanmış kalır (yapışkan).
    let kanit = hesap
        .as_ref()
        .map(|h| guvenlik::dogrulama_kaniti_var(&h.anahtar))
        .unwrap_or(false);
    let dogrulandi = orij_parola || yerel.dogrulandi || kanit || (baglandi && sifre_var);
    // Rol/doğrulama değiştiyse (verildi / kaldırıldı) yerel kaydı güncelle
    // (hesap_durumunu_uygula ve fail-open bu kaydı okur). API kapalıysa dokunma.
    if api_acik {
        if let Some(h) = hesap.as_ref() {
            if yerel.rol_yol != rol_yol || yerel.dogrulandi != dogrulandi {
                yerel_rol_dogrulama_yaz(h, dogrulandi, rol_yol);
            }
        }
    }
    let etkin_baglandi = baglandi || orij_parola || dogrulandi;
    if !etkin_baglandi {
        neden = "baglanti_yok".into();
    } else if !dogrulandi {
        neden = "parola_yok".into();
    }

    let yetki = hesap_yetki::HesapYetki {
        anahtar: yerel.anahtar.clone(),
        ad: yerel.ad.clone(),
        tur: yerel.tur.clone(),
        dogrulandi,
        rol_yol,
        kozmetik_serbest: dogrulandi,
        offline_izin_bitis: yerel.offline_izin_bitis,
        sahip_kilidi: yerel.sahip_kilidi,
    };

    let cizim_serbest = hesap_yetki::cizim_izinli(&yetki);
    let kozmetik_serbest = hesap_yetki::kozmetik_izinli(&yetki);

    // Aktif hesabı kurulumlara köprüle
    let mut kilit_degisti = false;
    if let Some(h) = hesap.as_ref() {
        guvenlik::aktif_hesap_yaz(&h.anahtar);
        // ROL KİLİDİ: çizim izni değiştiyse (rol düştü/verildi, doğrulama
        // kayboldu) kozmetikleri HEMEN uygula — yeniden başlatma bekleme.
        // API kapalıysa yerel kayıt korunur (fail-open): sunucuya ulaşamadan
        // kilitlemek, çevrimdışı oyuncunun kozmetiğini haksız yere silerdi.
        if api_acik {
            let once = hesap_yetki::cizim_izinli(&yerel);
            if once != cizim_serbest {
                crate::kozmetik::hesap_durumunu_uygula(&h.anahtar);
                // Katalog + dosyalar + değişim işareti: açık oyundaki mod da
                // anında görsün (etiket kalktı/geri geldi).
                crate::kozmetik_kopru::katalog_yenile_anahtar(
                    &h.uuid.replace('-', "").to_lowercase(),
                    &h.anahtar,
                );
                kilit_degisti = true;
            }
        }
        // B maddesi: doğrulama durumu bu çağrıda DEĞİŞTİYSE (Discord'da /bagla
        // yapıldı, launcher bunu "Kontrol et" ile öğrendi) hem arayüzün ✕
        // işareti hem de AÇIK OYUN anında güncellenir — menü değiştirmeye
        // gerek kalmaz. `degisim.json` işareti modun hemen okumasını sağlar.
        let dogrulandi_degisti = yerel.dogrulandi != dogrulandi;
        if dogrulandi_degisti {
            guvenlik::degisim_isareti_yaz("dogrulama", &h.anahtar);
            kilit_degisti = true;
        }
    }

    // Arayüze anında haber: 5 sn'lik yoklamayı beklemeden kozmetik sayfası,
    // ana sayfa vitrini ve ad rozeti tazelenir.
    //
    // B maddesi: ayrıca `yikim:guvenlik` yayınlanır — arayüz bunu görünce
    // YALNIZ güvenlik/hesap kartlarını yeniden çizer (sayfa tamamını değil).
    // Kullanıcı şikayeti: "Ayarlar'da doğrulama yaptım ama ✕ işareti menü
    // değiştirene kadar duruyordu" — kaynak: durum değişince arayüze haber
    // gitmiyordu, yalnız sayfa yeniden açıldığında okunuyordu.
    let durum_ozeti = json!({
        "anahtar": hesap.as_ref().map(|h| h.anahtar.clone()).unwrap_or_default(),
        "cizim_serbest": cizim_serbest,
        "kozmetik_serbest": kozmetik_serbest,
        "rol_yol": rol_yol,
        "dogrulandi": dogrulandi,
    });
    if kilit_degisti {
        let _ = app.emit("yikim:yetki", durum_ozeti.clone());
    }
    let ozet_metin = durum_ozeti.to_string();
    let onceki = SON_GUVENLIK_OZETI.lock().ok().and_then(|g| g.clone());
    if onceki.as_deref() != Some(ozet_metin.as_str()) {
        if let Ok(mut g) = SON_GUVENLIK_OZETI.lock() {
            *g = Some(ozet_metin);
        }
        let _ = app.emit("yikim:guvenlik", durum_ozeti);
    }

    Ok(json!({
        "cihaz_hazir": cihaz.is_some(),
        "cihaz_id": cihaz.as_ref().map(|c| c.cihaz_id.clone()).unwrap_or_default(),
        "api_acik": api_acik,
        "bot_acik": bot_acik,
        "sunucu_anahtar": sunucu_anahtar,
        "hesap": hesap.as_ref().map(|h| json!({
            "anahtar": h.anahtar,
            "ad": h.ad,
            "tur": h.tur,
            "uuid": h.uuid,
        })),
        "baglandi": etkin_baglandi,
        // İlk kez mi? Şifre yoksa launcher "giriş yap" değil "şifre oluştur"
        // adımını gösterir. API kapalıyken yerel kayıt esas alınır.
        "sifre_var": if api_acik {
            sifre_var || orij_parola || dogrulandi
        } else {
            yerel.dogrulandi || orij_parola || kanit
        },
        "dogrulandi": dogrulandi,
        "discord_ad": discord_ad,
        "neden": neden,
        "yetki": yetki,
        "kozmetik_serbest": kozmetik_serbest,
        "cizim_serbest": cizim_serbest,
        "carpi": hesap_yetki::carpi_goster(&yetki),
    }))
}

/// Launcher'ın gösterdiği bağlama kodunu üret (ya da mevcut kodu döndür).
#[tauri::command]
pub async fn cmd_guvenlik_baglama_kod() -> Result<serde_json::Value, String> {
    let h = secili_hesap().ok_or("hesap yok")?;
    let mut govde = json!({
        "hesap_anahtar": h.anahtar,
        "hesap_ad": h.ad,
        "tur": h.tur,
        "uuid": h.uuid,
    });
    kanit_ekle(&mut govde, &h);
    guvenlik_api::api_cagir("/api/baglama/kod", govde).await
}

/// Bağlantı durumunu sor (arayüz yoklama yapar).
static BAGLAMA_CACHE: std::sync::Mutex<
    Option<(std::time::Instant, String, serde_json::Value)>,
> = std::sync::Mutex::new(None);
const BAGLAMA_OMRU: std::time::Duration = std::time::Duration::from_secs(5);

pub fn baglama_onbellegi_temizle() {
    if let Ok(mut k) = BAGLAMA_CACHE.lock() {
        *k = None;
    }
}

#[tauri::command]
pub async fn cmd_guvenlik_baglama_durum() -> Result<serde_json::Value, String> {
    let h = secili_hesap().ok_or("hesap yok")?;
    let anahtar = sorgu_anahtari(&h).await;
    if let Ok(k) = BAGLAMA_CACHE.lock() {
        if let Some((zaman, cache_anahtar, deger)) = k.as_ref() {
            if cache_anahtar == &anahtar && zaman.elapsed() < BAGLAMA_OMRU {
                return Ok(deger.clone());
            }
        }
    }
    let deger: serde_json::Value = guvenlik_api::api_cagir(
        "/api/baglama/durum",
        json!({ "hesap_anahtar": anahtar }),
    )
    .await?;
    if let Ok(mut k) = BAGLAMA_CACHE.lock() {
        *k = Some((std::time::Instant::now(), anahtar, deger.clone()));
    }
    Ok(deger)
}

/// Şifre ile giriş doğrula; başarılıysa yerel yetki 7 gün için yazılır.
///
/// KÖK NEDEN (A maddesi — "ilk kez indiren kullanıcı giriş yapamıyor"):
/// `/api/giris/dogrula` Microsoft/doğrulanmış ama ŞİFRESİZ hesapta HTTP 200
/// ile `{dogrulandi:false, neden:"parola_yok"}` döner. Eski launcher bunu
/// "giriş başarısız" saymayıp sessizce geçiyordu → kullanıcı "şifremde sorun
/// var" diyordu. Artık bu durum `Err` olarak döner ve arayüz DOĞRUDAN şifre
/// oluşturma adımını açar (neden gövdede taşınır).
#[tauri::command]
pub async fn cmd_guvenlik_giris(parola_hash: String) -> Result<serde_json::Value, String> {
    let h = secili_hesap().ok_or("hesap yok")?;
    // IP yalnız ilk girişte sunucuya yazılır; 7 gün sonra sunucu kendisi siler.
    let ip = guvenlik_api::genel_ip().await;
    let v = guvenlik_api::api_cagir::<serde_json::Value>(
        "/api/giris/dogrula",
        json!({
            "hesap_anahtar": h.anahtar,
            "hesap_ad": h.ad,
            "tur": h.tur,
            "parola_hash": parola_hash,
            "ip": ip,
            // A maddesi: sunucudaki `hesap.uuid` sütunu boş kaldığı için
            // isim çözümlemesi (arkadaş listesi, OneClient oyuncu adı)
            // HAM UUID gösteriyordu. Gerçek UUID buradan taşınır.
            "uuid": h.uuid,
        }),
    )
    .await;

    let v = match v {
        Ok(v) => v,
        // Hata mesajını Türkçeleştir (ham "api_hata 409: parola_yok" değil).
        Err(e) => return Err(hata_mesaji(&e)),
    };

    let dogrulandi = v.get("dogrulandi").and_then(|x| x.as_bool()).unwrap_or(false);
    let rol_yol = v.get("rol_yol").and_then(|x| x.as_bool()).unwrap_or(false);
    let bitis = v.get("yetki_bitis").and_then(|x| x.as_i64()).unwrap_or(0);
    if !dogrulandi {
        // Sunucu 200 döndü ama giriş onaylanmadı: neden gövdede. Bu BİR
        // HATADIR — arayüz kullanıcıya ne yapması gerektiğini söylemeli.
        let neden = v
            .get("neden")
            .and_then(|x| x.as_str())
            .unwrap_or("dogrulanamadi");
        return Err(format!("neden:{neden}"));
    }
    crate::iletisim::hesap_parola_hash_yaz(&h.id, parola_hash.trim());
    yerel_kaydet(&h, true, rol_yol, bitis);
    baglama_onbellegi_temizle();
    // B maddesi: giriş sonrası ✕ işareti ve oyun içi durum ANINDA güncellenir.
    durumu_yansit(&h, "dogrulama");
    Ok(v)
}

/// "Şifremi unuttum" — tek seferlik sıfırlama KODUNU İSTE.
///
/// Kodun kenderi LAUNCHER'A DÖNMEZ: Discord botu onu hesabın bağlı olduğu
/// kullanıcıya DM'le iletir. Launcher yalnız "istek alındı" bilgisini görür
/// ve kullanıcıyı Discord'daki `/sifirla <kullanıcı adı>` komutuna yönlendirir.
///
/// GÜVENLİK: hesap Discord'a bağlı olmalı + bot çevrimiçi olmalı + saatte
/// en fazla 5 istek (worker `sifirlaIstek`). Yanıt hesabın var olup
/// olmadığını sızdırmaz (bağlantı yoksa "bağlantı yok" döner).
#[tauri::command]
pub async fn cmd_guvenlik_sifirla_istek() -> Result<serde_json::Value, String> {
    let h = secili_hesap().ok_or("hesap yok")?;
    let v = guvenlik_api::api_cagir::<serde_json::Value>(
        "/api/sifirla/istek",
        json!({ "hesap_anahtar": h.anahtar }),
    )
    .await;
    let v = match v {
        Ok(v) => v,
        Err(e) => return Err(hata_mesaji(&e)),
    };
    baglama_onbellegi_temizle();
    Ok(v)
}

/// "Şifremi unuttum" kodunu doğrula ve yeni şifre kur.
///
/// Kod tek seferlik + 10 dakika geçerli (worker `/api/sifirla/dogrula`).
/// Ayrıca cihaz kilidi (5 hatalı deneme) korunur.
#[tauri::command]
pub async fn cmd_guvenlik_sifirla(kod: String, parola_hash: String) -> Result<serde_json::Value, String> {
    let v = guvenlik_api::api_cagir(
        "/api/sifirla/dogrula",
        json!({ "kod": kod, "parola_hash": parola_hash }),
    )
    .await;
    let v = match v {
        Ok(v) => v,
        Err(e) => return Err(hata_mesaji(&e)),
    };
    baglama_onbellegi_temizle();
    // Şifre değişti: açık oyun + arayüz ✕ işareti anında tazelensin.
    if let Some(h) = secili_hesap() {
        crate::iletisim::hesap_parola_hash_yaz(&h.id, parola_hash.trim());
        durumu_yansit(&h, "sifre");
    }
    Ok(v)
}

/// İlk şifreyi oluştur (yalnız Discord bağı doğrulandıktan sonra).
///
/// KÖK NEDEN (A maddesi): worker `/api/parola/kur` yalnız `hesap_anahtar`
/// alıyordu; doğrulama YAPILMIŞ ama sunucuda `hesap` satırı OLUŞMAMIŞ
/// Microsoft hesapta 404 "hesap yok" dönüyordu. Discord /bagla akışı hesap
/// satırını zaten oluşturur; yine de burada `hesapYoksaOlusturGetir` ile
/// aynı gövde gönderilerek (ad + tur) satır yoksa oluşturulur, sonra parola
/// kurulur. Böylece "doğrulandı ama şifre yok" hesapta kullanıcı ilk
/// şifresini sorunsuz oluşturur.
#[tauri::command]
pub async fn cmd_guvenlik_parola_kur(parola_hash: String) -> Result<serde_json::Value, String> {
    let h = secili_hesap().ok_or("hesap yok")?;
    let ip = guvenlik_api::genel_ip().await;
    // ÖNCE hesap satırını garanti et (yoksa oluştur) — "hesap yok" 404'ü
    // bu yüzden oluşuyordu.
    let mut garanti = json!({
        "hesap_anahtar": h.anahtar,
        "hesap_ad": h.ad,
        "tur": h.tur,
        "uuid": h.uuid,
    });
    kanit_ekle(&mut garanti, &h);
    let _ = guvenlik_api::api_cagir::<serde_json::Value>("/api/hesap/garanti", garanti).await;
    let mut govde = json!({
        "hesap_anahtar": h.anahtar,
        "hesap_ad": h.ad,
        "tur": h.tur,
        "parola_hash": parola_hash,
        "ip": ip,
        "uuid": h.uuid,
    });
    kanit_ekle(&mut govde, &h);
    let v = guvenlik_api::api_cagir::<serde_json::Value>("/api/parola/kur", govde).await;
    let v = match v {
        Ok(v) => v,
        Err(e) => return Err(hata_mesaji(&e)),
    };
    crate::iletisim::hesap_parola_hash_yaz(&h.id, parola_hash.trim());
    baglama_onbellegi_temizle();
    Ok(v)
}

/// Orijinal (Microsoft) hesap ismi kapisi - cracked isim girilirken sorulur.
///
/// Kullanicinin yazdigi `ad` sunucuda kayitli bir orijinal (ms:) hesaba aitse
/// ve o hesabin YIKIMLient sifresi varsa `{ gerekli: true, sifre_var: true }`
/// doner; arayuz o hesabin YIKIMLient sifresini sorar. Boylece orijinal
/// hesabin ismini cracked kullanan kisi ancak sifreyi bilirse kozmetik ve
/// DM'lere erisebilir.
#[tauri::command]
pub async fn cmd_orijinal_durum(ad: String) -> Result<serde_json::Value, String> {
    let ad = ad.trim().to_string();
    if ad.is_empty() {
        return Ok(json!({ "gerekli": false }));
    }
    let v = guvenlik_api::api_cagir::<serde_json::Value>(
        "/api/iletisim/orijinal-durum",
        json!({ "uuid": "", "ad": ad }),
    )
    .await?;
    Ok(v)
}

/// Orijinal hesabin YIKIMLient sifresini dogrula. Dogruysa parola ozeti
/// (duz parola degil) bu cracked hesap kimligi icin saklanir; boylece oyun
/// acilirken oturum jetonu orijinal hesabin kimligiyle alinabilir.
#[tauri::command]
pub async fn cmd_orijinal_dogrula(
    app: tauri::AppHandle,
    ad: String,
    parola_hash: String,
) -> Result<serde_json::Value, String> {
    let ad = ad.trim().to_string();
    if ad.is_empty() || parola_hash.trim().is_empty() {
        return Err("isim/parola eksik".into());
    }
    // Cracked hesabin kendi UUID'si (offline-mode algoritmasi).
    let acc = crate::auth::offline_account(&ad);
    let v = match guvenlik_api::api_cagir::<serde_json::Value>(
        "/api/iletisim/orijinal-dogrula",
        json!({
            "uuid": acc.uuid,
            "ad": ad,
            "parola_hash": parola_hash.trim(),
        }),
    )
    .await
    {
        Ok(v) => v,
        Err(e) => return Err(hata_mesaji(&e)),
    };
    if v.get("dogru").and_then(|x| x.as_bool()).unwrap_or(false) {
        // Sifre dogru: hem orijinal parola ozetini hem orijinal ms hesabin
        // güvenlik anahtarini sakla. Yerel yetkiyi de dogrulandi yaz ki
        // kullanici sifreyle giris yaptiktan sonra Discord /bagla adimi
        // tekrar istenmesin.
        crate::iletisim::orijinal_parola_yaz(&acc.id, parola_hash.trim());
        let sahip = v
            .get("sahip_anahtar")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if !sahip.is_empty() {
            crate::iletisim::orijinal_anahtar_yaz(&acc.id, &sahip);
        }
        let anahtar = hesap_yetki::hesap_anahtari(&ad, "cracked", &acc.uuid);
        let h = HesapKimlik {
            id: acc.id.clone(),
            anahtar: anahtar.clone(),
            ad: ad.clone(),
            tur: "cracked".into(),
            uuid: acc.uuid.clone(),
            access_token: String::new(),
        };
        let once = hesap_yetki::yerel_yetki(&anahtar);
        let rol_yol = v
            .get("rol_yol")
            .and_then(|x| x.as_bool())
            .unwrap_or(once.rol_yol);
        let yetki = hesap_yetki::HesapYetki {
            anahtar: anahtar.clone(),
            ad: ad.clone(),
            tur: "cracked".into(),
            dogrulandi: true,
            rol_yol,
            kozmetik_serbest: true,
            offline_izin_bitis: once.offline_izin_bitis,
            sahip_kilidi: once.sahip_kilidi,
        };
        guvenlik::hesap_kaydet(&guvenlik::HesapYetkiKayit {
            anahtar: anahtar.clone(),
            ad: ad.clone(),
            tur: "cracked".into(),
            dogrulandi: true,
            rol_yol,
            kozmetik_serbest: true,
            sahip_kilidi: once.sahip_kilidi,
            offline_izin_bitis: once.offline_izin_bitis,
            guncellendi: crate::core::now_millis(),
        });
        baglama_onbellegi_temizle();
        durumu_yansit(&h, "dogrulama");
        let ozet = json!({
            "anahtar": anahtar,
            "cizim_serbest": hesap_yetki::cizim_izinli(&yetki),
            "kozmetik_serbest": hesap_yetki::kozmetik_izinli(&yetki),
            "rol_yol": rol_yol,
            "dogrulandi": true,
        });
        let _ = app.emit("yikim:yetki", ozet.clone());
        let _ = app.emit("yikim:guvenlik", ozet);
    }
    Ok(v)
}

/// Tüm hesapların doğrulama özeti — arayüz ad başındaki ✕ işaretini
/// çevrimdışıyken bile gösterebilsin (yerel kayıttan okunur).
#[tauri::command]
pub fn cmd_guvenlik_ozet() -> serde_json::Value {
    let hesaplar: Vec<serde_json::Value> = commands::load_accounts()
        .iter()
        .map(|a| {
            let tur = if a.kind == "microsoft" { "microsoft" } else { "cracked" };
            let anahtar = hesap_yetki::hesap_anahtari(&a.name, tur, &a.uuid);
            let mut y = hesap_yetki::yerel_yetki(&anahtar);
            // Orijinal isimle sifre dogrulanmis cracked hesap dogrulanmis sayilir.
            if tur == "cracked" && crate::iletisim::orijinal_parola_oku(&a.id).is_some() {
                y.dogrulandi = true;
                y.kozmetik_serbest = true;
            }
            json!({
                "id": a.id,
                "anahtar": anahtar,
                "ad": a.name,
                "dogrulandi": y.dogrulandi,
                "rol_yol": y.rol_yol,
                "carpi": hesap_yetki::carpi_goster(&y),
                "kozmetik_serbest": hesap_yetki::kozmetik_izinli(&y),
                "cizim_serbest": hesap_yetki::cizim_izinli(&y),
            })
        })
        .collect();
    json!({ "hesaplar": hesaplar })
}

/// Kozmetik/skin değiştirme izni var mı? (arayüz düğmelerini kilitlemek için)
#[tauri::command]
pub async fn cmd_hesap_yetki() -> Result<serde_json::Value, String> {
    let h = secili_hesap().ok_or("hesap yok")?;
    let mut y = hesap_yetki::yerel_yetki(&h.anahtar);
    if orijinal_parola_dogrulandi(&h) {
        y.dogrulandi = true;
        y.kozmetik_serbest = true;
    }
    Ok(json!({
        "anahtar": h.anahtar,
        "ad": h.ad,
        "dogrulandi": y.dogrulandi,
        "rol_yol": y.rol_yol,
        "kozmetik_serbest": hesap_yetki::kozmetik_izinli(&y),
        "cizim_serbest": hesap_yetki::cizim_izinli(&y),
        "carpi": hesap_yetki::carpi_goster(&y),
        "offline_izin_bitis": y.offline_izin_bitis,
    }))
}

/// Bir hesabın kozmetiğini kurulumlara uygula (hesap değişince çağrılır).
///
/// v0.10.53: senkron komuttu — disk yazımı sürerken ana iş parçacığını
/// tutuyor, kilit çakışmasında tüm arayüz (sekmeler, Durdur, kapatma)
/// donuyordu. Artık `spawn_blocking` içinde çalışır.
#[tauri::command]
pub async fn cmd_hesap_kozmetik_uygula(anahtar: String) -> Result<serde_json::Value, String> {
    let yazilan = tauri::async_runtime::spawn_blocking(move || {
        let yazilan = crate::kozmetik::hesap_durumunu_uygula(&anahtar);
        guvenlik::aktif_hesap_yaz(&anahtar);
        yazilan
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(json!({ "tamam": true, "yazilan": yazilan }))
}
