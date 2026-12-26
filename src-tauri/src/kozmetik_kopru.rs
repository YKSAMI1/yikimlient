//! OYUN İÇİ KOZMETİK SEÇİCİSİ — launcher köprüsü (v0.7.10).
//!
//! Oyun içi ana menüde karakterin altında deri / pelerin / elitra seçicisi var.
//! Mod ağa çıkmaz: kataloğu ve küçük dosyaları launcher burada hazırlar.
//!
//! ## Dosyalar (kurulum içi, `.yikim/`)
//!   kozmetik-katalog.txt : sekmeli satırlar (mod bunu okur)
//!       D <id> <ad> <slim 0|1> <göreli dosya>     deri kitaplığı
//!       P <id> <ad> <hd 0|1>   <göreli dosya>     pelerin
//!       K <id> <ad> <hd 0|1>   <göreli dosya>     kanat (elitra)
//!       A <deri-id> <pelerin-id> <kanat-id>       seçili olanlar (boş = yok)
//!   kozmetik/            : katalog dosyalarının kopyaları (mod doku olarak okur)
//!   kozmetik-istek.txt   : mod yazar — `tur<TAB>id` (boş id = kapat). Launcher
//!                          işler, siler ve kataloğu tazeler.
//!
//! ## Seçim akışı
//!   deri   → kitaplıktaki PNG aktif hesabın önbelleğine + tüm kurulumların
//!            `.yikim/deri.png` dosyasına yazılır (mod anında görür).
//!   pelerin/kanat → katalogdaki aktif kayıt değişir ve dosya tüm kurulumlara
//!            dağıtılır (oyun açıkken bile mod mtime'dan anlar).

use crate::instances::Instance;
use std::path::{Path, PathBuf};

fn state_dir(inst: &Instance) -> PathBuf {
    inst.dir().join(".yikim")
}

/// Hesaba özel seçim dosyası — ANAHTARLI türevi (oyun içi hesap köprüsü:
/// merkezî seçim yerine geçiş yapılan hesabın kendi dosyası okunur).
fn hesap_dosya_anahtar(ad: &str, anahtar: &str) -> PathBuf {
    crate::kozmetik_katalog::hesap_dosya_anahtar(ad, anahtar)
}

/// Anahtarlı türev: hesaba özel dosya, yoksa eski paylaşılan dosya.
fn hesap_oku_anahtar(ad: &str, anahtar: &str) -> Option<serde_json::Value> {
    let yol = hesap_dosya_anahtar(ad, anahtar);
    if let Ok(s) = std::fs::read_to_string(&yol) {
        if let Ok(j) = serde_json::from_str::<serde_json::Value>(&s) {
            return Some(j);
        }
    }
    // Paylasilan (eski) dosyadan devralma YOK: hesap degisiminde onceki
    // hesabin deri/Mojang secimi yeni hesaba sizar. Anahtar bosken zaten
    // yukaridaki `hesap_dosya_anahtar` paylasilan dosyayi okur.
    None
}

fn hesap_yaz_anahtar(ad: &str, js: &serde_json::Value, anahtar: &str) {
    let yol = hesap_dosya_anahtar(ad, anahtar);
    if let Some(parent) = yol.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(yol, js.to_string());
}



/// Oyun içinde seçilmiş deri kimliği ("" = hesabın kendi derisi).
pub fn secili_deri() -> String {
    secili_deri_anahtar(&crate::kozmetik_katalog::hesap_anahtari())
}

/// Anahtarlı türev: o hesabın seçili deri kimliği.
fn secili_deri_anahtar(anahtar: &str) -> String {
    hesap_oku_anahtar("secili-deri", anahtar)
        .and_then(|j| j["id"].as_str().map(str::to_string))
        .unwrap_or_default()
}

/// Anahtarlı türev: o hesabın seçili Mojang pelerini.
fn mojang_secili_anahtar(anahtar: &str) -> String {
    hesap_oku_anahtar("mojang-aktif", anahtar)
        .and_then(|j| j["id"].as_str().map(str::to_string))
        .unwrap_or_default()
}

fn mojang_secili_yaz_anahtar(id: &str, anahtar: &str) {
    hesap_yaz_anahtar("mojang-aktif", &serde_json::json!({ "id": id }), anahtar);
}

/// o hesabın Mojang pelerinleri (önbellek dosyası hesap bazlı).
fn mojang_pelerinleri_anahtar(anahtar: &str) -> Vec<crate::skins::Pelerin> {
    let yol = crate::core::app_dir().join("cache").join(format!("capes-{anahtar}.json"));
    std::fs::read(yol)
        .ok()
        .and_then(|v| serde_json::from_slice::<Vec<crate::skins::Pelerin>>(&v).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.dosya.as_deref().map(|d| Path::new(d).is_file()).unwrap_or(false))
        .collect()
}

fn secili_deri_yaz_anahtar(id: &str, anahtar: &str) {
    hesap_yaz_anahtar("secili-deri", &serde_json::json!({ "id": id }), anahtar);
}

/// Skin Merkezi'nden giyilen kitaplık derisini kaydet (v0.7.15).
///
/// Yalnız `secili-deri` dosyası yetmez: `.yikim/kozmetik-katalog.txt` A
/// satırı da tazelenmezse oyun içi seçici eski/boş deri kimliğini görür ve
/// slim/wide bilgisi yanlış hesaplanır. Kataloğu aktif hesap anahtarıyla tüm
/// kurulumlara yeniden yaz, ardından moda değişim işareti bırak.
pub fn secili_deri_yaz_pub(id: &str) {
    let anahtar = crate::kozmetik_katalog::hesap_anahtari();
    let yetki = aktif_hesap().map(|a| yetki_anahtari(&a)).unwrap_or_default();
    secili_deri_yaz_anahtar(id, &anahtar);
    for inst in crate::instances::list() {
        katalog_yaz_anahtar(&inst, &anahtar, &yetki);
    }
    crate::guvenlik::degisim_isareti_yaz("kozmetik", &anahtar);
}

