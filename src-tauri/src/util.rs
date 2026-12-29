use crate::core::TOTAL_BYTES_WRITTEN;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DlProgress {
    pub done_files: u32,
    pub total_files: u32,
    pub total_bytes: u64,
    pub bytes_per_sec: u64,
    pub current_file: String,
}

pub struct DlOpts {
    pub concurrency: usize,
    pub retries: usize,
}

impl Default for DlOpts {
    fn default() -> Self {
        // Eski sabitler 24 (mrpack) / 32 (sürüm dosyaları) arka planda ters
        // tepiyordu — bkz. `core::oneri_concurrency`.
        Self { concurrency: crate::core::oneri_concurrency(), retries: 3 }
    }
}

// ---------- iptal desteği ----------

static CANCEL_FLAG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn cancel_all_downloads() {
    CANCEL_FLAG.store(true, Ordering::Relaxed);
}

fn is_canceled() -> bool {
    CANCEL_FLAG.load(Ordering::Relaxed)
}

/// JSON'u diskten oku (yoksa default).
pub fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// JSON'u atomik olarak diske yaz (tmp → rename, bozulmaya dayanıklı).
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("tmp");
    let data = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, data).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Paralel dosya indirme motoru.
/// - Yol + SHA1 verilmişse mevcut dosyayı doğrular, doğruysa atlar (disk I/O minimum).
/// - HTTP/2 keep-alive havuzlu client kullanır.
/// - Progress event'leri callback ile iletilir (UI'ye throttle edilmiş).
pub async fn download_many<F>(
    files: Vec<(String, PathBuf, Option<String>)>, // (url, dest, sha1)
    opts: DlOpts,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(DlProgress) + Send,
{
    use futures_util::stream::{self, StreamExt};

    let total_files = files.len() as u32;
    let started = Instant::now();
    CANCEL_FLAG.store(false, Ordering::Relaxed);
    let counter = std::sync::Arc::new(AtomicU64Counter::default());
    let done = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let failures: std::sync::Arc<std::sync::Mutex<Vec<String>>> =
        std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let client = crate::core::http_client();
    // Yeniden deneme sayısı kapanışa TAŞINIR (önce sabit `> 3` idi ve
    // `opts.retries` hiç okunmuyordu: 0 isteğine rağmen 3 kez + 1.5 sn
    // bekleniyordu).
    let retries = opts.retries;

    // İlk progress: toplam dosya sayısı
    on_progress(DlProgress {
        done_files: 0,
        total_files,
        total_bytes: 0,
        bytes_per_sec: 0,
        current_file: String::new(),
    });

    let mut report_ticker = tokio::time::interval(std::time::Duration::from_millis(150));
    report_ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    let jobs = stream::iter(files.into_iter().map(|(url, dest, sha)| {
        let client = client.clone();
        let counter = counter.clone();
        let done = done.clone();
        let failures = failures.clone();
        async move {
            if is_canceled() {
                done.fetch_add(1, Ordering::Relaxed);
                return;
            }
            // Sha1 doğruysa atla. Doğrulama BLOKLİ (dosyayı okuyup hash'ler) —
            // eşzamanlı iş parçacığını tutmamesi için blok havuzuna verilir.
            if let Some(expected) = &sha {
                if verify_sha1_async(dest.clone(), expected.clone()).await {
                    done.fetch_add(1, Ordering::Relaxed);
                    return;
                }
            }
            let mut deneme = 0usize;
            loop {
                match download_one(&client, &url, &dest, &counter).await {
                    Ok(()) => {
                        // İndirilen dosya BEKLENEN SHA1 ile doğrulanmalı; bozuk
                        // içerik geçerli sayılmaz, silinip yeniden denenir.
                        let dogru = match &sha {
                            Some(expected) => {
                                verify_sha1_async(dest.clone(), expected.clone()).await
                            }
                            None => true,
                        };
                        if dogru {
                            break;
                        }
                        let _ = tokio::fs::remove_file(&dest).await;
                        if deneme >= retries {
                            failures
                                .lock()
                                .unwrap()
                                .push(format!("{url}: SHA1 doğrulanamadı"));
                            break;
                        }
                        deneme += 1;
                        crate::core::msleep(300 * deneme as u64);
                    }
                    Err(e) => {
                        if deneme >= retries {
                            failures.lock().unwrap().push(format!("{url}: {e}"));
                            break;
                        }
                        deneme += 1;
                        crate::core::msleep(300 * deneme as u64);
                    }
                }
            }
            done.fetch_add(1, Ordering::Relaxed);
        }
    }))
    .buffer_unordered(opts.concurrency);

    // Progress throttle: her 150ms'de bir güncelle
    let mut jobs = std::pin::pin!(jobs);

    loop {
        let mut j = jobs.as_mut();
        tokio::select! {
            item = j.next() => {
                match item {
                    Some(_) => {
                        if done.load(Ordering::Relaxed) >= total_files {
                            break;
                        }
                    }
                    None => break,
                }
            }
            _ = report_ticker.tick() => {
                let bytes = counter.0.load(Ordering::Relaxed);
                let secs = started.elapsed().as_secs_f64().max(0.05);
                on_progress(DlProgress {
                    done_files: done.load(Ordering::Relaxed),
                    total_files,
                    total_bytes: bytes,
                    bytes_per_sec: (bytes as f64 / secs) as u64,
                    current_file: String::new(),
                });
            }
        }
    }

    let failures = failures.lock().unwrap();
    if is_canceled() {
        return Err("indirme iptal edildi".into());
    }
    if !failures.is_empty() {
        return Err(format!(
            "{} dosya indirilemedi. İlk hata: {}",
            failures.len(),
            failures[0]
        ));
    }

    let bytes = counter.0.load(Ordering::Relaxed);
    on_progress(DlProgress {
        done_files: total_files,
        total_files,
        total_bytes: bytes,
        bytes_per_sec: (bytes as f64 / started.elapsed().as_secs_f64().max(0.05)) as u64,
        current_file: String::new(),
    });
    Ok(())
}

#[derive(Default)]
struct AtomicU64Counter(std::sync::atomic::AtomicU64);

async fn download_one(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    counter: &AtomicU64Counter,
) -> Result<(), String> {
    if !crate::core::indirme_url_guvenli(url) {
        return Err("güvensiz indirme adresi".into());
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    if resp.content_length().unwrap_or(0) > crate::core::MAX_INDIRME_BOYUT {
        return Err("dosya boyut sınırını aşıyor".into());
    }

    let mut stream = resp.bytes_stream();
    let mut yazilan: u64 = 0;
    // Geçici dosyaya (.yari) yaz, başarıda atomik olarak hedefe taşı. Yarım
    // kalan indirme hedefte bozuk dosya bırakmaz; hata yolunda temizlenir.
    let tmp = gecici_yol(dest, ".yari");
    let mut temizlik = GeciciTemizlik { yol: tmp.clone(), aktif: true };
    // Arabellekli yazma: her pencere parçası (chunk) ayrı bir disk çağrısı
    // yapıyordu; 24 eşzamanlı indirmede bu syscall fırtınasına dönüşüyor ve
    // arka planda (oyun disk/CPU'yu meşgul ederken) belirgin yavaşlık
    // yaratıyor. 256 KB'lik ara bellekle yazmalar ~64 kat seyreldi.
    let dosya = tokio::fs::File::create(&tmp).await.map_err(|e| e.to_string())?;
    let mut file = tokio::io::BufWriter::with_capacity(256 * 1024, dosya);
    use tokio::io::AsyncWriteExt;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| e.to_string())?;
        yazilan = yazilan.saturating_add(chunk.len() as u64);
        if yazilan > crate::core::MAX_INDIRME_BOYUT {
            drop(file);
            return Err("dosya boyut sınırını aşıyor".into());
        }
        file.write_all(&chunk).await.map_err(|e| e.to_string())?;
        counter.0.fetch_add(chunk.len() as u64, Ordering::Relaxed);
        TOTAL_BYTES_WRITTEN.fetch_add(chunk.len() as u64, Ordering::Relaxed);
    }
    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);
    yerine_koy(&tmp, dest)?;
    temizlik.aktif = false;
    Ok(())
}

