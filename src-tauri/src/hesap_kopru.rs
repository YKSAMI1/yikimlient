//! OYUN İÇİ HESAP DEĞİŞTİRME KÖPRÜSÜ (launcher ↔ mod).
//!
//! Mod oyunun ana menüsünden hesap listesini gösterir; seçim launcher'a
//! dosya köprüsüyle iletilir çünkü **taze oturum jetonu** yalnızca launcher'da
//! üretilebilir (Microsoft refresh token orada durur):
//!
//!   .yikim/hesaplar.json       launcher → mod : kayıtlı hesaplar (jeton YOK)
//!   .yikim/hesap-istek.json    mod → launcher : {"id": "<hesap id>", "at": <ms>}
//!   .yikim/hesap-oturum.json   launcher → mod : {"istek": <ms>, "id", "ad",
//!                                               "uuid", "token", "tip", "hata"}
//!
//! `hesaplar.json` içinde access token BULUNMAZ: liste yalnızca isim/uuid/tür
//! taşır. Jeton, mod açıkça hesap değiştirmek istediğinde `hesap-oturum.json`
//! ile bir kez verilir (oyun süreci zaten kendi jetonunu komut satırından alır).
//!
//! Değişim tamamlanınca launcher'ın kendi seçimi de güncellenir
//! (`cfg.last_selected_account`) → bir sonraki açılış aynı hesapla başlar;
//! ayrıca `.yikim/yetki.json` yeni hesap için yeniden yazılır (atölye yetkisi
//! anında doğru hesabı yansıtsın).
//!
//! ÇOK LAUNCHER NOTU: pencere `--hesap <id>` ile açıldıysa o PIN korunur
//! (süreç-içi geçersiz kılma `secili_hesap()` içinde önce okunur) — oyun içi
//! değişim config'i günceller ama o pencerenin kimliğini zorla değiştirmez.
//! Kullanıcı arayüzden açıkça hesap seçerse pin kalkar.
//!
//! Her kurulumun cevabı KENDİ `.yikim/hesap-oturum.json` dosyasına yazılır:
//! kopya kurulumun oyunu değişir, diğer açık oyunu ETKİLEMEZ.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};

use crate::auth::Account;
use crate::config::YikimConfig;
use crate::core;
use crate::instances::Instance;

fn state_dir(inst: &Instance) -> PathBuf {
    inst.dir().join(".yikim")
}

pub fn hesaplar_path(inst: &Instance) -> PathBuf {
    state_dir(inst).join("hesaplar.json")
}

pub fn istek_path(inst: &Instance) -> PathBuf {
    state_dir(inst).join("hesap-istek.json")
}

pub fn oturum_path(inst: &Instance) -> PathBuf {
    state_dir(inst).join("hesap-oturum.json")
}

/// İki UUID aynı mı? (tireli/tiresiz yazımlar ve büyük/küçük harf farkı
/// önemsenmez: launcher `ms:<uuid>` tireli, oyun oturumu da tireli yazar;
/// eski kayıtlarda tiresiz görebiliriz.)
fn uuid_esit(a: &str, b: &str) -> bool {
    let temiz = |s: &str| {
        // "ms:<uuid>" gibi önekli kimliklerle çalışabilsin diye sondaki
        // parça alınır; düz UUID aynen kalır.
        let s = s.trim();
        let s = s.rsplit_once(':').map(|(_, k)| k).unwrap_or(s);
        s.replace('-', "").to_ascii_lowercase()
    };
    if a.trim().is_empty() || b.trim().is_empty() {
        return false;
    }
    temiz(a) == temiz(b)
}

/// İstek gövdesinden hesabı bul: önce launcher kimliği (`id`), olmazsa
/// UUID. Oyun içi köprü `id` yazar; Plus modu UUID ile sorar (launcher
/// kimliğini bilmez) — ikisi de aynı hesaba düşmeli.
fn hesap_bul<'a>(list: &'a [Account], id: &str, uuid: &str) -> Option<&'a Account> {
    if !id.is_empty() {
        if let Some(a) = list.iter().find(|a| a.id == id) {
            return Some(a);
        }
    }
    if !uuid.is_empty() {
        if let Some(a) = list.iter().find(|a| uuid_esit(&a.uuid, uuid)) {
            return Some(a);
        }
        // launcher kimliği "ms:<uuid>" / "offline:<uuid>" biçimindedir
        if let Some(a) = list
            .iter()
            .find(|a| a.id.split_once(':').map(|(_, k)| uuid_esit(k, uuid)).unwrap_or(false))
        {
            return Some(a);
        }
    }
    None
}

/// Hesap değişiminde kurulumdaki DM izlerini temizle (arşiv + okundu
/// imleçleri). Neden: eski hesabın mesajları/okundu bilgisi yeni hesapta
/// "eski + görülmüş mesaj" olarak birikiyordu. Arşiv HESABIN kendisine
/// aittir → geçişte silinir; sunucu yeni hesabın kendi verisini verir.
///
/// Kapsam YALNIZ `.yikim/sohbet` ve `.yikim/okundu`: parti/grup arşivi,
/// kozmetik, ayar ve kayıtlı dünya DOKUNULMAZ. Hata YUTULUR (en iyi çaba —
/// geçiş akışı asla bu temizliğe bağlı değildir).
fn dm_izlerini_temizle(inst: &Instance) -> usize {
    let dir = state_dir(inst);
    let mut silinen = 0usize;
    for ad in ["sohbet", "okundu"] {
        let yol = dir.join(ad);
        if !yol.exists() {
            continue;
        }
        if std::fs::remove_dir_all(&yol).is_ok() {
            silinen += 1;
        }
    }
    silinen
}