/// Aktif hesap (UUID eşlemesi için). Yoksa None.
///
/// MERKEZİ seçimden okunur: `--hesap <id>` ile açılan launcher'ın kendi
/// hesabı (iki launcher = iki hesap) burada da doğru görünür.
fn aktif_hesap() -> Option<crate::auth::Account> {
    crate::commands::secili_hesap().ok()
}

/// Hesap bazlı `.kapali` işaretlerinin anahtarı (`ms:<uuid>` / `offline:<uuid>`).
///
/// Katalog anahtarı (`skins::hesap_anahtari` = tiresiz küçük uuid) ile
/// KARIŞTIRILMAMALI: `.kapali` işaretleri `guvenlik::hesap_kozmetik_kapali`
/// tarafından bu anahtarla saklanır.
pub(crate) fn yetki_anahtari(acc: &crate::auth::Account) -> String {
    crate::hesap_kopru::anahtar_hesap(acc)
}

fn kopyala_degistiyse(kaynak: &Path, hedef: &Path) {
    let Ok(icerik) = std::fs::read(kaynak) else { return };
    if std::fs::read(hedef).is_ok_and(|mevcut| mevcut == icerik) { return; }
    if let Some(parent) = hedef.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(hedef, icerik);
}

fn ayni_dosya_icerigi(hedef: &Path, kaynak: &[u8]) -> bool {
    std::fs::read(hedef).is_ok_and(|mevcut| mevcut == kaynak)
}

/// Kozmetik dosyasini ve 64x32 kucuk kopyasini yaz.
///
/// Mod paylasimda once `*.kucuk.png` dosyasini arar (HD tasarim 6.3 MB
/// sinirini asinca pelerin/elitra karsi tarafa hic gitmiyordu); kopru yalniz
/// buyuk dosyayi yazdigi icin kucuk kopya hic olusmuyordu.
fn yaz_kucuklu(hedef: &Path, kucuk_hedef: &Path, png: &[u8]) {
    if !ayni_dosya_icerigi(hedef, png) {
        let _ = std::fs::write(hedef, png);
    }
    if let Some(kucuk) = crate::kozmetik::kucuk_png(png) {
        if !ayni_dosya_icerigi(kucuk_hedef, &kucuk) {
            let _ = std::fs::write(kucuk_hedef, &kucuk);
        }
    }
}

fn satir_temiz(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ").trim().to_string()
}

/// Katalog dosyasını + görsel kopyalarını yaz (merkezî seçili hesap için).
pub fn katalog_yaz(inst: &Instance) {
    match aktif_hesap() {
        Some(acc) => katalog_yaz_anahtar(
            inst,
            &crate::skins::hesap_anahtari(&acc),
            &yetki_anahtari(&acc),
        ),
        None => katalog_yaz_anahtar(inst, "", ""),
    }
}

/// Katalog + görsel kopyaları VERİLEN hesap için yaz (oyun içi hesap
/// değiştirme köprüsü): merkezî seçim yerine geçiş yapılan hesabın kendi
/// kataloğu/aktif kayıtları okunur — iki launcher açıkken `--hesap`
/// geçersiz kılması merkezî seçimi eski hesapta tutabilir.
pub fn katalog_yaz_hesap(inst: &Instance, acc: &crate::auth::Account) {
    katalog_yaz_anahtar(inst, &crate::skins::hesap_anahtari(acc), &yetki_anahtari(acc))
}

/// VERİLEN hesabın kataloğunu + görsel kopyalarını TÜM kurulumlara yeniden yaz
/// ve moda değişim işareti bırak.
///
/// Launcher içi kozmetik işlemlerinden (seçim, fotoğraf kaydı, silme, ad
/// değiştirme, Mojang pelerini) sonra çağrılır: bu komutlar hesap deposunu /
/// küçük dosyayı yazar; kurulumdaki `kozmetik-katalog.txt`, `pelerin.png` /
/// `elytra.png` ve `degisim.json` olmadan oyun açıkken değişiklik görünmez.
pub fn katalog_yenile(acc: &crate::auth::Account) {
    katalog_yenile_anahtar(&crate::skins::hesap_anahtari(acc), &yetki_anahtari(acc));
}

/// VERİLEN katalog + yetki anahtarı için kataloğu tüm kurulumlara yeniden yaz
/// ve moda değişim işareti bırak.
///
/// Yetki değişince (YIKM etiketi kalktı/geri geldi) `Account` nesnesi olmadan
/// çağrılabilir: rol yoklaması hesabın `ms:<uuid>` yetki anahtarını bilir.
pub fn katalog_yenile_anahtar(anahtar: &str, yetki: &str) {
    for inst in crate::instances::list() {
        katalog_yaz_anahtar(&inst, anahtar, yetki);
    }
    crate::guvenlik::degisim_isareti_yaz("kozmetik", anahtar);
}