/// `hedef` ile aynı klasörde, uzantı değiştirmeden ekli geçici yol.
fn gecici_yol(hedef: &Path, ek: &str) -> PathBuf {
    let mut s = hedef.as_os_str().to_os_string();
    s.push(ek);
    PathBuf::from(s)
}

/// Geçici dosyayı başarıda silmeyen, hata/erken dönüşte silen bekçi.
struct GeciciTemizlik {
    yol: PathBuf,
    aktif: bool,
}

impl Drop for GeciciTemizlik {
    fn drop(&mut self) {
        if self.aktif {
            let _ = std::fs::remove_file(&self.yol);
        }
    }
}

/// Geçici dosyayı hedefe yerleştir (önce yedek, taşıma hatasında geri al).
pub fn yerine_koy(tmp: &Path, hedef: &Path) -> Result<(), String> {
    if !hedef.exists() {
        return std::fs::rename(tmp, hedef).map_err(|e| e.to_string());
    }
    let yedek = gecici_yol(hedef, ".yedek");
    let _ = std::fs::remove_file(&yedek);
    std::fs::rename(hedef, &yedek).map_err(|e| e.to_string())?;
    match std::fs::rename(tmp, hedef) {
        Ok(()) => {
            let _ = std::fs::remove_file(&yedek);
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::rename(&yedek, hedef);
            Err(e.to_string())
        }
    }
}

/// SHA-1 doğrulamasını BLOK havuzunda çalıştır (async iş parçacığını tutmasın).
pub async fn verify_sha1_async(dest: PathBuf, expected: String) -> bool {
    tokio::task::spawn_blocking(move || verify_sha1(&dest, &expected))
        .await
        .unwrap_or(false)
}

