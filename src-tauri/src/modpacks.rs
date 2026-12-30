use crate::core;
use serde::{Deserialize, Serialize};

/// Java argüman presetleri — her biri farklı bir hedefe optimize.
/// {ram_mb} yer tutucusu instance RAM değeriyle değiştirilir.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JavaPreset {
    pub id: String,
    pub name: String,
    pub description: String,
    pub recommended_ram_mb: u32,
    pub args: Vec<String>,
}

pub fn java_presets() -> Vec<JavaPreset> {
    vec![
        JavaPreset {
            id: "balanced".into(),
            name: "Dengeli".into(),
            description: "Günlük oyun için dengeli GC. FPS ve kararlılık arasında iyi denge; her donanımda güvenli seçim."
                .into(),
            recommended_ram_mb: 4096,
            args: vec![
                "-Xms{ram_mb}M".into(),
                "-Xmx{ram_mb}M".into(),
                "-XX:+UseG1GC".into(),
                "-XX:+ParallelRefProcEnabled".into(),
                "-XX:MaxGCPauseMillis=200".into(),
                "-XX:+UnlockExperimentalVMOptions".into(),
                "-XX:+DisableExplicitGC".into(),
                "-XX:G1NewSizePercent=30".into(),
                "-XX:G1MaxNewSizePercent=40".into(),
                "-XX:G1HeapRegionSize=8M".into(),
                "-XX:G1ReservePercent=20".into(),
                "-XX:InitiatingHeapOccupancyPercent=15".into(),
                "-XX:G1MixedGCCountTarget=4".into(),
                "-XX:+PerfDisableSharedMem".into(),
            ],
        },
        JavaPreset {
            id: "low_framerate".into(),
            name: "Yüksek FPS".into(),
            description: "Kısa GC duraklamaları ile kare süresini sabitler. Turnuva/PVP ve akıcı 1% low için ideal."
                .into(),
            recommended_ram_mb: 4096,
            args: vec![
                "-Xms{ram_mb}M".into(),
                "-Xmx{ram_mb}M".into(),
                "-XX:+UseG1GC".into(),
                "-XX:MaxGCPauseMillis=130".into(),
                "-XX:+ParallelRefProcEnabled".into(),
                "-XX:+UnlockExperimentalVMOptions".into(),
                "-XX:+DisableExplicitGC".into(),
                "-XX:G1NewSizePercent=40".into(),
                "-XX:G1MaxNewSizePercent=50".into(),
                "-XX:G1HeapRegionSize=16M".into(),
                "-XX:G1ReservePercent=15".into(),
                "-XX:InitiatingHeapOccupancyPercent=10".into(),
                "-XX:+PerfDisableSharedMem".into(),
                "-XX:+AlwaysPreTouch".into(),
            ],
        },
        JavaPreset {
            id: "kayit".into(),
            name: "Kayıt / OBS (video çekim)".into(),
            description: "Video çekimi ve yayın için: ZGC (generational) ile milisaniye altı duraklamalar, AlwaysPreTouch ile sabit kare zamanı, OBS'un ek yüküne karşı pay bırakan tutarlı FPS. Kapatma/OBS açarken takılma yaşayanlar için.".into(),
            recommended_ram_mb: 8192,
            args: vec![
                "-Xms{ram_mb}M".into(),
                "-Xmx{ram_mb}M".into(),
                // ZGC: duraklamaları ~1 ms'in altında tutar → kare zamanı sabit,
                // kayıtta "shutter"/titreme yapmaz. Çok çekirdekli sistemlerde G1'den iyi.
                "-XX:+UseZGC".into(),
                "-XX:+ZGenerational".into(),
                "-XX:+DisableExplicitGC".into(),
                // Sayfaları baştan dokun: oyun açıldıktan sonra ilk dakikada
                // işletim sisteminin sayfa verdikten kaynaklı takılmaları siler.
                "-XX:+AlwaysPreTouch".into(),
                "-XX:+PerfDisableSharedMem".into(),
                // Minecraft milyonlarca tekrar eden dizgi üretir; ZGC bunu tekilleştirir.
                "-XX:+UseStringDeduplication".into(),
            ],
        },
        JavaPreset {
            id: "ultra_fps".into(),
            name: "Ultra FPS (Eski PC)".into(),
            description: "Zayıf/eski makineler için: küçük heap, kısa GC duraklamaları, minimum arka plan yükü. Entegre grafikli ve 8 GB RAM'li sistemlerde en yüksek kare hızı.".into(),
            recommended_ram_mb: 2048,
            args: vec![
                "-Xms512M".into(),
                "-Xmx{ram_mb}M".into(),
                "-XX:+UseG1GC".into(),
                "-XX:MaxGCPauseMillis=40".into(),
                "-XX:+ParallelRefProcEnabled".into(),
                "-XX:+UnlockExperimentalVMOptions".into(),
                "-XX:+DisableExplicitGC".into(),
                "-XX:G1NewSizePercent=28".into(),
                "-XX:G1MaxNewSizePercent=36".into(),
                "-XX:G1HeapRegionSize=4M".into(),
                "-XX:G1ReservePercent=15".into(),
                "-XX:InitiatingHeapOccupancyPercent=20".into(),
                "-XX:+UseStringDeduplication".into(),
                "-XX:+PerfDisableSharedMem".into(),
            ],
        },
        JavaPreset {
            id: "low_ram".into(),
            name: "Düşük RAM (Zayıf PC)".into(),
            description: "2 GB civarı RAM ile akıcı oyun. Eski/zayıf bilgisayarlar ve entegre grafikler için optimize edildi."
                .into(),
            recommended_ram_mb: 2048,
            args: vec![
                "-Xms512M".into(),
                "-Xmx{ram_mb}M".into(),
                "-XX:+UseSerialGC".into(),
                "-XX:+DisableExplicitGC".into(),
                "-XX:MaxMetaspaceSize=256M".into(),
                "-XX:CompressedClassSpaceSize=64M".into(),
                "-XX:MaxDirectMemorySize=256M".into(),
                "-XX:+UseStringDeduplication".into(),
                "-Xss1M".into(),
            ],
        },
        JavaPreset {
            id: "low_latency".into(),
            name: "Düşük Gecikme".into(),
            description: "Cinematic/ZGC ile milisaniye altı duraklamalar. En düşük input lag; çok çekirdekli sistemler önerilir."
                .into(),
            recommended_ram_mb: 6144,
            args: vec![
                "-Xms{ram_mb}M".into(),
                "-Xmx{ram_mb}M".into(),
                "-XX:+UseZGC".into(),
                "-XX:+ZGenerational".into(),
                "-XX:+DisableExplicitGC".into(),
                "-XX:+AlwaysPreTouch".into(),
                "-XX:+PerfDisableSharedMem".into(),
            ],
        },
        JavaPreset {
            id: "aggressive".into(),
            name: "Agresif FPS".into(),
            description: "Deneysel JVM bayraklarıyla maksimum kare hızı. Bazı sistemlerde kararsız olabilir — test edin."
                .into(),
            recommended_ram_mb: 4096,
            args: vec![
                "-Xms{ram_mb}M".into(),
                "-Xmx{ram_mb}M".into(),
                "-XX:+UseG1GC".into(),
                "-XX:MaxGCPauseMillis=100".into(),
                "-XX:+ParallelRefProcEnabled".into(),
                "-XX:+UnlockExperimentalVMOptions".into(),
                "-XX:+DisableExplicitGC".into(),
                "-XX:G1NewSizePercent=50".into(),
                "-XX:G1MaxNewSizePercent=60".into(),
                "-XX:G1HeapRegionSize=32M".into(),
                "-XX:G1ReservePercent=10".into(),
                "-XX:InitiatingHeapOccupancyPercent=8".into(),
                // DÜZELTME: "G1MixedGCTargetCount" diye bir bayrak YOK — doğru adı
                // G1MixedGCCountTarget. Tanınmayan -XX bayrağı JVM'i başlatmayı reddediyordu.
                "-XX:G1MixedGCCountTarget=6".into(),
                "-XX:+PerfDisableSharedMem".into(),
                "-XX:+AlwaysPreTouch".into(),
            ],
        },
        JavaPreset {
            id: "hicbir".into(),
            name: "Hiçbiri (JVM argümanı yok)".into(),
            description: "Launcher hiçbir -X/-XX bayrağı eklemez; oyun Java'nın varsayılan ayarlarıyla açılır. Mod paketi kendi argümanlarını zorunlu kılıyorsa (bazı paketler öyle) veya JVM bayrakları çakışıyorsa bunu seç.".into(),
            recommended_ram_mb: 4096,
            args: vec![],
        },
        JavaPreset {
            id: "ozel".into(),
            name: "Özel".into(),
            description: "Her şeyi kendin ayarla: RAM, chunk mesafesi ve JVM argümanlarını sen yazarsın — launcher değerlere karışmaz.".into(),
            recommended_ram_mb: 4096,
            args: vec![],
        },
    ]
}