/// Katalog + kopyaları VERİLEN anahtar (hesap) için yaz. Anahtar boşsa
/// paylaşılan (ortaş) kayıtlar kullanılır.
///
/// `yetki_anahtar` hesap bazlı `.kapali` işaretlerinin anahtarıdır
/// (`ms:<uuid>` / `offline:<uuid>`); `anahtar` katalog anahtarıdır (tiresiz uuid).
fn katalog_yaz_anahtar(inst: &Instance, anahtar: &str, yetki_anahtar: &str) {
    let dir = state_dir(inst);
    let kok = dir.join("kozmetik");
    let _ = std::fs::create_dir_all(kok.join("deri"));
    let _ = std::fs::create_dir_all(kok.join("pelerin"));
    let _ = std::fs::create_dir_all(kok.join("kanat"));

    let mut out = String::new();
    // Katalogda GERÇEKTEN listelenen kopya yolları: en sonda listede olmayan
    // dosyalar silinir (eski hesabın pelerin/kanat kopyaları kurulumda
    // kalmasın — mod yalnız listelenenleri açar, ama dosyada kalmak sızıntı).
    let mut kullanilan: Vec<String> = Vec::new();
    // İzin kapısı: YIKM etiketi/doğrulama yoksa özel kozmetik kayıtları
    // kataloğa ve kurulum kopyalarına HİÇ yazılmaz; mod yalnız varsayılan
    // YIKIM pelerini/elitrasını görür (etiket geri gelince otomatik döner).
    let izinli = !yetki_anahtar.is_empty()
        && crate::kozmetik::ozel_izinli(yetki_anahtar);

    // --- deriler (skins kitaplığı) ---
    let mut deri_idler: Vec<String> = Vec::new();
    for kayit in crate::skins::kitaplik_oku(&crate::skins::kitaplik_kok()) {
        let kaynak = Path::new(&kayit.dosya);
        if !kaynak.is_file() {
            continue;
        }
        let goreli = format!("kozmetik/deri/{}.png", kayit.id);
        kopyala_degistiyse(kaynak, &dir.join(&goreli));
        out.push_str(&format!(
            "D\t{}\t{}\t{}\t{}\n",
            satir_temiz(&kayit.id),
            satir_temiz(&kayit.ad),
            if kayit.slim { 1 } else { 0 },
            goreli
        ));
        deri_idler.push(kayit.id.clone());
    }

    // --- pelerin / kanat (kozmetik kataloğu) ---
    if izinli {
        for kayit in crate::kozmetik_katalog::liste_anahtar(anahtar) {
            // Katalog kaydı YALNIZCA o turun kendi klasorune listelenir.
            let tur = kayit.tur.as_str();
            let (harf, klasor) = match tur {
                crate::kozmetik_katalog::PELERIN => ('P', "pelerin"),
                crate::kozmetik_katalog::KANAT => ('K', "kanat"),
                _ => continue,
            };
            let Some(png) = crate::kozmetik_katalog::icerik(tur, &kayit.id) else { continue };
            let goreli = format!("kozmetik/{klasor}/{}.png", kayit.id);
            let hedef = dir.join(&goreli);
            let yaz = !ayni_dosya_icerigi(&hedef, &png);
            if yaz {
                if let Some(parent) = hedef.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::write(&hedef, &png);
            }
            kullanilan.push(goreli.clone());
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\n",
                harf,
                satir_temiz(&kayit.id),
                satir_temiz(&kayit.ad),
                if kayit.hd { 1 } else { 0 },
                goreli
            ));
        }
    }

    // --- gömülü varsayılan YIKIM pelerini/elitrası (gardıropta kart) ---
    // Hiç kayıt olmasa da seçilebilir olmalı: mod bu satırları P/K kartı
    // olarak gösterir; seçilince id `varsayilan` istek dosyasına yazılır.
    for (harf, klasor, dosya) in [
        ('P', "pelerin", "pelerin.png"),
        ('K', "kanat", "elytra.png"),
    ] {
        let Some(png) = crate::kozmetik::varsayilan_png(dosya) else { continue };
        let goreli = format!("kozmetik/{klasor}/varsayilan.png");
        let hedef = dir.join(&goreli);
        if !ayni_dosya_icerigi(&hedef, png) {
            if let Some(parent) = hedef.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&hedef, png);
        }
        kullanilan.push(goreli.clone());
        out.push_str(&format!("{harf}\tvarsayilan\tYIKIM Varsayılan\t0\t{goreli}\n"));
    }

    // --- Mojang pelerinleri (hesabın kendi pelerinleri) ---
    let mojang = mojang_secili_anahtar(anahtar);
    let _ = std::fs::create_dir_all(kok.join("mojang"));
    let mojang_liste = mojang_pelerinleri_anahtar(anahtar);
    for kayit in &mojang_liste {
        let Some(dosya) = kayit.dosya.as_deref() else { continue };
        let goreli = format!("kozmetik/mojang/{}.png", kayit.id);
        kopyala_degistiyse(Path::new(dosya), &dir.join(&goreli));
        kullanilan.push(goreli.clone());
        out.push_str(&format!(
            "M\t{}\t{}\t{}\t{}\n",
            satir_temiz(&kayit.id),
            satir_temiz(&kayit.ad),
            if kayit.id == mojang { 1 } else { 0 },
            goreli
        ));
    }
    // Hesap bazli "kapali" isareti: kapali turde secim dosyasi yazilmaz.
    // Isaretler YETKI anahtariyla (`ms:<uuid>` / `offline:<uuid>`) saklanir;
    // katalog anahtariyla okunursa hesap kapattigi halde acik gorunur.
    let pelerin_kapali = !yetki_anahtar.is_empty()
        && crate::guvenlik::hesap_kozmetik_kapali(yetki_anahtar, "pelerin.png");
    let kanat_kapali = !yetki_anahtar.is_empty()
        && crate::guvenlik::hesap_kozmetik_kapali(yetki_anahtar, "elytra.png");

    // Seçili Mojang pelerini gerçekten duruyor mu? Mod pelerin.png'yi okur.
    if !pelerin_kapali {
        if let Some(kayit) = mojang_liste.iter().find(|p| p.id == mojang) {
            if let Some(dosya) = kayit.dosya.as_deref() {
                if let Ok(png) = std::fs::read(dosya) {
                    yaz_kucuklu(&dir.join("pelerin.png"), &dir.join("pelerin.kucuk.png"), &png);
                }
            }
        }
    }

    // --- seçili olanlar ---
    let mut deri = secili_deri_anahtar(anahtar);
    if !deri_idler.iter().any(|id| *id == deri) {
        deri.clear();
    }
    let (pelerin, kanat) = if izinli {
        (
            crate::kozmetik_katalog::aktif_id_anahtar(
                crate::kozmetik_katalog::PELERIN,
                anahtar,
            )
            .unwrap_or_default(),
            crate::kozmetik_katalog::aktif_id_anahtar(crate::kozmetik_katalog::KANAT, anahtar)
                .unwrap_or_default(),
        )
    } else {
        // İzin yokken seçili YIKIM kozmetiği varsayılan tasarımdır; hesap
        // kapatmışsa boş kalır (vanilla görünüm).
        (
            if pelerin_kapali {
                String::new()
            } else {
                "varsayilan".to_string()
            },
            if kanat_kapali {
                String::new()
            } else {
                "varsayilan".to_string()
            },
        )
    };
    out.push_str(&format!("A\t{deri}\t{pelerin}\t{kanat}\n"));
    if !mojang_liste.is_empty() {
        out.push_str(&format!("MA\t{mojang}\n"));
    }

    // --- bu HESABIN seçimlerini kuruluma uygula (v0.7.12) ---
    // Hesap değişince oyun içinde de o hesabın pelerini/kanadı görünsün:
    // seçim yoksa kurulumdaki kopya kaldırılır, varsa yazılır.
    let pelerin_hedef = dir.join("pelerin.png");
    let pelerin_kucuk = dir.join("pelerin.kucuk.png");
    if pelerin_kapali {
        let _ = std::fs::remove_file(&pelerin_hedef);
        let _ = std::fs::remove_file(&pelerin_kucuk);
    } else if !pelerin.is_empty() {
        let png = if pelerin == "varsayilan" {
            crate::kozmetik::varsayilan_png("pelerin.png").map(|p| p.to_vec())
        } else {
            crate::kozmetik_katalog::icerik(crate::kozmetik_katalog::PELERIN, &pelerin)
        };
        if let Some(png) = png {
            yaz_kucuklu(&pelerin_hedef, &pelerin_kucuk, &png);
        }
    } else if mojang.is_empty() {
        // Bu hesapta hiç pelerin seçili değil: kurulumdaki eski kopya kalmasın
        // (yoksa hesap değişince önceki hesabın pelerini görünmeye devam eder).
        let _ = std::fs::remove_file(&pelerin_hedef);
        let _ = std::fs::remove_file(&pelerin_kucuk);
    }
    let kanat_hedef = dir.join("elytra.png");
    let kanat_kucuk = dir.join("elytra.kucuk.png");
    if kanat_kapali || kanat.is_empty() {
        let _ = std::fs::remove_file(&kanat_hedef);
        let _ = std::fs::remove_file(&kanat_kucuk);
    } else {
        let png = if kanat == "varsayilan" {
            crate::kozmetik::varsayilan_png("elytra.png").map(|p| p.to_vec())
        } else {
            crate::kozmetik_katalog::icerik(crate::kozmetik_katalog::KANAT, &kanat)
        };
        if let Some(png) = png {
            yaz_kucuklu(&kanat_hedef, &kanat_kucuk, &png);
        }
    }

    // --- katalogda ARTIK listelenmeyen kopyaları sil ---
    // Hesap değiştiğinde yeni katalogda geçmeyen ESKİ hesabın dosyaları
    // (pelerin/kanat kopyaları) `.yikim/kozmetik/` altında kalıyordu. Mod
    // yalnız listelenenleri açsa da dosyada kalan çizim sızıntıdır.
    for klasor in ["pelerin", "kanat"] {
        let k = kok.join(klasor);
        let Ok(okuma) = std::fs::read_dir(&k) else { continue };
        for kayit in okuma.flatten() {
            let yol = kayit.path();
            if !yol.is_file() {
                continue;
            }
            let goreli = format!("kozmetik/{klasor}/{}", kayit.file_name().to_string_lossy());
            if !kullanilan.iter().any(|g| g == &goreli) {
                let _ = std::fs::remove_file(yol);
            }
        }
    }

    let _ = std::fs::write(dir.join("kozmetik-katalog.txt"), out);
}

