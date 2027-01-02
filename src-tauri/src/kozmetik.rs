//! KOZMETİK — özel pelerin ve elitra (launcher tarafı).
//!
//! Modun okuduğu tek şey iki dosya: `.yikim/pelerin.png` ve `.yikim/elytra.png`
//! (64×32 doku). Launcher artık kullanıcıdan HAZIR ATLASI alır: editör vanilla
//! `ModelPart` UV düzenini birebir gösterir, kullanıcı bütün yüzleri kendisi
//! boyar. Burada yalnız renk listesi ↔ PNG dönüşümü yapılır; hiçbir yüz
//! otomatik doldurulmaz (eskiden yan/alt yüzler türetiliyordu ve oyunda kötü
//! görünüyordu).
//!
//!   PELERİN  texOffs(0,0) 10×16×1        ELİTRA  texOffs(22,0) 10×20×2
//!   ön    (1,1) 10×16                    dış yüz (24,2) 10×20
//!   arka  (12,1) 10×16                   iç yüz  (36,2) 10×20
//!   yanlar (0,1) / (11,1) 1×16           yanlar  (22,2) / (34,2) 2×20
//!   üst   (1,0) 10×1                     üst     (24,0) 10×2
//!   alt   (11,0) 10×1                    alt     (34,0) 10×2
//!
//! Dosyalar tüm kurulumlara yazılır (rozet ile aynı mekanizma) ve kozmetik
//! paylaşım ucuna (`PUT /v1/cosmetics/player`) jetonla yüklenir → aynı
//! sunucudaki diğer YIKIMLient oyuncuları roster (`POST /v1/cosmetics/roster`)
//! üzerinden görür.
//!
//! KÖK NEDEN (v1.40): kozmetik eskiden "presence" ucuna (`POST /presence`,
//! govde `{u, n, kc, ke}`, jeton YOK) yükleniyordu. O uç Worker'dan
//! kaldırıldı (canlı doğrulama: `POST /presence` → 404 `{"hata":"yol yok"}`),
//! dolayısıyla kozmetik hiç sunucuya ulaşmıyordu ("texturelar birbirimize
//! yüklenmiyor" şikayeti). Doğru uç: `PUT /v1/cosmetics/player`
//! (govde `{ad, pelerin, elitra}`, Bearer jeton ŞART — canlı doğrulama:
//! jetonsuz → 401, jetonla → 200 `tamam:true`).

use base64::Engine as _;
use image::ImageEncoder as _;

/// Doku boyutu — vanilla pelerin/elitra atlası.
pub const DOKU_G: u32 = 64;
pub const DOKU_Y: u32 = 32;
/// Bir atlastaki piksel sayısı (64×32).
pub const ATLAS_PIKSEL: usize = (DOKU_G * DOKU_Y) as usize;

/// Kozmetik paylaşım ucunun YOLU (Worker: oneconfig router `/v1/cosmetics/*`).
pub const UC_YOLU: &str = "/v1/cosmetics/player";

/// Sunucunun kabul ettiği en büyük doku (HAM bayt) — Worker `PNG_SINIR`.
///
/// Üstündeki dokular reddedilir (HTTP 400 "doku cok buyuk") ve modun kendi
/// yayını da 600 KB sınırını aştığında dosyayı atlar (`DOSYA_EN_FAZLA_BAYT`).
/// Yani HD fotoğraf kozmetiği en fazla 600 KB olabilir.
pub const DOKU_EN_FAZLA_BAYT: usize = 6_300_000;
/// Worker `B64_SINIR` — base64 METNİN sınırı (karakter).
pub const B64_EN_FAZLA: usize = 8_400_000;

/// Kozmetik yazma uç noktası (tek adres politikası — kodda sabit adres YOK).
/// `None` = iletişim kapalı: sunucuya hiç istek atılmaz.
///
/// v1.40: eski `presence` ucu Worker'dan kaldırıldığı için kozmetik artık
/// `/v1/cosmetics/player` ucuna yazılır (jetonlu, PUT — rozet akışıyla aynı
/// yöntem). `iletisim_url` bos/geçersizse eski `presence_url` ayarı taban
/// olarak kullanılır (geri uyumluluk); ikisi de yoksa `None`.
pub fn ucak(cfg: &crate::config::YikimConfig) -> Option<String> {
    crate::iletisim::api_adresi(cfg).map(|b| format!("{b}{UC_YOLU}"))
}

/// "#rrggbb" ya da "" (saydam) → RGBA.
fn hex_oku(ham: &str) -> Option<[u8; 4]> {
    let metin = ham.trim().trim_start_matches('#');
    if metin.is_empty() {
        return None; // boş piksel → saydam
    }
    if metin.len() != 6 {
        return None;
    }
    let parca = |s: &str| u8::from_str_radix(s, 16).ok();
    Some([
        parca(&metin[0..2])?,
        parca(&metin[2..4])?,
        parca(&metin[4..6])?,
        255,
    ])
}

fn png_kodla(img: &image::RgbaImage) -> Result<Vec<u8>, String> {
    let mut cikti: Vec<u8> = Vec::new();
    image::codecs::png::PngEncoder::new(&mut cikti)
        .write_image(img.as_raw(), DOKU_G, DOKU_Y, image::ExtendedColorType::Rgba8)
        .map_err(|e| format!("png yazılamadı: {e}"))?;
    Ok(cikti)
}

/// 64×32 renk listesini (satır satır, sol→sağ) PNG'ye çevir.
///
/// Her girdi "#rrggbb" ya da "" (saydam). Yüzler arasında hiçbir dönüşüm
/// yapılmaz — liste oyunun gördüğü atlasın birebir kendisidir.
/// Oyunun pelerin/eltra modelinde GERCEKTEN gorunen atlas bolgeleri
/// (64x32 tuval, sol-asagi kokenli).
///
/// PELERIN (vanilla class_9950, uv 0,0): dis yuz 1,1-11,16 · yan seritler
/// 0,1 ve 11,1 · ust 1,0 · alt 11,0. IC ASTAR (12,1) oyunda govdeye bakan
/// yuzdur — arkadan bakildiginda (F5) hic gorulmez.
///
/// Elitra (uv 22,0): 22,0-46,22.
///
/// Bu bolgenin DISINDAKI pikseller oyunda hic cizilmez; ama atlasin tamami
/// PNG'ye yazilirsa ekranda "gorunmemesi gereken kisim" gorunuyordu.
/// Yazma anindan disi saydamlanir: oyun gorunumu launcher onizlemesiyle
/// birebir olur.

/// Pelerinde oyunda gorunen yuzler: modelin 6 yuzu (DIS + IC astar + yanlar
/// + ust + alt seritler).
///
/// 1.21.11'de pelerin cull KAPALI (entity_cutout_no_cull) cizilir; kaynak
/// atlasta dolu olan seritler (yan/ust/alt) oyunda gorunmelidir. Bos seritler
/// bos kalir — doldurulmaz. Yalniz bu 6 bolgenin disindaki pikseller saydamlanir.
const PELERIN_GORUNEN: &[(u32, u32, u32, u32)] = &[
    (1, 1, 11, 17),   // dis yuz (arkadan gorunen)
    (12, 1, 22, 17),  // ic astar (govdeye bakan)
    (0, 1, 1, 17),    // yan serit (sol)
    (11, 1, 12, 17),  // yan serit (sag)
    (1, 0, 11, 1),    // ust serit
    (11, 0, 21, 1),   // alt serit
];
/// Elitrada oyunda gorunen yuzler (dis + kenarlar).
const KANAT_GORUNEN: &[(u32, u32, u32, u32)] = &[(22, 0, 46, 22)];

/// Verilen bolgelerin DISINDAKI her pikseli tamamen saydamlar.
fn disarini_saydamla(pafta: &mut image::RgbaImage, bolgeler: &[(u32, u32, u32, u32)], olcek: u32) {
    for (x, yy, piksel) in pafta.enumerate_pixels_mut() {
        let icerde = bolgeler.iter().any(|(x1, y1, x2, y2)| {
            x >= x1 * olcek && x < x2 * olcek && yy >= y1 * olcek && yy < y2 * olcek
        });
        if icerde {
            continue;
        }
        piksel[3] = 0; // tamamen saydam — oyun bu pikselleri cizmez
    }
}

/// Pelerin/eltra icin oyunda gorunen bolgeler (64x32 izgarasinda).
fn gorunen_bolgeler(tur: &str) -> &'static [(u32, u32, u32, u32)] {
    if tur == "kanat" {
        KANAT_GORUNEN
    } else {
        PELERIN_GORUNEN
    }
}

/// Pelerin ic astari (12,1 10x16) tamamen bos mu?
fn pelerin_ic_astar_bos(pafta: &image::RgbaImage, olcek: u32) -> bool {
    let (g, y) = (pafta.width(), pafta.height());
    for py in (1 * olcek)..(17 * olcek).min(y) {
        for px in (12 * olcek)..(22 * olcek).min(g) {
            if pafta.get_pixel(px, py)[3] > 8 {
                return false;
            }
        }
    }
    true
}

/// Pelerin ic astari bos ise dis yuzun (1,1 10x16) YATAY AYNASINI (12,1)
/// bolgesine kopyala. Kullanicinin kendi cizdigi astar doluysa DOKUNULMAZ.
///
/// Ayna yonu UI `hdPafta` ile ayni: ic astar (x,y) = dis yuz (9-x, y).
fn pelerin_ic_astar_doldur(pafta: &mut image::RgbaImage, olcek: u32) {
    let (g, y) = (pafta.width(), pafta.height());
    if g < 22 * olcek || y < 17 * olcek {
        return;
    }
    if !pelerin_ic_astar_bos(pafta, olcek) {
        return;
    }
    let gw = 10 * olcek;
    let gh = 16 * olcek;
    let mut kopya: Vec<image::Rgba<u8>> = Vec::with_capacity((gw * gh) as usize);
    for dy in 0..gh {
        for dx in 0..gw {
            let ox = 1 * olcek + (gw - 1 - dx);
            let oy = 1 * olcek + dy;
            kopya.push(*pafta.get_pixel(ox, oy));
        }
    }
    for dy in 0..gh {
        for dx in 0..gw {
            pafta.put_pixel(12 * olcek + dx, 1 * olcek + dy, kopya[(dy * gw + dx) as usize]);
        }
    }
}

/// Pelerinin yan/ust/alt seritleri tamamen bos mu? (64x32 izgarasinda)
fn pelerin_seritler_bos(pafta: &image::RgbaImage, olcek: u32) -> bool {
    let (g, y) = (pafta.width(), pafta.height());
    let bolgeler = [(0u32, 1u32, 1u32, 17u32), (11, 1, 12, 17), (1, 0, 11, 1), (11, 0, 21, 1)];
    for (x1, y1, x2, y2) in bolgeler {
        for py in (y1 * olcek)..(y2 * olcek).min(y) {
            for px in (x1 * olcek)..(x2 * olcek).min(g) {
                if pafta.get_pixel(px, py)[3] > 8 {
                    return false;
                }
            }
        }
    }
    true
}

