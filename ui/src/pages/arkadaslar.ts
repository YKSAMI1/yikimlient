import { icon, invoke } from "../main";

/** HTML kaçışı — sunucudan/oyunculardan gelen tüm metinler innerHTML'e basılmadan önce geçirilir. */
const kacis = (s: unknown): string =>
  String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");

interface IletisimDurumu {
  acik: boolean;
  neden?: string;
  ad?: string;
  /** Sunucudaki kendi UUID'miz (Social v2 /social/snapshot). */
  aktif?: string;
  arkadaslar?: Array<{
    uuid: string;
    ad: string;
    cevrimici?: boolean;
    okunmamis?: boolean;
    /** Son DM ozeti (launcher'da sifre cozulmez, oldugu gibi gosterilir). */
    son?: string;
  }>;
  bekleyenler?: Array<{ uuid: string; ad: string }>;
  /** Parti davetleri (gelen). */
  davetler?: Array<{ parti?: string; kod?: string; gonderen?: string; gonderenAd?: string; liderAd?: string }>;
  /** Grup davetleri (gelen). */
  grupDavetleri?: Array<{ grup?: string; ad?: string; kod?: string; gonderenAd?: string }>;
  grupSayisi?: number;
  parti?: {
    var?: boolean;
    parti?: string;
    kod?: string;
    liderMi?: boolean;
    dunyaAdres?: string;
    uyeler?: unknown[];
    davetler?: unknown[];
  };
  grup?: { gruplar?: Array<{ id: string; ad: string }>; secili?: string; kanalSecili?: string };
}

/**
 * ARKADASLAR sayfasi (launcher) — kullanici istegi 2026-12-12:
 * launcher'da kimlerin cevrimici oldugu gorunsun.
 *
 * Veri kaynagi TEK cagri: `GET /social/snapshot` (Worker, Social v2).
 * Eskiden uc ayri uc cagriliyordu (`/api/iletisim/arkadaslar`, `?bekleyen=1`,
 * `/api/iletisim/parti-davetler`); son uc Worker'da HIC YOKTU (404) — kaldirildi.
 *
 * `cevrimici` alani sunucuda `presence_oyuncu` (son 5 dk) uzerinden hesaplanir.
 * Mesaj govdeleri E2E sifreli: launcher'da anahtar olmadigi icin `son` alani
 * yalniz "son mesaj var" ozeti olarak gosterilir, icerik cozulmez.
 */
export function renderArkadaslar(root: HTMLElement): void {
  root.classList.add("arkadaslar-page");
  root.innerHTML = `
    <div class="page-wrap">
      <div class="page-header anim-fade-up">
        <h1>Arkadaşlar</h1>
        <p>Çevrimiçi arkadaşlarını burada gör; oyun içindeki sosyal ekrandan (M) da aynı listeye ulaşırsın.</p>
      </div>
      <div id="yikim-arkadaslar"><div class="spinner" style="margin:40px auto"></div></div>
    </div>
  `;
  yukle(root);

  // Sayfa açıkken 15 saniyede bir tazele: çevrimiçi durumu güncel kalsın.
  const sayac = window.setInterval(() => {
    if (!document.body.contains(root)) {
      window.clearInterval(sayac);
      return;
    }
    yukle(root, true);
  }, 15_000);
}

function kisiSatiri(
  k: { uuid: string; ad: string; okunmamis?: boolean; son?: string },
  online: boolean,
  alt: string
): string {
  return `
    <div class="card anim-fade-up" style="display:flex;align-items:center;gap:12px;padding:12px 16px;margin-bottom:10px">
      <span style="width:9px;height:9px;border-radius:50%;background:${online ? "var(--ok, #4ade80)" : "var(--text-faint)"};box-shadow:${online ? "0 0 8px var(--ok, #4ade80)" : "none"}"></span>
      <div style="flex:1;min-width:0">
        <b style="font-size:14px">${kacis(k.ad || "Oyuncu")}</b>
        <div style="font-size:12px;color:var(--text-dim)">${kacis(alt) || (online ? "Çevrimiçi" : "Çevrimdışı")}</div>
      </div>
      <span class="chip" style="font-size:11px">${online ? "Çevrimiçi" : "Çevrimdışı"}</span>
      ${k.okunmamis
        ? `<span class="chip" style="font-size:11px;background:var(--warn, #fbbf24);color:#3b2a00" title="Okunmamış mesaj var">Okunmamış</span>
           <span style="width:8px;height:8px;border-radius:50%;background:var(--warn, #fbbf24);box-shadow:0 0 6px var(--warn, #fbbf24)" title="Okunmamış mesaj var"></span>`
        : ""}
    </div>`;
}

/** Arkadasin alt satiri: okunmamis ise vurgulu, degilse son mesaj ozeti. */
function arkadasAlt(k: { okunmamis?: boolean; son?: string }): string {
  if (k.okunmamis) {
    const son = ozet(k.son);
    return son ? `Okunmamış mesaj — ${son}` : "Okunmamış mesaj";
  }
  return ozet(k.son) || (k.son ? "Son mesaj" : "");
}

/** Son mesaj ozetini kirp (launcher icerigi cozmez, uzun metin tasmasi). */
function ozet(son?: string): string {
  if (!son) return "";
  return `Son mesaj: ${kacis(son)}`;
}