/// Oyun içi "Skin Ekle" isteğini işle (tek kullanımlık, satır satır).
///
/// Mod PNG'yi `.yikim/kozmetik/deri/<id>.png` yoluna önceden yazar ve
/// `.yikim/skin-ekle-istek.txt` dosyasına `ekle<TAB>id<TAB>ad<TAB>slim` satırı
/// ekler. İstek dosyası atomik olarak işleme adına taşınır; böylece art arda
/// gelen eklemelerde satır kaybolmaz.
fn skin_ekle_isle(inst: &Instance) {
    let dir = state_dir(inst);
    let istek = dir.join("skin-ekle-istek.txt");
    if !istek.is_file() {
        return;
    }
    let isleniyor = dir.join("skin-ekle-istek.isleniyor.txt");
    if std::fs::rename(&istek, &isleniyor).is_err() {
        return;
    }
    let Ok(metin) = std::fs::read_to_string(&isleniyor) else {
        let _ = std::fs::remove_file(&isleniyor);
        return;
    };
    let _ = std::fs::remove_file(&isleniyor);

    let mut eklenen = 0usize;
    for satir in metin.lines() {
        let satir = satir.trim();
        if satir.is_empty() {
            continue;
        }
        let mut parcalar = satir.split('\t');
        let komut = parcalar.next().unwrap_or("").trim();
        if komut != "ekle" {
            continue;
        }
        let id = parcalar.next().unwrap_or("").trim();
        let ad = parcalar.next().unwrap_or("").trim();
        let slim = parcalar.next().unwrap_or("").trim() == "1";
        if !crate::skins::guvenli_id(id) {
            continue;
        }
        let kaynak_dosya = dir.join("kozmetik").join("deri").join(format!("{id}.png"));
        let Ok(png) = std::fs::read(&kaynak_dosya) else {
            continue;
        };
        if png.is_empty() || png.len() > 8 * 1024 * 1024 {
            continue;
        }
        match crate::skins::kayit_ekle_idli(
            &crate::skins::kitaplik_kok(),
            id,
            ad,
            &png,
            slim,
            "oyun-ici",
        ) {
            Ok(kayit) => {
                eklenen += 1;
                crate::core::yikim_log(format!(
                    "oyun ici skin eklendi: {} ({})",
                    kayit.ad, kayit.id
                ));
            }
            Err(e) => {
                crate::core::yikim_log(format!("oyun ici skin eklenemedi: {id}: {e}"));
            }
        }
    }
    if eklenen == 0 {
        return;
    }
    let (anahtar, yetki) = match aktif_hesap() {
        Some(a) => (crate::skins::hesap_anahtari(&a), yetki_anahtari(&a)),
        None => (String::new(), String::new()),
    };
    for hedef in crate::instances::list() {
        katalog_yaz_anahtar(&hedef, &anahtar, &yetki);
    }
    crate::guvenlik::degisim_isareti_yaz("kozmetik", &anahtar);
}