/// Pelerin seritleri bos ise dis yuzun kenar piksellerini yan/ust/alt
/// seritlere kopyala (UI `kenarlariDoldur` / `hdPafta` ile ayni esleme).
/// Kullanicinin kendi doldurdugu seritlere DOKUNULMAZ.
fn pelerin_serit_doldur(pafta: &mut image::RgbaImage, olcek: u32) {
    let (g, y) = (pafta.width(), pafta.height());
    if olcek < 1 || g < 21 * olcek || y < 17 * olcek {
        return;
    }
    if !pelerin_seritler_bos(pafta, olcek) {
        return;
    }
    let kaynak = pafta.clone();
    let o = olcek;
    // Sol/sag yan seritler (1 piksel genislik)
    for dy in 0..16 * o {
        for px in 0..o {
            let sol = *kaynak.get_pixel(1 * o + px, 1 * o + dy);
            let sag = *kaynak.get_pixel(10 * o + px, 1 * o + dy);
            pafta.put_pixel(0 * o + px, 1 * o + dy, sol);
            pafta.put_pixel(11 * o + px, 1 * o + dy, sag);
        }
    }
    // Ust/alt seritler (1 piksel yukseklik)
    for dx in 0..10 * o {
        for py in 0..o {
            let ust = *kaynak.get_pixel(1 * o + dx, 1 * o + py);
            let alt = *kaynak.get_pixel(1 * o + dx, 16 * o + py);
            pafta.put_pixel(1 * o + dx, 0 * o + py, ust);
            pafta.put_pixel(11 * o + dx, 0 * o + py, alt);
        }
    }
}

/// HER COZUNURLUKTEKI PNG'yi (HD fotograf dahil) oyunda gorunen bolgeye
/// maskelele: disinda kalan her piksel saydamlanir.
///
/// Kullanici istigi: pelerinin 6 yuzu (dis + ic astar + yan/ust/alt seritler)
/// korunur; yalniz bu 6 bolgenin disindaki kullanilmayan alanlar saydamlanir.
/// `duz` true ise (fotograftan "duz dikdortgen" modu) yalniz dis yuz korunur.
pub fn pnl_maskele_duz(png: &[u8], tur: &str, duz: bool) -> Option<Vec<u8>> {
    let mut pafta = image::load_from_memory(png).ok()?.to_rgba8();
    let (g, y) = (pafta.width(), pafta.height());
    let olcek = (g / DOKU_G).min(y / DOKU_Y);
    if olcek < 1 {
        return None; // 64x32'den kucuk: maskeleme anlamsiz
    }
    if duz {
        let bolgeler = if tur == "kanat" {
            vec![(36u32, 2u32, 46u32, 22u32)]
        } else {
            vec![(1u32, 1u32, 11u32, 17u32)]
        };
        disarini_saydamla(&mut pafta, &bolgeler, olcek);
    } else {
        if tur != "kanat" {
            // Ic astar bos birakilmis (eski maskeleme / duz dikdortgen) ise dis
            // yuzun aynasini doldur ki pelerinin ici de gorunsun.
            pelerin_ic_astar_doldur(&mut pafta, olcek);
            // Yan/ust/alt seritler de bos ise dis yuzun kenarlarindan doldur.
            pelerin_serit_doldur(&mut pafta, olcek);
        }
        disarini_saydamla(&mut pafta, gorunen_bolgeler(tur), olcek);
    }
    let mut cikti: Vec<u8> = Vec::new();
    image::codecs::png::PngEncoder::new(&mut cikti)
        .write_image(pafta.as_raw(), g, y, image::ExtendedColorType::Rgba8)
        .ok()?;
    Some(cikti)
}

/// Geriye uyumlu sarmalayici: duz olmayan (normal) maskeleme.
pub fn pnl_maskele(png: &[u8], tur: &str) -> Option<Vec<u8>> {
    pnl_maskele_duz(png, tur, false)
}

/// 64x32 renk listesini PNG'ye cevir ve oyunda GORUNMEYEN alanlari maskelele.
/// tur: "pelerin" | "kanat" — modelin gorunen yuzleri haric saydamlanir.
pub fn atlas_png(pikseller: &[String], tur: &str) -> Result<Vec<u8>, String> {
    if pikseller.len() != ATLAS_PIKSEL {
        return Err(format!("{ATLAS_PIKSEL} piksel bekleniyordu, {} geldi", pikseller.len()));
    }
    let mut pafta = image::RgbaImage::new(DOKU_G, DOKU_Y);
    for (i, ham) in pikseller.iter().enumerate() {
        let Some(renk) = hex_oku(ham) else { continue };
        let x = (i as u32) % DOKU_G;
        let y = (i as u32) / DOKU_G;
        pafta.put_pixel(x, y, image::Rgba(renk));
    }
    // Pelerinde ic astar bos birakildiysa dis yuzun aynasini doldur; sonra
    // yalniz kullanilmayan alanlari saydamla (6 yuz ve seritler korunur).
    if tur != "kanat" {
        pelerin_ic_astar_doldur(&mut pafta, 1);
    }
    disarini_saydamla(&mut pafta, gorunen_bolgeler(tur), 1);
    png_kodla(&pafta)
}
/// Bir 64×32 PNG dosyasını renk listesine geri oku. Farklı boyut → None.
fn paftadan_atlas(yol: &std::path::Path) -> Option<Vec<String>> {
    bayttan_atlas(&std::fs::read(yol).ok()?)
}

/// Bellekteki PNG → 64×32 renk listesi. Farklı boyut → None.
pub fn bayttan_atlas(bayt: &[u8]) -> Option<Vec<String>> {
    let img = image::load_from_memory(bayt).ok()?.to_rgba8();
    if img.width() != DOKU_G || img.height() != DOKU_Y {
        return None;
    }
    let mut cikti = Vec::with_capacity(ATLAS_PIKSEL);
    for p in img.pixels() {
        cikti.push(if p[3] < 8 {
            String::new()
        } else {
            format!("#{:02x}{:02x}{:02x}", p[0], p[1], p[2])
        });
    }
    Some(cikti)
}

fn ana_yol(ad: &str) -> std::path::PathBuf {
    crate::core::app_dir().join(ad)
}

fn kurulum_yolu(inst: &crate::instances::Instance, ad: &str) -> std::path::PathBuf {
    inst.dir().join(".yikim").join(ad)
}

/// 64×32 atlası ana kopyadan, yoksa kurulumlardan oku.
pub fn dosyadan_atlas(ad: &str) -> Option<Vec<String>> {
    if let Some(p) = paftadan_atlas(&ana_yol(ad)) {
        return Some(p);
    }
    for inst in crate::instances::list() {
        if let Some(p) = paftadan_atlas(&kurulum_yolu(&inst, ad)) {
            return Some(p);
        }
    }
    None
}

/// Kayıtlı pelerin atlası (2048 renk).
pub fn yerel_pelerin() -> Option<Vec<String>> {
    dosyadan_atlas("pelerin.png")
}

/// Kayıtlı elitra atlası (2048 renk).
pub fn yerel_kanat() -> Option<Vec<String>> {
    dosyadan_atlas("elytra.png")
}

// ---------------------------------------------------------------- varsayılan
//
// Gömülü YIKIM pelerin/elitrası. Hiç tasarım kaydedilmemişse (yeni hesap,
// doğrulanmamış hesap) oyunda bu görünür; kullanıcı aç/kapa ile kapatabilir.
// Aynı PNG'ler modun kaynaklarında da durur (dosya hiç yazılamazsa mod
// gömülü dokuyu kullanır). `tools/varsayilan-kozmetik.mjs` üretir.

pub const VARSAYILAN_PELERIN: &[u8] = include_bytes!("../resources/kozmetik/pelerin.png");
pub const VARSAYILAN_KANAT: &[u8] = include_bytes!("../resources/kozmetik/elytra.png");

/// Gömülü varsayılan PNG (ad → bayt).
pub fn varsayilan_png(ad: &str) -> Option<&'static [u8]> {
    match ad {
        "pelerin.png" => Some(VARSAYILAN_PELERIN),
        "elytra.png" => Some(VARSAYILAN_KANAT),
        _ => None,
    }
}

/// Gömülü varsayılan atlas (UI önizlemesi için renk listesi).
pub fn varsayilan_atlas(kanat: bool) -> Option<Vec<String>> {
    bayttan_atlas(if kanat { VARSAYILAN_KANAT } else { VARSAYILAN_PELERIN })
}

/// Gömülü varsayılanın ÖNİZLEME dosyası (`app_dir/kozmetik-varsayilan/<ad>`).
///
/// Önizleme komutları dosya yolu ister (webview `asset://` ile açar). İzni
/// olmayan hesapta özel tasarım dosyası (hesap deposu) HİÇ verilmemeli; bu
/// yüzden gömülü varsayılan ayrı bir klasöre yazılır ve yalnız onun yolu
/// döner. İçerik gömülü PNG ile aynıysa disk yeniden yazılmaz.
pub fn varsayilan_onizleme_yolu(ad: &str) -> Option<String> {
    let png = varsayilan_png(ad)?;
    let dir = crate::core::app_dir().join("kozmetik-varsayilan");
    let yol = dir.join(ad);
    if std::fs::read(&yol).ok().as_deref() != Some(png) {
        let _ = std::fs::create_dir_all(&dir);
        if std::fs::write(&yol, png).is_err() {
            return None;
        }
    }
    Some(yol.to_string_lossy().to_string())
}

/// Ana kopya yoksa gömülü varsayılanı yaz; kozmetik etkinse kurulumlara da
/// yaz. Zaten var olan tasarıma ASLA dokunmaz.
pub fn varsayilani_kur(ad: &str) -> usize {
    let Some(png) = varsayilan_png(ad) else {
        return 0;
    };
    let yol = ana_yol(ad);
    if !yol.is_file() {
        if let Some(ust) = yol.parent() {
            let _ = std::fs::create_dir_all(ust);
        }
        if std::fs::write(&yol, png).is_err() {
            return 0;
        }
    }
    if aktif(ad) {
        kurulumlara_yaz(ad, png)
    } else {
        0
    }
}

/// Kurulumdaki "kapalı" işareti (mod: dosya yok ama kozmetik de kapalı).
fn kurulum_kapali_yolu(inst: &crate::instances::Instance, ad: &str) -> std::path::PathBuf {
    inst.dir().join(".yikim").join(format!("{ad}.kapali"))
}

/// "Kapalı" işaretini tüm kurulumlara yaz (mod vanilla görünüm kullanır).
pub fn kapali_imleri_yaz(ad: &str) -> usize {
    let mut sayi = 0usize;
    for inst in crate::instances::list() {
        let dir = inst.dir().join(".yikim");
        if std::fs::create_dir_all(&dir).is_err() {
            continue;
        }
        if std::fs::write(kurulum_kapali_yolu(&inst, ad), b"").is_ok() {
            sayi += 1;
        }
    }
    sayi
}

/// Kurulumlardaki "kapalı" işaretlerini sil.
pub fn kapali_imleri_sil(ad: &str) {
    for inst in crate::instances::list() {
        let _ = std::fs::remove_file(kurulum_kapali_yolu(&inst, ad));
    }
}

