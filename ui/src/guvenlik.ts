/* ============================================================
   GÜVENLİK ARAYÜZÜ — hesap doğrulama (Discord /bagla kodu), şifre.
   ------------------------------------------------------------
   Akış (tasarım §9, §19):
     1) Kod al         → launcher 8 karakterlik kod gösterir; kullanıcı kodu
        Discord'daki bot komut kanalına (ya da botun DM'ine) /bagla KOD
        yazar. Kod OLMADAN doğrulama yapılamaz — bu adım İLK KURULUMDA
        görünmek zorundadır (kullanıcı şikayeti: "kod alma şeyi yok").
     2) Şifre oluştur  → yalnız bağlantı doğrulandıktan sonra açılır.
        Şifresi olmayan hesapta bu adım BİRİNCİL, şifresi olan hesapta
        "Giriş yap" birincildir (sonraki girişlerde şifre kullanılır).
     3) Doğrulandı     → kozmetik/skin değiştirme açılır (7 gün).
   Doğrulanmayan hesap kullanılabilir; yalnız kozmetik değişimi kilitli.
   API kapalıyken oyun ve mevcut kozmetikler çalışmaya devam eder.
   ============================================================ */
import { currentAccount, invoke, listen, openModal, refreshState, renderAccountPill, state, toast } from "./main";

/** Launcher'ın bildiği hesap doğrulama özeti (yerel kayıttan, çevrimdışı güvenli). */
export interface HesapGuvenlik {
  id: string;
  anahtar: string;
  ad: string;
  dogrulandi: boolean;
  rol_yol: boolean;
  carpi: boolean;
  kozmetik_serbest: boolean;
  cizim_serbest: boolean;
}

let ozet: Record<string, HesapGuvenlik> = {};
let ozetZaman = 0;
/** Bağlantı yoklaması — güvenlik kartı yeniden çizilince temizlenir. */
let yoklama: ReturnType<typeof setInterval> | null = null;
/** Çizme izninin son bilinen durumu — değişince kullanıcıya haber ver. */
let rolYolOnce: boolean | null = null;
/** Son yayılan `yikim:yetki` özet imzası - aynı durumda olay tekrarlanmaz. */
let yetkiImza = "";

// ------------------------------------------------------------- canlı tazeleme
//
// B MADDESİ (kullanıcı şikayeti): "Ayarlar → güvenlikte doğrulama yaptım ama
// ✕ işareti menü değiştirene kadar duruyor."
//
// Nedeni: doğrulama/şifre hesap işlemleri YALNIZ Rust tarafında yerel kayda
// yazıyordu; arayüz ✕ işaretini yalnız sayfa yeniden çizilince okuyordu.
// Artık Rust (`cmd_guvenlik_durum` + giriş/şifre/sıfırlama komutları) hâlâ
// `yikim:guvenlik` olayı yayıyor; bu dinleyici:
//   1) hesap özetini (✕ işaretleri) ANINDA tazeler,
//   2) sol ray hesap bloğunu günceller,
//   3) ayarlar sayfasındaki hesap listesinin ✕ işaretlerini yerinde düzeltir,
//   4) açık sayfaların (`yikim:yetki`) kendini tazelemesini tetikler.
// Menü değiştirmeye / sayfa yeniden açmaya GEREK YOK.

/** ✕ işaretlerini + sol rayı anında güncelle (sayfa yeniden çizmeden). */
export async function guvenlikAnindaYansit(): Promise<void> {
  await guvenlikOzetYukle(true);
  renderAccountPill();
  // Ayarlar sayfası açıksa hesap listesindeki ✕ işaretlerini yerinde düzelt.
  document.querySelectorAll<HTMLElement>(".acc-row").forEach((row) => {
    const id = row.dataset.id;
    if (!id) return;
    row.classList.toggle("active", currentAccount()?.id === id);
    const acc = state.accounts?.find((a) => a.id === id);
    const adAlani = row.querySelector("b");
    if (acc && adAlani) adAlani.innerHTML = hesapCarpi(acc.id) + esc(acc.name);
  });
  // `yikim:yetki` yalnız izin/doğrulama gerçekten değiştiyse yayılır. Her
  // olayda yayılsaydı kozmetik sayfası kendini yeniden yükleyip döngü kurardı.
  const acc = currentAccount();
  const o = acc ? ozet[acc.id] : undefined;
  const imza = o
    ? `${o.anahtar}|${o.dogrulandi}|${o.rol_yol}|${o.cizim_serbest}|${o.kozmetik_serbest}|${o.carpi}`
    : "";
  if (imza === yetkiImza) return;
  yetkiImza = imza;
  window.dispatchEvent(new CustomEvent("yikim:yetki"));
}

/** Rust tarafından yayınlanan canlı güvenlik olayını dinle (tek kez kurulur). */
let guvenlikDinleyiciKuruldu = false;
export function guvenlikCanliDinleyici(): void {
  if (guvenlikDinleyiciKuruldu) return;
  guvenlikDinleyiciKuruldu = true;
  void listen("yikim:guvenlik", () => {
    void guvenlikAnindaYansit();
  });
}

export function guvenlikYoklamayiDurdur(): void {
  if (yoklama !== null) {
    clearInterval(yoklama);
    yoklama = null;
  }
}

// ---------------------------------------------------------------- izin yoklaması
//
// Çizme izni sunucuda değişirse bunu API'ye yazılır. Launcher
// açıkken bunu duymak için 5 sn'de bir + pencere odağa gelince sorulur. Rust
// tarafı (`cmd_guvenlik_durum`) değişimi görünce kozmetik dosyalarını ANINDA
// günceller; burada da `yikim:yetki` olayı yayılır → açık sayfa kendini
// tazeler. Yeniden başlatma GEREKMEZ.

let rolYoklama: ReturnType<typeof setInterval> | null = null;
let rolImza = "";