pub fn java_preset_by_id(id: &str) -> Option<JavaPreset> {
    java_presets().into_iter().find(|p| p.id == id)
}

/// Standart modlar (otomatik kurulum setleri) — Fabric için.
/// id = Modrinth SLUG (sürüm çözümü repos katmanında slug→project→version yapılır).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StandardMod {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub category: String,  // "performans" | "pvp" | "gorunum"
    pub enabled_by_default: bool,
}

pub fn standard_mods() -> Vec<StandardMod> {
    vec![
        // ==================== PERFORMANS (12) ====================
        StandardMod {
            id: "fabric-api".into(), slug: "fabric-api".into(),
            name: "Fabric API".into(),
            description: "Hemen hemen tüm Fabric modlarının ihtiyaç duyduğu çekirdek kütüphane.".into(),
            category: "performans".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "sodium".into(), slug: "sodium".into(),
            name: "Sodium".into(),
            description: "Render motorunu baştan yazar; FPS'i 2-5 katına çıkarır. Setin temeli.".into(),
            category: "performans".into(), enabled_by_default: true,
        },
        // NOT: "Lite FPS" (lite-fps-patrolin) ARTIK PAKETTE YOK.
        // Kare sınırlayıcısını Thread.sleep + onSpinWait busy-spin ile değiştiriyor;
        // YIKIM Plus'ın FPS yönetimi/vanilla limiter ile çakışıp drop ve CPU
        // yakmasına yol açıyordu. Eski kurulumlarda kalanı retired_mods/'a taşınır.
        StandardMod {
            id: "lithium".into(), slug: "lithium".into(),
            name: "Lithium".into(),
            description: "Oyun mantığını (fizik, mob AI, blok tick) optimize eder; sunucu TPS'ine de yansır.".into(),
            category: "performans".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "ferrite-core".into(), slug: "ferrite-core".into(),
            name: "FerriteCore".into(),
            description: "RAM kullanımını ciddi düşürür (chunk cache, model verisi azaltma).".into(),
            category: "performans".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "krypton".into(), slug: "krypton".into(),
            name: "Krypton".into(),
            description: "Ağ yığınını optimize eder; düşük ping ve daha az ağ kaynaklı takılma.".into(),
            category: "performans".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "modernfix".into(), slug: "modernfix".into(),
            name: "ModernFix".into(),
            description: "Açılış süresini kısaltır, bellek kullanımını düşürür, genel iyileştirmeler.".into(),
            category: "performans".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "entityculling".into(), slug: "entityculling".into(),
            name: "EntityCulling".into(),
            description: "Görüş dışındaki varlıkların render'ını atlar; kalabalık yerlerde büyük FPS kazancı.".into(),
            category: "performans".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "immediatelyfast".into(), slug: "immediatelyfast".into(),
            name: "ImmediatelyFast".into(),
            description: "Anlık render yolu optimizasyonu; HUD, GUI ve varlık çizimini hızlandırır.".into(),
            category: "performans".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "noisium".into(), slug: "noisium".into(),
            name: "Noisium".into(),
            description: "Dünya üretim (noise) performansını artırır; yeni chunk üretimi hızlanır.".into(),
            category: "performans".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "particle-core".into(), slug: "particle-core".into(),
            name: "Particle Core".into(),
            description: "Parçacık render'ını optimize eder; efekt yoğun anlarda FPS korur.".into(),
            category: "performans".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "dynamic-fps".into(), slug: "dynamic-fps".into(),
            name: "Dynamic FPS".into(),
            description: "Pencere odakta değilken FPS'i düşürür; arka planda CPU/GPU boşa yakmaz.".into(),
            category: "performans".into(), enabled_by_default: true,
        },
        // ==================== PVP ====================
        StandardMod {
            id: "complete-shield-fixes".into(), slug: "complete-shield-fixes".into(),
            name: "Shield Fixes".into(),
            description: "Kalkan gecikmesi/hasar hatalarını düzeltir; PVP'de adil bloklama.".into(),
            category: "pvp".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "walksylib".into(), slug: "walksylib".into(),
            name: "WalksyLib".into(),
            description: "Shield Fixes'in bağımlı olduğu kütüphane (otomatik kurulur).".into(),
            category: "pvp".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "bactromod".into(), slug: "bactromod".into(),
            name: "BactroMod".into(),
            description: "PVP kullanışlıları: hit takibi, combo sayacı ve ekrana oturan HUD.".into(),
            category: "pvp".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "betterf3".into(), slug: "betterf3".into(),
            name: "BetterF3".into(),
            description: "Debug ekranını düzenler; koordinat, yön ve ping okunurluğu artar.".into(),
            category: "pvp".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "held-item-info".into(), slug: "held-item-info".into(),
            name: "Held Item Info".into(),
            description: "Elindeki eşyanın adını hotbar üstünde gösterir; hızlı eşya kontrolü.".into(),
            category: "pvp".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "mouse-tweaks".into(), slug: "mouse-tweaks".into(),
            name: "Mouse Tweaks".into(),
            description: "Envanterde sürükle-bırak hızlandırma; çanta/ekipman yönetimini akıcı yapar.".into(),
            category: "pvp".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "shulkerboxtooltip".into(), slug: "shulkerboxtooltip".into(),
            name: "Shulker Box Tooltip".into(),
            description: "Shulker kutularının içini tooltip'te gösterir; kit kontrolü kolaylaşır.".into(),
            category: "pvp".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "damage-tilt".into(), slug: "damage-tilt".into(),
            name: "Damage Tilt".into(),
            description: "Hasar alınca kamera sarsıntısını yön bilgisiyle geri getirir (1.9+ kaldırılmıştı).".into(),
            category: "pvp".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "xaeros-minimap".into(), slug: "xaeros-minimap".into(),
            name: "Xaero's Minimap".into(),
            description: "Hafif minimap; FPS'e neredeyse sıfır maliyet. Uzak sunucularda yön bulma.".into(),
            category: "pvp".into(), enabled_by_default: false,
        },
        StandardMod {
            id: "xaeros-world-map".into(), slug: "xaeros-world-map".into(),
            name: "Xaero's World Map".into(),
            description: "Dünya haritası; Xaero minimap ile birebir uyumlu waypoint sistemi.".into(),
            category: "pvp".into(), enabled_by_default: false,
        },
        StandardMod {
            id: "item-scroller".into(), slug: "item-scroller".into(),
            name: "Item Scroller".into(),
            description: "Envanterde toplu taşıma kısayolları; kit doldurmayı saniyelere indirir.".into(),
            category: "pvp".into(), enabled_by_default: false,
        },
        // ==================== GÖRÜNÜM (7) ====================
        StandardMod {
            id: "sodium-extra".into(), slug: "sodium-extra".into(),
            name: "Sodium Extra".into(),
            description: "Sodium'a OptiFine benzeri ek grafik ayarları ekler (animasyon, parçacık kontrolü).".into(),
            category: "gorunum".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "reeses-sodium-options".into(), slug: "reeses-sodium-options".into(),
            name: "Reese's Sodium Options".into(),
            description: "Sodium'un video ayarları ekranını düzenler; arama ve açıklama ekler.".into(),
            category: "gorunum".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "lambdynamiclights".into(), slug: "lambdynamiclights".into(),
            name: "LambDynamicLights".into(),
            description: "Elindeki meşale ışık verir — dinamik ışıklandırma. (FPS maliyeti var, istersen kapat)".into(),
            category: "gorunum".into(), enabled_by_default: false,
        },
        StandardMod {
            id: "iris".into(), slug: "iris".into(),
            name: "Iris Shaders".into(),
            description: "Shader desteği (OptiFine shader'larıyla uyumlu). Güçlü GPU ister — açıp kapatabilirsin.".into(),
            category: "gorunum".into(), enabled_by_default: false,
        },
        StandardMod {
            id: "appleskin".into(), slug: "appleskin".into(),
            name: "AppleSkin".into(),
            description: "Yemeklerin doygunluk değerlerini gösterir; kaç protein/şeker — hayatta kalma netleşir.".into(),
            category: "gorunum".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "fastanim".into(), slug: "fastanim".into(),
            name: "FastAnim".into(),
            description: "Su/lav cam yüzey animasyonlarını hızlandırır; görsel akıcılık artar.".into(),
            category: "gorunum".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "modmenu".into(), slug: "modmenu".into(),
            name: "Mod Menu".into(),
            description: "Oyun içinde mod listesi + ayar butonu; kurulu modları oyun içinden yönet.".into(),
            category: "gorunum".into(), enabled_by_default: true,
        },
        // NOT: "Capes" / "MinecraftCapes" modları ARTIK PAKETTE YOK.
        // Sebep: (1) Mojang/OptiFine pelerinini oyunda gösterirler — YIKIM
        // pelerininin TEK kaynak olması isteniyor ("sadece YIKIMLient
        // pelerinleri"); (2) YIKIM kozmetik sistemiyle aynı slotta çalışıp
        // çakışıyordu. Eski kurulumlarda kalanları retired_mods/'a taşınır.
        StandardMod {
            id: "fabric-language-kotlin".into(), slug: "fabric-language-kotlin".into(),
            name: "Fabric Language Kotlin".into(),
            description: "Kotlin tabanlı modların bağımlılığı (Zoomify gibi modlar ister).".into(),
            category: "gorunum".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "yacl".into(), slug: "yacl".into(),
            name: "YetAnotherConfigLib (YACL)".into(),
            description: "Konfigürasyon kütüphanesi; Zoomify gibi modlar bağımlıdır.".into(),
            category: "gorunum".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "fzzy-config".into(), slug: "fzzy-config".into(),
            name: "Fzzy Config".into(),
            description: "Konfigürasyon kütüphanesi; Particle Core gibi modlar bağımlıdır.".into(),
            category: "gorunum".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "moreculling".into(), slug: "moreculling".into(),
            name: "More Culling".into(),
            description: "Varlık/blok yüzlerini daha agresif süzer; kalabalık yerlerde ekstra FPS.".into(),
            category: "performans".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "threadfixer".into(), slug: "threadfixer".into(),
            name: "ThreadFixer".into(),
            description: "Arka plan iş parçacıklarını düzgün adlandırır; takılmaları azaltır.".into(),
            category: "performans".into(), enabled_by_default: true,
        },
        // ==================== İSTEK LİSTESİ + KÜTÜPHANELER ====================
        // (kullanıcı listesindeki eksik modlar; (Kapalı) işaretliler varsayılan kapalı)
        StandardMod {
            id: "auth-me".into(), slug: "auth-me".into(),
            name: "Auth Me".into(),
            description: "Cracked/sunucu girişlerini otomatik kaydeder; şifre istemini otomatik doldurur.".into(),
            category: "yardarci".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "fastquit".into(), slug: "fastquit".into(),
            name: "FastQuit".into(),
            description: "Oyun kapanışını hızlandırır; dünya kaydını arka planda bekletmez.".into(),
            category: "performans".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "litematica".into(), slug: "litematica".into(),
            name: "Litematica".into(),
            description: "Işınlayıcı blue print sistemi; kopya kalıpları planla/uygula.".into(),
            category: "yardarci".into(), enabled_by_default: false,
        },
        StandardMod {
            id: "gamma-utils".into(), slug: "gamma-utils".into(),
            name: "Gamma Utils (Fullbright)".into(),
            description: "Gece görüşü/tam parlaklık; karanlık mağaralarda görüş netleşir.".into(),
            category: "gorunum".into(), enabled_by_default: false,
        },
        StandardMod {
            id: "simple-voice-chat".into(), slug: "simple-voice-chat".into(),
            name: "Simple Voice Chat".into(),
            description: "Yakın konuma dayalı sesli sohbet; sunucu tarafında da kurulu olmalıdır.".into(),
            category: "yardarci".into(), enabled_by_default: false,
        },
        StandardMod {
            id: "morechathistory".into(), slug: "morechathistory".into(),
            name: "More Chat History".into(),
            description: "Sohbet geçmişini uzatır; önceki mesajları kaydırmayı kolaylaştırır.".into(),
            category: "yardarci".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "no-chat-reports".into(), slug: "no-chat-reports".into(),
            name: "No Chat Reports".into(),
            description: "Sohbet imzasını kaldırır (sunucu destekliyorsa); gizlilik odaklı.".into(),
            category: "yardarci".into(), enabled_by_default: false,
        },
        StandardMod {
            id: "no-chat-restrictions".into(), slug: "no-chat-restrictions".into(),
            name: "No Chat Restrictions".into(),
            description: "Sohbet karakter/mesaj sınırlarını kaldırır; uzun mesaj yazmayı kolaylaştırır.".into(),
            category: "yardarci".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "gnetum".into(), slug: "gnetum".into(),
            name: "Gnetum".into(),
            description: "HUD güncellemelerini karelere dağıtarak yükü azaltır; scoreboard/actionbar düzeni.".into(),
            category: "gorunum".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "crash-assistant".into(), slug: "crash-assistant".into(),
            name: "Crash Assistant".into(),
            description: "Çökme sonrası tanı paneli; neyin bozduğunu daha hızlı bulur.".into(),
            category: "yardarci".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "cubes-without-borders".into(), slug: "cubes-without-borders".into(),
            name: "Cubes Without Borders".into(),
            description: "Tam ekran/bordersız pencere düzeltmeleri; çoklu monitör için daha iyi.".into(),
            category: "yardarci".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "esf".into(), slug: "esf".into(),
            name: "Entity Sound Features (ESF)".into(),
            description: "Varlık seslerini (mob sesleri) daha gerçekçi yönetir.".into(),
            category: "gorunum".into(), enabled_by_default: false,
        },
        StandardMod {
            id: "entitytexturefeatures".into(), slug: "entitytexturefeatures".into(),
            name: "Entity Texture Features (ETF)".into(),
            description: "Mob varyasyon dokuları (göz rengi, rastgele desenler); EMF ile birlikte çalışır.".into(),
            category: "gorunum".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "entity-model-features".into(), slug: "entity-model-features".into(),
            name: "Entity Model Features (EMF)".into(),
            description: "Community optimizasyon modlarıyla uyumlu mob model değişimleri (Optifine uyumluluk).".into(),
            category: "gorunum".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "effecttimerplus".into(), slug: "effecttimerplus".into(),
            name: "Effect Timer Plus".into(),
            description: "Aktif etki simgelerinin üstüne kalan süre sayacı ekler.".into(),
            category: "pvp".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "ukus-armor-hud".into(), slug: "ukus-armor-hud".into(),
            name: "uku's Armor HUD".into(),
            description: "Kalkan/kılıç dayanıklılığını HUD'da gösterir; PVP kit takibi kolaylaşır.".into(),
            category: "pvp".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "ukulib".into(), slug: "ukulib".into(),
            name: "ukulib".into(),
            description: "uku's Armor HUD'nin bağımlılığı olan çekirdek kütüphane (otomatik kurulur).".into(),
            category: "pvp".into(), enabled_by_default: true,
        },
        StandardMod {
            id: "player-kits".into(), slug: "player-kits".into(),
            name: "Player Kits".into(),
            description: "Kit şablonları (sunucu/modülü); deneyimli PVP sunucuları ister.".into(),
            category: "pvp".into(), enabled_by_default: false,
        },
        StandardMod {
            id: "modify-player-data".into(), slug: "modify-player-data".into(),
            name: "Modify Player Data (kapalı)".into(),
            description: "Tek oyunculu oyunda oyuncu verisi inceleme/düzenleme aracı.".into(),
            category: "yardarci".into(), enabled_by_default: false,
        },
        StandardMod {
            id: "carpet".into(), slug: "carpet".into(),
            name: "Carpet Mod (kapalı)".into(),
            description: "Tek oyunculu debug/kontrol modu; sadece geliştiriciler kullanır.".into(),
            category: "yardarci".into(), enabled_by_default: false,
        },
        StandardMod {
            id: "auto-lectern".into(), slug: "auto-lectern".into(),
            name: "Auto Lectern (kapalı)".into(),
            description: "Lectern sayfalama otomasyonu; yerel oyunlarda kolaylık.".into(),
            category: "yardarci".into(), enabled_by_default: false,
        },
    ]
}