/// Modun seçim isteğini uygula (tek kullanımlık).
pub fn istek_isle(inst: &Instance) {
    // Önce yeni skin ekleme istekleri: seçim varsa katalog yeni skinle yazılsın.
    skin_ekle_isle(inst);
    let yol = state_dir(inst).join("kozmetik-istek.txt");
    let Ok(metin) = std::fs::read_to_string(&yol) else { return };
    let _ = std::fs::remove_file(&yol);
    let mut parcalar = metin.trim().split('\t');
    let tur = parcalar.next().unwrap_or("").trim().to_string();
    let id = parcalar.next().unwrap_or("").trim().to_string();
    // Secim dosyalari ve katalog BU hesabin anahtariyla yazilir: merkezi secim
    // (--hesap gecersiz kilmasi) baska hesabi gosteriyor olabilir.
    let (anahtar, yetki) = match aktif_hesap() {
        Some(a) => (crate::skins::hesap_anahtari(&a), yetki_anahtari(&a)),
        None => (String::new(), String::new()),
    };
    match tur.as_str() {
        "deri" => secim_deri(&id, &anahtar),
        "pelerin" => {
            secim_kozmetik(crate::kozmetik_katalog::PELERIN, &id, "pelerin.png", &anahtar, &yetki)
        }
        "mojang" => secim_mojang(&id, &anahtar, &yetki),
        "kanat" => {
            secim_kozmetik(crate::kozmetik_katalog::KANAT, &id, "elytra.png", &anahtar, &yetki)
        }
        _ => return,
    }
    katalog_yaz_anahtar(inst, &anahtar, &yetki);
    // Oyun içi seçim de bir kozmetik değişimidir: mod anında tazelesin.
    crate::guvenlik::degisim_isareti_yaz("kozmetik", &anahtar);
}