// ---------------------------------------------------------------- aktif hesap
//
// OYUN İÇİ HESAP DEĞİŞTİMİ: modun ana menüsünden hesap değiştirilince Rust
// (`hesap_kopru`) config'i ve kurulum dosyalarını günceller, sonra
// `hesap-degisti` olayını yayınlar. Launcher arayüzü bunu dinlemezse
// "launcher'da hesap değişmiyor" görünümü oluşuyordu (kullanıcı şikayeti):
// sol rayın hesap bloğu ve Ayarlar'daki "Bu pencere: X" göstergesi eski
// hesapta kalıyordu.
//
// İki yol birlikte:
//   1) `hesap-degisti` olayı — anında (aynı launcher penceresinde).
//   2) Pencere odağa gelince kontrol — iki launcher açıkken isteği diğer
//      süreç işlediyse olay bu pencereye düşmez; ad karşılaştırmasıyla
//      yakalanır (ucuz: tek komut çağrısı).

/** Son bilinen aktif hesap adı (değişim algılamak için). */
let sonAktifHesapAdi = "";

/** Hesap dinleyicisi bir kez kurulsun (uygulama ömrü boyunca yaşar). */
let hesapDinleyiciKuruldu = false;

/**
 * Aktif hesabın launcher arayüzüne yansıması: durum tazele + sol ray hesap
 * bloğu + Ayarlar göstergesi (pencere olayı ile) + bilgilendirme.
 */
async function aktifHesabiYansit(ad: string): Promise<void> {
  sonAktifHesapAdi = ad;
  await refreshState(); // sayfa yeniden çizilmez; durum güncellenir
  renderAccountPill();
  // ✕ işareti hesap bazlı: yeni hesabın doğrulama durumunu özetle.
  await guvenlikOzetYukle(true);
  window.dispatchEvent(new CustomEvent("yikim:hesap", { detail: { ad } }));
  if (ad) toast(`Oyunda hesap değişti: ${ad}`, "ok");
}

/** Pencere odağa gelince/olay sesiz kalırsa diye aktif hesabı kontrol et. */
async function aktifHesapKontrol(): Promise<void> {
  let ad = "";
  try {
    ad = String(await invoke("cmd_aktif_hesap_secimi") || "");
  } catch {
    return; // eski launcher sürümü: sessizce geç
  }
  if (ad === sonAktifHesapAdi) return;
  const ilk = sonAktifHesapAdi === "";
  sonAktifHesapAdi = ad;
  if (ilk) return; // ilk okuma yalnız taban çizgisi
  await aktifHesabiYansit(ad);
}

export function hesapDegisimDinleyicisi(): void {
  if (hesapDinleyiciKuruldu) return;
  hesapDinleyiciKuruldu = true;
  void listen("hesap-degisti", (e: any) => {
    const ad = String(e?.payload?.ad || "").trim();
    void aktifHesabiYansit(ad);
  });
  // Oyun açıkken başka launcher penceresi hesap değiştirmiş olabilir.
  window.addEventListener("focus", () => void aktifHesapKontrol());
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) void aktifHesapKontrol();
  });
  void aktifHesapKontrol();
}

export function rolYoklamayiBaslat(): void {
  if (rolYoklama !== null) return;
  // Oyun içi hesap değişimi arayüze yansısın (bkz. yukarıdaki bölüm).
  hesapDegisimDinleyicisi();
  // İSTEK TASARRUFU + PERFORMANS: döngü 60 sn; odak/sekme olayları en fazla
  // 20 sn'de bir yeni istek tetikler (pencereye sürekli tıklamak istek
  // fırtınası yapmasın).
  let sonTik = 0;
  const tik = (zorla = false): void => {
    const simdi = Date.now();
    if (!zorla && simdi - sonTik < 20_000) return;
    sonTik = simdi;
    void rolTazele();
  };
  rolYoklama = setInterval(() => tik(true), 60000);
  window.addEventListener("focus", () => tik());
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) tik();
  });
  tik(true);
}

export function rolYoklamayiDurdur(): void {
  if (rolYoklama !== null) {
    clearInterval(rolYoklama);
    rolYoklama = null;
  }
}

async function rolTazele(): Promise<void> {
  if (document.hidden) return;
  try {
    await guvenlikOzetYukle(true);
    const t = await guvenlikYetkiTazele();
    if (!t) return; // API kapalı: yerel durum korunur
    const imza = `${t.cizimSerbest}|${t.rolYol}|${t.dogrulandi}`;
    if (imza === rolImza) return;
    const ilk = rolImza === "";
    rolImza = imza;
    // Çizme izni değişti mi? Kullanıcı ne olduğunu anlamlı bir
    // mesajla duysun: izin açıldı / izin kapanıp tasarım kilitlendi basit
    // bir bildirim yeterli (ayrıntı Kozmetikler sayfasındaki kutuda).
    if (t.dogrulandi && rolYolOnce !== null && rolYolOnce !== t.rolYol) {
      if (t.rolYol) {
        toast(
          'Çizme izni açıldı ✓ pelerinini ve elitranı çizebilirsin — Kozmetikler sayfasına geç.',
          "ok",
        );
      } else {
        toast(
          'Çizme izni kapandı — tasarımın kaydedildi ama şu an varsayılan YIKIM pelerini/elitrası görünüyor. İzin geri gelince aynı tasarım döner.',
          "err",
        );
      }
    }
    rolYolOnce = t.rolYol;
    if (ilk) return; // ilk okuma yalnız taban çizgisi
    window.dispatchEvent(new CustomEvent("yikim:yetki", { detail: t }));
  } catch {
    // Sessiz: ağ hatası kozmetiği kilitlemez.
  }
}

/** Tüm hesapların doğrulama durumunu yerel kayıttan tazele. */
export async function guvenlikOzetYukle(zorla = false): Promise<void> {
  if (!zorla && Date.now() - ozetZaman < 15000) return;
  try {
    const v = (await invoke("cmd_guvenlik_ozet")) as { hesaplar?: HesapGuvenlik[] };
    ozet = {};
    for (const h of v.hesaplar || []) ozet[h.id] = h;
    ozetZaman = Date.now();
  } catch {
    // Eski launcher sürümü: güvenlik komutu yok — sessizce geç.
  }
}