/// Emekliye ayrılan standart modlar (dosya adı önekleri). Nedenleri:
/// - zoomify: bizim modun YERLEŞİK zoom'u ile C tuşu çakışması (işlevsel kopya)
/// - zfastnoise: Noisium ile aynı işi yapıyor (dünya üretimi) → çakışma + sıfır fayda
/// - ixeris: 1.21.9+ yeni giriş sistemi (KeyInput/MouseInput) riski; panel girişlerimize zarar verebilir
/// - c2me-fabric: kalite/kararlılık gözetimi ile çıkarıldı
/// - capes / minecraftcapes: Mojang ve üçüncü parti pelerinini oyunda gösterir;
///     YIKIM pelerini tek kaynak olmalı + kozmetik sistemimizle çakışıyordu
/// - litefps: FPS limiter'ı busy-spin ile değiştiriyor; YIKIM Plus FPS yönetimi
///     ve vanilla limiter ile çakışıp drop/CPU yakımına yol açıyordu
/// Kurulumda rastlanırsa `retired_mods/` klasörüne TAŞINIR (silinmez — geri dönüş her zaman açık).
pub fn retired_mod_prefixes() -> Vec<&'static str> {
    vec!["zoomify", "zfastnoise", "ixeris", "c2me-fabric", "capes", "minecraftcapes", "litefps"]
}

