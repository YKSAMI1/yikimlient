pub mod auth;
pub mod commands;
pub mod config;
pub mod core;
pub mod curtain;
pub mod discord_rpc;
pub mod bellek;

pub mod emote_binary;
pub mod game_options;
pub mod hesap_kopru;
pub mod instances;
pub mod kozmetik;
pub mod kozmetik_katalog;
pub mod kozmetik_kopru;
pub mod launcher;
pub mod modpacks;
pub mod repos;
pub mod rozet;
pub mod server_list;
pub mod skins;
pub mod stats;
pub mod util;
pub mod guvenlik;
pub mod guvenlik_api;
pub mod guvenlik_komut;
pub mod hesap_yetki;
pub mod yikim_mod;
pub mod yikim_sicak;
pub mod yikim_ui;
pub mod yikimpack;

/// İletişim katmanı: tek kapı adresi + oyun/launcher dosya köprüsü.
pub mod iletisim;

/// Tek seferlik temizlik (eski sosyal yığın kalıntıları) + açılış hook'u.
pub mod temizlik;

/// Test izolasyon kilidi (yalnızca test derlemesinde).
#[cfg(test)]
pub mod test_kilit;

/// Launcher sürümü (Cargo.toml) — Discord presence ve loglar için.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicUsize};
use tokio::sync::RwLock;

/// Uygulama durum kökü.
pub struct AppState {
    pub config: RwLock<config::YikimConfig>,
    pub active_downloads: AtomicUsize,
    pub cancel_all: AtomicBool,
    /// AÇIK OYUN SÜREÇLERİ (javaw PID'leri) — ÇOK OYUNLU küme.
    ///
    /// Esken tek değerdi (`Option<u32>`); aynı anda ikinci kopya / iki ayrı
    /// kurulum açılabilsin diye kümeye çevrildi. Oyun çıkışında pid buradan
    /// çıkarılır; küme BOŞALDĞINDA launcher penceresi geri gösterilir.
    pub game_pids: RwLock<HashSet<u32>>,
    /// Açık perdenin planı (restart akışı). Perde penceresi cmd_get_curtain_plan ile çeker;
    /// cmd_curtain_ready kapatınca temizlenir.
    pub curtain_plan: RwLock<Option<curtain::CurtainPlanView>>,
}

impl AppState {
    pub fn new(cfg: config::YikimConfig) -> Self {
        Self {
            config: RwLock::new(cfg),
            active_downloads: AtomicUsize::new(0),
            cancel_all: AtomicBool::new(false),
            game_pids: RwLock::new(HashSet::new()),
            curtain_plan: RwLock::new(None),
        }
    }

    /// Başlatılan oyunu açık kümesine ekle.
    pub async fn oyun_acildi(&self, pid: u32) {
        self.game_pids.write().await.insert(pid);
    }

    /// Kapanan oyunu kümeden çıkar. Dönüş: küme boşaldı mı (son oyun kapandı)?
    pub async fn oyun_kapandi(&self, pid: u32) -> bool {
        let mut kume = self.game_pids.write().await;
        kume.remove(&pid);
        kume.is_empty()
    }