/// Dosyanın SHA1'i eşleşiyor mu? (yok/hata → false)
///
/// AKIŞLI okur: önceki sürüm dosyayı TAMAMEN RAM'e alıyordu (256MB tavanı
/// vardı — client jar'ı gibi büyük dosyalarda doğrulama başarısız oluyor ve
/// gereksiz yeniden indirmeye yol açıyordu). Şimdi 64 KB'lik dilimlerle
/// okunur: sabit bellek, her boyutta dosyada doğru.
pub fn verify_sha1(path: &Path, expected: &str) -> bool {
    use sha1::Digest as _;
    use std::io::Read as _;
    let Ok(dosya) = std::fs::File::open(path) else { return false };
    let mut okuyucu = std::io::BufReader::with_capacity(64 * 1024, dosya);
    let mut h = sha1::Sha1::new();
    let mut dilim = [0u8; 64 * 1024];
    loop {
        match okuyucu.read(&mut dilim) {
            Ok(0) => break,
            Ok(n) => h.update(&dilim[..n]),
            Err(_) => return false,
        }
    }
    let digest = h.finalize();
    let computed: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    computed.eq_ignore_ascii_case(expected)
}

pub use futures_util::stream::StreamExt as _;

#[cfg(test)]
mod testler {
    use super::*;

    /// Bilinen içeriğin SHA-1'i (sha1("") = da39a3ee…).
    fn sha1_hex(veri: &[u8]) -> String {
        use sha1::Digest as _;
        let mut h = sha1::Sha1::new();
        h.update(veri);
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    /// AKIŞLI doğrulama, RAM'e alma sürümüyle AYNI sonucu vermeli:
    /// boş dosya, tek dilimden küçük, dilim sınırını aşan büyük içerik.
    #[test]
    fn sha1_akisman_eslesir() {
        let dir = std::env::temp_dir().join("yikim-util-sha1-testi");
        std::fs::create_dir_all(&dir).unwrap();
        let yollar = [
            ("bos", Vec::new()),
            ("kucuk", b"merhaba yikim".to_vec()),
            // 64 KB dilim sınırını birkaç kez aşan içerik (eski sürüm 256MB
            // üstünü reddediyordu — akışlı sürüm her boyutu doğrular).
            ("buyuk", vec![7u8; 200 * 1024]),
        ];
        for (ad, veri) in yollar {
            let yol = dir.join(format!("{ad}.bin"));
            std::fs::write(&yol, &veri).unwrap();
            let beklenen = sha1_hex(&veri);
            assert!(verify_sha1(&yol, &beklenen), "{ad}: doğru hash reddedildi");
            assert!(
                !verify_sha1(&yol, &bekdenmeyen()),
                "{ad}: YANLIŞ hash kabul edildi"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn bekdenmeyen() -> String {
        "0".repeat(40)
    }

    /// Var olmayan dosya → false (panik yok).
    #[test]
    fn sha1_eksik_dosya() {
        assert!(!verify_sha1(Path::new("yok/boyle/bir/dosya.bin"), &"a".repeat(40)));
    }

    /// `verify_sha1_async` blok havuzunda çalışır ve aynı sonucu verir.
    #[tokio::test]
    async fn sha1_async_eslesir() {
        let dir = std::env::temp_dir().join("yikim-util-sha1-async");
        std::fs::create_dir_all(&dir).unwrap();
        let yol = dir.join("m.bin");
        std::fs::write(&yol, b"async icerik").unwrap();
        let beklenen = sha1_hex(b"async icerik");
        assert!(verify_sha1_async(yol.clone(), beklenen.clone()).await);
        assert!(!verify_sha1_async(yol.clone(), bekdenmeyen()).await);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// İndirme motoru TÜM işleri tüketir (tıkanma/sonsuz döngü yok) ve
    /// paralellik sınırı aşılsa bile başarısız işlerin tamamını raporlar.
    #[tokio::test]
    async fn download_many_tum_isleri_tuketir() {
        let dir = std::env::temp_dir().join("yikim-util-dl-testi");
        std::fs::create_dir_all(&dir).unwrap();
        // Bağlantı reddi (dinleyen olmayan port) → hızlı ve deterministik hata.
        let isler: Vec<(String, PathBuf, Option<String>)> = (0..10)
            .map(|i| {
                (
                    format!("http://127.0.0.1:9/yok-{i}.bin"),
                    dir.join(format!("dosya-{i}.bin")),
                    None,
                )
            })
            .collect();
        let olay = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let o = olay.clone();
        let sonuc = download_many(
            isler,
            DlOpts { concurrency: 3, retries: 0 },
            move |p| {
                o.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                // Son yayın: toplam dosya sayısı kadar "bitti" görülmeli.
                assert!(p.total_files == 10);
            },
        )
        .await;
        assert!(sonuc.is_err(), "ulaşılamayan adresler hata dönmeli");
        // Hata mesajı 10 dosyanın TAMAMINI sayar → hiçbir iş takılmamış.
        let hata = sonuc.err().unwrap_or_default();
        assert!(hata.starts_with("10 dosya indirilemedi"), "işler tükenmedi: {hata}");
        assert!(olay.load(std::sync::atomic::Ordering::Relaxed) >= 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