/// Hesabın yetki/kozmetik anahtarını üret (`ms:<uuid>` / `offline:<uuid>`).
/// Kozmetik deposu + yetki kaydı bu anahtarla saklanır.
pub(crate) fn anahtar_hesap(acc: &Account) -> String {
    let tur = if acc.kind == "microsoft" {
        "microsoft"
    } else {
        "cracked"
    };
    crate::hesap_yetki::hesap_anahtari(&acc.name, tur, &acc.uuid)
}

/// Kozmetik dosya adları (kurulum içi `.yikim/` yolları).
const KOZMETIK_DOSYALAR: [&str; 2] = ["pelerin.png", "elytra.png"];

/// Hesap değişiminde kozmetik durumunu TEK kurulumda, TUTARLI sırayla uygula
/// (oyun içi köprü — `degistir`).
///
/// NEDEN BU SIRA: eskiden köprü önce `katalog_yaz_hesap` (yeni hesabın SEÇİLİ
/// kozmetiğini yazar) sonra `hesap_durumunu_uygula_tek` (kurulumdaki dosyaları
/// SİLİP hesabın deposundaki tasarımı ya da GÖMÜLÜ VARSAYILANI yazar) çağırıyordu.
/// İkinci çağrı birincinin yazdığı SEÇİMİ sildiği için:
///   * seçili katalog/Mojang pelerini olan hesapta "kendi pelerini" yerine
///     varsayılan pelerin görünüyordu (kullanıcı şikayeti),
///   * yeni hesapta hiç kozmetik yoksa gömülü varsayılan zorla yazılıyordu.
///
/// DOĞRU ÖNCELİK (son yazan kazanır):
///   1. `hesap_durumunu_uygula_tek` — ESKİ hesabın kurulumdaki bütün izlerini
///      siler; yeni hesap "kapalı" dediyse işaret yazar, deposunda tasarım
///      varsa yazar, hiçbiri yoksa gömülü varsayılanı bırakır.
///   2. `katalog_yaz_hesap` — katalog + kopyaları ve YENİ hesabın SEÇİLİ
///      kozmetiğini (pelerin/elitra kataloğu ve Mojang pelerini) yazar.
///   3. [secimi_koru] — 2. adım SEÇİM yoksa dosyayı sildiğinden hesabın KENDİ
///      tasarımı (1. adım) geri yazılır; "kapalı" hesaplarda 2. adımın geri
///      yazdığı seçim dosyası kaldırılır; kozmetik izni olmayan (doğrulanmamış)
///      hesaplarda seçim dosyası geçersiz sayılır.
///
/// Kozmetik modülleri (`kozmetik.rs` / `kozmetik_kopru.rs`) kozmetik agentının
/// dosyalarıdır — burada YALNIZ sıra/koordinasyon (durum senkronu) düzeltilir.
pub fn kozmetik_gecisi_tek(inst: &Instance, acc: &crate::auth::Account) {
    let anahtar = anahtar_hesap(acc);
    crate::kozmetik::hesap_durumunu_uygula_tek(inst, &anahtar);
    crate::kozmetik_kopru::katalog_yaz_hesap(inst, acc);
    secimi_koru(inst, &anahtar);
    // Seçili hesabın kendi derisi (kitaplık seçimi ya da hesabın skini):
    // oyun içi gövde/ESC menüsü bu dosyadan okur → hesap değişince tazelenir.
    crate::commands::write_oyun_derisi(inst, acc);
    // Hesap geçişi de bir kozmetik değişimidir: açık oyun önbelleğini kırsın.
    crate::guvenlik::degisim_isareti_yaz("kozmetik", &anahtar);
}

/// Aynı koordinasyon TÜM kurulumlarda ve MERKEZİ seçimle (arayüzden hesap
/// seçimi — `cmd_select_account`): oyun açıkken de kozmetik dosyaları yeni
/// hesabın kendi seçimine göre yenilenir.
pub fn kozmetik_gecisi_tum(acc: &crate::auth::Account) {
    let anahtar = anahtar_hesap(acc);
    for inst in crate::instances::list() {
        // Çok launcher koruması: BAŞKA hesabın oyunu açık olan kuruluma dokunma.
        if crate::curtain::baska_hesabin_oyunu_acik(&inst, &acc.id) {
            continue;
        }
        crate::kozmetik::hesap_durumunu_uygula_tek(&inst, &anahtar);
        crate::kozmetik_kopru::katalog_yaz_hesap(&inst, acc);
        secimi_koru(&inst, &anahtar);
        crate::commands::write_oyun_derisi(&inst, acc);
    }
    // Açık oyun(lar) hesap değişimini (kozmetik dosyaları dahil) anında görsün.
    crate::guvenlik::degisim_isareti_yaz("kozmetik", &anahtar);
}