export function hesapDogrulandi(accId: string): boolean {
  return ozet[accId]?.dogrulandi ?? false;
}

/** Hesabın çizme izni var mı? (özel pelerin/elitra çizme izni) */
export function hesapRolYol(accId: string): boolean {
  return ozet[accId]?.rol_yol ?? false;
}

/** Kozmetik değiştirme izni (doğrulandı + sunucu kilidi kapalı). */
export function hesapKozmetikSerbest(accId: string): boolean {
  return ozet[accId]?.kozmetik_serbest ?? false;
}

/** Kozmetik sayfası için yetki özeti — "kısıtlı görünüm" kararı bundan çıkar. */
export interface KozmetikErisim {
  cizimSerbest: boolean;
  dogrulandi: boolean;
  rolYol: boolean;
}

/**
 * Seçili hesabın izin/doğrulama durumunu SUNUCU yetkisine göre tazele.
 *
 * `cmd_guvenlik_durum` izni API'den sorar ve yerel kayda yazar; bu çağrı
 * yapılmadan kozmetik sayfasında yükleme düğmeleri eski (yetkisiz) durumda
 * kalıyordu — HD fotoğraf ve maske yükleme bu yüzden reddediliyordu.
 */
export async function guvenlikYetkiTazele(): Promise<KozmetikErisim | null> {
  let d: any = null;
  try {
    d = await invoke("cmd_guvenlik_durum");
  } catch {
    return null;
  }
  const anahtar: string = d?.hesap?.anahtar ?? "";
  const accId = state.accounts?.find((a) => hesapAnahtar(a) === anahtar)?.id;
  const erisim: KozmetikErisim | null = accId
    ? {
        cizimSerbest: !!d?.cizim_serbest,
        dogrulandi: !!d?.dogrulandi,
        rolYol: !!d?.yetki?.rol_yol,
      }
    : null;
  if (!accId) return erisim;
  const eski = ozet[accId];
  ozet[accId] = {
    id: accId,
    anahtar,
    ad: String(d?.hesap?.ad ?? eski?.ad ?? ""),
    dogrulandi: !!d?.dogrulandi,
    rol_yol: !!d?.yetki?.rol_yol,
    carpi: !!d?.carpi,
    kozmetik_serbest: !!d?.kozmetik_serbest,
    cizim_serbest: !!d?.cizim_serbest,
  };
  ozetZaman = Date.now();
  return erisim;
}

/** Hesap listesindeki kayıttan yerel güvenlik anahtarını üret. */
function hesapAnahtar(acc: { id: string; uuid?: string; kind?: string; name?: string }): string {
  // Launcher içindeki anahtar üretimi Rust ile aynı: ms:<uuid> / offline:<uuid>
  const tur = acc.kind === "microsoft" ? "ms" : "offline";
  const uuid = acc.uuid || "";
  return uuid ? `${tur}:${uuid}` : `${tur}:${(acc.name || acc.id).toLowerCase()}`;
}

/**
 * Rust/API hata mesajını Türkçe, anlaşılır bir cümleye çevir.
 *
 * A maddesi (kullanıcı şikayeti: "şifresinde sorun var" / hiç mesaj yok):
 * giriş başarısız olunca arayüz ya ham `api_hata 409: parola_yok` metnini
 * gösteriyor ya da hiçbir şey yapmıyordu (Microsoft + şifresiz hesapta
 * sunucu HTTP 200 ile `{dogrulandi:false, neden:"parola_yok"}` dönüyordu).
 * Artık Rust AÇIK hata döndürüyor; bu eşleme bunu kullanıcıya çevirir.
 */
export function hataMesaji(ham: unknown): string {
  const m = String(ham ?? "").replace(/^Error:\s*/, "");
  if (m.startsWith("neden:")) {
    const n = m.slice(6);
    if (n === "parola_yok") {
      return "Bu hesabın şifresi yok — aşağıdan «Şifreni oluştur» ile devam et.";
    }
    if (n === "baglanti_yok") {
      return "Bu hesap henüz Discord'a bağlanmamış. «Kod al» ile doğrulama kodunu alıp Discord'da /bagla yaz.";
    }
    return `Giriş doğrulanamadı (${n}).`;
  }
  if (m.includes("kilit") || m.includes("24 saat"))
    return "Çok fazla hatalı deneme — bu cihaz 24 saat kilitli. Sonra tekrar dene.";
  if (m.includes("eski_parola_sifirla"))
    return "Bu şifre eski bir sürümde oluşturulmuş. «Şifremi unuttum» ile yeni şifre belirle.";
  if (m.includes("bot_kapali"))
    return "Discord botu şu an çevrimdışı — kısa süre sonra tekrar dene.";
  if (m.includes("baglanti_yok"))
    return "Önce hesabını Discord'da /bagla koduyla bağla.";
  if (m.includes("parola_var"))
    return "Bu hesabın şifresi zaten var — giriş yapmayı dene.";
  if (m.includes("parola_yok"))
    return "Bu hesabın şifresi yok — aşağıdan «Şifreni oluştur» ile devam et.";
  if (m.includes("cok_sik"))
    return "Çok sık kod istedin — 1 saat içinde en fazla 5 kez isteyebilirsin.";
  if (m.includes("parola hatali"))
    return "Şifre hatalı — tekrar dene (5 hatalı denemede cihaz 24 saat kilitlenir).";
  if (m.includes("hesap baska bir discord"))
    return "Bu hesap başka bir Discord hesabına bağlı.";
  if (m.includes("kod geçersiz") || m.includes("kod bulunamadi"))
    return "Kod geçersiz — doğru yazdığından ve süresinin dolmadığından emin ol.";
  if (m.includes("kod kullanilmis") || m.includes("kod zaten kullanilmis"))
    return "Bu kod daha önce kullanılmış — yeni kod al.";
  if (m.includes("kod suresi doldu"))
    return "Kodun süresi doldu (10 dakika) — yeni kod al.";
  if (m.includes("hesap bulunamadi"))
    return "Hesap bulunamadı — kullanıcı adını kontrol et.";
  if (m.startsWith("api_kapali") || m.includes("api_kapali"))
    return "Sunucuya ulaşılamıyor — bağlantını kontrol edip tekrar dene.";
  return m || "İşlem olmadı — tekrar dene.";
}