fn secim_deri(id: &str, anahtar: &str) {
    let cache_kok = crate::core::app_dir().join("cache");
    let hesap = aktif_hesap().map(|a| a.uuid.replace('-', ""));
    if id.is_empty() {
        secili_deri_yaz_anahtar("", anahtar);
        if let Some(anahtar) = hesap {
            // Hesabın KENDİ derisine dön. Seçilen kitaplık derisi önbelleğe
            // yazıldığı için gerçek deri ayrı yedekte tutulur (v0.7.12).
            let gercek = cache_kok.join(format!("hesap-deri-{anahtar}.png"));
            let bayt = std::fs::read(&gercek)
                .ok()
                .or_else(|| std::fs::read(cache_kok.join(format!("skin-{anahtar}.png"))).ok());
            if let Some(bayt) = bayt {
                let _ = std::fs::write(cache_kok.join(format!("skin-{anahtar}.png")), &bayt);
                // v0.7.13 — "Kullanma" da HESABA yazılır: aksi hâlde sunucular
                // ve diğer oyuncular seçilmiş deriyi görmeye devam ediyordu.
                // Slim bilgisi kurulum dosyalarına da geçmeli: önce oku, sonra yaz.
                let slim = std::fs::read_to_string(
                    cache_kok.join(format!("hesap-deri-{anahtar}.json")),
                )
                .ok()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                .and_then(|j| j["slim"].as_bool())
                .unwrap_or(false);
                deri_yaz_her_kuruluma(&bayt, slim);
                if let Some(acc) = aktif_hesap() {
                    // Soğuma kuyruğu: "Kullanma" da sessizce düşmesin (v0.7.15)
                    deri_hesaba_yaz(acc, bayt, slim, "");
                }
            }
        }
        return;
    }
    let kayit = crate::skins::kitaplik_oku(&crate::skins::kitaplik_kok())
        .into_iter()
        .find(|k| k.id == id);
    let Some(kayit) = kayit else { return };
    let Ok(png) = std::fs::read(&kayit.dosya) else { return };

    // Aktif hesabın önbelleği: sonraki açılışlar da bu deriyle başlasın
    if let Some(anahtar) = hesap {
        let _ = std::fs::create_dir_all(&cache_kok);
        // Hesabın GERÇEK derisini ilk seçimde yedekle ("Kullanma" geri dönsün)
        let gercek = cache_kok.join(format!("hesap-deri-{anahtar}.png"));
        if !gercek.is_file() {
            if let Ok(eski) = std::fs::read(cache_kok.join(format!("skin-{anahtar}.png"))) {
                if !eski.is_empty() {
                    let _ = std::fs::write(&gercek, &eski);
                }
            }
            // Varyantı da yedekle: "Kullanma" geri dönerken slim/classic
            // bilgisi kaybolmasın (yoksa kalın gövdeye dönüyordu).
            let gercek_meta = cache_kok.join(format!("hesap-deri-{anahtar}.json"));
            if !gercek_meta.is_file() {
                if let Ok(eski) = std::fs::read_to_string(cache_kok.join(format!("skin-{anahtar}.json"))) {
                    let _ = std::fs::write(&gercek_meta, eski);
                }
            }
        }
        let _ = std::fs::write(cache_kok.join(format!("skin-{anahtar}.png")), &png);
        let _ = std::fs::write(
            cache_kok.join(format!("skin-{anahtar}.json")),
            serde_json::json!({ "slim": kayit.slim }).to_string(),
        );
    }
    deri_yaz_her_kuruluma(&png, kayit.slim);
    secili_deri_yaz_anahtar(&kayit.id, anahtar);
    // v0.7.13 — SEÇİM HESABA YAZILIR: eskiden yalnız `.yikim/deri.png`
    // yazılıyordu, yani değişiklik SADECE bu istemcide görünüyordu (sunucular
    // ve diğer oyuncular eski skini görüyordu, slim seçimi de kayboluyordu).
    // Artık launcher'ın Skin Merkezi ile aynı yol: Mojang'a `variant` ile
    // yükleme → skin her yerde (sunucuda, launcher'da) değişir.
    if let Some(acc) = aktif_hesap() {
        deri_hesaba_yaz(acc, png.clone(), kayit.slim, &kayit.id);
    }
}

// ---------------- Hesaba deri yazma kuyruğu (v0.7.15) ----------------

/// Bekleyen son yükleme isteği. Hızlı seçimlerde (60 sn soğuma) eskiden istek
/// sessizce düşüyordu: oyunda yeni skin görünüyor, sunucuda ve diğer
/// oyuncularda ESKİ skin kalıyordu. Artık son istek kuyruğa alınır, soğuma
/// bitince otomatik yüklenir ("en son seçilen kazanır").
struct DeriIstegi {
    acc: crate::auth::Account,
    png: Vec<u8>,
    slim: bool,
    id: String,
}

fn deri_kuyruk() -> &'static std::sync::Mutex<Option<DeriIstegi>> {
    static K: std::sync::OnceLock<std::sync::Mutex<Option<DeriIstegi>>> = std::sync::OnceLock::new();
    K.get_or_init(|| std::sync::Mutex::new(None))
}

fn deri_kuyruk_calisiyor() -> &'static std::sync::atomic::AtomicBool {
    static D: std::sync::OnceLock<std::sync::atomic::AtomicBool> = std::sync::OnceLock::new();
    D.get_or_init(|| std::sync::atomic::AtomicBool::new(false))
}

/// `skins.rs` (Skin Merkezi) tarafından kuyruğa istek eklemek için.
pub(crate) fn deri_hesaba_yaz_pub(
    acc: crate::auth::Account,
    png: Vec<u8>,
    slim: bool,
    id: &str,
) {
    deri_hesaba_yaz(acc, png, slim, id);
}