/// SEÇİMİ KORU (adım 3): katalog yazımı seçimi uyguladıktan sonra hesap
/// deposunun durumu seçimi ezmesin.
///
/// * "kapalı" işaretli hesap → dosya hiç olmasın (mod vanilla görünüm).
/// * SEÇİM yazıldıysa ve hesabın kozmetik izni varsa → olduğu gibi kalsın.
/// * SEÇİM yoksa ve hesabın deposunda kendi tasarımı varsa → tasarım yazılsın
///   (katalog yazımı seçim olmadığı için dosyayı silmişti).
/// * Tasarım da yok → dosya yok: mod kendi gömülü varsayılanını gösterir
///   (launcher'ın gömülü dosyasıyla AYNI görsel — kişi başına pelerin
///   dayatmak yok).
fn secimi_koru(inst: &Instance, anahtar: &str) {
    let izinli = crate::hesap_yetki::kozmetik_izinli(&crate::hesap_yetki::yerel_yetki(anahtar));
    let dir = crate::curtain::state_dir(inst);
    for ad in KOZMETIK_DOSYALAR {
        let yol = dir.join(ad);
        let kucuk = dir.join(ad.replace(".png", ".kucuk.png"));
        // "kapalı" her şeyi yeniler: katalog yazımı seçimi geri yazdıysa sil.
        if crate::guvenlik::hesap_kozmetik_kapali(anahtar, ad) {
            let _ = std::fs::remove_file(&yol);
            let _ = std::fs::remove_file(&kucuk);
            continue;
        }
        if yol.is_file() {
            // SEÇİM (katalog pelerini/kanadı veya Mojang pelerini) yazıldı.
            if izinli {
                // 64×32 yedek kopya ESKİ tasarımdan kalmış olabilir (HD dosya
                // yüklenemezse mod bu kopyaya düşer): dosyadan yeniden üret.
                match std::fs::read(&yol)
                    .ok()
                    .and_then(|png| crate::kozmetik::kucuk_png(&png))
                {
                    Some(k) => {
                        if !std::fs::read(&kucuk).is_ok_and(|mevcut| mevcut == k) {
                            let _ = std::fs::write(&kucuk, &k);
                        }
                    }
                    None => {
                        let _ = std::fs::remove_file(&kucuk);
                    }
                }
                continue;
            }
            // Doğrulanmamış / rolü olmayan hesapta özel kozmetik KAPALI:
            // seçim dosyası geçersiz sayılır (tasarım §9).
            let _ = std::fs::remove_file(&yol);
            let _ = std::fs::remove_file(&kucuk);
        }
        if izinli {
            if let Some(png) = crate::guvenlik::hesap_kozmetik_oku(anahtar, ad) {
                let _ = std::fs::write(&yol, &png);
                if let Some(k) = crate::kozmetik::kucuk_png(&png) {
                    let _ = std::fs::write(&kucuk, &k);
                }
            }
        }
    }
}

/// Oyun içi değişim BU launcher'ın kendi seçimini de güncellemeli mi?
///
/// * `sahip` yoksa (künye yok/ölü) → evet: oyun bu süreçten açıldı.
/// * `sahip` = bu sürecin seçili hesabı → evet: kullanıcı oyun içinde açıkça
///   hesap seçti, pencere de onu takip etmeli.
/// * `sahip` başka launcher'ın hesabı → HAYIR: iki launcher açıkken diğer
///   pencerenin oyununa karışmak kendi seçimimizi bozar (DM kimliği karışır).
fn secim_bu_launchera_mi(sahip: Option<&str>, kendi_id: &str) -> bool {
    match sahip {
        Some(s) if !s.trim().is_empty() => s == kendi_id,
        _ => true,
    }
}

/// Bu launcher penceresinin ŞU AN seçili hesap kimliği (`--hesap`
/// sabitlemesi dahil — oyunu hangi hesapla açtığımız buradan bilinir).
fn kendi_secim_id() -> String {
    crate::commands::secili_hesap()
        .map(|h| h.id)
        .unwrap_or_default()
}

/// `hesaplar.json` gövdesi — jeton içermez.
///
/// Aktif hesap kimliği MERKEZİ seçimden gelir: süreç-içi `--hesap`
/// geçersiz kılması varsa o (iki launcher = iki hesap), yoksa
/// `cfg.last_selected_account`.
pub fn hesaplar_json() -> Value {
    hesaplar_json_aktif(None)
}

/// `hesaplar_json`'un açık-aktif seçilen türevi. `aktif` = oyun içi hesap
/// değiştirme sonrası SEÇİLEN hesabın kimliği: hangi launcher yazarsa
/// yazsın sonuç aynı olur (iki launcher aynı isteği de görür).
pub fn hesaplar_json_aktif(aktif: Option<&str>) -> Value {
    let cfg = YikimConfig::load_or_default();
    let list = crate::commands::load_accounts();
    let aktif = aktif
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            crate::commands::secili_hesap()
                .map(|h| h.id)
                .ok()
                .filter(|id| !id.trim().is_empty())
        })
        .unwrap_or_else(|| {
            if cfg.last_selected_account.trim().is_empty() {
                list.first().map(|a| a.id.clone()).unwrap_or_default()
            } else {
                cfg.last_selected_account.clone()
            }
        });
    let hesaplar: Vec<Value> = list
        .iter()
        .map(|a| {
            // Oyun içi "Hesaplar" paneli Discord satırını launcher'dan okur:
            // doğrulama durumu yerel güvenlik kaydından, Discord adı launcher'ın
            // API'den öğrendiği değerden gelir (mod API çağırmaz).
            let tur = if a.kind == "microsoft" { "microsoft" } else { "cracked" };
            let anahtar = crate::hesap_yetki::hesap_anahtari(&a.name, tur, &a.uuid);
            let yetki = crate::hesap_yetki::yerel_yetki(&anahtar);
            json!({
                "id": a.id,
                "ad": a.name,
                "tip": a.kind,
                "uuid": a.uuid,
                "dogrulandi": yetki.dogrulandi,
                "discord": crate::guvenlik::discord_ad_oku(&anahtar).unwrap_or_default(),
            })
        })
        .collect();
    json!({
        "at": core::now_millis(),
        "aktif": aktif,
        "hesaplar": hesaplar,
    })
}