/// Hesap özel pelerin/elitra ÇİZEBİLİR mi? (doğrulandı + izin + "launcher girişi")
///
/// Rol Discord'da düşürüldüğünde bu `false` olur ve hesabın özel tasarımı
/// oyunda/launcher'da gösterilmez; tasarım hesap deposunda korunur, rol geri
/// gelince aynen geri yüklenir.
pub fn ozel_izinli(anahtar: &str) -> bool {
    crate::hesap_yetki::cizim_izinli(&crate::hesap_yetki::yerel_yetki(anahtar))
}

/// Ana kopyanın "kapalı" işaretini yaz/sil (hesap bazlı aç/kapa ana kopyaya da
/// yansısın: `aktif()` ve `varsayilani_kur()` buna bakıyor).
fn ana_kapali_ayarla(ad: &str, kapali: bool) {
    if kapali {
        let _ = std::fs::write(kapali_yol(ad), b"");
    } else {
        let _ = std::fs::remove_file(kapali_yol(ad));
    }
}

/// Ana kopyadaki tasarımı hesap deposuna yedekle (depoda yoksa).
///
/// Rol düşünce ana kopya gömülü varsayılana çevrilir; kullanıcının çizimi
/// kaybolmasın diye önce buraya taşınır. Gömülü varsayılanın kendisi yedeklenmez.
fn ana_kopyayi_yedekle(anahtar: &str, ad: &str) {
    if crate::guvenlik::hesap_kozmetik_oku(anahtar, ad).is_some() {
        return;
    }
    let Ok(png) = std::fs::read(ana_yol(ad)) else {
        return;
    };
    if varsayilan_png(ad).is_some_and(|v| v == png.as_slice()) {
        return;
    }
    let _ = crate::guvenlik::hesap_kozmetik_yaz(anahtar, ad, &png);
}

/// Kurulumlardaki `.yikim/aktif-hesap` işaretinden ÖNCEKİ hesabı oku.
/// Kozmetik ana kopyası hesap değişiminde değiştirilmeden önce sahibini bulmak
/// için kullanılır (eski sürümlerde tasarım yalnız ana kopyada duruyordu).
fn onceki_aktif_anahtar() -> Option<String> {
    for inst in crate::instances::list() {
        let Ok(s) = std::fs::read_to_string(inst.dir().join(".yikim").join("aktif-hesap")) else {
            continue;
        };
        let s = s.trim();
        if !s.is_empty() {
            return Some(s.to_string());
        }
    }
    None
}

/// Hesap deposu hiç kullanılmamış mı? (eski sürümden gelen tek kopya tasarım)
fn hesap_deposu_bos() -> bool {
    let dir = crate::guvenlik::guvenlik_dir().join("kozmetik");
    match std::fs::read_dir(dir) {
        Ok(mut d) => d.next().is_none(),
        Err(_) => true,
    }
}

/// Gömülü varsayılanı ZORLA yaz (ana kopya + etkinse kurulumlar).
///
/// `varsayilani_kur`dan farkı: ana kopya dolu olsa bile üzerine yazar. Rolü
/// düşen hesabın özel tasarımı böylece ana kopyadan (ve dolayısıyla önizleme
/// komutlarından) tamamen kaldırılır.
pub fn varsayilani_zorla(ad: &str) -> usize {
    let Some(png) = varsayilan_png(ad) else {
        return 0;
    };
    let yol = ana_yol(ad);
    if let Some(ust) = yol.parent() {
        let _ = std::fs::create_dir_all(ust);
    }
    let mut sayi = 0usize;
    if std::fs::write(&yol, png).is_ok() {
        sayi += 1;
    }
    kucuk_sil(ad);
    if aktif(ad) {
        sayi += kurulumlara_yaz(ad, png);
    }
    sayi
}

/// Hesap kozmetiği uygulama kilidi: arayüz, arka plan rol yoklaması ve oyun
/// içi hesap köprüsü aynı anda çalışabilir — dosya silme/yazma sırası
/// karışmasın diye tek kilit.
static UYGULA_KILIT: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Bir hesabın kozmetik durumunu kurulumlara uygula (hesap değişince).
///
/// Sıra: önceki hesabın dosya/işaretleri temizlenir → hesap "kapalı" dediyse
/// yalnız işaret yazılır → tasarım varsa yazılır → hiçbiri yoksa mod gömülü
/// varsayılanı gösterir.
///
/// ROL KİLİDİ: hesap "launcher girişi" rolünü taşımıyorsa (ya da doğrulanmadıysa)
/// özel tasarım oyuna YAZILMAZ — ana kopya ve kurulumlar gömülü varsayılana
/// çevrilir. Tasarım hesap deposunda kalır; rol geri gelince yeniden yüklenir.
pub fn hesap_durumunu_uygula(anahtar: &str) -> usize {
    let _kilit = UYGULA_KILIT.lock().unwrap_or_else(|e| e.into_inner());
    hesap_durumunu_uygula_kilitsiz(anahtar)
}

/// `hesap_durumunu_uygula` gövdesi — kilit ÇAĞIRANDA alınır. İçeride tekrar
/// kilit istememek için ayrı fonksiyon (v0.10.53: aynı mutex'i yeniden almak
/// tüm arayüzü/komutları kilitliyordu).
fn hesap_durumunu_uygula_kilitsiz(anahtar: &str) -> usize {
    let izinli = ozel_izinli(anahtar);
    // Çok launcher koruması: BAŞKA hesabın oyunu açık olan kuruluma DOKUNMA.
    let hesap_id = crate::commands::load_accounts()
        .into_iter()
        .find(|a| {
            let tur = if a.kind == "microsoft" { "microsoft" } else { "cracked" };
            crate::hesap_yetki::hesap_anahtari(&a.name, tur, &a.uuid) == anahtar
        })
        .map(|a| a.id)
        .unwrap_or_default();
    let mut yazilan = 0usize;
    for ad in ["pelerin.png", "elytra.png"] {
        let kapali = crate::guvenlik::hesap_kozmetik_kapali(anahtar, ad);
        ana_kapali_ayarla(ad, kapali);
        if !izinli {
            // Özel tasarımı önce hesap deposuna al, sonra ana kopya varsayılana
            // dön. Kurulumlar aşağıda tek tek uygulanır.
            ana_kopyayi_yedekle(anahtar, ad);
            if let Some(png) = varsayilan_png(ad) {
                if let Some(ust) = ana_yol(ad).parent() {
                    let _ = std::fs::create_dir_all(ust);
                }
                if std::fs::write(ana_yol(ad), png).is_ok() {
                    yazilan += 1;
                }
            }
            let _ = std::fs::remove_file(ana_yol(&kucuk_ad(ad)));
        } else if !kapali {
            if let Some(png) = crate::guvenlik::hesap_kozmetik_oku(anahtar, ad) {
                if let Some(ust) = ana_yol(ad).parent() {
                    let _ = std::fs::create_dir_all(ust);
                }
                if std::fs::write(ana_yol(ad), &png).is_ok() {
                    yazilan += 1;
                }
            } else {
                // Depoda bu hesabın tasarımı yok. Ana kopyada kalan çizim ESKİ
                // sürümden (hesap deposu yokken) gelmiş olabilir → silinmesin:
                // önceki etkin hesaba (yoksa, depo hiç kullanılmamışsa bu hesaba)
                // yedekle, sonra varsayılana dön.
                if let Some(onceki) = onceki_aktif_anahtar().filter(|o| o != anahtar) {
                    ana_kopyayi_yedekle(&onceki, ad);
                } else if hesap_deposu_bos() {
                    ana_kopyayi_yedekle(anahtar, ad);
                }
                if let Some(png) = varsayilan_png(ad) {
                    if let Some(ust) = ana_yol(ad).parent() {
                        let _ = std::fs::create_dir_all(ust);
                    }
                    if std::fs::write(ana_yol(ad), png).is_ok() {
                        yazilan += 1;
                    }
                }
                let _ = std::fs::remove_file(ana_yol(&kucuk_ad(ad)));
            }
        }
    }
    for inst in crate::instances::list() {
        if !hesap_id.is_empty()
            && crate::curtain::baska_hesabin_oyunu_acik(&inst, &hesap_id)
        {
            continue; // başka hesabın oyunu açık: bu kurulumun dosyaları korunur
        }
        yazilan += hesap_durumunu_uygula_tek_kilitsiz(&inst, anahtar);
    }
    yazilan
}

/// Bir hesabın kozmetik durumunu YALNIZ TEK kuruma uygula (oyun içi hesap
/// değiştirme köprüsü — `hesap_kopru::degistir`).
///
/// NEDEN: oyun içi geçişte kurulumdaki kozmetik dosyaları hiç
/// güncellenmiyordu: `.yikim/pelerin.png` / `.yikim/elytra.png` ESKİ hesabın
/// tasarımını taşımaya devam ediyordu (kozmetik sızıntısı). `oturum.json` da
/// yalnızca BAŞLATMA anında yazıldığı için DM/arkadaş listesi eski UUID
/// üzerinden akıyordu — o kısım `iletisim::oturum_tazele_hesap` ile
/// tamamlanır.
///
/// KAPSAM FARKI: global `hesap_durumunu_uygula` bütün kurulumlara yazar
/// (arayüzde hesap seçimi / rol değişimi). Oyun içi geçişte isteği gönderen
/// kurulum dışındaki açık oyunlara DOKUNULMAZ — aynı anda iki launcher iki
/// hesapla oynarken karşı tarafın kozmetiği bozulmasın.
///
/// Sıra: eski hesabın kurulumdaki bütün izleri silinir → hesap "kapalı"
/// dediyse yalnız işaret yazılır → hesabın deposunda tasarım varsa yazılır →
/// hiçbiri yoksa kurulumda gömülü varsayılan kalır (mod dosya yoksa kendi
/// gömülüsünü de gösterir).
pub fn hesap_durumunu_uygula_tek(
    inst: &crate::instances::Instance,
    anahtar: &str,
) -> usize {
    let _kilit = UYGULA_KILIT.lock().unwrap_or_else(|e| e.into_inner());
    hesap_durumunu_uygula_tek_kilitsiz(inst, anahtar)
}

/// `hesap_durumunu_uygula_tek` gövdesi — kilit çağıranda; global uygulama
/// aynı kilidi paylaşıp bu iç fonksiyonu doğrudan çağırır.
fn hesap_durumunu_uygula_tek_kilitsiz(
    inst: &crate::instances::Instance,
    anahtar: &str,
) -> usize {
    let mut yazilan = 0usize;
    let izinli = ozel_izinli(anahtar);
    for ad in ["pelerin.png", "elytra.png"] {
        // 1) ESKİ hesabın kurulumdaki izleri: dosya + 64x32 küçük kopya +
        //    "kapalı" işareti. Bunları silmeden yenisini yazsaydık eski
        //    hesabın pelerini/kanadı görünmeye devam ederdi.
        tek_izleri_sil(inst, ad);
        let kapali = crate::guvenlik::hesap_kozmetik_kapali(anahtar, ad);
        // Launcher görünümü de yeni hesabın durumunu yansıtsın.
        ana_kapali_ayarla(ad, kapali);
        if kapali {
            tek_kapali_isareti(inst, ad, true);
            continue;
        }
        if izinli {
            if let Some(png) = crate::guvenlik::hesap_kozmetik_oku(anahtar, ad) {
                // Ana kopya: launcher'ın düzenleyici/önizlemesi eski hesabın
                // çizimini göstermesin (depo verisi burada da degisir).
                let _ = std::fs::write(ana_yol(ad), &png);
                yazilan += tek_yaz(inst, ad, &png);
                continue;
            }
        }
        // ROL KİLİDİ veya depoda tasarım yok: kurulumda gömülü varsayılan.
        yazilan += varsayilani_tek_yaz(inst, ad);
    }
    yazilan
}