/** Hesap adının başına konan ✕ işareti (doğrulanmamış hesap). */
export function hesapCarpi(accId: string): string {
  const h = ozet[accId];
  if (!h || h.dogrulandi) return "";
  return `<span class="gv-carpi" title="Hesap doğrulanmadı — kozmetik değiştirmek için Ayarlar → Güvenlik">✕</span>`;
}

/** Hesap adı + ✕ (tek yerde kullanılsın). */
export function hesapAdi(acc: { id: string; name: string }): string {
  return `${hesapCarpi(acc.id)}${esc(acc.name || "")}`;
}

/**
 * İstemci tarafı parola türetme.
 * Sunucu bu değeri tuz + pepper ile yeniden türetip ŞİFRELİ saklar; düz
 * parola hiçbir yere yazılmaz. PBKDF2-SHA256, sabit tuz (cihazlar arası
 * aynı sonuç üretmeli), 210k tur.
 */
export async function parolaHash(parola: string): Promise<string> {
  const enc = new TextEncoder();
  const anahtar = await crypto.subtle.importKey("raw", enc.encode(parola), "PBKDF2", false, ["deriveBits"]);
  const bit = await crypto.subtle.deriveBits(
    { name: "PBKDF2", salt: enc.encode("yikimlient-parola-v1"), iterations: 210000, hash: "SHA-256" },
    anahtar,
    256,
  );
  return Array.from(new Uint8Array(bit))
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
}

function esc(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c] as string));
}

function durumSatiri(renk: "ok" | "uyari" | "hata", baslik: string, alt: string): string {
  return `<div class="gv-durum ${renk}">
    <span class="gv-nokta"></span>
    <div><b>${esc(baslik)}</b><small>${esc(alt)}</small></div>
  </div>`;
}

const sifreAlani = (id: string, etiket: string) => `
  <label class="gv-etiket" for="${id}">${etiket}</label>
  <input class="input gv-girdi" id="${id}" type="password" autocomplete="new-password" minlength="8" placeholder="en az 8 karakter" />`;