/// Tek kurulumun `.yikim/hesaplar.json` dosyasını tazele.
pub fn write_hesaplar(inst: &Instance) {
    write_hesaplar_aktif(inst, None);
}

/// `write_hesaplar`'in açık-aktif seçilen türevi (oyun içi hesap değişimi).
pub fn write_hesaplar_aktif(inst: &Instance, aktif: Option<&str>) {
    let dir = state_dir(inst);
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let govde = serde_json::to_string_pretty(&hesaplar_json_aktif(aktif)).unwrap_or_default();
    if let Err(e) = std::fs::write(dir.join("hesaplar.json"), format!("{govde}\n")) {
        core::yikim_log(format!("hesaplar.json yazılamadı: {e}"));
    }
}

/// Launcher'da hesap listesi değiştiyse tüm kurulumlara yansıt (oyun açıkken
/// mod bir sonraki okuyuşunda görür).
pub fn tum_kurulumlara_yaz() {
    for inst in crate::instances::list() {
        write_hesaplar(&inst);
    }
}

/// Bekleyen hesap isteğini işle ve modun beklediği cevabı yaz.
///
/// Ağ (jeton yenileme) gerektirebildiği için async; çağıran watcher.
///
/// `id` launcher hesap kimliği (`ms:…` / `offline:…`), `uuid` yedek arama
/// anahtarı (Plus modu UUID ile sorar).
async fn degistir(inst_id: &str, id: &str, uuid: &str, istek_no: i64) -> Value {
    let mut list = crate::commands::load_accounts();
    let Some(hedef) = hesap_bul(&list, id, uuid).cloned() else {
        return json!({ "istek": istek_no, "hata": "hesap bulunamadı" });
    };
    let mut acc: Account = hedef;
    let hedef_id = acc.id.clone();

    // BU oyun bu launcher'ın mı? (künye hangi hesap açtıysa). Pin kararı
    // DEĞİŞTİRME öncesi alınır — sonra seçili hesap zaten yeni hesap olur.
    let sahip = crate::instances::Instance::load(inst_id)
        .as_ref()
        .and_then(crate::curtain::oyun_acik_hesap);
    let bizim_oyun = secim_bu_launchera_mi(sahip.as_deref(), &kendi_secim_id());

    // Microsoft hesabında jeton süresi dolmak üzereyse tazele. Yenileme
    // başarısız olursa eski jetonla devam (oyun içi oturum yine değişir).
    if acc.kind == "microsoft" && acc.expires_at - core::now_millis() < 300_000 {
        match crate::auth::refresh_account(&acc).await {
            Ok(yeni) => {
                acc = yeni.clone();
                if let Some(hedef) = list.iter_mut().find(|a| a.id == hedef_id) {
                    *hedef = yeni;
                }
                if let Err(e) = crate::commands::save_accounts(&list) {
                    core::yikim_log(format!("hesap jetonu tazelendi ama diske yazılamadı: {e}"));
                }
            }
            Err(e) => {
                core::yikim_log(format!("hesap jetonu tazelenemedi (eski jeton kullanılacak): {e}"));
            }
        }
    }

    // Launcher'ın kendi seçimi de bu hesap olsun → sonraki açılış tutarlı.
    let mut cfg = YikimConfig::load_or_default();
    cfg.last_selected_account = acc.id.clone();
    if let Err(e) = cfg.save() {
        core::yikim_log(format!("seçili hesap yazılamadı: {e}"));
    }

    // OYUN İÇİ SEÇİM = AÇIK SEÇİM: bu pencerenin `--hesap` sabitlemesi
    // kalkar. Kalırsa `secili_hesap()` ESKİ hesapta dönmeye devam eder →
    // periyodik jeton yenileme ESKİ hesabın jetonunu yazar, launcher
    // arayüzü de eski hesabı "aktif" gösterir (kullanıcının şikayeti).
    // İKİ launcher açıkken yalnız oyunun SAHİBİ olan pencere güncellenir.
    if bizim_oyun {
        crate::commands::hesap_geversiz_kilma_temizle();
    }

    let mut oturum_hatasi = String::new();
    if let Some(inst) = Instance::load(inst_id) {
        // Atölye yetkisi hesap adına/türüne bağlı → anında yeniden yaz.
        crate::curtain::write_atolye_yetki(&inst, &cfg, &acc.name, &acc.kind);
        // Aktif hesap SEÇİLEN olsun: isteği hangi launcher işlerse işlesin
        // (iki launcher açıkken her ikisi de görür) sonuç aynı kalır.
        write_hesaplar_aktif(&inst, Some(&acc.id));

        // --- KİMLİK + KOZMETİK TEMİZLİĞİ (2026-12-11) ---
        // Eskiden köprü yalnızca oturumu yazıyordu: kurulumdaki ESKİ hesabın
        // (a) kozmetik dosyaları (`.yikim/pelerin.png` / `elytra.png`,
        //      katalog kopyaları) ve (b) iletişim jtonu (`.yikim/oturum.json`)
        // yerinde kalıyordu → eski hesabın pelerini görünüyor ve DM/sohbet
        // eski UUID üzerinden akıyordu. Şimdi: eski izler silinir, yeni
        // hesabın KENDİ depo verisi yazılır.
        let tur = if acc.kind == "microsoft" { "microsoft" } else { "cracked" };
        let anahtar = crate::hesap_yetki::hesap_anahtari(&acc.name, tur, &acc.uuid);
        // Kozmetik durumu TEK tutarlı sırayla: eski hesabın izleri temizlenir,
        // yeni hesabın kendi SEÇİLİ kozmetiği (katalog/Mojang pelerini) yaşar,
        // seçim yoksa hesabın kendi tasarımı; "kapalı" hesaplarda hiç dosya
        // olmaz (bkz. `kozmetik_gecisi_tek` — sıra burada düzeltildi).
        kozmetik_gecisi_tek(&inst, &acc);
        // Modun "hangi hesap açık" bilgisi (rozet ✕ işareti).
        crate::guvenlik::aktif_hesap_yaz(&anahtar);
        // C maddesi: OYUN İÇİ hesap değişimi de canlı değişim işareti
        // yazsın — mod yeni hesabın doğrulama durumunu ANINDA görsün
        // (`degisim.json`, tur="hesap").
        crate::guvenlik::degisim_isareti_yaz("hesap", &anahtar);
        // DM izleri: eski hesabın arşivi + okundu imleçleri YENİ hesapta
        // "eski/görülmüş mesaj" olarak birikmesin. Yeni hesap sunucudan
        // kendi verisini çeker (kayıtlı dünya/modlar DOKUNULMAZ).
        let dm_temiz = dm_izlerini_temizle(&inst);
        if dm_temiz > 0 {
            core::yikim_log(format!(
                "oyun içi hesap değişti: eski hesabın {dm_temiz} DM izi silindi ({inst_id})"
            ));
        }
        // Açık-oyun könyesi: jeton yazımını engelleyen eski hesap kalsın diye
        // hesabı güncelle (pid korunur).
        crate::curtain::oyun_acik_hesap_degistir(&inst, &acc.id, &acc.name);
        // İletişim jtonu YENİ hesap için yeniden yaz. Alınamazsa (iletişim
        // kapalı/ağ yok) eski oturumu SİL: mod eski UUID ile istek atmasın.
        if let Err(e) = crate::iletisim::oturum_tazele_hesap(&inst, &acc).await {
            crate::iletisim::oturum_sil(&crate::curtain::state_dir(&inst));
            core::yikim_log(format!(
                "yeni hesabın iletişim jetonu alınamadı ({e}) — eski oturum silindi"
            ));
            // Hesap geçişi yine de tamam (`hata` boş kalır); jeton alınamadı
            // bilgisi ayrı alanda taşınır ki mod kullanıcıya nedeni gösterebilsin.
            oturum_hatasi = e;
        }
    } else {
        // kurulum kaydı yoksa (oyun çalışırken silinmiş olabilir) listeye yaz
        tum_kurulumlara_yaz();
    }

    json!({
        "istek": istek_no,
        "id": acc.id,
        "ad": acc.name,
        "uuid": acc.uuid,
        "token": acc.access_token,
        "tip": acc.kind,
        "hata": "",
        "oturum_hatasi": oturum_hatasi,
    })
}