/// Dosya adı / fabric id karşılaştırması için normalize: '-', '_', '.' atılır, küçük harf.
pub fn mod_key_norm(s: &str) -> String {
    s.chars().filter(|c| *c != '-' && *c != '_' && *c != '.').collect::<String>().to_lowercase()
}

/// YIKIM çekirdek + Plus + Compose/Config jar'larının fabric.mod.json içindeki
/// zorunlu `depends`lerinden Modrinth'ten otomatik kurulması gerekenler.
/// (oneconfigv1 / polycompose kendi gömülü jar'larımızla gelir; minecraft,
/// fabricloader ve java Modrinth modu değildir.)
pub fn yikim_dependency_ids() -> Vec<&'static str> {
    vec!["fabric-api", "fabric-language-kotlin"]
}

/// YIKIM'ın çalışması için zorunlu bağımlılıklar (standart setteki kayıtları).
pub fn yikim_dependencies() -> Vec<StandardMod> {
    let ids = yikim_dependency_ids();
    standard_mods()
        .into_iter()
        .filter(|m| ids.iter().any(|&id| m.id == id))
        .collect()
}

/// Verilen standard mod YIKIM'ın zorunlu bağımlılığı mı?
pub fn is_yikim_dependency(id: &str) -> bool {
    yikim_dependency_ids().iter().any(|&d| d == id)
}