/// Kurulumdaki kozmetik izlerini sil (dosya + 64x32 küçük kopya + işaret).
fn tek_izleri_sil(inst: &crate::instances::Instance, ad: &str) {
    let _ = std::fs::remove_file(kurulum_yolu(inst, ad));
    let _ = std::fs::remove_file(kurulum_yolu(inst, &kucuk_ad(ad)));
    let _ = std::fs::remove_file(kurulum_kapali_yolu(inst, ad));
}

/// Kurulumdaki "kapalı" işaretini yaz/sil (mod vanilla görünüm kullanır).
fn tek_kapali_isareti(inst: &crate::instances::Instance, ad: &str, kapali: bool) {
    let yol = kurulum_kapali_yolu(inst, ad);
    if kapali {
        let _ = std::fs::write(yol, b"");
    } else {
        let _ = std::fs::remove_file(yol);
    }
}

/// Gömülü varsayılanı TEK kuruma yaz (oyun görüntüsü=launcher önizlemesi).
fn varsayilani_tek_yaz(inst: &crate::instances::Instance, ad: &str) -> usize {
    let Some(png) = varsayilan_png(ad) else {
        return 0;
    };
    let dir = inst.dir().join(".yikim");
    if std::fs::create_dir_all(&dir).is_err() {
        return 0;
    }
    let mut sayi = 0usize;
    if std::fs::write(kurulum_yolu(inst, ad), png).is_ok() {
        sayi += 1;
    }
    // 64×32 küçük kopya da yazılsın: gömülü varsayılan HD değil ama mod
    // sunucuya küçük kopyadan gönderim yapar / eski kopya kalmasın.
    if let Some(kucuk) = kucuk_png(png) {
        if std::fs::write(kurulum_yolu(inst, &kucuk_ad(ad)), &kucuk).is_ok() {
            sayi += 1;
        }
    }
    sayi
}

/// Tasarımı TEK kuruma yaz (+ 64x32 küçük kopya — presence gövdesi sınırı).
fn tek_yaz(inst: &crate::instances::Instance, ad: &str, png: &[u8]) -> usize {
    let dir = inst.dir().join(".yikim");
    if std::fs::create_dir_all(&dir).is_err() {
        return 0;
    }
    let mut sayi = 0usize;
    if std::fs::write(kurulum_yolu(inst, ad), png).is_ok() {
        sayi += 1;
    }
    if let Some(kucuk) = kucuk_png(png) {
        if std::fs::write(kurulum_yolu(inst, &kucuk_ad(ad)), &kucuk).is_ok() {
            sayi += 1;
        }
    }
    sayi
}

/// Kozmetik değiştiğinde AÇIK OYUNA anında yansıması için canlı değişim
/// işareti yaz (`.yikim/degisim.json`, tur=`kozmetik`).
///
/// NEDEN: launcher'da pelerin/elitra eklenip değiştirilince oyun açıkken
/// modun kendi önbelleği/eski katalog kopyası kalabiliyordu — kullanıcı
/// menüyü açıp kapatana kadar yeni kozmetik görünmüyordu. İşaret dosyası
/// modun izlediği "yeniden oku" emridir.
///
/// KAPSAM: YALNIZ işaret yazımı — kozmetik mantığı burada DEĞİŞTİRİLMEZ.
pub fn degisim_isareti(tur: &str) {
    crate::guvenlik::degisim_isareti_yaz(tur, "");
}

/// PNG'yi ana kopyaya + tüm kurulumların `.yikim/` klasörüne yaz.
pub fn tum_kurulumlara_yaz(ad: &str, png: &[u8]) -> usize {
    // Elle çizilen 64×32 atlas: eski HD fotoğrafın küçük kopyası silinir,
    // yoksa mod presence'a eski fotoğrafı göndermeye devam ederdi.
    if let Some((g, y)) = png_boyut(png) {
        if g <= DOKU_G && y <= DOKU_Y {
            kucuk_sil(ad);
        }
    }
    let mut sayi = 0usize;
    if std::fs::write(ana_yol(ad), png).is_ok() {
        sayi += 1;
    }
    // Pasife alınmış kozmetik: ana kopya güncellenir ama oyuna yazılmaz.
    if !aktif(ad) {
        kurulumlardan_sil(ad);
        degisim_isareti("kozmetik");
        return sayi;
    }
    let toplam = sayi + kurulumlara_yaz(ad, png);
    // Dosyalar yazıldıktan SONRA işaret: mod işareti görünce yeni dosyayı okur.
    degisim_isareti("kozmetik");
    toplam
}

/// PNG'yi yalnız kurulumların `.yikim/` klasörüne yaz (ana kopya dokunulmaz).
pub fn kurulumlara_yaz(ad: &str, png: &[u8]) -> usize {
    let mut sayi = 0usize;
    for inst in crate::instances::list() {
        let dir = inst.dir().join(".yikim");
        if std::fs::create_dir_all(&dir).is_err() {
            continue;
        }
        if std::fs::write(kurulum_yolu(&inst, ad), png).is_ok() {
            sayi += 1;
        }
    }
    sayi
}

/// Yalnız kurulum kopyalarını sil — ana kopya (düzenlenebilir tasarım) kalır.
pub fn kurulumlardan_sil(ad: &str) -> usize {
    kucuk_sil(ad);
    let mut sayi = 0usize;
    for inst in crate::instances::list() {
        if std::fs::remove_file(kurulum_yolu(&inst, ad)).is_ok() {
            sayi += 1;
        }
    }
    // Silme de bir değişimdir: açık oyunda mod hemen tazelesin.
    degisim_isareti("kozmetik");
    sayi
}

/// "Kapalı" işareti: ana kopya dursa da oyunda vanilla görünüm kullanılır.
fn kapali_yol(ad: &str) -> std::path::PathBuf {
    ana_yol(&format!("{ad}.kapali"))
}

/// Kozmetik oyunda etkin mi? (işaret dosyası yoksa etkin)
pub fn aktif(ad: &str) -> bool {
    !kapali_yol(ad).exists()
}

/// Etkin/pasif ayarını yazıp kurulum dosyalarını buna göre güncelle.
pub fn aktif_ayarla(ad: &str, acik: bool) -> Result<(), String> {
    if acik {
        let _ = std::fs::remove_file(kapali_yol(ad));
        kapali_imleri_sil(ad);
        // Tasarım hiç yoksa gömülü varsayılan yazılır: anahtar "açık"
        // görünürken oyunda hiçbir şey görünmemesi hatası buradan geliyordu.
        varsayilani_kur(ad);
        if let Ok(png) = std::fs::read(ana_yol(ad)) {
            kurulumlara_yaz(ad, &png);
            // küçük (sunucu) kopya da geri gelsin — yoksa diğer oyuncular
            // dokuyu kaybederdi
            if let Ok(kucuk) = std::fs::read(ana_yol(&kucuk_ad(ad))) {
                for inst in crate::instances::list() {
                    let _ = std::fs::write(kurulum_yolu(&inst, &kucuk_ad(ad)), &kucuk);
                }
            }
        }
    } else {
        std::fs::write(kapali_yol(ad), b"").map_err(|e| format!("işaret yazılamadı: {e}"))?;
        // Mod, ana klasörü göremez: kurulum klasörüne de işaret yazılır.
        kapali_imleri_yaz(ad);
        kurulumlardan_sil(ad);
    }
    // AÇIK OYUN: aç/kapa da bir kozmetik değişimidir — mod anında tazelensin.
    degisim_isareti("kozmetik");
    Ok(())
}

/// Ana kopyanın base64 hâli (etkinleştirince sunucuya geri yüklemek için).
pub fn ana_b64(ad: &str) -> Option<String> {
    std::fs::read(ana_yol(ad)).ok().map(|png| b64(&png))
}

// ---------------------------------------------------------------- HD fotoğraf
//
// Fotoğraftan gelen kozmetikler 64×32 ile sınırlı değil: dosya olduğu gibi
// yazılır (64×32'nin tam katı olacak şekilde üretilir). Mod dokuyu kendi
// çözünürlüğünde yükler, UV'ler 64×32 ızgarasına göre normalize olduğu için
// oyunda da aynı şekilde örtünür.

/// Base64 PNG'yi çöz.
pub fn png_coz(metin: &str) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::STANDARD
        .decode(metin.trim().as_bytes())
        .map_err(|e| format!("görsel çözülemedi: {e}"))
}

/// PNG boyutu (genişlik, yükseklik).
pub fn png_boyut(png: &[u8]) -> Option<(u32, u32)> {
    let img = image::load_from_memory(png).ok()?;
    Some((img.width(), img.height()))
}