    /// Hâlâ açık bir oyun var mı?
    pub async fn oyun_var(&self) -> bool {
        !self.game_pids.read().await.is_empty()
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let cfg = config::YikimConfig::load_or_default();

    // SÜREÇ BAŞINA HESAP SEÇİMİ (A): `--hesap <id>` / `--account <id>`.
    // Aynı anda iki launcher açıldığında her biri kendi hesabıyla çalışsın.
    // Değer KALICI değildir (config.json'a yazılmaz) — yalnız bu süreç açık
    // kaldıkça geçerlidir. Bilinmeyen id sessizce varsayılana döner.
    if let Some(id) = commands::hesap_argumanini_ayikla(&std::env::args().collect::<Vec<_>>()) {
        commands::hesap_geversiz_kilma_kur(&id);
    }

    // LINUX RENDER YOLU (v0.4.12 — GERİ ALINDI):
    // v0.4.10'da DMABUF aktarımı herkese kapatılmıştı. Sonuç: WebKitGTK
    // yazılım çizimine düşüyor → launcher kasıyor ve WebGL bağlamı hiç
    // açılmadığı için 3B karakter önizlemesi boş kalıyordu. Beyaz ekranın
    // asıl sebebi zaten düzeltilen kaynak yolu hatasıydı; bu yüzden varsayılan
    // olarak GPU yolu AÇIK. Şüpheli sürücüde hâlâ boş pencere görülürse
    //   YIKIM_WEBKIT_GUVENLI=1
    // ortam değişkeni verilerek güvenli (yazılım) yol isteğe bağlı seçilir.
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("YIKIM_WEBKIT_GUVENLI").is_some()
            && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none()
        {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
            core::yikim_log("WebKit: güvenli (yazılım) çizim yolu seçildi".to_string());
        }
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        // YIKIM ARA YÜZ SUNUCUSU: ana pencere sıcak-kanal UI'ı yükler.
        // Windows: http://yikim.localhost, Linux: yikim://localhost (tauri.linux.conf.json).
        .register_uri_scheme_protocol("yikim", |_ctx, istek| yikim_ui::sunuc(istek))
        .manage(AppState::new(cfg))
        .invoke_handler(tauri::generate_handler![
            commands::cmd_get_state,
            commands::cmd_save_settings,
            commands::cmd_list_accounts,
            commands::cmd_get_account_skin,
            commands::cmd_list_emotes,
            commands::cmd_add_emote,
            commands::cmd_emote_bayt_coz,
            commands::cmd_import_emote_dosyasi,
            commands::cmd_pick_emote,
            commands::cmd_kozmetik_kaydet,
            commands::cmd_kozmetik_oku,
            iletisim::cmd_iletisim_oturum_tazele,
    iletisim::cmd_iletisim_durum,
            commands::cmd_kozmetik_fotograf,
            commands::cmd_kozmetik_aktif,
            commands::cmd_guncelleme_bilgi,
            commands::cmd_guncelleme_sonrasi_ac,
            commands::cmd_kozm_katalog,
            commands::cmd_kozm_sec,
            commands::cmd_kozm_sil,
            commands::cmd_kozm_ad,
            commands::cmd_rozet_ciz,
            commands::cmd_rozet_oku,
            commands::cmd_rozet_yetki,
            commands::cmd_rozet_sil,
            commands::cmd_rozet_izinler,
            commands::cmd_delete_emote,
            commands::cmd_add_offline_account,
            commands::cmd_ms_login_begin,
            commands::cmd_ms_login_cancel,
            commands::cmd_select_account,
            commands::cmd_remove_account,
            commands::cmd_create_instance,
    commands::cmd_list_loader_versions,
            commands::cmd_delete_instance,
            commands::cmd_rename_instance,
            commands::cmd_duplicate_instance,
            commands::cmd_get_instance,
            commands::cmd_set_instance_icon,
            commands::cmd_pick_instance_icon,
            commands::cmd_pick_instance_cover,
    commands::cmd_pick_scene_image,
    commands::cmd_crop_scene_image,
    commands::cmd_clear_scene_image,
            commands::cmd_set_instance_cover,
            commands::cmd_resolve_mod_icons,
            commands::cmd_list_java_arg_presets,
            commands::cmd_list_standard_mods,
            commands::cmd_list_versions,
            commands::cmd_list_mods,
            commands::cmd_toggle_mod,
            commands::cmd_check_mod_updates,
            commands::cmd_update_mod,
            commands::cmd_update_all_mods,
            commands::cmd_delete_mod,
            commands::cmd_open_mods_folder,
            commands::cmd_open_instance_folder,
            commands::cmd_repos_search,
            commands::cmd_repos_popular,
            commands::cmd_repos_get_versions,
            commands::cmd_repos_project,
            commands::cmd_repos_install,
            commands::cmd_install_pack_files,
            commands::cmd_update_pack,
            commands::cmd_set_instance_java_preset,
            commands::cmd_set_instance_ram,
            commands::cmd_set_instance_custom,
            commands::cmd_get_app_dir,
            commands::cmd_list_news,
            commands::cmd_list_yikim_news,
            commands::cmd_get_stats,
            commands::cmd_list_logs,
            commands::cmd_read_log,
            commands::cmd_process_restart_request,
            commands::cmd_restart_curtain_open,
            commands::cmd_get_curtain_plan,
            commands::cmd_curtain_ready,
            commands::cmd_get_system_info,
            commands::cmd_resolve_java,
            commands::cmd_pick_java,
            commands::cmd_launch_instance,
            commands::cmd_kill_game,
            commands::cmd_open_instance_copy,
            commands::cmd_ikinci_launcher_ac,
            commands::cmd_aktif_hesap_secimi,
            commands::cmd_cancel_downloads,
            commands::cmd_check_updates,
            commands::cmd_upd_teshis,
            commands::cmd_get_community_stats,
            commands::cmd_pick_pack_file,
            commands::cmd_import_pack_file,
            commands::cmd_export_yikimpack,
            commands::cmd_repos_install_content,
            commands::cmd_list_content_files,
            commands::cmd_add_content_file,
            commands::cmd_add_content_path,
            commands::cmd_route_dropped,
            commands::cmd_delete_content_file,
            commands::cmd_open_content_folder,
            guvenlik_komut::cmd_guvenlik_durum,
            guvenlik_komut::cmd_guvenlik_baglama_kod,
            guvenlik_komut::cmd_guvenlik_baglama_durum,
            guvenlik_komut::cmd_guvenlik_giris,
            guvenlik_komut::cmd_guvenlik_sifirla,
            guvenlik_komut::cmd_guvenlik_sifirla_istek,
            guvenlik_komut::cmd_guvenlik_parola_kur,
            guvenlik_komut::cmd_orijinal_durum,
            guvenlik_komut::cmd_orijinal_dogrula,
            guvenlik_komut::cmd_guvenlik_ozet,
            guvenlik_komut::cmd_hesap_yetki,
            guvenlik_komut::cmd_hesap_kozmetik_uygula,
            skins::cmd_skin_hub,
            skins::cmd_skin_giy,
            skins::cmd_skin_giy_kitaplik,
            skins::cmd_skin_pelerin,
            skins::cmd_skin_kaydet,
            skins::cmd_skin_sil,
            skins::cmd_skin_yeniden_adlandir,
            skins::cmd_skin_yedek,
            skins::cmd_skin_yedek_geri_yukle,
            skins::cmd_skin_disa_aktar,
            skins::cmd_hesap_kafa,
            temizlik::cmd_temizlik_uyari,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            // Arayüz dosyalarının gerçek yerini Tauri'ye sor (Linux deb/AppImage'da
            // /usr/lib/YIKIMLient, Windows'ta kurulum dizini) — exe yanı varsayımı
            // Linux'ta her zaman yanlıştı ve beyaz ekrana yol açıyordu.
            yikim_ui::kaynak_kok_kur(&handle);
            // KURULUM TAŞIMA (bir kez): eski `inst-<zaman>` kimlik/klasör adlarını
            // paket adının slug'ına çevir (kurulum klasörü artık anlamlı ad taşır).
            // Dünyalar/mods/logs yerinde kalır — yalnızca klasör adı ve kayıttaki
            // id değişir.
            {
                let tasiyanlar = instances::slug_migrate();
                if !tasiyanlar.is_empty() {
                    for eski_yeni in &tasiyanlar {
                        core::yikim_log(format!("kurulum kimliği güncellendi: {eski_yeni}"));
                    }
                }
            }
            match yikim_ui::etkin_dir() {
                Some(yol) => core::yikim_log(format!("UI: {}", yol.display())),
                None => core::yikim_log(
                    "UI BULUNAMADI: gömülü arayüz de sıcak paket de yok (beyaz ekran nedeni)".to_string(),
                ),
            }
            // Teşhis probe'u: `--__yikim_probe <inst_id>` ile başlatılırsa
            // 5 sn sonra başlatma tetikler, launch-cmd.txt diskе yazılır, sonra çıkar.
            let mut args = std::env::args().skip(1);
            if let Some(inst_id) = args
                .next()
                .zip(args.next())
                .filter(|(a, _)| a == "--__yikim_probe")
                .map(|(_, id)| id)
            {
                let h = handle.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    match commands::cmd_launch_instance(h.clone(), inst_id.clone(), None).await {
                        Ok(r) => core::yikim_log(format!("probe: launch pid={} id={inst_id}", r.pid)),
                        Err(e) => core::yikim_log(format!("probe: launch hatası: {e}")),
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                    std::process::exit(0);
                });
            }
            // .yikimpack çift tıklama: dosya açılışta argüman olarak gelir →
            // arayüze "kurulumu başlat" olayı yayınlanır. Arayüz hazır olmadan
            // emit edilirse olay yutulur; kısa bekleyip atmak gerekir.
            if let Some(yol) = std::env::args().nth(1).filter(|a| {
                std::path::Path::new(a)
                    .extension()
                    .map(|e| e.to_string_lossy().to_lowercase() == yikimpack::UZANTI)
                    .unwrap_or(false)
            }) {
                let h = handle.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    let _ = { use tauri::Emitter; h.emit("yikimpack-ac", &yol) };
                    core::yikim_log(format!("yikimpack dosyası açıldı: {yol}"));
                });
            }
            // Uzantı kaydı: .yikimpack çift tıklaması YIKIMLient'i açsın.
            // (HKCU — yükseltilmiş izin gerekmez; yalnızca ilk kez yazılır.)
            {
                let exe = std::env::current_exe()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default();
                if !exe.is_empty() {
                    let onayli = crate::core::app_dir().join(".yikimpack-kayitli");
                    if !onayli.exists() {
                        yikimpack::uzanti_kaydet(&exe);
                        let _ = std::fs::write(&onayli, &exe);
                    }
                }
            }
            // TEK SEFERLİK TEMİZLİK (sürüm başına bir kez): eski sosyal
            // yığının `yikimplus/` kalıntılarını (chats/friends/groups/parti)
            // siler. Kayıtlı dünyaya (`saves/`) DOKUNMAZ. Damga dosyası
            // varsa hiçbir şey yapmaz; bildirim `cmd_temizlik_uyari` ile
            // arayüze en fazla bir kez düşer.
            temizlik::baslat();
            // Asset scope'a gerçek veri klasörünü (core::app_dir) runtime'da ekle.
            // conf'taki $APPDATA, identifier klasörüne (com.yikimlient.app) çözüldüğü için
            // .yikimlient dizini statik scope'la kapsanamıyor — bu şart.
            use tauri::Manager;
            if let Err(e) = app.asset_protocol_scope().allow_directory(core::app_dir(), true) {
                core::yikim_log(format!("asset scope eklenemedi: {e}"));
            }
            // SICAK kanal: derlemesiz güncellemeler (mod vb.) — hemen + 15 dk'da bir.
            yikim_sicak::kanali_dagit(handle.clone());
            // ROZET YETKİSİ KALICILIĞI (v0.4.15): presence sunucusu ücretsiz
            // katmanda yeniden başlayınca izin listesini kaybediyor → "verdiğim
            // yetki gidiyor". Launcher'ın kendi kaydı (config.atolye_izinli)
            // açılışta sessizce sunucuya geri basılır; liste ancak adı listeden
            // çıkardığında değişir.
            {
                let cfg = config::YikimConfig::load_or_default();
                let sahip = commands::selected_account()
                    .map(|h| h.name)
                    .unwrap_or_default();
                let admin = cfg.atolye_admin.iter().any(|a| a.eq_ignore_ascii_case(&sahip));
                if admin && !cfg.atolye_izinli.is_empty() {
                    let liste = cfg.atolye_izinli.clone();
                    let ucak = rozet::izin_ucagi(&cfg);
                    tauri::async_runtime::spawn(async move {
                        match rozet::izin_listesi_yaz(&liste, ucak.as_deref()).await {
                            Ok(()) => core::yikim_log("rozet izin listesi sunucuya geri yazıldı".into()),
                            Err(e) => core::yikim_log(format!("rozet izin listesi yazılamadı: {e}")),
                        }
                    });
                }
            }
            tauri::async_runtime::spawn(async move {
                // Arka plan ısıtma: sürüm manifesti + haberler (best-effort, UI'yi engellemez).
                if let Err(e) = repos::warm_caches(&handle).await {
                    core::yikim_log(format!("cache warm: {e}"));
                }
            });
            // Hesaba özel kozmetik Worker senkronu: başka cihazda yüklenen
            // tasarım yoksa açılışta sessizce geri yükle (rol izni şartı
            // `sunucudan_geri_yukle` içinde; arayüzü engellemez).
            if let Ok(acc) = commands::selected_account() {
                tauri::async_runtime::spawn(async move {
                    let _ = kozmetik::sunucudan_geri_yukle(&acc).await;
                });
            }
            // Oyun içi katalog isteklerini yanıtlayan arka plan izleyicisi
            commands::spawn_catalog_watcher(app.handle().clone());
            // Oyun içi hesap değiştirme istekleri (mod → launcher → taze oturum)
            hesap_kopru::spawn_hesap_watcher(app.handle().clone());
            // Oyun içi "launcher'ı aç / doğrulamaya git" isteği (Discord Bağla).
            hesap_kopru::spawn_launcher_istek_watcher(app.handle().clone());
            // "launcher girişi" rolü düşünce kozmetik ANINDA kilitlensin: arka plan
            // yoklaması webview gizliyken (oyun açıkken) de çalışır.
            guvenlik_komut::rol_yoklamayi_baslat(app.handle().clone());
            // Discord Rich Presence: launcher acikken YIKIMLient logosu + indirme butonu
            // (yalnizca yerel IPC, internet trafigi yok).
            discord_rpc::basla();
            discord_rpc::launcher_presence();
            if let Some(win) = app.get_webview_window("main") {
                // BELLEK: yalnız pencere gizli/küçültülmüş halde 30 saniye
                // kaldığında çalışma kümesini bir kez boşalt.
                bellek::basla(win.clone());
                // NOT (performans): Windows 11 Mica arka plan efekti kaldırıldı.
                // Pencere opak olduğu için görünür bir katkısı yoktu; DWM'nin
                // arka plan bulanıklığını sürekli hesaplamasına yol açıyordu.
                let _ = win.show();
                // İletişim oturum jtonu (adres ayarlıysa).
                iletisim::basla(app.handle().clone());
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("YIKIMLient çalıştırılamadı");
}