async function yukle(root: HTMLElement, sessiz = false): Promise<void> {
  const host = root.querySelector("#yikim-arkadaslar") as HTMLElement | null;
  if (!host) return;
  let durum: IletisimDurumu;
  try {
    durum = (await invoke("cmd_iletisim_durum")) as IletisimDurumu;
  } catch {
    if (!sessiz) {
      host.innerHTML = `
        <div class="card anim-fade-up" style="text-align:center;padding:40px 24px">
          <div style="margin-bottom:10px">${icon("user")}</div>
          <h3>Arkadaş listesi alınamadı</h3>
          <p>Launcher'a giriş yaptığından ve Ayarlar → İletişim adresinin doğru olduğundan emin ol.</p>
        </div>`;
    }
    return;
  }
  if (!durum.acik) {
    host.innerHTML = `
      <div class="card anim-fade-up" style="text-align:center;padding:40px 24px">
        <div style="margin-bottom:10px">${icon("user")}</div>
        <h3>İletişim kapalı</h3>
        <p>${kacis(durum.neden || "Ayarlar → İletişim'den adresi ayarla, launcher'da hesabına giriş yap.")}</p>
      </div>`;
    return;
  }
  const arkadaslar = durum.arkadaslar || [];
  const bekleyenler = durum.bekleyenler || [];
  const davetler = durum.davetler || [];
  const grupDavetleri = durum.grupDavetleri || [];
  const grupSayisi = durum.grupSayisi ?? durum.grup?.gruplar?.length ?? 0;
  const uyeSayisi = Array.isArray(durum.parti?.uyeler) ? durum.parti!.uyeler!.length : 0;
  const cevrimiciSayi = arkadaslar.filter((a) => a.cevrimici).length;
  const parcalar: string[] = [];
  parcalar.push(`
    <div class="card anim-fade-up" style="display:flex;gap:18px;padding:14px 18px;margin-bottom:14px;flex-wrap:wrap">
      <div><b style="font-size:22px">${arkadaslar.length}</b><div style="font-size:12px;color:var(--text-dim)">arkadaş</div></div>
      <div><b style="font-size:22px;color:var(--ok, #4ade80)">${cevrimiciSayi}</b><div style="font-size:12px;color:var(--text-dim)">çevrimiçi</div></div>
      <div><b style="font-size:22px">${bekleyenler.length}</b><div style="font-size:12px;color:var(--text-dim)">bekleyen istek</div></div>
      <div><b style="font-size:22px">${davetler.length}</b><div style="font-size:12px;color:var(--text-dim)">parti daveti</div></div>
      <div><b style="font-size:22px">${grupSayisi}</b><div style="font-size:12px;color:var(--text-dim)">grup</div></div>
    </div>`);
  parcalar.push(`<h3 style="margin:6px 0 10px">Çevrimiçi</h3>`);
  const online = arkadaslar.filter((a) => a.cevrimici);
  if (online.length) {
    for (const k of online) parcalar.push(kisiSatiri(k, true, arkadasAlt(k)));
  } else {
    parcalar.push(`<div class="card" style="padding:18px;margin-bottom:12px;color:var(--text-dim);font-size:13px">Şu anda çevrimiçi arkadaşın yok.</div>`);
  }
  const offline = arkadaslar.filter((a) => !a.cevrimici);
  if (offline.length) {
    parcalar.push(`<h3 style="margin:14px 0 10px">Diğer arkadaşlar</h3>`);
    for (const k of offline) parcalar.push(kisiSatiri(k, false, arkadasAlt(k)));
  }
  if (bekleyenler.length) {
    parcalar.push(`<h3 style="margin:14px 0 10px">Bekleyen istekler</h3>`);
    for (const k of bekleyenler) {
      parcalar.push(`<div class="card" style="padding:10px 16px;margin-bottom:8px;font-size:13px">${kacis(k.ad || "Oyuncu")} <span style="color:var(--text-dim)">— oyun içinde kabul edebilirsin</span></div>`);
    }
  }
  if (durum.parti?.var) {
    parcalar.push(`<h3 style="margin:14px 0 10px">Parti</h3>`);
    parcalar.push(`<div class="card" style="padding:12px 16px;margin-bottom:8px;font-size:13px;display:flex;gap:14px;flex-wrap:wrap;align-items:center">
      <span>Parti kodu: <b>${kacis(durum.parti.kod || "—")}</b></span>
      <span style="color:var(--text-dim)">${uyeSayisi} üye</span>
      ${durum.parti.dunyaAdres ? `<span style="color:var(--text-dim)">Dünya: ${kacis(durum.parti.dunyaAdres)}</span>` : ""}
      <span style="color:var(--text-dim)">— oyun içinde yönetebilirsin</span>
    </div>`);
  }
  if (davetler.length) {
    parcalar.push(`<h3 style="margin:14px 0 10px">Parti davetleri</h3>`);
    for (const d of davetler) {
      parcalar.push(`<div class="card" style="padding:10px 16px;margin-bottom:8px;font-size:13px">
        ${kacis(d.gonderenAd || d.liderAd || "Bir oyuncu")} partisine davet etti <b>${kacis(d.kod || "")}</b>
        <span style="color:var(--text-dim)">— oyun içinde kabul edebilirsin</span></div>`);
    }
  }
  if (grupDavetleri.length) {
    parcalar.push(`<h3 style="margin:14px 0 10px">Grup davetleri</h3>`);
    for (const d of grupDavetleri) {
      parcalar.push(`<div class="card" style="padding:10px 16px;margin-bottom:8px;font-size:13px">
        ${kacis(d.gonderenAd || "Bir oyuncu")} seni <b>${kacis(d.ad || "gruba")}</b> davet etti <b>${kacis(d.kod || "")}</b>
        <span style="color:var(--text-dim)">— oyun içinde kabul edebilirsin</span></div>`);
    }
  }
  host.innerHTML = parcalar.join("");
}