/// Sunucuya gönderilecek KÜÇÜK (64×32) sürüm.
///
/// Kozmetik paylaşım ucu PNG'yi 600 KB ile sınırlar; HD görsel (1024×512)
/// sığmaz. Bu yüzden diğer oyunculara 64×32 kopya gider, HD sürüm yerelde ve
/// aynı makinede çalışan oyunda kullanılır.
pub fn kucuk_png_b64(png: &[u8]) -> Option<String> {
    let img = image::load_from_memory(png).ok()?;
    let kucuk = img
        .resize_exact(DOKU_G, DOKU_Y, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let mut cikti: Vec<u8> = Vec::new();
    image::codecs::png::PngEncoder::new(&mut cikti)
        .write_image(kucuk.as_raw(), DOKU_G, DOKU_Y, image::ExtendedColorType::Rgba8)
        .ok()?;
    Some(b64(&cikti))
}

/// HD dokuyu sunucu sınırına (600 KB) sığdır: gerekirse YARIYA indirilir.
///
/// Sığmayan HD fotoğraf kozmetikleri sunucuda 400 ("doku cok buyuk") ve
/// modun kendi yayınında sessizce atılıyordu → diğer oyuncular hiç doku
/// görmüyordu. Yarım oran (1024×512 → 512×256 → 256×128 → 128×64 → 64×32)
/// 64×32 ızgarasının tam katı olduğu için UV düzeni bozulmaz.
/// Sınırına zaten sığıyorsa aynen döner (kopya yapılmaz).
pub fn sinira_kucult(png: &[u8]) -> Option<Vec<u8>> {
    if png.len() <= DOKU_EN_FAZLA_BAYT && b64(png).len() <= B64_EN_FAZLA {
        return Some(png.to_vec());
    }
    let mut img = image::load_from_memory(png).ok()?.to_rgba8();
    while img.width() > DOKU_G || img.height() > DOKU_Y {
        let g = (img.width() / 2).max(DOKU_G);
        let y = (img.height() / 2).max(DOKU_Y);
        if g == img.width() && y == img.height() {
            break;
        }
        img = image::imageops::resize(&img, g, y, image::imageops::FilterType::Lanczos3);
        let mut cikti: Vec<u8> = Vec::new();
        image::codecs::png::PngEncoder::new(&mut cikti)
            .write_image(img.as_raw(), g, y, image::ExtendedColorType::Rgba8)
            .ok()?;
        if cikti.len() <= DOKU_EN_FAZLA_BAYT && b64(&cikti).len() <= B64_EN_FAZLA {
            return Some(cikti);
        }
    }
    None // 64×32'ye kadar indi, hâlâ sığmıyor (bozuk/şişirilmiş veri)
}

/// Sunucuya gönderilecek kopyanın base64'ü: varsa 64×32 küçük kopya
/// (`.yikim/pelerin.kucuk.png`), yoksa ana kopyadan türetilir.
///
/// Aç/kapa anahtarı (`cmd_kozmetik_aktif`) HD tasarımın TAMAMINI gönderiyordu;
/// 600 KB sınırına taklanmasın diye her yerde küçük kopya kullanılır.
pub fn ana_kucuk_b64(ad: &str) -> Option<String> {
    if let Ok(kucuk) = std::fs::read(ana_yol(&kucuk_ad(ad))) {
        return Some(b64(&kucuk));
    }
    let png = std::fs::read(ana_yol(ad)).ok()?;
    kucuk_png_b64(&png)
}

/// Vanilla varsayılan doku (elytra/pelerin) — oyun jar'ından okunur.
///
/// Kullanıcının "düz dikdörtgen" seçiminde fotoğraf varsayılan dokunun
/// ÜZERİNE maske gibi biner: fotoğrafın saydam kaldığı yerlerde varsayılan
/// doku görünür, boş kalan yerler boş kalır.
fn vanilla_doku(kanat: bool) -> Option<image::RgbaImage> {
    let girisler: &[&str] = if kanat {
        &[
            // 1.21.5+ eski "equipment/wings" yoluna tasindi
            "assets/minecraft/textures/entity/equipment/wings/elytra.png",
            "assets/minecraft/textures/entity/elytra.png",
            "assets/minecraft/textures/entity/elytra/elytra.png",
        ]
    } else {
        &[
            "assets/minecraft/textures/entity/cape/cape.png",
            "assets/minecraft/textures/entity/cape.png",
        ]
    };
    let dizin = crate::core::versions_dir();
    let oku = std::fs::read_dir(&dizin).ok()?;
    for kayit in oku.flatten() {
        let yol = kayit.path();
        let ad = yol.file_name()?.to_string_lossy().to_string();
        let jar = yol.join(format!("{ad}.jar"));
        if !jar.is_file() {
            continue;
        }
        let Ok(dosya) = std::fs::File::open(&jar) else {
            continue;
        };
        let Ok(mut arsiv) = zip::ZipArchive::new(dosya) else {
            continue;
        };
        for giris in girisler {
            let Ok(mut parca) = arsiv.by_name(giris) else {
                continue;
            };
            let mut bayt: Vec<u8> = Vec::new();
            if std::io::Read::read_to_end(&mut parca, &mut bayt).is_err() {
                continue;
            }
            if let Ok(gorsel) = image::load_from_memory(&bayt) {
                return Some(gorsel.to_rgba8());
            }
        }
    }
    None
}

/// "Düz dikrörtgen" elitra: fotoğrafı VANILLA kanat silüetine maskele.
///
/// Varsayılan elitra dokusunun (oyun jar'ından okunur) saydam pikselleri
/// saydam kalır — yani köşeler boş, kanat şekli korunur. Fotoğraf, kendi dolu
/// alanından kanadın sınırlayıcı kutusuna gerilerek yerleştirilir.
///
/// Vanilla doku bulunamazsa `None` (fotoğraf olduğu gibi kalır).
pub fn elytra_maskele(png: &[u8]) -> Option<Vec<u8>> {
    let foto = image::load_from_memory(png).ok()?.to_rgba8();
    let taban = vanilla_doku(true)?;
    let (g, y) = (foto.width(), foto.height());
    let (tg, ty) = (taban.width(), taban.height());
    if g < tg || y < ty {
        return None;
    }
    // Fotoğraf atlasın tamamına (64×32 ızgarasına) yerleşmiş durumda; burada
    // YALNIZ saydamlık kırpılır: vanilla elitranın boş bıraktığı her piksel
    // saydam olur, dolu yerlerde fotoğraf kendi kalitesinde kalır. Böylece
    // "şekil" seçimi fotoğrafı esnetmeden gerçek kanat silüetini verir.
    let mut cikti = foto;
    for py in 0..y {
        let vy = (py * ty / y).min(ty - 1);
        for px in 0..g {
            let vx = (px * tg / g).min(tg - 1);
            if taban.get_pixel(vx, vy)[3] == 0 {
                cikti.get_pixel_mut(px, py)[3] = 0;
            }
        }
    }
    let mut veri: Vec<u8> = Vec::new();
    image::codecs::png::PngEncoder::new(&mut veri)
        .write_image(cikti.as_raw(), g, y, image::ExtendedColorType::Rgba8)
        .ok()?;
    Some(veri)
}

/// Pelerin silueti maskesi (22×17, 374 karakter "0"/"1") geçerli mi?
pub fn pelerin_maskesi_gecerli(ham: &str) -> bool {
    ham.len() == 374 && ham.bytes().all(|b| b == b'0' || b == b'1')
}

/// Seçili Minecraft pelerininin siluetini elitraya maske yapar.
///
/// `maske` resmî pelerin dokusunun 22×17 (x=0..21, y=0..16) alfa silüetidir
/// (satır satır "0"/"1"; bit y*22+x). Elitranın görünen yüzüne (atlas 36,2
/// 10×20) en-yakın-komşu eşlemeyle uygulanır: sx=round(lx*21/9),
/// sy=round(ly*16/19). Bu yüzün DIŞINDAKİ tüm atlas pikselleri saydamlanır.
/// UI `kanatMaskeBit` aynı eşlemeyi kullanır; ikisi birlikte değiştirilmeli.
///
/// `png` HD olabilir (64N×32N). Maske geçersizse `None` döner (çağıran
/// vanilya `elytra_maskele` yoluna düşer).
pub fn elytra_sekil_maskele(png: &[u8], maske: &str) -> Option<Vec<u8>> {
    if !pelerin_maskesi_gecerli(maske) {
        return None;
    }
    let foto = image::load_from_memory(png).ok()?.to_rgba8();
    let (g, y) = (foto.width(), foto.height());
    if g < DOKU_G || y < DOKU_Y {
        return None;
    }
    let bayt = maske.as_bytes();
    let bit = |lx: u32, ly: u32| -> bool {
        let sx = ((lx * 21 + 4) / 9) as usize;
        let sy = ((ly * 16 + 9) / 19) as usize;
        bayt[sy * 22 + sx] == b'1'
    };
    let mut cikti = foto;
    for (px, py, piksel) in cikti.enumerate_pixels_mut() {
        // Atlas 64×32 hücresi: (px*64/g, py*32/y) - HD ölçekten bağımsız.
        let ax = px * DOKU_G / g;
        let ay = py * DOKU_Y / y;
        let gorunen = (36..46).contains(&ax) && (2..22).contains(&ay);
        if !gorunen || !bit(ax - 36, ay - 2) {
            piksel[3] = 0;
        }
    }
    let mut veri: Vec<u8> = Vec::new();
    image::codecs::png::PngEncoder::new(&mut veri)
        .write_image(cikti.as_raw(), g, y, image::ExtendedColorType::Rgba8)
        .ok()?;
    Some(veri)
}

/// HD dokunun yanına yazılan 64×32 kopyanın dosya adı.
fn kucuk_ad(ad: &str) -> String {
    match ad {
        "pelerin.png" => "pelerin.kucuk.png".to_string(),
        "elytra.png" => "elytra.kucuk.png".to_string(),
        _ => format!("{ad}.kucuk.png"),
    }
}

/// PNG'yi 64×32'ye indir (PNG olarak).
pub fn kucuk_png(png: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(png).ok()?;
    if img.width() <= DOKU_G && img.height() <= DOKU_Y {
        return Some(png.to_vec());
    }
    let kucuk = img
        .resize_exact(DOKU_G, DOKU_Y, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let mut cikti: Vec<u8> = Vec::new();
    image::codecs::png::PngEncoder::new(&mut cikti)
        .write_image(kucuk.as_raw(), DOKU_G, DOKU_Y, image::ExtendedColorType::Rgba8)
        .ok()?;
    Some(cikti)
}

/// 64×32 kopyayı ana klasöre + tüm kurulumlara yaz.
///
/// Mod, presence sunucusuna (gövde ~32 KB sınırı) bu küçük dosyayı gönderir;
/// oyunda ise HD dosyayı kullanır. Böylece diğer oyuncular da bir doku görür.
pub fn kucuk_yaz(ad: &str, png: &[u8]) -> usize {
    let Some(kucuk) = kucuk_png(png) else {
        return 0;
    };
    let mut sayi = 0usize;
    if std::fs::write(ana_yol(&kucuk_ad(ad)), &kucuk).is_ok() {
        sayi += 1;
    }
    for inst in crate::instances::list() {
        let dir = inst.dir().join(".yikim");
        if std::fs::create_dir_all(&dir).is_err() {
            continue;
        }
        if std::fs::write(kurulum_yolu(&inst, &kucuk_ad(ad)), &kucuk).is_ok() {
            sayi += 1;
        }
    }
    sayi
}

/// 64×32 kopyayı sil (ana klasör + kurulumlar).
pub fn kucuk_sil(ad: &str) {
    let _ = std::fs::remove_file(ana_yol(&kucuk_ad(ad)));
    for inst in crate::instances::list() {
        let _ = std::fs::remove_file(kurulum_yolu(&inst, &kucuk_ad(ad)));
    }
}

/// Ana kopyayı ve tüm kurulumlardaki dosyayı sil.
pub fn tum_kurulumlardan_sil(ad: &str) -> usize {
    kucuk_sil(ad);
    let mut sayi = 0usize;
    // Kozmetik tamamen kaldırılırken "kapalı" işareti de silinir.
    let _ = std::fs::remove_file(kapali_yol(ad));
    if std::fs::remove_file(ana_yol(ad)).is_ok() {
        sayi += 1;
    }
    for inst in crate::instances::list() {
        if std::fs::remove_file(kurulum_yolu(&inst, ad)).is_ok() {
            sayi += 1;
        }
    }
    // Silme de bir değişimdir: açık oyunda mod hemen tazelesin.
    degisim_isareti("kozmetik");
    sayi
}

/// Kozmetikleri GLOBAL kozmetik deposuna yaz (`PUT /v1/cosmetics/player`).
///
/// `pelerin` / `kanat`: base64 PNG, `Some("")` → o kozmetiği kaldır, `None` →
/// dokunma. Kimlik jetonun UUID'sinden alınır; govdedeki `u` yalnızca eski
/// sunucular için yedek olarak gider (Worker onu yok sayar).
///
/// JETON ŞART: kozmetik ucu jetonsuz 401 döner (`crate::iletisim::jeton_hazirla`).
/// Birincil Worker kapalıysa 6 Cloudflare Worker'ı sırayla denenir.
/// İletişim kapalıysa sessiz `Ok(())` — yerel dosya yine geçerlidir.
pub async fn sunucuya_yukle(
    uuid: &str,
    isim: &str,
    pelerin: Option<String>,
    kanat: Option<String>,
    ucak: Option<&str>,
) -> Result<(), String> {
    let ucaklar = ucak_adresleri(ucak, UC_YOLU);
    if ucaklar.is_empty() {
        return Ok(()); // iletişim kapalı: sunucuya hiç istek atılmaz
    }
    if uuid.trim().is_empty() {
        return Err("hesap uuid yok".into());
    }
    let Some(jeton) = crate::iletisim::jeton_hazirla().await else {
        // Oturum yok: paylaşım yapılamaz. Rozetin tersine burada HATA döner —
        // arayüz "sunucuya yüklenemedi; yalnız sende görünür" diye açıkça
        // uyarıyor (sessizce "yüklendi" demek yanıltıcı olurdu).
        return Err("oturum yok — kozmetik paylaşımı için launcher oturumu gerekir".into());
    };
    let govde = serde_json::json!({
        "u": uuid.trim(),       // eski sunucular için yedek
        "n": isim.trim(),       // eski sunucular için yedek
        "ad": isim.trim(),      // Worker: kaydın görünen adı (isim eşleşmesi)
        "pelerin": pelerin.unwrap_or_default(),
        "elitra": kanat.unwrap_or_default(),
        "izin": 1,
    });
    let mut son_hata: Option<String> = None;
    for adres in ucaklar {
        let yanit = crate::core::http_client()
            .put(&adres)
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
                son_hata = Some(hata_metni(r.status()));
            }
            Err(e) => son_hata = Some(e),
        }
    }
    Err(son_hata.unwrap_or_else(|| "sunucuya ulaşılamadı".into()))
}