/// Seçilen deriyi hesaba yaz: soğuma varsa beklet, sonra yükle.
///
/// v0.10.45 — cooldown/429/geçici hata artık isteği DÜŞÜRMEZ: 60 sn beklenip
/// tekrar denenir (en son seçim kazanır). 400/403/oturum gibi kalıcı hatalarda
/// döngüden çıkılır ve `.yikim/deri-durum.txt` hata yazar.
fn deri_hesaba_yaz(acc: crate::auth::Account, png: Vec<u8>, slim: bool, id: &str) {
    // Çatlak hesap: Mojang'a yazılmaz; yerel uygulama zaten yapıldı.
    if acc.kind != "microsoft" {
        return;
    }
    if let Ok(mut k) = deri_kuyruk().lock() {
        *k = Some(DeriIstegi { acc, png, slim, id: id.to_string() });
    }
    if deri_kuyruk_calisiyor().swap(true, std::sync::atomic::Ordering::SeqCst) {
        return; // çalışan işçi yeni isteği kendisi alır
    }
    tauri::async_runtime::spawn(async move {
        use std::sync::atomic::Ordering;
        loop {
            let Some(istek) = deri_kuyruk().lock().ok().and_then(|mut k| k.take()) else {
                deri_kuyruk_calisiyor().store(false, Ordering::SeqCst);
                // yarış: bu arada yeni istek geldiyse tekrar başlat
                let var = deri_kuyruk().lock().map(|k| k.is_some()).unwrap_or(false);
                if var && !deri_kuyruk_calisiyor().swap(true, Ordering::SeqCst) {
                    continue;
                }
                return;
            };
            // 1) Yerel soğuma bitene kadar bekle; yeni seçim gelirse bekleme kesilir.
            let mut yeni_secim = false;
            loop {
                let kalan = crate::skins::soguma_kalan(&istek.acc);
                if kalan <= 0 {
                    break;
                }
                if deri_kuyruk().lock().map(|k| k.is_some()).unwrap_or(false) {
                    yeni_secim = true;
                    break; // dıştaki döngü yeni isteği alır
                }
                let bekle = kalan.min(1000).max(200) as u64;
                tokio::time::sleep(std::time::Duration::from_millis(bekle)).await;
            }
            if yeni_secim {
                continue;
            }
            let mut son_hata = String::new();
            let mut basarili = false;
            let mut atlandi = false;
            let mut deneme = 0u32;
            loop {
                match crate::skins::skin_yukle_dene(&istek.acc, &istek.png, istek.slim).await {
                    Ok(()) => {
                        basarili = true;
                        let ad = if istek.id.is_empty() { "hesabin kendi derisi" } else { istek.id.as_str() };
                        crate::core::yikim_log(format!("deri hesaba uygulandi: {ad}"));
                        break;
                    }
                    Err(e) => {
                        son_hata = e.mesaj;
                        if !e.yeniden {
                            break; // kalıcı hata: tekrar deneme
                        }
                        deneme += 1;
                        if deneme >= 6 {
                            break;
                        }
                        // 2) 429/cooldown/geçici hata: ~1 dakika bekle.
                        // Yeni seçim gelirse bekleme kesilir, yeni istek işlenir.
                        let bitis = std::time::Instant::now()
                            + std::time::Duration::from_secs(60);
                        loop {
                            if deri_kuyruk().lock().map(|k| k.is_some()).unwrap_or(false) {
                                atlandi = true;
                                break;
                            }
                            let simdi = std::time::Instant::now();
                            if simdi >= bitis {
                                break;
                            }
                            let kalan = (bitis - simdi).as_millis().min(500).max(100) as u64;
                            tokio::time::sleep(std::time::Duration::from_millis(kalan)).await;
                        }
                        if atlandi {
                            break;
                        }
                    }
                }
            }
            if atlandi {
                continue; // daha yeni bir seçim var, bunu atla
            }
            if basarili {
                // v0.7.17 — KANIT: "yüklendi" demek yetmez, diğer oyuncular
                // hesabın PROFİLİNDEKİ deriyi görür. Mojang profiline bakıp
                // gerçekten bu deri mi duruyor diye kontrol et.
                // Mojang yükleme uç noktası 2xx döndükten hemen sonra profil/CDN
                // hâlâ eski dokuyu sunabilir. Tek anlık karşılaştırma başarıyı
                // yanlışlıkla "yükleme reddedildi" diye işaretliyordu. Profilin
                // yayılmasına kısa süre tanıyıp birkaç kez doğrula.
                let mut dogrulandi = false;
                let mut dogrulama_hatasi = String::new();
                for deneme in 0..6 {
                    match crate::skins::hesaptaki_deri_ayni_mi(&istek.acc, &istek.png).await {
                        Ok(true) => {
                            dogrulandi = true;
                            break;
                        }
                        Ok(false) => {}
                        Err(e) => dogrulama_hatasi = e,
                    }
                    if deneme < 5 {
                        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    }
                }
                if dogrulandi {
                    deri_durum_yaz("ok", &istek.id, "");
                } else {
                    crate::core::yikim_log(format!(
                        "deri yükleme API tarafından kabul edildi; profil/CDN doğrulaması gecikiyor{}",
                        if dogrulama_hatasi.is_empty() { String::new() } else { format!(": {dogrulama_hatasi}") }
                    ));
                    // Upload çağrısı başarıyla döndü. Profil/CDN gecikmesini
                    // yükleme hatası gibi gösterme; sonraki oturumda yenilenir.
                    deri_durum_yaz("ok", &istek.id, "");
                }
            } else {
                crate::core::yikim_log(format!("deri hesaba uygulanamadi: {son_hata}"));
                deri_durum_yaz("hata", &istek.id, &son_hata);
            }
        }
    });
}

/// Oyun içi panele sonucu göster: `.yikim/deri-durum.txt` (ok|hata<TAB>id<TAB>mesaj).
fn deri_durum_yaz(durum: &str, id: &str, mesaj: &str) {
    let satir = format!(
        "{durum}\t{}\t{}\n",
        id.replace(['\t', '\n'], " "),
        mesaj.replace(['\t', '\n'], " ")
    );
    for inst in crate::instances::list() {
        let dir = inst.dir().join(".yikim");
        if std::fs::create_dir_all(&dir).is_ok() {
            let _ = std::fs::write(dir.join("deri-durum.txt"), &satir);
        }
    }
}

