//! TEK SEFERLİK TEMİZLİK (migration) — eski sosyal yığının JSON kalıntıları.
//!
//! Sürüm geçişlerinde BİR KEZ çalışır: kaldırılmış sosyal yığının
//! (DM/parti/grup/arkadaş önbellekleri) kurulum dizinlerinde bıraktığı
//! `yikimplus/` kalıntılarını siler. Oyuncunun KAYDEDİLMİŞ dünya (`saves/`),
//! klan ve diğer verilerine ASLA dokunulmaz.
//!
//! Akış:
//!   1) Global damga (`%APPDATA%/.yikimlient/temizlik-tamam.txt`) — varsa
//!      hiçbir şey yapma. (Eski sürüm-başına `temizlik-tamam-<SÜRÜM>.txt`
//!      damgalarından biri varsa da temizlik yapılmış sayılır ve yeniden
//!      çalıştırılmaz; böylece her launcher güncellemesi aynı işi tekrarlamaz.)
//!   2) `instances/*/yikimplus/` altındaki eski sosyal önbelleklerini sil:
//!      `chats/`, `friends/`, `groups/`, `parti/` dizinleri ve aynı adlı
//!      düz JSON dosyaları. TÜM silmeler try-catch — hata SESSİZce yutulur.
//!   3) "Yapılan iş" listesi `log`'a yazılır (YALNIZ göreli yollar + bayt
//!      sayısı — kişisel veri, hesap adı, UUID veya mesaj içeriği ASLA).
//!   4) Bir şey silindiyse arayüze BİR kez gösterilecek bildirim dosyası
//!      bırakılır; `cmd_temizlik_uyari` onu EN FAZLA BİR KEZ döner (dosyayı
//!      tüketir — aynı uyarı iki kez görünmez).
//!
//! KİLİT: süreç içinde `baslat()` yalnızca bir kez çalışır (OnceLock) ve
//! sürüm damgası SİLME öncesi yazılır — böylece aynı anda açılan iki
//! launcher aynı kalıntıyı iki kez silmez (silme zaten idempotenttir).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::APP_VERSION;

/// Eski sosyal yığının bıraktığı DİZİN kalıntıları (yikimplus/ altı).
/// Hem yeni adlandırmayı (chats/friends/groups) hem ESKI java yığınınının
/// Türkçe klasör adlarını (sohbet/arkadas/grup) kapsar.
const SOSYAL_DIZINLER: [&str; 7] = [
    "chats", "sohbet", "friends", "arkadas", "groups", "grup", "parti",
];

/// Eski sosyal yığının bıraktığı düz JSON kalıntıları (yikimplus/ altı).
const SOSYAL_DOSYALAR: [&str; 7] = [
    "chats.json", "sohbet.json", "friends.json", "arkadas.json", "groups.json", "grup.json",
    "parti.json",
];

/// Bir kurulumda ASLA silinmeyecek adlar (kayıtlı dünya/klan/kurulum verisi).
const DOKUNULMAZ_ADLAR: [&str; 8] = [
    "saves", "mods", "resourcepacks", "options.txt", "config", "yikimlient.json", ".yikim", "logs",
];

/// Temizlik raporu — arayüze ve log'a sadece bu gider (kişisel veri YOK).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemizlikRapor {
    /// Temizliği yapan sürüm.
    pub surum: String,
    /// Silinen hedeflerin GÖRELİ yolları (app_dir'e göre) — kişisel veri içermez.
    pub silinen: Vec<String>,
    /// Toplam silinen bayt (bilgi amaçlı).
    pub bayt: u64,
}

/// Global (sürümden bağımsız) temizlik damgası.
///
/// <p>ESKİDEN sürüm başına `temizlik-tamam-&lt;SÜRÜM&gt;.txt` yazılıyordu; her
/// launcher güncellemesi aynı temizliği YENİDEN çalıştırıyordu. Artık tek
/// seferliktir — kullanıcının sosyal/arkadaş verisi güncellemelerde korunur.
/// Eski sürüm damgalarından biri varsa da temizlik zaten yapılmış sayılır
/// (geriye uyumluluk: mevcut kurulumlar ikinci kez temizlenmez).</p>
pub fn damga_yolu() -> PathBuf {
    crate::core::app_dir().join("temizlik-tamam.txt")
}

/// Eski sürüm-başına damgalardan herhangi biri var mı?
/// (`temizlik-tamam-<sürüm>.txt`)
fn eski_damga_var_mi(dizin: &Path) -> bool {
    let Ok(girdiler) = std::fs::read_dir(dizin) else {
        return false;
    };
    for g in girdiler.flatten() {
        let ad = g.file_name().to_string_lossy().to_string();
        if let Some(kalan) = ad.strip_prefix("temizlik-tamam-") {
            if kalan.ends_with(".txt") && kalan.len() > 4 {
                return true;
            }
        }
    }
    false
}

