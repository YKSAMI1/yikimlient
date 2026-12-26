use crate::core::config_path;
use serde::{Deserialize, Serialize};

/// Global launcher ayarları. Tema, varsayılan java arg preset'i, ram vb.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct YikimConfig {
    pub theme: String,           // "orange" | "dark" | "light" | "neon" | custom id
    pub custom_accent: String,   // hex renk (tema = custom ise)
    pub language: String,        // "tr"
    pub default_ram_mb: u32,     // java -Xmx
    pub default_java_preset: String,
    pub keep_launcher_open: bool,
    /// Oyun açılınca launcher penceresi gizlenir (RAM tasarrufu — isteğe bağlı,
    /// varsayılan KAPALI: launcher hep görünür kalır).
    /// Oyun kapanınca Rust çekirdeği geri gösterir.
    pub hide_on_launch: bool,
    pub full_screen_game: bool,
    pub show_news: bool,
    /// Discord Rich Presence (yalnizca yerel IPC, internet trafigi yok).
    pub discord_rpc: bool,
    /// Tek seferlik gecis isareti: eski config'lerde discord_rpc:false yaziliydi
    /// ama RPC hic calismiyordu (kullanici secimi degil). Ilk yuklemede duzeltilir.
    pub discord_rpc_v1: bool,
    pub last_selected_account: String,
    pub window_maximized: bool,
    pub stats_enabled: bool,
    /// İlk açılış rehberi (eski tur) tamamlandı mı? — geriye dönük uyumluluk.
    pub guided_tour_done: bool,
    /// Eski ilk kurulum sihirbazı — geriye dönük uyumluluk.
    pub onboarding_done: bool,
    /// Tek seferlik tema geçişi: bu sürümde herkesi "modern" dünyaya geçir.
    pub tema_modern_v1: bool,
    /// Modern tema ilk kurulum turu tamamlandı mı? — yalnız boş gelen
    /// (hesabı ve kurulumu olmayan) kullanıcılara bir kez gösterilir.
    pub modern_tur_done: bool,
    /// Benzersiz kurulum kimliği (indirme/kurulum sayacı için; rastgele,
    /// kişisel veri taşımaz). İlk açılışta üretilir.
    pub kurulum_id: String,
    /// Ambiens parçacık yoğunluğu: "none" | "low" | "mid" | "high"
    pub fx_particles: String,
    /// Özel fare imleci: "standart" | "yikim" | "hedef" | "nokta"
    pub cursor_style: String,
    pub java_dir: Option<String>,      // özel java bin klasörü (boşsa otomatik)
    pub download_concurrency: usize,   // paralel indirme sayısı
    /// Microsoft Build of OpenJDK 25 (mod paketleri için optimize JVM —
    /// Java 21+ isteyen sürümlerde Mojang runtime'ı yerine bu kullanılır).
    /// İndirme başarısızsa otomatik Mojang java-runtime'a düşer.
    pub use_java25: bool,
    /// Çapraz rozet presence uç noktası (boşsa mod varsayılanını kullanır).
    /// VDS sahipleri kendi sunucusunu buraya yazar: http://VDS_IP:8787/presence
    pub presence_url: Option<String>,
    /// İletişim uç noktası (DM/arkadaş/parti/presence için TEK adres).
    /// Boşsa iletişim kapalıdır (tasarım §4 — kodda sabit adres yok).
    pub iletisim_url: Option<String>,
    /// Piksel Atölyesi YÖNETİCİLERİ (yalnızca Microsoft hesap).
    /// Varsayılan: ["YKSAMI1"] — admin her şeyi yapar.
    pub atolye_admin: Vec<String>,
    /// Atölyeyi kullanmasına izin verilen oyuncular (her hesap türü olabilir).
    pub atolye_izinli: Vec<String>,
    /// Rozet editöründe kullanıcının kendi eklediği renkler ("#rrggbb", en fazla 24).
    /// Hazır paletin dışında istediği rengi kalıcı olarak saklar.
    pub rozet_renkler: Vec<String>,
    /// Rozet editöründe son seçili renk (açılışta hatırlanır).
    pub rozet_renk: String,
    /// Dünya başına görsel özelleştirme: {"sahne": {"accent":"#ffd83d","radius":"yumusak"}}
    /// Boş alan = dünyanın kendi rengi/köşesi kullanılır.
    pub tema_ozel: std::collections::HashMap<String, TemaOzel>,
    /// Sahne dünyasında karakterin arkasındaki piksel manzara
    /// (kiraz | nether | end | bastion | mantar | buz | col | okyanus | ozel | rastgele)
    pub sahne_arka: String,
    /// true: kullanıcı ayarlardan elle sahne seçti — o sahne sabit kalır.
    /// false (varsayılan): her ana menü açılışında rastgele bir sahne gelir.
    pub sahne_arka_elle: bool,
    /// "ozel" sahne seçiliyse kullanıcının seçtiği fotoğrafın yolu (dosya).
    pub sahne_arka_ozel: Option<String>,
    /// Kırpma öncesi kullanıcının seçtiği ham fotoğraf (kalite korunur).
    pub sahne_arka_kaynak: Option<String>,
    /// Ana menü karakter animasyonları (emote) oynasın mı?
    pub menu_animasyon: bool,
    /// Animasyon oynatma sıklığı: "sakin" | "normal" | "canli"
    pub menu_animasyon_hiz: String,
}

