//! Oyun sunucu listesi (servers.dat) — her kurulumda YIKIM SMP hazır dursun.
//!
//! servers.dat sıkıştırmasız binary NBT'dir (root adı boş). fastnbt ile okunur,
//! "yikimdara.com.tr" listede yoksa eklenir ve geri yazılır. Eski sürümlerin
//! "YIKIMDARA" adıyla yazdığı kayıt "YIKIM SMP" olarak güncellenir. Kullanıcının
//! mevcut sunucuları, ikonları ve tercihleri korunur; dosya zaten güncelse
//! hiçbir yazma yapılmaz (idempotent, bozulma riski sıfır).

use crate::core::yikim_log;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const DEFAULT_SERVER_NAME: &str = "YIKIM SMP";
pub const DEFAULT_SERVER_IP: &str = "yikimdara.com.tr";
/// Eski sürümlerin yazdığı ad - mevcut kayıtlarda bu ad YIKIM SMP'ye çevrilir.
const ESKI_SERVER_NAME: &str = "YIKIMDARA";

#[derive(Serialize, Deserialize, Default)]
struct ServersFile {
    #[serde(default)]
    servers: Vec<ServerEntry>,
}

#[derive(Serialize, Deserialize)]
struct ServerEntry {
    name: String,
    ip: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(rename = "acceptTextures", default, skip_serializing_if = "Option::is_none")]
    accept_textures: Option<i8>,
}

/// Kurulum klasöründe YIKIM SMP sunucusu yoksa ekle; eski "YIKIMDARA" adlı
/// kayıt varsa "YIKIM SMP" yap. Hata oyunu ASLA engellemez.
pub fn ensure_default(game_dir: &Path) {
    let path = game_dir.join("servers.dat");
    let mut file: ServersFile = std::fs::read(&path)
        .ok()
        .and_then(|b| fastnbt::from_bytes(&b).ok())
        .unwrap_or_default();
    let mut degisti = false;
    if let Some(mevcut) = file.servers.iter_mut().find(|s| s.ip == DEFAULT_SERVER_IP) {
        // Sıralamayı/ikonu/tercihleri koru, yalnızca eski otomatik adı yenile.
        if mevcut.name == ESKI_SERVER_NAME {
            mevcut.name = DEFAULT_SERVER_NAME.into();
            degisti = true;
        }
    } else {
        file.servers.push(ServerEntry {
            name: DEFAULT_SERVER_NAME.into(),
            ip: DEFAULT_SERVER_IP.into(),
            icon: None,
            accept_textures: None,
        });
        degisti = true;
    }
    if !degisti {
        return; // zaten güncel - dokunma
    }
    match fastnbt::to_bytes(&file) {
        Ok(bytes) => match std::fs::write(&path, bytes) {
            Ok(()) => yikim_log("sunucu listesi hazır: YIKIM SMP (yikimdara.com.tr)".into()),
            Err(e) => yikim_log(format!("servers.dat yazılamadı: {e}")),
        },
        Err(e) => yikim_log(format!("servers.dat üretilemedi: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gerçek NBT yaz/oku turu: yazdığımız dosyayı tekrar okuyabilmeliyiz.
    #[test]
    fn yaz_ve_geri_oku() {
        let dir = std::env::temp_dir().join(format!("yikim-srv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        ensure_default(&dir);
        let raw = std::fs::read(dir.join("servers.dat")).unwrap();
        let file: ServersFile = fastnbt::from_bytes(&raw).unwrap();
        assert_eq!(file.servers.len(), 1);
        assert_eq!(file.servers[0].name, "YIKIM SMP");
        assert_eq!(file.servers[0].ip, "yikimdara.com.tr");
        // idempotent: ikinci çağrı yazmamalı
        ensure_default(&dir);
        let raw2 = std::fs::read(dir.join("servers.dat")).unwrap();
        assert_eq!(raw, raw2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Eski sürümden kalan "YIKIMDARA" adlı kayıt "YIKIM SMP" olur; diğer
    /// sunucular korunur.
    #[test]
    fn eski_ad_yikim_smp_olur() {
        let dir = std::env::temp_dir().join(format!("yikim-srv-eski-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let eski = ServersFile {
            servers: vec![
                ServerEntry {
                    name: "Başka Sunucu".into(),
                    ip: "ornek.com".into(),
                    icon: None,
                    accept_textures: Some(1),
                },
                ServerEntry {
                    name: "YIKIMDARA".into(),
                    ip: "yikimdara.com.tr".into(),
                    icon: None,
                    accept_textures: None,
                },
            ],
        };
        std::fs::write(dir.join("servers.dat"), fastnbt::to_bytes(&eski).unwrap()).unwrap();
        ensure_default(&dir);
        let file: ServersFile =
            fastnbt::from_bytes(&std::fs::read(dir.join("servers.dat")).unwrap()).unwrap();
        assert_eq!(file.servers.len(), 2);
        assert_eq!(file.servers[0].name, "Başka Sunucu");
        assert_eq!(file.servers[1].name, "YIKIM SMP");
        assert_eq!(file.servers[1].ip, "yikimdara.com.tr");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