/// Launcher içinde sunduğumuz başlangıç sürümleri (quick pick).
///
/// Ara sürümler de burada: 1.21.4 / 1.21.6 gibi sürümler indirilebilir olduğu
/// hâlde listede olmadığı için kullanıcı "ara sürümler eksik" diyordu.
pub fn featured_versions() -> Vec<String> {
    vec![
        "1.21.11".into(),
        "1.21.10".into(),
        "1.21.9".into(),
        "1.21.8".into(),
        "1.21.7".into(),
        "1.21.6".into(),
        "1.21.5".into(),
        "1.21.4".into(),
        "1.21.3".into(),
        "1.21.2".into(),
        "1.21.1".into(),
        "1.20.4".into(),
        "1.20.1".into(),
        "1.19.2".into(),
        "1.8.9".into(),
    ]
}

/// Dizin ağacını siler ve silinen baytı döndürür (sessiz; hata olsa da devam).
fn dizin_sil_bayt(p: &std::path::Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(p) else { return 0 };
    let mut toplam = 0u64;
    for e in rd.flatten() {
        let yol = e.path();
        let Ok(meta) = e.metadata() else { continue };
        if meta.is_dir() {
            toplam += dizin_sil_bayt(&yol);
            let _ = std::fs::remove_dir(&yol);
        } else {
            toplam += meta.len();
            let _ = std::fs::remove_file(&yol);
        }
    }
    let _ = std::fs::remove_dir(p);
    toplam
}