/// Tek bir dünyanın kullanıcı özelleştirmesi. Hepsi opsiyonel: boş alan
/// dünyanın kendi değerini korur.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TemaOzel {
    /// Vurgu rengi (hex, "#rrggbb")
    pub accent: String,
    /// Köşe yumuşaklığı: "" (dünya varsayılanı) | "keskin" | "yumusak" | "hap"
    pub radius: String,
}

impl Default for YikimConfig {
    fn default() -> Self {
        Self {
            theme: "modern".into(),
            custom_accent: "#ff7a1a".into(),
            language: "tr".into(),
            default_ram_mb: 4096,
            default_java_preset: "balanced".into(),
            keep_launcher_open: false,
            hide_on_launch: false,
            full_screen_game: false,
            show_news: true,
            discord_rpc: true,
            discord_rpc_v1: false,
            last_selected_account: String::new(),
            window_maximized: false,
            stats_enabled: true,
            guided_tour_done: false,
            onboarding_done: false,
            tema_modern_v1: false,
            modern_tur_done: false,
            kurulum_id: String::new(),
            fx_particles: "mid".into(),
            cursor_style: "standart".into(),
            java_dir: None,
            download_concurrency: 8,
            use_java25: true,
            presence_url: None,
            iletisim_url: Some("https://yikim-guvenlik.yikimlient.workers.dev".into()),
            atolye_admin: vec!["YKSAMI1".into()],
            atolye_izinli: vec![],
            rozet_renkler: vec![],
            rozet_renk: "#ffd83d".into(),
            tema_ozel: std::collections::HashMap::new(),
            sahne_arka: "kiraz".into(),
            sahne_arka_elle: false,
            sahne_arka_ozel: None,
            sahne_arka_kaynak: None,
            menu_animasyon: true,
            menu_animasyon_hiz: "normal".into(),
        }
    }
}

impl YikimConfig {
    pub fn load_or_default() -> Self {
        let mut cfg: Self = crate::util::read_json(&config_path()).unwrap_or_default();
        let mut degisti = false;
        if !cfg.discord_rpc_v1 {
            cfg.discord_rpc = true;
            cfg.discord_rpc_v1 = true;
            degisti = true;
        }
        // Tek seferlik geçiş (v0.10.61): mevcut kullanıcılar dahil herkesi
        // modern dünyaya al; sonradan Ayarlar'dan tema değiştirmek serbest.
        if !cfg.tema_modern_v1 {
            cfg.theme = "modern".into();
            cfg.tema_modern_v1 = true;
            degisti = true;
        }
        if cfg.kurulum_id.trim().is_empty() {
            cfg.kurulum_id = uuid::Uuid::new_v4().simple().to_string();
            degisti = true;
        }
        if degisti {
            let _ = cfg.save();
        }
        cfg
    }

    pub fn save(&self) -> Result<(), String> {
        crate::util::write_json(&config_path(), self)
    }
}