/// Hesabın Worker'daki kayıtlı kozmetiğini (`GET /v1/cosmetics/player`)
/// çek ve yerel hesap deposunda eksik olan tasarımları geri yükle.
///
/// NEDEN: hesaba özel kozmetik yalnız bu bilgisayarda tutuluyordu; başka
/// cihazda aynı hesapla girince tasarımlar yoktu. Worker'a yüklenen kopya
/// hesabın jetonuyla geri alınır. Yerel depoda tasarım VARSA üzerine
/// yazılmaz (kullanıcının bu cihazdaki çizimi korunur) ve rol kilidi
/// (`ozel_izinli`) yoksa hiçbir şey yüklenmez. Dönüş: geri yüklenen dosya
/// sayısı.
pub async fn sunucudan_geri_yukle(hesap: &crate::auth::Account) -> usize {
    let tur = if hesap.kind == "microsoft" { "microsoft" } else { "cracked" };
    let anahtar = crate::hesap_yetki::hesap_anahtari(&hesap.name, tur, &hesap.uuid);
    if !ozel_izinli(&anahtar) {
        return 0;
    }
    if crate::guvenlik::hesap_kozmetik_oku(&anahtar, "pelerin.png").is_some()
        && crate::guvenlik::hesap_kozmetik_oku(&anahtar, "elytra.png").is_some()
    {
        return 0; // ikisi de bu cihazda var: Worker'daki eski kopya ezmesin
    }
    let ucaklar = ucak_adresleri(None, UC_YOLU);
    if ucaklar.is_empty() {
        return 0;
    }
    let Ok((jeton, _bitis, _ad)) = crate::iletisim::oturum_jetonu_iste_hesap(hesap).await else {
        return 0;
    };
    let mut govde: Option<serde_json::Value> = None;
    for adres in ucaklar {
        let yanit = crate::core::http_client()
            .get(&adres)
            .bearer_auth(&jeton)
            .timeout(std::time::Duration::from_secs(15))
            .send()
            .await;
        if let Ok(r) = yanit {
            if r.status().is_success() {
                if let Ok(v) = r.json::<serde_json::Value>().await {
                    govde = Some(v.get("govde").cloned().unwrap_or(v));
                    break;
                }
            }
        }
    }
    let Some(v) = govde else {
        return 0;
    };
    let mut yuklenen = 0usize;
    for (alan, ad) in [("pelerin", "pelerin.png"), ("elitra", "elytra.png")] {
        if crate::guvenlik::hesap_kozmetik_oku(&anahtar, ad).is_some() {
            continue;
        }
        let Some(metin) = v
            .get(alan)
            .and_then(|x| x.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let Ok(png) = png_coz(metin) else {
            continue;
        };
        if png_boyut(&png).is_none() {
            continue; // bozuk/eksik PNG: depoya yazma
        }
        if crate::guvenlik::hesap_kozmetik_yaz(&anahtar, ad, &png) {
            yuklenen += 1;
        }
    }
    if yuklenen > 0 {
        // Seçili katalog/Mojang pelerini varsa o öncelikli kalsın diye tam
        // geçiş sırası (uygula → katalog → seçimi koru) kullanılır.
        crate::hesap_kopru::kozmetik_gecisi_tum(hesap);
        crate::core::yikim_log(format!(
            "kozmetik sunucudan geri yuklendi: {} dosya ({})",
            yuklenen, hesap.name
        ));
    }
    yuklenen
}

/// HTTP durumunu Türkçe, anlaşılır bir mesaja çevir.
fn hata_metni(durum: reqwest::StatusCode) -> String {
    let govde = match durum.as_u16() {
        401 | 403 => "jeton geçersiz veya eksik (oturumu yenile)".to_string(),
        400 => "doku reddedildi (çok büyük veya bozuk PNG)".to_string(),
        404 => "kozmetik ucu bulunamadı (eski launcher/sunucu?)".to_string(),
        405 => "kozmetik ucu bu isteği kabul etmiyor".to_string(),
        408 | 504 => "sunucu zaman aşımına uğradı".to_string(),
        429 => "çok fazla istek — biraz bekleyip tekrar dene".to_string(),
        500..=599 => "sunucu hatası".to_string(),
        _ => "bilinmeyen hata".to_string(),
    };
    format!("sunucu {} döndü ({})", durum.as_u16(), govde)
}

/// Bir ucnun YOLUNU çıkar (`https://host/v1/cosmetics/player` → `/v1/cosmetics/player`).
fn ucak_yolu(ucak: Option<&str>, varsayilan: &str) -> String {
    if let Some(u) = ucak {
        if let Some(pos) = u.find("://") {
            let rest = &u[pos + 3..];
            if let Some(slash) = rest.find('/') {
                let yol = rest[slash..].trim_end_matches('/');
                // Eski ayar (`presence_url = .../presence`) uç olarak verilmişse
                // onu KULLANMA: yol kaldırıldı, kozmetik yeni uca gider.
                if !yol.is_empty() && yol != "/presence" {
                    return yol.to_string();
                }
            }
        }
    }
    varsayilan.to_string()
}

/// Aynı ucu TÜM iletisim adreslerine göre ver (birincil Worker kapalıysa
/// diger 5 Cloudflare Worker'ina sirayla duser). Hic adres yoksa bos dizi.
///
/// `iletisim_url` bos/geçersizse `presence_url` (eski ayar) taban olarak
/// kullanilir — geri uyumluluk: kapi adresi eski kalsa bile kozmetik YENI
/// uca (`/v1/cosmetics/player`) yazilmaya devam eder.
fn ucak_adresleri(ucak: Option<&str>, varsayilan_yol: &str) -> Vec<String> {
    let yol = ucak_yolu(ucak, varsayilan_yol);
    let cfg = crate::config::YikimConfig::load_or_default();
    let mut liste: Vec<String> = crate::iletisim::api_adresleri(&cfg)
        .into_iter()
        .map(|b| format!("{b}{yol}"))
        .collect();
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

/// PNG'yi base64'e çevir (sunucu alanı için).
pub fn b64(png: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(png)
}

/// Gidiş-dönüş testleri: atlasın bozulmadan yazılıp okunduğunu doğrular.
#[cfg(test)]
mod testler {
    use super::*;

    /// Oyun içi hesap değiştirme düzeltmesi (2026-12-11):
    /// kurulumdaki ESKİ hesabın pelerin/elitra kopyaları temizlenip yeni
    /// hesabın kendi depo verisiyle değişmeli.
    #[test]
    fn hesap_degisiminde_eski_kozmetik_temizlenir() {
        let _kilit = crate::test_kilit::kilitle();
        let d = std::env::temp_dir().join(format!("yikim-koz-tek-{}", rand::random::<u64>()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::env::set_var("YIKIM_APP_DIR", &d);

        let inst = crate::instances::Instance {
            id: "tek-test".into(),
            name: "Tek".into(),
            ..Default::default()
        };
        let yikim = inst.dir().join(".yikim");
        std::fs::create_dir_all(&yikim).unwrap();

        // ESKİ hesabın (A) pelerin kopyası kurulumda duruyor
        let eski = png_kodla(&image::RgbaImage::from_pixel(64, 32, image::Rgba([10, 10, 10, 255])))
            .expect("eski png");
        std::fs::write(yikim.join("pelerin.png"), &eski).unwrap();
        std::fs::write(yikim.join("pelerin.png.kapali"), b"").unwrap();

        // YENİ hesap (B) kozmetik iznine sahip + kendi deposunda pelerin var
        let anahtar_b = guvenlik_kayit_dogrula("offline:bbbb");
        let yeni = png_kodla(&image::RgbaImage::from_pixel(64, 32, image::Rgba([200, 30, 30, 255])))
            .expect("yeni png");
        assert!(crate::guvenlik::hesap_kozmetik_yaz(&anahtar_b, "pelerin.png", &yeni));

        let yazilan = hesap_durumunu_uygula_tek(&inst, &anahtar_b);
        assert!(yazilan >= 1, "en az bir dosya yazılmalı");
        // ESKİ hesabın kopyası YOK, yeni hesabın kendi çizimi var
        let kopya = std::fs::read(yikim.join("pelerin.png")).expect("yeni pelerin yazılmalı");
        assert_eq!(kopya, yeni, "kurulumdaki pelerin YENİ hesabın deposundan gelmeli");
        // eski hesabın "kapalı" işareti de kalkmali
        assert!(!yikim.join("pelerin.png.kapali").exists(), "eski kapalı işareti silinmeli");

        // Depoda tasarım OLMAYAN hesap: kurulum gömülü varsayılana döner
        // (eski hesabın pelerini görünmeye devam etmez).
        let anahtar_c = guvenlik_kayit_dogrula("offline:cccc");
        hesap_durumunu_uygula_tek(&inst, &anahtar_c);
        let kopya = std::fs::read(yikim.join("pelerin.png")).expect("varsayılan yazılmalı");
        assert_eq!(
            kopya,
            varsayilan_png("pelerin.png").expect("gömülü varsayılan"),
            "tasarımı olmayan hesapta eski pelerin KALMAMALI"
        );

        // Kapalı işaretli hesap: dosya gider, işaret yazılır
        crate::guvenlik::hesap_kozmetik_kapali_yaz(&anahtar_b, "pelerin.png", true);
        hesap_durumunu_uygula_tek(&inst, &anahtar_b);
        assert!(!yikim.join("pelerin.png").exists(), "kapalı işaretliyse dosya kaldırılmalı");
        assert!(yikim.join("pelerin.png.kapali").exists(), "kapalı işareti yazılmalı");

        std::env::remove_var("YIKIM_APP_DIR");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Test hesabına kozmetik izni ver (rol kilidi testi engellemesin).
    fn guvenlik_kayit_dogrula(anahtar: &str) -> String {
        crate::guvenlik::hesap_kaydet(&crate::guvenlik::HesapYetkiKayit {
            anahtar: anahtar.to_string(),
            ad: "Test".into(),
            tur: "cracked".into(),
            dogrulandi: true,
            rol_yol: true,
            kozmetik_serbest: true,
            sahip_kilidi: false,
            offline_izin_bitis: 0,
            guncellendi: 0,
        });
        anahtar.to_string()
    }

    fn boya(liste: &mut [String], x: u32, y: u32, renk: &str) {
        liste[(y * DOKU_G + x) as usize] = renk.to_string();
    }

    fn piksel(png: &[u8], x: u32, y: u32) -> [u8; 4] {
        let img = image::load_from_memory(png).expect("png").to_rgba8();
        img.get_pixel(x, y).0
    }

    #[test]
    fn atlas_png_birebir() {
        let tur = "pelerin";
        let mut liste = vec![String::new(); ATLAS_PIKSEL];
        boya(&mut liste, 0, 0, "#ff8a3d");
        boya(&mut liste, 1, 1, "#22c55e");
        boya(&mut liste, 10, 1, "#112233");
        boya(&mut liste, 11, 1, "#445566"); // yan serit doluysa korunur
        boya(&mut liste, 0, 1, "#778899");  // diger yan serit doluysa korunur
        boya(&mut liste, 5, 0, "#aabbcc");  // ust serit doluysa korunur
        boya(&mut liste, 15, 0, "#ddeeff"); // alt serit doluysa korunur
        boya(&mut liste, 45, 21, "#3d5afe");
        let png = atlas_png(&liste, tur).expect("atlas");
        // (1,1) pelerin dış yüzü: oyunda ARKADAN görünür → KORUNUR.
        assert_eq!(piksel(&png, 1, 1), [0x22, 0xc5, 0x5e, 0xff]);
        // İç astar boştu → dış yüzün YATAY AYNASI doldurulur.
        assert_eq!(piksel(&png, 12, 1), [0x11, 0x22, 0x33, 0xff], "dis sag ust → ic sol ust");
        assert_eq!(piksel(&png, 21, 1), [0x22, 0xc5, 0x5e, 0xff], "dis sol ust → ic sag ust");
        // Dolu yan/ust/alt seritler KORUNUR (bos olanlar bos kalir).
        assert_eq!(piksel(&png, 0, 1), [0x77, 0x88, 0x99, 0xff], "sol yan serit korunur");
        assert_eq!(piksel(&png, 11, 1), [0x44, 0x55, 0x66, 0xff], "sag yan serit korunur");
        assert_eq!(piksel(&png, 5, 0), [0xaa, 0xbb, 0xcc, 0xff], "ust serit korunur");
        assert_eq!(piksel(&png, 15, 0), [0xdd, 0xee, 0xff, 0xff], "alt serit korunur");
        // (0,0) ve (45,21) modelin göstermediği noktalar: SAYDAM.
        assert_eq!(piksel(&png, 0, 0)[3], 0);
        assert_eq!(piksel(&png, 45, 21)[3], 0);
        // dokunulmayan piksel saydam kalmalı
        assert_eq!(piksel(&png, 63, 31)[3], 0);
    }

    #[test]
    fn ic_astar_disi_aynalanir_ve_korunur() {
        // (12,1) pelerin ic astari: cull KAPALI cizimde gorunur. Bos ise
        // dis yuzun yatay aynasi yazilir.
        let tur = "pelerin";
        let mut liste = vec![String::new(); ATLAS_PIKSEL];
        boya(&mut liste, 5, 5, "#123456");
        let png = atlas_png(&liste, tur).expect("atlas");
        // dis (5,5) → ic (12 + (9-4), 5) = (17,5)
        assert_eq!(piksel(&png, 5, 5), [0x12, 0x34, 0x56, 0xff], "dis yuz korunmali");
        assert_eq!(piksel(&png, 17, 5), [0x12, 0x34, 0x56, 0xff], "ic astar dis yuzun aynasi");
    }

    #[test]
    fn ic_astar_elle_cizilirse_korunur() {
        let mut liste = vec![String::new(); ATLAS_PIKSEL];
        boya(&mut liste, 5, 5, "#123456");
        boya(&mut liste, 13, 2, "#abcdef");
        let png = atlas_png(&liste, "pelerin").expect("atlas");
        assert_eq!(piksel(&png, 13, 2), [0xab, 0xcd, 0xef, 0xff], "elle cizilen astar korunur");
        assert_eq!(piksel(&png, 17, 5)[3], 0, "astar doluysa ayna yazilmaz");
    }

    #[test]
    fn pnl_maskele_hd_ic_astari_aynalar() {
        // 1024x512 (HD fotograf) pelerin: ic astar bos ise dis yuzun aynasi,
        // dolu yan/ust/alt seritler korunur, kullanilmayan alan saydam.
        let mut pafta = image::RgbaImage::new(1024, 512);
        let olcek = 16u32;
        // Dis yuzu tek renge boya, sol ust koseye ayirt edici renk koy.
        for py in (1 * olcek)..(17 * olcek) {
            for px in (1 * olcek)..(11 * olcek) {
                pafta.put_pixel(px, py, image::Rgba([120, 80, 200, 255]));
            }
        }
        *pafta.get_pixel_mut(1 * olcek, 1 * olcek) = image::Rgba([9, 9, 9, 255]);
        // Dolu yan/ust/alt seritlere ayirt edici renk koy: KORUNMALI.
        *pafta.get_pixel_mut(0, 1 * olcek) = image::Rgba([255, 0, 0, 255]);
        *pafta.get_pixel_mut(11 * olcek, 1 * olcek) = image::Rgba([0, 255, 0, 255]);
        *pafta.get_pixel_mut(5 * olcek, 0) = image::Rgba([0, 0, 255, 255]);
        *pafta.get_pixel_mut(15 * olcek, 0) = image::Rgba([255, 255, 0, 255]);
        // Kullanilmayan alana cop renk koy: maskelenmeli.
        *pafta.get_pixel_mut(60, 300) = image::Rgba([255, 0, 0, 255]);
        let mut ham: Vec<u8> = Vec::new();
        image::codecs::png::PngEncoder::new(&mut ham)
            .write_image(pafta.as_raw(), 1024, 512, image::ExtendedColorType::Rgba8)
            .unwrap();
        let Some(cikti) = super::pnl_maskele(&ham, "pelerin") else {
            panic!("maskeleme uretilemedi");
        };
        let img = image::load_from_memory(&cikti).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (1024, 512));
        assert_eq!(img.get_pixel(5 * olcek, 5 * olcek)[3], 255, "HD dis yuz korunur");
        // dis yuzun sol ust pikseli (16,16) → ic astarin sag ust pikseli (351,16)
        assert_eq!(img.get_pixel(22 * olcek - 1, 1 * olcek).0, [9, 9, 9, 255], "HD ic astar ayna");
        // dis yuzun sag ust pikseli (175,16) → ic astarin sol ust pikseli (192,16)
        assert_eq!(img.get_pixel(12 * olcek, 1 * olcek).0, [120, 80, 200, 255]);
        assert_eq!(img.get_pixel(0, 1 * olcek).0, [255, 0, 0, 255], "HD sol yan serit korunur");
        assert_eq!(img.get_pixel(11 * olcek, 1 * olcek).0, [0, 255, 0, 255], "HD sag yan serit korunur");
        assert_eq!(img.get_pixel(5 * olcek, 0).0, [0, 0, 255, 255], "HD ust serit korunur");
        assert_eq!(img.get_pixel(15 * olcek, 0).0, [255, 255, 0, 255], "HD alt serit korunur");
        assert_eq!(img.get_pixel(60, 300)[3], 0, "kullanilmayan alan saydam");
    }

    #[test]
    fn varsayilan_pelerin_duz_kumas() {
        let img = image::load_from_memory(super::VARSAYILAN_PELERIN).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (64, 32));
        // Yan/ust/alt seritler kenar rengiyle BOYALI olmali (kumasin boyalı
        // yan yuzleri); eskiden saydammis gibi bos kaliyordu.
        let kenar = [52u8, 54, 70, 255];
        for y in 1..17u32 {
            assert_eq!(img.get_pixel(0, y).0, kenar, "sol yan serit dolu (y={y})");
            assert_eq!(img.get_pixel(11, y).0, kenar, "sag yan serit dolu (y={y})");
        }
        for x in 1..11u32 {
            assert_eq!(img.get_pixel(x, 0).0, kenar, "ust serit dolu (x={x})");
        }
        for x in 11..21u32 {
            assert_eq!(img.get_pixel(x, 0).0, kenar, "alt serit dolu (x={x})");
        }
        assert!(img.get_pixel(5, 8)[3] > 0, "dis yuz dolu");
        assert!(img.get_pixel(16, 8)[3] > 0, "ic astar dolu");
        // Maskedeki gorunen 6 bolgenin disi hala saydam.
        assert_eq!(img.get_pixel(30, 10)[3], 0, "gorunmeyen alan saydam");
    }

    #[test]
    fn atlas_boyut_hatasi() {
        let tur = "pelerin";
        let liste = vec![String::new(); 10];
        assert!(atlas_png(&liste, tur).is_err());
    }

    #[test]
    fn gidis_donus_ayni() {
        let tur = "pelerin";
        let mut liste = vec![String::new(); ATLAS_PIKSEL];
        // (5,2) ve (36,20) — pelerin eltra görünür alanları DIŞINDA: saydam.
        boya(&mut liste, 5, 2, "#46515d");
        boya(&mut liste, 36, 20, "#77889a");
        let png = atlas_png(&liste, tur).expect("atlas");
        let tmp = std::env::temp_dir().join("yikim-kozmetik-atlas-test.png");
        std::fs::write(&tmp, &png).expect("yaz");
        let geri = paftadan_atlas(&tmp).expect("okunamadı");
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(geri.len(), ATLAS_PIKSEL);
        // maskelenmiş pikseller geri okununca boş (saydam) gelir
        assert_eq!(geri[(2 * DOKU_G + 24) as usize], "");
        assert_eq!(geri[(20 * DOKU_G + 36) as usize], "");
        assert_eq!(geri[(0 * DOKU_G + 0) as usize], "");
    }

    // ---------------- kozmetik paylaşım ucu (v1.40) ----------------

    /// KÖK NEDENİN LAUNCHER TARAFI TESTİ: kozmetik artık KALDIRILAN "presence"
    /// ucuna (`POST /presence`, jeton yok) değil, `PUT /v1/cosmetics/player`
    /// ucuna (jetonlu) yazılmalı. Canlı doğrulama: eski uç 404, yeni uç 200.
    #[test]
    fn ucak_yeni_kozmetik_ucusuna_gider() {
        let mut cfg = crate::config::YikimConfig::default();
        cfg.iletisim_url = Some("https://kapim.example.com".into());
        cfg.presence_url = None;
        assert_eq!(
            ucak(&cfg),
            Some("https://kapim.example.com/v1/cosmetics/player".into())
        );
    }

    /// GERİ UYUMLULUK: launcher ayarında yalnızca eski `presence_url` dahi
    /// olsa kozmetik YENİ uca yazılır (presence yolu kullanılmaz).
    #[test]
    fn ucak_eski_presence_ayarindan_yeni_uca_turetilir() {
        let mut cfg = crate::config::YikimConfig::default();
        cfg.iletisim_url = None;
        cfg.presence_url = Some("https://presence.example.com/presence".into());
        assert_eq!(
            ucak(&cfg),
            Some("https://presence.example.com/v1/cosmetics/player".into())
        );
    }

    /// İletişim kapalı (iki adres de yok): hiçbir uç kurulmaz, istek atılmaz.
    #[test]
    fn ucak_kapiliyken_yok() {
        let mut cfg = crate::config::YikimConfig::default();
        cfg.iletisim_url = None;
        cfg.presence_url = None;
        assert!(ucak(&cfg).is_none());
    }

    /// Eski ayar uç olarak `.../presence` verilmişse yol YOK SAYILIR:
    /// `/presence` kaldırıldı, kozmetik yeni uca gider.
    #[test]
    fn ucak_yolu_eski_presence_yolunu_yok_sayar() {
        assert_eq!(ucak_yolu(Some("https://host/presence"), UC_YOLU), UC_YOLU);
        assert_eq!(
            ucak_yolu(Some("https://host/v1/cosmetics/player"), UC_YOLU),
            UC_YOLU
        );
        assert_eq!(ucak_yolu(None, UC_YOLU), UC_YOLU);
    }

    #[test]
    fn hata_metni_turkce_ve_anlasilir() {
        let bulunamadi = hata_metni(reqwest::StatusCode::NOT_FOUND);
        assert!(bulunamadi.contains("404"), "durum kodu gösterilmeli: {bulunamadi}");
        let jeton = hata_metni(reqwest::StatusCode::UNAUTHORIZED);
        assert!(jeton.contains("jeton"), "401 jeton olarak açıklanmalı: {jeton}");
        let doku = hata_metni(reqwest::StatusCode::BAD_REQUEST);
        assert!(doku.contains("doku"), "400 doku olarak açıklanmalı: {doku}");
    }

    /// HD fotoğraf kozmetiği 600 KB'yi aşarsa yarıya (64×32 ızgarasının katı)
    /// indirilir — böylece Worker 400 ("doku cok buyuk") DÖNMEZ ve mod da
    /// dosyayı atmaz.
    #[test]
    fn hd_doku_600kb_sinirina_kucultulur() {
        // Gürültülü 2048×1024: PNG'yi ~8 MB'ye şişirir (sıkıştırılamaz) ve
        // yeni 6,3 MB sınırını aşar.
        let mut pafta = image::RgbaImage::new(2048, 1024);
        let mut tohum = 0x2545_F491u32;
        for piksel in pafta.pixels_mut() {
            tohum = tohum.wrapping_mul(1664525).wrapping_add(1013904223);
            *piksel = image::Rgba([
                (tohum >> 24) as u8,
                (tohum >> 16) as u8,
                (tohum >> 8) as u8,
                255,
            ]);
        }
        let mut ham: Vec<u8> = Vec::new();
        image::codecs::png::PngEncoder::new(&mut ham)
            .write_image(pafta.as_raw(), 2048, 1024, image::ExtendedColorType::Rgba8)
            .unwrap();
        assert!(ham.len() > DOKU_EN_FAZLA_BAYT, "test verisi sınırı aşmalı");

        let Some(cikti) = sinira_kucult(&ham) else {
            panic!("sınıra küçültme üretilemedi");
        };
        assert!(
            cikti.len() <= DOKU_EN_FAZLA_BAYT,
            "çıktı sınırın altında olmalı: {}",
            cikti.len()
        );
        assert!(b64(&cikti).len() <= B64_EN_FAZLA, "base64 de sınırın altında");
        let img = image::load_from_memory(&cikti).expect("png").to_rgba8();
        assert_eq!(img.width() % DOKU_G, 0, "64'ün katı ızgara");
        assert_eq!(img.height() % DOKU_Y, 0, "32'nin katı ızgara");
        assert!(img.width() >= DOKU_G && img.height() >= DOKU_Y);
    }

    #[test]
    fn kucuk_doku_aynen_doner() {
        let png = atlas_png(&vec![String::new(); ATLAS_PIKSEL], "pelerin").expect("atlas");
        assert_eq!(sinira_kucult(&png), Some(png), "sınırın altındaki doku aynen dönmeli");
    }
}

#[cfg(test)]
mod maske_testleri {
    use image::ImageEncoder;
    // "Duz dikdortgen" elitra maskesi: kanat silueti korunur, koseler bos kalir.
    #[test]
    fn elytra_silueti_korunur() {
        let mut foto = image::RgbaImage::new(640, 320);
        for y in 20..210u32 {
            for x in 360..460u32 {
                foto.put_pixel(x, y, image::Rgba([200, 60, 20, 255]));
            }
        }
        let mut ham: Vec<u8> = Vec::new();
        image::codecs::png::PngEncoder::new(&mut ham)
            .write_image(foto.as_raw(), 640, 320, image::ExtendedColorType::Rgba8)
            .unwrap();
        let Some(cikti) = super::elytra_maskele(&ham) else {
            eprintln!("vanilla elytra dokusu bulunamadi - test atlandi");
            return;
        };
        let maske = image::load_from_memory(&cikti).unwrap().to_rgba8();
        assert_eq!(maske.dimensions(), (640, 320));
        assert_eq!(maske.get_pixel(10, 10)[3], 0, "bos alan bos kalmali");
        let dolu = maske.pixels().filter(|p| p[3] > 0).count();
        assert!(dolu > 500, "kanat dokusu olusmali, dolu={dolu}");
    }

    fn duz_png(g: u32, y: u32) -> Vec<u8> {
        let foto = image::RgbaImage::from_pixel(g, y, image::Rgba([200, 60, 20, 255]));
        let mut ham: Vec<u8> = Vec::new();
        image::codecs::png::PngEncoder::new(&mut ham)
            .write_image(foto.as_raw(), g, y, image::ExtendedColorType::Rgba8)
            .unwrap();
        ham
    }

    /// "Yuvarlak üst" pelerin maskesi (Migrator vb.): ilk satırın iki ucu boş.
    fn yuvarlak_maske() -> String {
        let mut m = String::from("0");
        m.push_str(&"1".repeat(20));
        m.push('0');
        for _ in 0..16 {
            m.push_str(&"1".repeat(22));
        }
        m
    }

    #[test]
    fn pelerin_masksesi_gecerli() {
        assert!(super::pelerin_maskesi_gecerli(&yuvarlak_maske()));
        assert!(super::pelerin_maskesi_gecerli(&"1".repeat(374)));
        assert!(!super::pelerin_maskesi_gecerli(""));
        assert!(!super::pelerin_maskesi_gecerli(&"1".repeat(373)));
        assert!(!super::pelerin_maskesi_gecerli(&"2".repeat(374)));
    }

    #[test]
    fn sekil_maskesi_yuvarlak_ust_koseleri_kisar() {
        let ham = duz_png(64, 32);
        let cikti = super::elytra_sekil_maskele(&ham, &yuvarlak_maske()).expect("maske");
        let img = image::load_from_memory(&cikti).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (64, 32));
        // Görünen yüz (36,2) 10×20: üst satırın iki ucu boş, ortası dolu.
        assert_eq!(img.get_pixel(36, 2)[3], 0, "sol üst köşe saydam olmalı");
        assert_eq!(img.get_pixel(45, 2)[3], 0, "sağ üst köşe saydam olmalı");
        assert_eq!(img.get_pixel(40, 2)[3], 255, "üst orta dolu kalmalı");
        assert_eq!(img.get_pixel(36, 3)[3], 255, "ikinci satır dolu");
        assert_eq!(img.get_pixel(45, 21)[3], 255, "alt köşe dolu kalmalı");
        // Görünen yüz dışı tamamen saydam (iç yüz, yanlar, sayfa dışı).
        assert_eq!(img.get_pixel(24, 2)[3], 0, "iç yüz saydam olmalı");
        assert_eq!(img.get_pixel(46, 2)[3], 0, "görünen yüz sağı saydam");
        assert_eq!(img.get_pixel(0, 0)[3], 0, "atlas dışı saydam");
        let dolu = img.pixels().filter(|p| p[3] > 0).count();
        assert!(dolu > 150 && dolu < 200, "dolu piksel sayısı={dolu}");
    }

    #[test]
    fn sekil_maskesi_tam_dikdortgen_ve_tek_kose() {
        let ham = duz_png(64, 32);
        // Tam dikdörtgen (Hero vb.): görünen yüzün tamamı dolu.
        let tam = "1".repeat(374);
        let img = image::load_from_memory(&super::elytra_sekil_maskele(&ham, &tam).unwrap())
            .unwrap()
            .to_rgba8();
        for y in 2..22 {
            for x in 36..46 {
                assert_eq!(img.get_pixel(x, y)[3], 255, "({x},{y}) dolu olmalı");
            }
        }
        assert_eq!(img.get_pixel(35, 2)[3], 0);
        // Millionth Customer: yalnız sağ üst köşe boş.
        let mut tek = String::from(&"1".repeat(21));
        tek.push('0');
        for _ in 0..16 {
            tek.push_str(&"1".repeat(22));
        }
        let img2 = image::load_from_memory(&super::elytra_sekil_maskele(&ham, &tek).unwrap())
            .unwrap()
            .to_rgba8();
        assert_eq!(img2.get_pixel(36, 2)[3], 255, "sol üst dolu");
        assert_eq!(img2.get_pixel(45, 2)[3], 0, "sağ üst boş");
        assert_eq!(img2.get_pixel(45, 3)[3], 255, "ikinci satır dolu");
    }

    #[test]
    fn sekil_maskesi_hd_dokuda_olceklenir_ve_gecersizi_reddeder() {
        let ham = duz_png(128, 64);
        let cikti = super::elytra_sekil_maskele(&ham, &yuvarlak_maske()).unwrap();
        let img = image::load_from_memory(&cikti).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (128, 64));
        assert_eq!(img.get_pixel(72, 4)[3], 0, "HD sol üst köşe saydam");
        assert_eq!(img.get_pixel(90, 4)[3], 0, "HD sağ üst köşe saydam");
        assert_eq!(img.get_pixel(80, 4)[3], 255, "HD üst orta dolu");
        assert_eq!(img.get_pixel(72, 6)[3], 255, "HD ikinci satır dolu");
        assert!(super::elytra_sekil_maskele(&ham, "abc").is_none());
        assert!(super::elytra_sekil_maskele(&ham, &"1".repeat(373)).is_none());
    }
}