/** Ayarlar sayfasına gömülen güvenlik kartını çiz ve olayları bağla. */
export async function guvenlikKartiCiz(host: HTMLElement): Promise<void> {
  guvenlikYoklamayiDurdur();
  host.innerHTML = `<div class="card set-card gv-kart"><h3>🛡️ Hesap Doğrulama</h3>
    <p class="set-sub">Durum okunuyor…</p></div>`;

  await guvenlikOzetYukle(true);

  let d: any = null;
  try {
    d = await invoke("cmd_guvenlik_durum");
  } catch {
    d = null;
  }

  if (!d) {
    host.innerHTML = `<div class="card set-card gv-kart">
      <h3>🛡️ Hesap Doğrulama</h3>
      ${durumSatiri("hata", "Güvenlik servisi bu sürümde yok", "Launcher'ı güncelle. Oyun ve mevcut kozmetikler çalışmaya devam eder.")}
    </div>`;
    return;
  }

  const acc = currentAccount();
  const yetki = d.yetki || {};
  const hesapVar = !!d.hesap;
  const carpi = d.carpi ? hesapCarpi(acc?.id || "") : "";

  // ---- Başlık durumu
  let durum = "";
  if (!d.api_acik) {
    durum = durumSatiri(
      "hata",
      "Sunucuya ulaşılamıyor",
      "Bağlantı, şifre oluşturma ve sıfırlama şu an kapalı. Oyun ve mevcut kozmetikler çalışmaya devam eder.",
    );
  } else if (!hesapVar) {
    durum = durumSatiri("uyari", "Önce hesap ekle", "Ayarlar → Hesaplar bölümünden bir hesap ekle.");
  } else if (d.baglandi && d.dogrulandi) {
    durum = durumSatiri(
      "ok",
      "Doğrulandı",
      d.yetki?.rol_yol
        ? "Kendi pelerin/elitranı çizebilir, fotoğraf (HD) ve maske yükleyebilirsin."
        : "Kozmetik ve skin değiştirme açık — kozmetiklerin hesabına bağlıdır.",
    );
  } else if (d.baglandi) {
    durum = durumSatiri("uyari", "Hesap bağlı — bu cihazda giriş yapmadın", "Şifreni gir; kozmetiklerin ve çizme iznin bu cihaza açılsın.");
  } else {
    durum = durumSatiri(
      "uyari",
      "Hesap doğrulanmadı",
      "Oynayabilirsin; kozmetik değiştirmek için aşağıdaki kodu Discord'daki bota /bagla ile yaz.",
    );
  }

  // ---- Gövde: duruma göre adımlar
  let govde = "";

  if (d.api_acik && hesapVar && !d.baglandi) {
    // İLK KURULUMUN Asıl ADIMI: kod YOKSA doğrulama hiç mümkün değil
    // (bot `/bagla KOD` ister). Bu yüzden bu blok her zaman görünür;
    // kullanıcı "Kod al" demeden akış ilerlemez.
    govde += `
      <div class="gv-adim">
        <div class="gv-adim-bas"><span class="gv-no">1</span><b>Discord'da doğrula — 8 haneli kodu al</b></div>
        <p class="gv-mini">
          Doğrulama Discord botu üzerinden yapılır. <b>Kod al</b>'a bas, çıkan 8 karakterlik
          kodu Discord sunucusundaki bot komut kanalına (ya da botun özel mesajına) tek
          başına şöyle yaz: <code>/bagla KOD</code>. Bot kodu onaylayınca buradaki bağlantı
          kendiliğinden tazelenir.
        </p>
        <div class="gv-kod-satir">
          <div class="gv-kod" id="gv-kod">···</div>
          <button class="btn primary sm" id="gv-kod-al">Kod al</button>
          <button class="btn ghost sm" id="gv-kopyala" hidden title="Kodu kopyala">Kopyala</button>
          <button class="btn ghost sm" id="gv-kontrol">Kontrol et</button>
        </div>
        <p class="gv-mini" id="gv-kod-alt">Kod 10 dakika geçerlidir; süresi dolarsa yeni kod al.</p>
        <p class="gv-mini">
          Kod onaylanınca bu kart kendiliğinden gelecek adıma geçer: <b>önce şifreni
          oluştur</b>, sonraki girişlerde ise e-posta/kullanıcı adı yerine bu cihazdaki
          hesabı ve şifreni kullan.
        </p>
      </div>`;
    // Botu görünmüyorsa kod onaylanamaz — kullanıcı neden ilerlemediğini görsün
    // ("botlar aktif" denilen ortamda yine de kapalı kaldığı oluyor: worker'ın
    //  /api/ping kalp atışı durmuşsa "Sunucu: kapalı" yazar).
    if (d.bot_acik === false) {
      govde += `
      <div class="gv-durum uyari" style="margin-top:8px">
        <span class="gv-nokta"></span>
        <div><b>Discord botu şu an çevrimdışı</b><small>Kodu alabilirsin ama onaylanamaz; bot açılınca «Kontrol et» ile devam et. Bu sırada oyun ve mevcut kozmetikler çalışmaya devam eder.</small></div>
      </div>`;
    }
  }

  if (d.api_acik && hesapVar && d.baglandi && !d.dogrulandi) {
    // 3) İLK KEZ: Discord kodu doğrulandı, şifre henüz YOK → doğrudan
    //    "şifreni oluştur" adımı açılır (kullanıcı "Giriş yap"a takılmaz).
    //    ŞİFRE VARSA: giriş adımı birincil; oluşturma ikinci planda kalır.
    const ilkKez = d.sifre_var === false;
    const girisBlok = `
      <div class="gv-adim" id="gv-giris-blok" ${ilkKez ? "hidden" : ""}>
        <div class="gv-adim-bas"><span class="gv-no">${ilkKez ? "4" : "3"}</span><b>Giriş yap</b></div>
        <p class="gv-mini">Hesabının şifresini gir — kozmetiklerin ve çizme iznin bu cihaza açılır. Şifre her cihazda aynıdır.</p>
        <div class="gv-izgara">
          ${sifreAlani("gv-giris-sifre", "Şifre")}
        </div>
        <div class="gv-alt-satir">
          <button class="btn primary" id="gv-giris">Giriş yap</button>
          <button class="btn ghost sm" id="gv-olustur-ac">Hesabımın şifresi yok</button>
        </div>
      </div>`;
    const olusturBlok = `
      <div class="gv-adim" id="gv-olustur-blok" ${ilkKez ? "" : "hidden"}>
        <div class="gv-adim-bas"><span class="gv-no">${ilkKez ? "3" : "4"}</span><b>Şifreni oluştur</b></div>
        <p class="gv-mini">${ilkKez
          ? "Discord kodunu doğruladın. Şimdi bu hesap için bir şifre oluştur — sonraki girişlerde bunu kullanacaksın."
          : "Bu şifre hesabını korur; her cihazda aynı şifreyle doğrulanırsın."}</p>
        <div class="gv-izgara">
          ${sifreAlani("gv-p1", "Yeni şifre")}
          ${sifreAlani("gv-p2", "Yeni şifre (tekrar)")}
        </div>
        <div class="gv-alt-satir">
          <button class="btn primary" id="gv-parola-kur">Şifreyi oluştur</button>
          ${ilkKez ? '<button class="btn ghost sm" id="gv-giris-ac">Şifrem zaten var</button>' : ""}
        </div>
        <p class="gv-mini">Şimdi oluşturmazsan oyun açılır; kozmetikler kilitli kalır.</p>
      </div>`;
    govde += ilkKez ? olusturBlok + girisBlok : girisBlok + olusturBlok;
  }

  // A maddesi: "Şifremi unuttum" YALNIZ doğrulanmış hesapta değil, bağlantı
  // kurulmuş HER durumda görünsün — ilk kez indiren kullanıcı şifresini
  // unuttuğunda / hatalı girdiğinde başka çıkışı olmasın.
  if (d.api_acik && hesapVar && (d.baglandi || d.dogrulandi)) {
    govde += `
      <div class="gv-alt-satir" style="margin-top:4px">
        <button class="btn ghost sm" id="gv-unuttum" title="Discord botundan tek seferlik kod alıp yeni şifre belirle">Şifremi unuttum</button>
      </div>`;
  }

  if (!d.api_acik) {
    govde += `<div class="gv-alt-satir"><button class="btn ghost sm" id="gv-yenile">Yeniden dene</button></div>`;
  }

  host.innerHTML = `<div class="card set-card gv-kart">
    <h3>🛡️ Hesap Doğrulama</h3>
    <p class="set-sub">Hesabını Discord'daki <code>/bagla</code> koduyla doğrula; kozmetiklerin hesabına bağlı kalır, cihaz değiştirince kaybolmaz.</p>
    ${carpi ? `<div class="gv-uyari-satir">${carpi}<span>Bu hesap doğrulanmadı — adının başında ✕ görünür.</span></div>` : ""}
    ${durum}
    ${govde}
    <div class="gv-alt-bilgi">
      <span>${d.bot_acik ? "Sunucu: çevrimiçi" : "Sunucu: kapalı (oyun çalışır)"}</span>
      <span>${d.cihaz_hazir ? "Cihaz imzası: hazır" : "Cihaz imzası: yok"}</span>
    </div>
  </div>`;

  // ---- Olaylar
  // Hesap bağlantısını kendiliğinden yokla: Discord'da /bagla KOD yazılınca
  // bağlantı gelir, kart yeniden çizilir ve şifre adımı açılır.
  // Sayfadan çıkıldıysa kart DOM'dan düşer; yoklama kendini durdurur.
  if (d.api_acik && hesapVar && !d.baglandi && !yoklama) {
    yoklama = setInterval(() => {
      if (!host.isConnected || !document.body.contains(host)) {
        guvenlikYoklamayiDurdur();
        return;
      }
      if (document.hidden) return; // arka planda istek atma
      void baglantiKontrol(true);
      // ISTEK TASARRUFU: eskiden 3 sn'ydi; her tur 2 API cagrisi (durum +
      // baglama/durum) demekti. 10 sn baglanti geri bildirimini korur,
      // gunluk istegi ~3 kat azaltir.
    }, 10_000);
  }

  const baglantiKontrol = async (sessiz = false): Promise<boolean> => {
    try {
      const v = (await invoke("cmd_guvenlik_baglama_durum")) as { baglandi?: boolean };
      if (v?.baglandi) {
        guvenlikYoklamayiDurdur();
        // B maddesi: kod onaylandı → ✕ işareti ve hesap listesi ANINDA
        // güncellenir, sayfa yeniden çizmeye gerek kalmaz.
        await guvenlikAnindaYansit();
        await guvenlikKartiCiz(host);
        return true;
      }
      if (!sessiz) toast("Bağlantı yok — Discord'da /bagla <kodu> yazdın mı? Kod almadıysan önce «Kod al».", "err");
    } catch (e) {
      if (!sessiz) toast(`Kontrol edilemedi: ${String(e).replace(/^Error:\s*/, "")}`, "err");
    }
    return false;
  };

  // ---- KOD AL (Discord /bagla) ----
  const kodEl = (): HTMLElement | null => host.querySelector<HTMLElement>("#gv-kod");
  const altEl = (): HTMLElement | null => host.querySelector<HTMLElement>("#gv-kod-alt");

  host.querySelector("#gv-kod-al")?.addEventListener("click", async () => {
    const btn = host.querySelector<HTMLButtonElement>("#gv-kod-al");
    if (btn) btn.disabled = true;
    try {
      const v = (await invoke("cmd_guvenlik_baglama_kod")) as { kod?: string; kalan_sn?: number };
      const kod = v.kod || "";
      if (kodEl()) kodEl()!.textContent = kod || "?";
      if (altEl()) {
        altEl()!.textContent = kod
          ? `Discord'da bota şunu yaz: /bagla ${kod} · ${Math.ceil((v.kalan_sn || 600) / 60)} dk geçerli`
          : "Kod alınamadı — sunucuya ulaşılamadı olabilir. Tekrar dene.";
      }
      const kopyala = host.querySelector<HTMLButtonElement>("#gv-kopyala");
      if (kopyala) {
        kopyala.hidden = !kod;
        kopyala.onclick = async () => {
          if (!kod) return;
          try {
            await navigator.clipboard.writeText(kod);
            const eskiYazi = kopyala.textContent;
            kopyala.textContent = "Kopyalandı ✓";
            setTimeout(() => {
              kopyala.textContent = eskiYazi;
            }, 1600);
          } catch {
            // pano kapalıysa elle seçebilsin diye kodu seçili göster
            const secim = window.getSelection();
            const aralik = document.createRange();
            aralik.selectNodeContents(host.querySelector("#gv-kod")!);
            secim?.removeAllRanges();
            secim?.addRange(aralik);
            toast("Pano kapalı — kodu elle seçip kopyala", "err");
          }
        };
      }
      if (kod) toast("Kod alındı — Discord'da /bagla <kod> yaz", "ok");
      // Kod alındıktan sonra bağlantıyı 3 sn'de bir yokla. Önceki (10 sn'lik)
      // yoklama varsa kapatıp hızlı aralıkla yeniden kur.
      if (kod) {
        guvenlikYoklamayiDurdur();
        yoklama = setInterval(() => {
          if (!host.isConnected || !document.body.contains(host)) {
            guvenlikYoklamayiDurdur();
            return;
          }
          if (document.hidden) return; // arka planda istek atma
          void baglantiKontrol(true);
        }, 3000);
      }
    } catch (e) {
      toast(`Kod alınamadı: ${String(e).replace(/^Error:\s*/, "")}`, "err");
    } finally {
      if (btn) btn.disabled = false;
    }
  });
  host.querySelector("#gv-kontrol")?.addEventListener("click", () => void baglantiKontrol(false));

  // ---- Şifreyle GİRİŞ (birincil yol) ----
  const girisYap = async (): Promise<void> => {
    const sifre = host.querySelector<HTMLInputElement>("#gv-giris-sifre")?.value || "";
    if (sifre.length < 8) return toast("Şifreni gir (en az 8 karakter)", "err");
    const btn = host.querySelector<HTMLButtonElement>("#gv-giris");
    if (btn) btn.disabled = true;
    try {
      const h = await parolaHash(sifre);
      const v = (await invoke("cmd_guvenlik_giris", { parolaHash: h })) as { dogrulandi?: boolean };
      // B maddesi: düğmeyi HER durumda geri aç (eski kodda hata yutulunca
      // düğme kilitli kalıyordu — "giriş düğmesi dondu" şikayeti).
      if (btn) btn.disabled = false;
      if (v?.dogrulandi) {
        // ✕ işareti ve sol ray ANINDA güncellenir — menü değiştirmeye gerek yok.
        await guvenlikAnindaYansit();
        toast("Giriş yapıldı ✓ kozmetikler açıldı");
        await guvenlikKartiCiz(host);
        return;
      }
      // Sunucu 200 döndürdü ama giriş onaylanmadı: Rust bunu artık `neden:`
      // önekli hata olarak fırlatıyor; yine de gövdeyi kontrol et.
      const neden = (v as { neden?: string })?.neden || "dogrulanamadi";
      if (neden === "parola_yok") sifreYokOlarakDevam();
      else toast(hataMesaji(`neden:${neden}`), "err");
    } catch (e) {
      if (btn) btn.disabled = false;
      const mesaj = hataMesaji(e);
      // Tauri, Rust `Err(String)` değerini düz metin reddi olarak iletir;
      // `e instanceof Error` bu yüzden hep false kalıyordu. Metni normalize et.
      const ham = String(e ?? "").replace(/^Error:\s*/, "");
      const blok = host.querySelector<HTMLElement>("#gv-olustur-blok");
      // Hesabın şifresi yok → doğrudan oluşturma bloğunu aç.
      if (ham.includes("parola_yok")) {
        if (blok) blok.hidden = false;
        toast(mesaj, "err");
        return;
      }
      // Eski sürümde oluşturulmuş şifre: sıfırlamaya yönlendir.
      if (ham.includes("eski_parola_sifirla")) {
        sifirlaModalAc(host);
        toast(mesaj, "err");
        return;
      }
      toast(mesaj, "err");
    }
  };
  // Şifresi olmayan hesapta kullanıcıyı doğrudan oluşturma adımına al.
  const sifreYokOlarakDevam = (): void => {
    const blok = host.querySelector<HTMLElement>("#gv-olustur-blok");
    if (blok) blok.hidden = false;
    const giris = host.querySelector<HTMLElement>("#gv-giris-blok");
    if (giris) giris.hidden = true;
    toast("Bu hesabın şifresi yok — aşağıdan oluşturabilirsin.", "err");
  };
  host.querySelector("#gv-giris")?.addEventListener("click", () => void girisYap());
  host.querySelector<HTMLInputElement>("#gv-giris-sifre")?.addEventListener("keydown", (e) => {
    if ((e as KeyboardEvent).key === "Enter") void girisYap();
  });
  host.querySelector("#gv-olustur-ac")?.addEventListener("click", () => {
    const blok = host.querySelector<HTMLElement>("#gv-olustur-blok");
    if (blok) blok.hidden = false;
  });
  host.querySelector("#gv-giris-ac")?.addEventListener("click", () => {
    const blok = host.querySelector<HTMLElement>("#gv-giris-blok");
    if (blok) blok.hidden = false;
  });

  host.querySelector("#gv-parola-kur")?.addEventListener("click", async () => {
    const p1 = host.querySelector<HTMLInputElement>("#gv-p1")?.value || "";
    const p2 = host.querySelector<HTMLInputElement>("#gv-p2")?.value || "";
    if (p1.length < 8) return toast("Şifre en az 8 karakter olmalı", "err");
    if (p1 !== p2) return toast("Şifreler eşleşmiyor", "err");
    const btn = host.querySelector<HTMLButtonElement>("#gv-parola-kur");
    if (btn) btn.disabled = true;
    try {
      const h = await parolaHash(p1);
      await invoke("cmd_guvenlik_parola_kur", { parolaHash: h });
      // Hemen giriş yap → 7 günlük yetki belgesi yazılsın.
      await invoke("cmd_guvenlik_giris", { parolaHash: h });
      toast("Şifre oluşturuldu ✓ kozmetikler açıldı");
      // B maddesi: ✕ işareti ve oyun içi durum ANINDA güncellenir.
      await guvenlikAnindaYansit();
      await guvenlikKartiCiz(host);
    } catch (e) {
      if (btn) btn.disabled = false;
      const m = String(e);
      if (m.includes("parola_var")) {
        // Şifre zaten VAR (başka cihazda oluşturulmuş): "unuttum"a yollama,
        // DOĞRUDAN giriş ekranına dön.
        const blok = host.querySelector<HTMLElement>("#gv-olustur-blok");
        if (blok) blok.hidden = true;
        const giris = host.querySelector<HTMLElement>("#gv-giris-blok");
        if (giris) giris.hidden = false;
        toast("Bu hesabın şifresi zaten var — yukarıdan giriş yap.", "err");
      } else {
        toast(hataMesaji(e), "err");
      }
    }
  });

  host.querySelector("#gv-unuttum")?.addEventListener("click", () => sifirlaModalAc(host));
  host.querySelector("#gv-yenile")?.addEventListener("click", () => void guvenlikKartiCiz(host));
}