/// Oyun başlamadan önce artık kullanılmayan ağır mod önbelleklerini temizler:
/// - `.bobby`: Bobby modu etkin değilse eski sunucu bölge önbelleği (yüz MB'lar)
/// - `config/minecraftcapes`: MinecraftCapes/Capes etkin değilse pelerin önbelleği
///   (YIKIM pelerin/elitra ile çakışır; emekli listesindedir)
/// - `.fabric/processedMods`: 30 günden eski Fabric remap dosyaları (gerekirse
///   Fabric Loader oyun açılışında yeniden üretir)
/// Yalnızca önbellek klasörlerine dokunur; dünya, kayıt, ekran görüntüsü ve
/// kullanıcı ayarlarına asla dokunmaz. Dönüş: temizlenen bayt.
pub fn eski_onbellekleri_temizle(kok: &std::path::Path, mods_dir: &std::path::Path) -> u64 {
    eski_onbellekleri_temizle_zaman(kok, mods_dir, std::time::SystemTime::now())
}

fn eski_onbellekleri_temizle_zaman(
    kok: &std::path::Path,
    mods_dir: &std::path::Path,
    simdi: std::time::SystemTime,
) -> u64 {
    let aktif_mod = |onekler: &[&str]| -> bool {
        let Ok(rd) = std::fs::read_dir(mods_dir) else { return false };
        rd.flatten().any(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if !n.ends_with(".jar") {
                return false; // .jar.disabled etkin değil
            }
            let key = mod_key_norm(&n);
            onekler.iter().any(|o| key.starts_with(&mod_key_norm(o)))
        })
    };
    let mut toplam = 0u64;

    // 1) Bobby: mod etkin değilse eski bölge önbelleğini sil.
    if !aktif_mod(&["bobby"]) {
        let p = kok.join(".bobby");
        if p.is_dir() {
            let b = dizin_sil_bayt(&p);
            if b > 0 {
                toplam += b;
                core::yikim_log(format!(
                    "onbellek temizlendi: .bobby ({:.1} MB)",
                    b as f64 / 1_048_576.0
                ));
            }
        }
    }

    // 2) MinecraftCapes: mod etkin değilse (emekliye ayrıldıysa) indirilmiş
    // pelerin/kulak önbelleğini sil.
    if !aktif_mod(&["capes", "minecraftcapes"]) {
        let p = kok.join("config").join("minecraftcapes");
        if p.is_dir() {
            let b = dizin_sil_bayt(&p);
            if b > 0 {
                toplam += b;
                core::yikim_log(format!(
                    "onbellek temizlendi: config/minecraftcapes ({:.1} MB)",
                    b as f64 / 1_048_576.0
                ));
            }
        }
    }

    // 3) Fabric remap önbelleği: yalnızca 30 günden eski dosyalar.
    let pm = kok.join(".fabric").join("processedMods");
    if pm.is_dir() {
        let sinir = std::time::Duration::from_secs(30 * 24 * 60 * 60);
        if let Ok(rd) = std::fs::read_dir(&pm) {
            for e in rd.flatten() {
                let Ok(meta) = e.metadata() else { continue };
                let eski = meta
                    .modified()
                    .ok()
                    .and_then(|m| simdi.duration_since(m).ok())
                    .map(|d| d > sinir)
                    .unwrap_or(false);
                if !eski {
                    continue;
                }
                let b = if meta.is_dir() {
                    dizin_sil_bayt(&e.path())
                } else {
                    let l = meta.len();
                    let _ = std::fs::remove_file(e.path());
                    l
                };
                toplam += b;
            }
        }
    }

    if toplam > 0 {
        core::yikim_log(format!(
            "eski mod onbellekleri temizlendi: toplam {:.1} MB",
            toplam as f64 / 1_048_576.0
        ));
    }
    toplam
}