fn yaz_oturum(yol: &std::path::Path, cevap: &Value) {
    if let Some(parent) = yol.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    let govde = serde_json::to_string(cevap).unwrap_or_default();
    let gecici = yol.with_extension(format!("json.tmp-{}", std::process::id()));
    if let Err(e) = std::fs::write(&gecici, format!("{govde}\n")) {
        core::yikim_log(format!("hesap-oturum.json yazılamadı: {e}"));
        return;
    }
    // Mod önceki oturum cevabını okuyor olabilir. Eski yanıtı kaldırıp tamamı
    // yazılmış yeni dosyayı taşı; kısmi JSON hiçbir zaman görünmesin.
    let _ = std::fs::remove_file(yol);
    if let Err(e) = std::fs::rename(&gecici, yol) {
        let _ = std::fs::remove_file(&gecici);
        core::yikim_log(format!("hesap-oturum.json taşınamadı: {e}"));
    }
}

/// Oyun içi hesap isteği watcher'ı — launcher açık kaldığı sürece canlıdır.
/// Gecikme 500 ms: ana menüde hesap değişimi "anlık" hissi verir.
pub fn spawn_hesap_watcher(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            // Oyun kapalıyken istek dosyası oluşamaz: seyrek tara (disk/CPU
            // tasarrufu). Oyun açıkken anlık tepki için hızlı kal.
            let oyun = {
                use tauri::Manager;
                app.state::<crate::AppState>().oyun_var().await
            };
            tokio::time::sleep(Duration::from_millis(if oyun { 500 } else { 4000 })).await;
            let dir = core::instances_dir();
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let istek = entry.path().join(".yikim").join("hesap-istek.json");
                if !istek.is_file() {
                    continue;
                }
                let Ok(icerik) = std::fs::read_to_string(&istek) else { continue };
                // Mod dosyayı yazarken yakalanmış olabiliriz: ayrıştırılamayan
                // istek SİLİNMEZ (sonraki turda yeniden denenir); yalnızca 5
                // saniyeden eski bozuk dosya temizlenir (sonsuz döngü olmasın).
                let Ok(Value::Object(req)) = serde_json::from_str::<Value>(&icerik) else {
                    let eski = std::fs::metadata(&istek)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .map(|e| e.as_secs() > 5)
                        .unwrap_or(false);
                    if eski {
                        let _ = std::fs::remove_file(&istek);
                    }
                    continue;
                };
                let req = Value::Object(req);
                // tek kullanımlık: işlemeden önce sil
                let _ = std::fs::remove_file(&istek);
                let id = req["id"].as_str().unwrap_or("").trim().to_string();
                // Plus modu launcher kimliğini bilmediği için UUID ile
                // sorabilir: `{"uuid": "<uuid>"}` — launcher ona bakar.
                let uuid = req["uuid"].as_str().unwrap_or("").trim().to_string();
                let istek_no = req["at"].as_i64().unwrap_or(0);
                let inst_id = req["instance"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| entry.file_name().to_string_lossy().to_string());

                let cevap = if id.is_empty() && uuid.is_empty() {
                    json!({ "istek": istek_no, "hata": "hesap kimliği boş" })
                } else {
                    degistir(&inst_id, &id, &uuid, istek_no).await
                };
                yaz_oturum(&entry.path().join(".yikim").join("hesap-oturum.json"), &cevap);

                let hata = cevap["hata"].as_str().unwrap_or("");
                if hata.is_empty() {
                    core::yikim_log(format!(
                        "oyun içi hesap değişti: {} ({} / {})",
                        cevap["ad"].as_str().unwrap_or("?"),
                        cevap["tip"].as_str().unwrap_or("?"),
                        inst_id
                    ));
                } else {
                    core::yikim_log(format!("oyun içi hesap değiştirilemedi: {hata}"));
                }
                // Launcher arayüzü açıksa listeyi tazelesin.
                let _ = tauri::Emitter::emit(&app, "hesap-degisti", &cevap);
            }
        }
    });
}