/**
 * "Şifremi unuttum" — GÜVENLİ akış (2 adım).
 *
 *   1) Kod iste     → Discord botuna `/sifirla <kullanıcı adı>` yazılır.
 *      Bot kodu hesabın BAĞLI OLDUĞU Discord kullanıcısına DM'le iletir
 *      (başka birine gitmez). Kod tek seferlik + 10 dakika geçerli.
 *   2) Kodu doğrula → kod + yeni şifre + tekrar → sunucu şifreyi değiştirir.
 *
 * GÜVENLİK NOTLARI:
 *   • Kod asla launcher ekranında GÖSTERİLMEZ — kullanıcı DM'den okur.
 *   • İstek hız sınırı: 1 saatte en fazla 5 kod (sunucu tarafında).
 *   • Cihaz kilidi (5 hatalı deneme → 24 saat) sıfırlamada da korunur.
 *   • Hesabın Discord'a bağlı olması ŞART; bağlı değilse açık hata.
 *   • Mesajlar HESABIN VAR OLUP OLMADIĞINI ifşa etmez.
 */
function sifirlaModalAc(host: HTMLElement): void {
  const acc = currentAccount();
  const m = openModal(`
    <h2>Şifremi unuttum</h2>
    <div class="sub">Discord botundan tek seferlik sıfırlama kodu al, sonra buraya yaz.</div>
    <div style="display:flex; flex-direction:column; gap:12px; margin-top:14px">
      <div class="gv-durum uyari" id="gv-sif-adim1">
        <span class="gv-nokta"></span>
        <div><b>1. Kodu Discord'dan al</b><small>Discord'da bot komut kanalına aşağıdaki komutu yaz; bot kodu <b>hesabına bağlı olan</b> kullanıcıya özel mesajla gönderir. Kod 10 dakika geçerlidir ve <b>tek seferliktir</b>. Kodu aldıktan sonra "Devam et"e bas.</small></div>
      </div>
      <p class="gv-mini" id="gv-sif-komut">Discord'da bot komut kanalına şunu yaz:<br /><code>/sifirla ${acc?.name ? esc(acc.name) : "kullaniciadin"}</code></p>
      <div class="gv-alt-satir">
        <button class="btn ghost" id="gv-sif-iptal">Vazgeç</button>
        <button class="btn primary" id="gv-sif-kod-al">Devam et</button>
      </div>
      <hr style="border:none; border-top:1px solid var(--line); margin:4px 0" />
      <div class="gv-durum" id="gv-sif-adim2" hidden>
        <span class="gv-nokta"></span>
        <div><b>2. Kodu ve yeni şifreni gir</b><small>DM'den gelen kodu aşağıya yapıştır.</small></div>
      </div>
      <div id="gv-sif-govde" hidden>
        <div>
          <label class="gv-etiket" for="gv-sif-kod">Kod</label>
          <input class="input gv-girdi" id="gv-sif-kod" placeholder="8 karakter" maxlength="12" style="text-transform:uppercase" autocomplete="one-time-code" />
        </div>
        ${sifreAlani("gv-sif-p1", "Yeni şifre")}
        ${sifreAlani("gv-sif-p2", "Yeni şifre (tekrar)")}
        <div class="gv-alt-satir">
          <button class="btn primary" id="gv-sif-tamam">Şifreyi değiştir</button>
        </div>
      </div>
      <p class="gv-mini">Güvenlik: 5 hatalı denemede bu cihazda hesap 24 saat kilitlenir. Kodu kimseyle paylaşma.</p>
    </div>
  `);

  // ---- adım 1: kodu hazırla (bot DM'i tetiklenir) ----
  const kodAlBtn = m.root.querySelector<HTMLButtonElement>("#gv-sif-kod-al");
  const adim2 = (): void => {
    m.root.querySelector<HTMLElement>("#gv-sif-govde")!.hidden = false;
    m.root.querySelector<HTMLElement>("#gv-sif-adim2")!.hidden = false;
    if (kodAlBtn) {
      kodAlBtn.textContent = "Tekrar dene";
      kodAlBtn.disabled = false;
    }
    m.root.querySelector<HTMLInputElement>("#gv-sif-kod")?.focus();
  };
  m.root.querySelector("#gv-sif-iptal")?.addEventListener("click", () => m.close());
  kodAlBtn?.addEventListener("click", async () => {
    if (kodAlBtn) kodAlBtn.disabled = true;
    try {
      await invoke("cmd_guvenlik_sifirla_istek");
      toast("Discord'da /sifirla yazıp DM'e gelen kodu aşağıya yapıştır.", "ok");
      adim2();
    } catch (e) {
      toast(hataMesaji(e), "err");
      if (kodAlBtn) kodAlBtn.disabled = false;
    }
  });

  // ---- adım 2: kod + yeni şifre ----
  m.root.querySelector("#gv-sif-tamam")?.addEventListener("click", async () => {
    const kod = (m.root.querySelector<HTMLInputElement>("#gv-sif-kod")?.value || "").trim().toUpperCase();
    const p1 = m.root.querySelector<HTMLInputElement>("#gv-sif-p1")?.value || "";
    const p2 = m.root.querySelector<HTMLInputElement>("#gv-sif-p2")?.value || "";
    if (!kod) return toast("Kodu gir", "err");
    if (p1.length < 8) return toast("Şifre en az 8 karakter olmalı", "err");
    if (p1 !== p2) return toast("Şifreler eşleşmiyor", "err");
    const btn = m.root.querySelector<HTMLButtonElement>("#gv-sif-tamam");
    if (btn) btn.disabled = true;
    try {
      const h = await parolaHash(p1);
      await invoke("cmd_guvenlik_sifirla", { kod, parolaHash: h });
      // Yeni şifreyle hemen giriş yap → 7 günlük yetki yazılsın, ✕ kalkar.
      await invoke("cmd_guvenlik_giris", { parolaHash: h });
      toast("Şifre değiştirildi ✓ kozmetikler açıldı");
      m.close();
      await guvenlikAnindaYansit();
      await guvenlikKartiCiz(host);
    } catch (e) {
      if (btn) btn.disabled = false;
      const mesaj = hataMesaji(e);
      const ham = String(e ?? "").replace(/^Error:\s*/, "");
      // Kod hatalı/geçersizse kullanıcı yeni kod alsın.
      if (ham.includes("kod") || ham.includes("kilit")) {
        toast(mesaj + " Yeni kod için Discord'da /sifirla yaz.", "err");
        return;
      }
      // Giriş adımı ayrıca başarısız olabilir (ör. bağlantı yok): şifre
      // değişmiş olabilir; durumu tazeleyip kullanıcıya yol gösterelim.
      toast(mesaj, "err");
      await guvenlikAnindaYansit();
    }
  });
}
/** Hesap durumunu tek satırda özetle (onboarding vb.). */
export function hesapDurumMetni(accId: string): string {
  const h = ozet[accId];
  if (!h) return "durum bilinmiyor";
  if (h.dogrulandi) return h.rol_yol ? "doğrulandı · çizim izni açık" : "doğrulandı";
  return "doğrulanmadı";
}

/** Onboarding/oturum açma sonrası özeti tazele (state.accounts hazırsa). */
export async function hesapDurumlariTazele(): Promise<void> {
  if (!state.accounts?.length) return;
  await guvenlikOzetYukle(true);
}