/// Arayüze bir kez gösterilecek "eski veri temizlendi" bildirimi.
pub fn uyari_yolu() -> PathBuf {
    crate::core::app_dir().join("temizlik-uyari.json")
}

/// Bir kurulum dizininde SİLİNEBİLECEK hedefler (saf filtre — test edilir).
///
/// Kural: yalnız `<dizin>/yikimplus/` altındaki eski sosyal kalıntıları.
/// `saves/`, `mods/`, `options.txt`, `.yikim/` vb. ASLA listeye girmez.
pub fn silinecek_yollar(dizin: &Path) -> Vec<PathBuf> {
    let yikimplus = dizin.join("yikimplus");
    let mut hedefler: Vec<PathBuf> = SOSYAL_DIZINLER.iter().map(|a| yikimplus.join(a)).collect();
    hedefler.extend(SOSYAL_DOSYALAR.iter().map(|a| yikimplus.join(a)));
    // Güvenlik ağı (savunma derinliği): DOKUNULMAZ adları ASLA filtreye
    // giremez — kayıtlı dünya (`saves/`), modlar, kurulum kaydı vb. korunur.
    hedefler.retain(|h| !dokunulmaz_mi(h));
    hedefler
}

/// Güvenlik ağı: bir yol DOKUNULMAZ listesine denk geliyor mu?
/// (Hedefin KENDİ adına bakar — üst dizinlerin adı önemli değil.)
fn dokunulmaz_mi(yol: &Path) -> bool {
    let ad = yol
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_default();
    DOKUNULMAZ_ADLAR.contains(&ad.as_str())
}

/// Dizin boyutu (özyinelemeli, hata YUTULUR — bilgi amaçlı).
fn dizin_boyutu(dizin: &Path) -> u64 {
    let Ok(girdiler) = std::fs::read_dir(dizin) else {
        return 0;
    };
    let mut toplam = 0u64;
    for g in girdiler.flatten() {
        let Ok(meta) = g.metadata() else { continue };
        if meta.is_dir() {
            toplam += dizin_boyutu(&g.path());
        } else {
            toplam += meta.len();
        }
    }
    toplam
}

/// Tek hedefi sessizce sil (dosya veya dizin). Başarılıysa bayt sayısı döner.
fn sessiz_sil(hedef: &Path) -> Option<u64> {
    let meta = std::fs::symlink_metadata(hedef).ok()?;
    let boyut = if meta.is_dir() {
        dizin_boyutu(hedef)
    } else {
        meta.len()
    };
    let sonuc = if meta.is_dir() {
        std::fs::remove_dir_all(hedef)
    } else {
        std::fs::remove_file(hedef)
    };
    sonuc.ok().map(|()| boyut)
}