/// OYUN İÇİ "LAUNCHER'I AÇ" İSTEĞİ.
///
/// Mod (Plus) doğrulanmamış hesapta Discord "Bağla" düğmesine basınca
/// `.yikim/launcher-istek.json` yazar. Launcher penceresi öne gelir ve
/// arayüz doğrulama kartına kaydırılır. Tarayıcı/dosya gezgini açılmaz.
pub fn spawn_launcher_istek_watcher(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            // Oyun yokken bu dosya oluşamaz: 4 sn'de bir tara.
            let oyun = {
                use tauri::Manager;
                app.state::<crate::AppState>().oyun_var().await
            };
            tokio::time::sleep(Duration::from_millis(if oyun { 700 } else { 4000 })).await;
            let Ok(entries) = std::fs::read_dir(core::instances_dir()) else { continue };
            for entry in entries.flatten() {
                let istek = entry.path().join(".yikim").join("launcher-istek.json");
                if !istek.is_file() {
                    continue;
                }
                let Ok(icerik) = std::fs::read_to_string(&istek) else { continue };
                let _ = std::fs::remove_file(&istek);
                let sayfa = serde_json::from_str::<Value>(&icerik)
                    .ok()
                    .and_then(|v| v.get("sayfa").and_then(|s| s.as_str()).map(str::to_string))
                    .unwrap_or_else(|| "guvenlik".to_string());
                if let Some(win) = tauri::Manager::get_webview_window(&app, "main") {
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                }
                let _ = tauri::Emitter::emit(&app, "yikim:sayfa", json!({ "sayfa": sayfa }));
                core::yikim_log(format!("oyun içi istek: launcher açıldı ({sayfa})"));
            }
        }
    });
}

#[cfg(test)]
mod kopru_testleri {
    use super::*;
    use crate::test_kilit::kilitle;