#[cfg(test)]
mod testler {
    use super::*;

    /// litefps standart sette artık yok, emekli listesinde var (eski kurulumlardan çıkarılır).
    #[test]
    fn litefps_standart_sette_yok_emekli_listesinde_var() {
        assert!(
            !standard_mods().iter().any(|m| m.id == "lite-fps-patrolin"
                || mod_key_norm(&m.slug).starts_with("litefps")),
            "litefps standart mod setinde olmamalı"
        );
        assert!(
            retired_mod_prefixes().contains(&"litefps"),
            "litefps emekli önek listesinde olmalı"
        );
        // 'litefps-1.0.0+fabric-1.21.11.jar' önekiyle eşleşir.
        let key = mod_key_norm("litefps-1.0.0+fabric-1.21.11");
        assert!(key.starts_with(&mod_key_norm("litefps")));
    }

    /// YIKIM'ın zorunlu bağımlılıkları standart sette tanımlı ve seçilebilir.
    #[test]
    fn yikim_bagimliliklari_standart_sette_tanimli() {
        let deps = yikim_dependencies();
        let ids: Vec<&str> = deps.iter().map(|m| m.id.as_str()).collect();
        assert!(ids.contains(&"fabric-api"), "fabric-api eksik: {ids:?}");
        assert!(ids.contains(&"fabric-language-kotlin"), "fabric-language-kotlin eksik: {ids:?}");
        assert_eq!(deps.len(), yikim_dependency_ids().len());
        assert!(is_yikim_dependency("fabric-api"));
        assert!(is_yikim_dependency("fabric-language-kotlin"));
        assert!(!is_yikim_dependency("sodium"));
    }