fn deri_yaz_her_kuruluma(png: &[u8], slim: bool) {
    let slim_bayt: &[u8] = if slim { b"1" } else { b"0" };
    for inst in crate::instances::list() {
        let dir = inst.dir().join(".yikim");
        if std::fs::create_dir_all(&dir).is_err() {
            continue;
        }
        // deri.png → mod gövde/kafa dokusu; skin.png + skin-slim → çatlak
        // hesap gerçek skini ve gövde modeli. Üçü birlikte güncellenir.
        let _ = std::fs::write(dir.join("deri.png"), png);
        let _ = std::fs::write(dir.join("skin.png"), png);
        let _ = std::fs::write(dir.join("skin-slim"), slim_bayt);
    }
}

/// Mojang pelerini seçimi: dosya doğrudan pelerin.png olarak uygulanır, katalog
/// pelerin'i boşaltılır (aynı anda iki pelerin olmasın).
fn secim_mojang(id: &str, anahtar: &str, yetki: &str) {
    crate::kozmetik_katalog::aktif_yaz_anahtar(crate::kozmetik_katalog::PELERIN, None, anahtar);
    if id.is_empty() {
        mojang_secili_yaz_anahtar("", anahtar);
        crate::skins::pelerin_cache_aktif_yaz(anahtar, None);
        crate::kozmetik::tum_kurulumlardan_sil("pelerin.png");
        return;
    }
    let Some(kayit) = mojang_pelerinleri_anahtar(anahtar)
        .into_iter()
        .find(|p| p.id == id)
    else {
        return;
    };
    let Some(dosya) = kayit.dosya else { return };
    let Ok(png) = std::fs::read(&dosya) else { return };
    mojang_secili_yaz_anahtar(&kayit.id, anahtar);
    // Hesabın "pelerin kapalı" işareti kalkmadan seçilen Mojang pelerini
    // oyunda görünmez.
    if !yetki.is_empty() {
        crate::guvenlik::hesap_kozmetik_kapali_yaz(yetki, "pelerin.png", false);
    }
    // Skin Merkezi önbelleği de seçimi yansıtsın (aktif bayrak + sahne PNG'si).
    crate::skins::pelerin_cache_aktif_yaz(anahtar, Some(&kayit.id));
    let _ = crate::kozmetik::aktif_ayarla("pelerin.png", true);
    crate::kozmetik::tum_kurulumlara_yaz("pelerin.png", &png);
}

/// Mojang pelerini seçimini hesabın kurulum dosyalarına uygula (Skin Merkezi).
///
/// `pelerin_uygula` Mojang'a yazdıktan sonra çağrılır: önbellek aktif bayrağı
/// zaten güncellendi; burada seçim dosyası (`mojang-aktif`), `.kapali` işareti
/// ve tüm kurulumların kataloğu / `pelerin.png` kopyası güncellenir.
/// `None` → hesabın Mojang pelerini çıkarıldı: seçim boşaltılır; katalog
/// pelerini seçiliyse o korunur (kararı `katalog_yaz_anahtar` uygular).
pub fn mojang_pelerin_uygula(acc: &crate::auth::Account, cape_id: Option<&str>) {
    let anahtar = crate::skins::hesap_anahtari(acc);
    let yetki = yetki_anahtari(acc);
    match cape_id {
        Some(id) => secim_mojang(id, &anahtar, &yetki),
        None => {
            mojang_secili_yaz_anahtar("", &anahtar);
        }
    }
    katalog_yenile(acc);
}

fn secim_kozmetik(tur: &str, id: &str, ad: &str, anahtar: &str, yetki: &str) {
    // YIKIM pelerini seçilince Mojang seçimi düşer.
    if tur == crate::kozmetik_katalog::PELERIN {
        mojang_secili_yaz_anahtar("", anahtar);
        crate::skins::pelerin_cache_aktif_yaz(anahtar, None);
    }
    if id.is_empty() {
        // Oyun içi "kapat": hesap deposundaki tasarım SİLİNMEZ, yalnız kapatılır
        // (launcher'daki a/kapa anahtarıyla aynı anlam: yeniden açınca döner).
        if !yetki.is_empty() {
            crate::guvenlik::hesap_kozmetik_kapali_yaz(yetki, ad, true);
        }
        let _ = crate::kozmetik::aktif_ayarla(ad, false);
        crate::kozmetik_katalog::aktif_yaz_anahtar(tur, None, anahtar);
        crate::kozmetik::tum_kurulumlardan_sil(ad);
        return;
    }
    // Hesabın "kapalı" işareti seçimden önce kalkmalı (aktif_ayarla açıkken
    // kurulumlara yazar; hesap deposundaki işaret de temizlenir).
    if !yetki.is_empty() {
        crate::guvenlik::hesap_kozmetik_kapali_yaz(yetki, ad, false);
    }
    crate::kozmetik_katalog::aktif_yaz_anahtar(tur, Some(id), anahtar);
    let png = if id == "varsayilan" {
        crate::kozmetik::varsayilan_png(ad).map(|p| p.to_vec())
    } else {
        crate::kozmetik_katalog::icerik(tur, id)
    };
    let Some(png) = png else { return };
    let _ = crate::kozmetik::aktif_ayarla(ad, true);
    crate::kozmetik::tum_kurulumlara_yaz(ad, &png);
    // Hesap deposu (launcher önizleme + eski yol) katalog seçimiyle eşitlensin:
    // oyun içi seçimden sonra launcher hâlâ eski 64x32 kopyayı gösteriyordu.
    if !yetki.is_empty() {
        crate::guvenlik::hesap_kozmetik_yaz(yetki, ad, &png);
        crate::kozmetik::kucuk_yaz(ad, &png);
    }
}