/// app_dir'e göre göreli yol (log/arayüz için; kullanıcı adı hiç görünmez).
fn goreli(yol: &Path) -> String {
    yol.strip_prefix(crate::core::app_dir())
        .unwrap_or(yol)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Temizliği çalıştır (GLOBAL olarak yalnızca bir kez). Bir şey silindiyse rapor döner.
///
/// Eski sürüm damgası varsa temizlik daha önce yapılmış demektir: global
/// damga yazılır ve tekrar çalıştırılmaz (kullanıcı verisi korunur).
/// Damga SİLME öncesi yazılır: aynı anda açılan iki launcher aynı kalıntıyı
/// iki kez silmesin (silme zaten idempotent — hata yutulur).
pub fn calistir() -> Option<TemizlikRapor> {
    let damga = damga_yolu();
    if damga.exists() {
        return None;
    }
    let app = crate::core::app_dir();
    if eski_damga_var_mi(&app) {
        // Önceki sürümlerde bir kez temizlenmiş: yeniden silme yok, yalnızca
        // global damgayı yazıp bundan sonraki sürümlerde de no-op kal.
        let _ = std::fs::write(&damga, b"eski sosyal kalinti temizligi tamam\n");
        return None;
    }
    let _ = std::fs::write(&damga, b"eski sosyal kalinti temizligi tamam\n");

    let mut silinen: Vec<String> = Vec::new();
    let mut bayt = 0u64;
    let kok = crate::core::instances_dir();
    if let Ok(girdiler) = std::fs::read_dir(&kok) {
        for g in girdiler.flatten() {
            let dizin = g.path();
            if !dizin.is_dir() {
                continue;
            }
            for hedef in silinecek_yollar(&dizin) {
                if !hedef.exists() {
                    continue;
                }
                if let Some(b) = sessiz_sil(&hedef) {
                    bayt += b;
                    silinen.push(goreli(&hedef));
                }
            }
        }
    }

    if silinen.is_empty() {
        return None;
    }
    let rapor = TemizlikRapor {
        surum: APP_VERSION.to_string(),
        silinen,
        bayt,
    };
    // Gizlilik: yapılan iş YALNIZ göreli yollardan oluşur (kişisel veri yok).
    crate::core::yikim_log(format!(
        "temizlik v{}: {} hedef silindi ({} bayt)",
        rapor.surum,
        rapor.silinen.len(),
        rapor.bayt
    ));
    if let Ok(json) = serde_json::to_string_pretty(&rapor) {
        let _ = std::fs::write(uyari_yolu(), json);
    }
    Some(rapor)
}

/// Açılışta bir kez çalıştır (sessiz; UI'yi engellemez).
pub fn baslat() {
    // Süreç kilidi: iki kez çağrılırsa ikincisi no-op.
    static BIR_KERE: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    if BIR_KERE.get().is_some() {
        return;
    }
    let _ = BIR_KERE.set(());
    if let Some(r) = calistir() {
        for y in &r.silinen {
            crate::core::yikim_log(format!("temizlik: silindi {y}"));
        }
    }
}

/// Arayüzün bir kez göstereceği bildirimi TÜKET (ikinci çağrı None döner).
pub fn uyari_al() -> Option<TemizlikRapor> {
    let yol = uyari_yolu();
    let metin = std::fs::read_to_string(&yol).ok()?;
    let rapor: TemizlikRapor = serde_json::from_str(&metin).ok()?;
    let _ = std::fs::remove_file(&yol); // EN FAZLA BİR KEZ gösterilir.
    Some(rapor)
}

/// Arayüz komutu: "eski veri temizlendi" bildirimi (yalnızca ilk çağrı).
#[tauri::command]
pub fn cmd_temizlik_uyari() -> Option<TemizlikRapor> {
    uyari_al()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// İzole app_dir + ortam değişkeni kilidi (testler paralel koşar).
    fn izole() -> (PathBuf, std::sync::MutexGuard<'static, ()>) {
        let d = std::env::temp_dir().join(format!("yikim-temizlik-{}", uuid::Uuid::new_v4()));
        let _ = std::fs::create_dir_all(&d);
        let kilit = crate::test_kilit::kilitle();
        std::env::set_var("YIKIM_APP_DIR", d.to_string_lossy().to_string());
        (d, kilit)
    }

    fn kaldir(d: &Path) {
        let _ = std::fs::remove_dir_all(d);
        std::env::remove_var("YIKIM_APP_DIR");
    }

    fn dosya_yaz(yol: &Path, icerik: &str) {
        if let Some(ebeveyn) = yol.parent() {
            let _ = std::fs::create_dir_all(ebeveyn);
        }
        std::fs::write(yol, icerik).expect("test dosyasi yazilamadi");
    }

    #[test]
    fn filtre_kayitli_dunyayi_ve_kurulum_verisini_asla_listelemez() {
        let (d, _kilit) = izole();
        let ornek = d.join("instances").join("inst-1");
        let hedefler = silinecek_yollar(&ornek);
        assert!(!hedefler.is_empty(), "sosyal hedefler uretilmeli");
        for h in &hedefler {
            assert!(
                !dokunulmaz_mi(h),
                "DOKUNULMAZ veri filtreye sokuldu: {}",
                h.display()
            );
            // Filtre TAM yikimplus sosyal yolları üretmeli (başka hiçbir şey).
            let yp = ornek.join("yikimplus");
            let beklenen: Vec<PathBuf> = SOSYAL_DIZINLER
                .iter()
                .chain(SOSYAL_DOSYALAR.iter())
                .map(|a| yp.join(a))
                .collect();
            assert_eq!(hedefler, beklenen, "filtre yalnizca sosyal kalintilari dondurmeli");
        }
        // Kayitli dunya ASLA listede olmamali:
        let saves = ornek.join("saves").join("DunyaAdi");
        assert!(!hedefler.iter().any(|h| h.starts_with(&saves)));
        assert!(!hedefler.iter().any(|h| h.components().any(|b| b.as_os_str() == "saves")));
        kaldir(&d);
    }

    #[test]
    fn mevcut_kalintilar_silinir_kayitli_dunya_kalir() {
        let (d, _kilit) = izole();
        let ornek = crate::core::instances_dir().join("inst-t");
        let _ = std::fs::create_dir_all(&ornek);
        // Eski sosyal kalintilari (yeni + eski java yigininin TURKCE adlari):
        dosya_yaz(&ornek.join("yikimplus").join("chats").join("aa.log"), "eski\n");
        dosya_yaz(&ornek.join("yikimplus").join("friends.json"), "{}\n");
        dosya_yaz(&ornek.join("yikimplus").join("parti.json"), "{}\n");
        dosya_yaz(&ornek.join("yikimplus").join("grup").join("g1.log"), "eski\n");
        dosya_yaz(&ornek.join("yikimplus").join("sohbet").join("dm.log"), "eski\n");
        dosya_yaz(&ornek.join("yikimplus").join("groups").join("g1.log"), "eski\n");
        // DOKUNULMAZ: kayitli dunya + kurulum verisi.
        dosya_yaz(&ornek.join("saves").join("DunyaAdi").join("level.dat"), "dunya");
        dosya_yaz(&ornek.join("yikimlient.json"), "{}");
        dosya_yaz(&ornek.join(".yikim").join("oturum.json"), "{}");

        let rapor = calistir().expect("kalinti oldugunda rapor donmeli");
        assert!(!rapor.silinen.is_empty());
        assert!(!rapor.silinen.iter().any(|y| y.contains("saves")), "kayitli dunya silindi!");
        assert!(!rapor.silinen.iter().any(|y| y.contains("yikimlient.json")));
        assert!(!rapor.silinen.iter().any(|y| y.contains(".yikim")));
        // Kalintilar gercekten gitmis (hem yeni hem TURKCE adlar):
        assert!(!ornek.join("yikimplus").join("chats").exists());
        assert!(!ornek.join("yikimplus").join("friends.json").exists());
        assert!(!ornek.join("yikimplus").join("grup").exists());
        assert!(!ornek.join("yikimplus").join("sohbet").exists());
        assert!(!ornek.join("yikimplus").join("groups").exists());
        // Dunya duruyor:
        assert!(ornek.join("saves").join("DunyaAdi").join("level.dat").exists());
        assert!(ornek.join("yikimlient.json").exists());
        assert_eq!(rapor.surum, APP_VERSION);
        kaldir(&d);
    }

    #[test]
    fn damga_sonrasi_tekrar_calismaz() {
        let (d, _kilit) = izole();
        let ornek = crate::core::instances_dir().join("inst-2");
        let _ = std::fs::create_dir_all(&ornek);
        dosya_yaz(&ornek.join("yikimplus").join("chats").join("aa.log"), "eski\n");

        assert!(calistir().is_some(), "ilk calistirma silmeli");
        assert!(damga_yolu().exists(), "damga yazilmali");
        assert!(calistir().is_none(), "ikinci calistirma (damga) no-op olmali");
        kaldir(&d);
    }

    #[test]
    fn eski_surum_damgasi_varsa_yeniden_temizlenmez() {
        let (d, _kilit) = izole();
        // Eski launcher sürümlerinden kalmış damga (0.10.31 gibi).
        dosya_yaz(&d.join("temizlik-tamam-0.10.31.txt"), "tamam\n");
        let ornek = crate::core::instances_dir().join("inst-eski");
        let _ = std::fs::create_dir_all(&ornek);
        dosya_yaz(&ornek.join("yikimplus").join("friends").join("f.json"), "{}\n");

        assert!(calistir().is_none(), "eski damga varken temizlik tekrar etmemeli");
        assert!(damga_yolu().exists(), "global damga yazilmali");
        assert!(
            ornek.join("yikimplus").join("friends").join("f.json").exists(),
            "eski damga varken mevcut dosyaya dokunulmamali"
        );
        kaldir(&d);
    }

    #[test]
    fn kalinti_yoksa_rapor_ve_uyari_cikmaz() {
        let (d, _kilit) = izole();
        let _ = std::fs::create_dir_all(crate::core::instances_dir().join("inst-temiz"));
        assert!(calistir().is_none(), "hedef yoksa rapor yok");
        assert!(!uyari_yolu().exists(), "bildirim dosyasi yazilmamali");
        kaldir(&d);
    }

    #[test]
    fn uyari_en_fazla_bir_kez_doner() {
        let (d, _kilit) = izole();
        let ornek = crate::core::instances_dir().join("inst-3");
        let _ = std::fs::create_dir_all(&ornek);
        dosya_yaz(&ornek.join("yikimplus").join("parti").join("p1.log"), "eski\n");

        assert!(calistir().is_some());
        let ilk = uyari_al().expect("bildirim bir kez dönmeli");
        assert_eq!(ilk.surum, APP_VERSION);
        assert!(uyari_al().is_none(), "ikinci çağrı None dönmeli (tükendi)");
        kaldir(&d);
    }
}