    /// Kullanılmayan mod önbellekleri temizlenir; etkin modun önbelleği ve yeni
    /// Fabric remap dosyaları korunur; dünya/ayarlar gibi kullanıcı verisine dokunulmaz.
    #[test]
    fn eski_mod_onbellekleri_temizlenir() {
        let tmp = std::env::temp_dir().join(format!("yikim-onbellek-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let mods = tmp.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("sodium-fabric-0.8.12.jar"), b"x").unwrap();
        std::fs::write(mods.join("bobby-5.2.11.jar.disabled"), b"x").unwrap();
        std::fs::create_dir_all(tmp.join(".bobby")).unwrap();
        std::fs::write(tmp.join(".bobby").join("r.0.0.mca"), vec![0u8; 4096]).unwrap();
        std::fs::create_dir_all(tmp.join("config").join("minecraftcapes").join("capes")).unwrap();
        std::fs::write(tmp.join("config").join("minecraftcapes").join("capes").join("a"), b"x").unwrap();
        let pm = tmp.join(".fabric").join("processedMods");
        std::fs::create_dir_all(&pm).unwrap();
        let eski = pm.join("eski-mod.jar");
        let yeni = pm.join("yeni-mod.jar");
        std::fs::write(&eski, b"eski").unwrap();
        std::fs::write(&yeni, b"yeni").unwrap();
        let now = std::time::SystemTime::now();
        let eski_zaman = now - std::time::Duration::from_secs(40 * 24 * 60 * 60);
        let yeni_zaman = now - std::time::Duration::from_secs(60 * 60);
        std::fs::OpenOptions::new().write(true).open(&eski).unwrap().set_modified(eski_zaman).unwrap();
        std::fs::OpenOptions::new().write(true).open(&yeni).unwrap().set_modified(yeni_zaman).unwrap();

        let b = eski_onbellekleri_temizle_zaman(&tmp, &mods, now);
        assert!(b >= 4096 + 5, "temizlenen bayt beklenenden az: {b}");
        assert!(!tmp.join(".bobby").exists(), ".bobby silinmeliydi");
        assert!(!tmp.join("config").join("minecraftcapes").exists(), "minecraftcapes önbelleği silinmeliydi");
        assert!(!eski.exists(), "30 günden eski remap dosyası silinmeliydi");
        assert!(yeni.exists(), "yeni remap dosyası korunmalıydı");
        assert!(mods.join("sodium-fabric-0.8.12.jar").exists(), "mod jar'ına dokunulmamalı");

        // Mod etkinse önbelleği korunur.
        let tmp2 = tmp.join("etkin");
        let mods2 = tmp2.join("mods");
        std::fs::create_dir_all(&mods2).unwrap();
        std::fs::write(mods2.join("bobby-5.2.11.jar"), b"x").unwrap();
        std::fs::write(mods2.join("MinecraftCapes Fabric 1.21.11-1.1.0.jar"), b"x").unwrap();
        std::fs::create_dir_all(tmp2.join(".bobby")).unwrap();
        std::fs::write(tmp2.join(".bobby").join("k.mca"), b"k").unwrap();
        std::fs::create_dir_all(tmp2.join("config").join("minecraftcapes")).unwrap();
        std::fs::write(tmp2.join("config").join("minecraftcapes").join("c.json"), b"c").unwrap();
        let b2 = eski_onbellekleri_temizle_zaman(&tmp2, &mods2, now);
        assert_eq!(b2, 0, "etkin modların önbelleği silinmemeli");
        assert!(tmp2.join(".bobby").exists());
        assert!(tmp2.join("config").join("minecraftcapes").exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