    /// İzole uygulama dizini + süreç-genel kilit (ortam değişkenini paylaşan
    /// testler seri koşar).
    fn izole_dizin() -> (PathBuf, std::sync::MutexGuard<'static, ()>) {
        let kilit = kilitle();
        let d = std::env::temp_dir().join(format!("yikim-kopru-{}", rand::random::<u64>()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("geçici dizin");
        std::env::set_var("YIKIM_APP_DIR", &d);
        (d, kilit)
    }

    fn temizle(d: &std::path::Path) {
        std::env::remove_var("YIKIM_APP_DIR");
        let _ = std::fs::remove_dir_all(d);
    }

    fn hesap(id: &str, ad: &str, uuid: &str) -> Account {
        Account {
            id: id.into(),
            name: ad.into(),
            kind: "offline".into(),
            uuid: uuid.into(),
            ..Default::default()
        }
    }

    fn kurulum(id: &str) -> Instance {
        let inst = Instance {
            id: id.into(),
            name: format!("Kurulum {id}"),
            ..Default::default()
        };
        inst.save().expect("kurulum kaydı");
        inst
    }

    /// Doğrulanmış hesap kaydı: kozmetik izni açık (depo testleri için).
    fn dogrulandi_kaydi(anahtar: &str, ad: &str) {
        let kayit = crate::guvenlik::HesapYetkiKayit {
            anahtar: anahtar.into(),
            ad: ad.into(),
            tur: "cracked".into(),
            dogrulandi: true,
            rol_yol: true,
            kozmetik_serbest: true,
            sahip_kilidi: false,
            offline_izin_bitis: 0,
            guncellendi: 0,
        };
        let yol = crate::guvenlik::hesaplar_yolu();
        if let Some(ust) = yol.parent() {
            std::fs::create_dir_all(ust).ok();
        }
        std::fs::write(yol, serde_json::to_vec_pretty(&[kayit]).unwrap()).expect("yetki kaydı");
    }

    /// 64×32 deneme pelerini (renk kodu ayırt eder).
    fn png(renk: &str) -> Vec<u8> {
        let piksel = vec![renk.to_string(); crate::kozmetik::ATLAS_PIKSEL];
        crate::kozmetik::atlas_png(&piksel, "pelerin").expect("atlas png")
    }

    /// Merkezî seçimi verilen hesaba çeker (katalog + seçim dosyaları hesap
    /// anahtarlı) ve katalogda bir pelerin kaydı açar.
    fn katalog_secimi_ac(acc: &Account, renk: &str) -> Vec<u8> {
        let mut cfg = YikimConfig::load_or_default();
        cfg.last_selected_account = acc.id.clone();
        cfg.save().expect("config");
        let govde = png(renk);
        crate::kozmetik_katalog::ekle(crate::kozmetik_katalog::PELERIN, "Test pelerin", &govde)
            .expect("katalog kaydı");
        govde
    }

    #[test]
    fn hesap_bul_id_ve_uuid_ile_eslesir() {
        let uuid = "11111111-1111-1111-1111-111111111111";
        let liste = vec![hesap(&format!("offline:{uuid}"), "OyuncuA", uuid)];
        // launcher kimliği ile
        assert!(hesap_bul(&liste, &format!("offline:{uuid}"), "").is_some());
        // Plus modu UUID ile sorar: tireli ve tiresiz yazım da eşleşir
        assert!(hesap_bul(&liste, "", uuid).is_some());
        assert!(hesap_bul(&liste, "", "11111111111111111111111111111111").is_some());
        // bilinmeyen kimlik
        assert!(hesap_bul(&liste, "offline:22222222-2222-2222-2222-222222222222", "").is_none());
        assert!(hesap_bul(&liste, "", "22222222-2222-2222-2222-222222222222").is_none());
        // boş kimlik asla eşleşmez
        assert!(!uuid_esit("", ""));
    }

    /// ŞİKAYET 3: hesabın kendi SEÇİLİ pelerini varsa depodaki tasarımın
    /// yerine o yazılır (eskiden katalog yazımı ardından gelen depo uygulaması
    /// seçimi siliyordu).
    #[test]
    fn secim_depodaki_tasarimi_ezer() {
        let (d, _kilit) = izole_dizin();
        let acc = hesap("acc-a", "OyuncuA", "uuid-a");
        crate::commands::save_accounts(&[acc.clone()]).unwrap();
        dogrulandi_kaydi(&anahtar_hesap(&acc), "OyuncuA");
        // Depoda (eski) tasarım var
        let tasarim = png("#00ff00");
        crate::guvenlik::hesap_kozmetik_yaz(&anahtar_hesap(&acc), "pelerin.png", &tasarim);
        // Katalogda SEÇİLMİŞ pelerin var
        let secim = katalog_secimi_ac(&acc, "#ff0000");
        let inst = kurulum("inst-1");

        kozmetik_gecisi_tek(&inst, &acc);

        let yol = crate::curtain::state_dir(&inst).join("pelerin.png");
        assert_eq!(std::fs::read(&yol).unwrap(), secim, "seçili pelerin yazılmalı");
        assert_ne!(std::fs::read(&yol).unwrap(), tasarim, "eski tasarım kazanmamalı");
        temizle(&d);
    }

    /// SEÇİM yoksa hesabın kendi tasarımı yazılır (katalog yazımı seçim
    /// olmadığı için dosyayı siliyor — devrede onarılır).
    #[test]
    fn secim_yoksa_depodaki_tasarim_yazilir() {
        let (d, _kilit) = izole_dizin();
        let acc = hesap("acc-b", "OyuncuB", "uuid-b");
        crate::commands::save_accounts(&[acc.clone()]).unwrap();
        dogrulandi_kaydi(&anahtar_hesap(&acc), "OyuncuB");
        let tasarim = png("#0000ff");
        crate::guvenlik::hesap_kozmetik_yaz(&anahtar_hesap(&acc), "pelerin.png", &tasarim);
        let inst = kurulum("inst-2");

        kozmetik_gecisi_tek(&inst, &acc);

        assert_eq!(
            std::fs::read(crate::curtain::state_dir(&inst).join("pelerin.png")).unwrap(),
            tasarim
        );
        temizle(&d);
    }

    /// Hiç kozmetiği olmayan hesapta kurulumda dosya KALMAZ: modun kendi
    /// gömülü varsayılanı görünür (eski hesabın pelerini / zorla yazılan
    /// varsayılan dosya değil).
    #[test]
    fn kozmetigi_olmayan_hesapta_dosya_kalmaz() {
        let (d, _kilit) = izole_dizin();
        let acc = hesap("acc-c", "OyuncuC", "uuid-c");
        crate::commands::save_accounts(&[acc.clone()]).unwrap();
        dogrulandi_kaydi(&anahtar_hesap(&acc), "OyuncuC");
        let inst = kurulum("inst-3");

        kozmetik_gecisi_tek(&inst, &acc);

        let dir = crate::curtain::state_dir(&inst);
        assert!(!dir.join("pelerin.png").exists(), "pelerin dosyası olmamalı");
        assert!(!dir.join("elytra.png").exists(), "elitra dosyası olmamalı");
        temizle(&d);
    }

    /// "Kapalı" işaretli hesap: seçim dosyası yazılsa bile kaldırılır.
    #[test]
    fn kapali_hesapta_dosya_kalmaz() {
        let (d, _kilit) = izole_dizin();
        let acc = hesap("acc-d", "OyuncuD", "uuid-d");
        crate::commands::save_accounts(&[acc.clone()]).unwrap();
        dogrulandi_kaydi(&anahtar_hesap(&acc), "OyuncuD");
        let _secim = katalog_secimi_ac(&acc, "#ff0000");
        crate::guvenlik::hesap_kozmetik_kapali_yaz(&anahtar_hesap(&acc), "pelerin.png", true);
        let inst = kurulum("inst-4");
        // Oyun açıkken `.yikim/` daima vardır (launcher bir sürü dosya yazar);
        // testte de gerçekçi başlangıç yapalım.
        std::fs::create_dir_all(crate::curtain::state_dir(&inst)).unwrap();

        kozmetik_gecisi_tek(&inst, &acc);

        let dir = crate::curtain::state_dir(&inst);
        assert!(!dir.join("pelerin.png").exists(), "kapalı hesapta dosya olmaz");
        assert!(dir.join("pelerin.png.kapali").exists(), "kapalı işareti yazılır");
        temizle(&d);
    }

    /// Doğrulanmamış (X işaretli) hesapta özel kozmetik KAPALI: seçim dosyası
    /// geçersiz sayılır, dosya yazılmaz.
    #[test]
    fn dogrulanmamis_hesapta_secim_dosyasi_yazilmaz() {
        let (d, _kilit) = izole_dizin();
        let acc = hesap("acc-e", "OyuncuE", "uuid-e");
        crate::commands::save_accounts(&[acc.clone()]).unwrap();
        // yetki kaydı YOK: doğrulanmamış sayılır
        let _secim = katalog_secimi_ac(&acc, "#ff0000");
        let inst = kurulum("inst-5");

        kozmetik_gecisi_tek(&inst, &acc);

        assert!(
            !crate::curtain::state_dir(&inst).join("pelerin.png").exists(),
            "doğrulanmamış hesapta seçili pelerin yazılmaz"
        );
        temizle(&d);
    }

    /// Köprünün uçtan uca davranışı: oyun içi değişim + DM izi temizliği +
    /// aktif işaretler. Ağ kapalı olduğu için iletişim jetonu SİLİNİR (eski
    /// hesabın jetonu taşınmaz).
    #[tokio::test]
    async fn degistir_dm_izlerini_temizler_ve_aktifi_degistirir() {
        let (d, _kilit) = izole_dizin();
        let a = hesap("acc-a", "OyuncuA", "uuid-a");
        let b = hesap("acc-b", "OyuncuB", "uuid-b");
        crate::commands::save_accounts(&[a.clone(), b.clone()]).unwrap();
        dogrulandi_kaydi(&anahtar_hesap(&b), "OyuncuB");
        let mut cfg = YikimConfig::load_or_default();
        cfg.last_selected_account = a.id.clone();
        cfg.save().unwrap();
        let inst = kurulum("inst-6");
        let dir = crate::curtain::state_dir(&inst);
        std::fs::create_dir_all(dir.join("sohbet")).unwrap();
        std::fs::create_dir_all(dir.join("okundu")).unwrap();
        std::fs::write(dir.join("sohbet").join("eski.json"), "{}").unwrap();
        std::fs::write(dir.join("okundu").join("eski.json"), "{}").unwrap();
        // Eski hesabın jetonu sızmasın diye bilinen başlangıç: dosya var
        crate::iletisim::oturum_yaz(&dir, "eski-jeton", 0, "OyuncuA", "oyuncu-a").unwrap();

        let cevap = degistir("inst-6", "acc-b", "", 4242).await;

        assert_eq!(cevap["id"], "acc-b", "cevap yeni hesabı döndürmeli");
        assert_eq!(cevap["hata"], "", "hata okumamalı: {cevap}");
        assert!(
            !cevap["oturum_hatasi"].as_str().unwrap_or("").is_empty(),
            "jeton alınamadığında neden `oturum_hatasi` alanında dönmeli: {cevap}"
        );
        // 1) launcher'ın kendi seçimi diske yazıldı
        assert_eq!(YikimConfig::load_or_default().last_selected_account, "acc-b");
        // 2) modun okuduğu liste: aktif = yeni hesap
        let hesaplar = std::fs::read_to_string(state_dir(&inst).join("hesaplar.json")).unwrap();
        assert!(hesaplar.contains("\"aktif\": \"acc-b\""), "aktif hesap güncellenmeli: {hesaplar}");
        // 3) DM izleri (eski hesabın arşivi + okundu imleçleri) temizlendi
        assert!(!dir.join("sohbet").exists(), "eski sohbet arşivi silinmeli");
        assert!(!dir.join("okundu").exists(), "eski okundu imleci silinmeli");
        // 4) modun "hangi hesap açık" bayrağı yeni hesaba geçti
        assert_eq!(std::fs::read_to_string(dir.join("aktif-hesap")).unwrap(), anahtar_hesap(&b));
        // 5) iletişim jetonu alınamadı (ağ kapalı): ESKİ jeton SİLİNDİ
        assert!(!dir.join("oturum.json").exists(), "eski jeton taşınmamalı");
        // 6) C maddesi: oyun içi değişim de canlı değişim işareti yazar —
        //    mod yeni hesabın doğrulama durumunu ANINDA görsün (menü kapatma yok).
        let isaret: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("degisim.json")).unwrap())
                .expect("degisim.json okunamadı");
        assert_eq!(isaret["tur"], "hesap", "oyun içi değişim tur=hesap yazmalı: {isaret}");
        assert_eq!(
            isaret["hesap"], anahtar_hesap(&b),
            "işaret yeni hesabın anahtarını taşımalı: {isaret}"
        );
        temizle(&d);
    }

    /// Bilinmeyen hesap: hata cevabı döner (mod beklemeye düşmesin).
    #[tokio::test]
    async fn degistir_bilinmeyen_hesapta_hata_doner() {
        let (d, _kilit) = izole_dizin();
        let a = hesap("acc-a", "OyuncuA", "uuid-a");
        crate::commands::save_accounts(&[a]).unwrap();
        let cevap = degistir("inst-yok", "boyle-bir-hesap-yok", "", 7).await;
        assert_eq!(cevap["hata"], "hesap bulunamadı");
        temizle(&d);
    }
}
