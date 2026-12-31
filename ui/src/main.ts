import "./theme.css";
import "./app.css";
import "./pages.css";
import "./explore.css";
import "./system-ui.css";
import "./world-afis.css";
import "./world-layouts.css";
import "./world-extra.css";
import "./world-modern.css";
import "./radius.css";
import "./perf.css";
import "@fontsource/pixelify-sans/400.css";
import "@fontsource/pixelify-sans/700.css";
import "@fontsource/pixelify-sans/latin-ext-400.css";
import "@fontsource/pixelify-sans/latin-ext-700.css";
import { registerPages } from "./pages";
import { bildirimAcKapa, bildirimEkle, bildirimKutuBaslat, bildirimZilIlkDurum } from "./bildirim";
import { startDropWatcher } from "./drop";
import { maybeStartTour } from "./tour";
import {
  guvenlikCanliDinleyici,
  guvenlikOzetYukle,
  hesapCarpi,
  parolaHash,
  rolYoklamayiBaslat,
} from "./guvenlik";
import { applyFx } from "./fx";
import { applyCursor } from "./cursor";
import { WINDOW_CONTROLS, icon, ICONS } from "./icons";
import { cascadeText, enterRows, enterStage, exitStage, switchPress } from "./motion";
export { icon };
export { switchPress, enterStage };

// ---------- Tauri API (global window.__TAURI__ üzerinden, withGlobalTauri) ----------
declare global {
  interface Window {
    __TAURI__: any;
    __TAURI_INTERNALS__: any;
  }
}

const T = window.__TAURI__;
const core = T.core;
const ev = T.event;

export const invoke = (cmd: string, args: Record<string, unknown> = {}) =>
  core.invoke(cmd, args);
/// Yerel dosyayı webview'de gösterilecek URL'ye çevir (asset protocol)
export const fileSrc = (path: string): string =>
  (window.__TAURI_INTERNALS__ as any).convertFileSrc(path);
export const listen = (event: string, handler: (e: any) => void) =>
  ev.listen(event, handler);

/// Kırık görsel fallback'i: img yerine aynı boyutlu SVG ikon koy.
/// Kullanım: <img onerror="window.__iconFallback && window.__iconFallback(this,'pc-icon ph','puzzle')">
(window as any).__iconFallback = (img: HTMLImageElement, cls: string, name: string) => {
  const span = document.createElement("span");
  span.className = cls;
  span.innerHTML = ICONS[name] || ICONS.info;
  img.replaceWith(span);
};

// Plugin JS'leri global bundle'da gelmez → doğrudan komut çağırıyoruz.
export const openExternal = (url: string): Promise<void> =>
  invoke("plugin:opener|open_url", { url });
export const openPath = (path: string): Promise<void> =>
  invoke("plugin:opener|open_path", { path });

// ---------- Durum ----------
export interface YikimState {
  config: any;
  accounts: { id: string; name: string; kind: string; uuid: string }[];
  instances: any[];
  featured_versions: string[];
  /// İndirilebilen tüm Minecraft sürümleri (Keşfet sürüm süzgeci).
  all_versions: string[];
  /// Yalnız stabil (release) sürümler, yeni → eski.
  release_versions: string[];
  /// snapshot + old_beta + old_alpha (yeni → eski).
  snapshot_versions: string[];
  curseforge: boolean;
  sys: any;
}

export const state: YikimState = {
  config: null,
  accounts: [],
  instances: [],
  featured_versions: [],
  all_versions: [],
  release_versions: [],
  snapshot_versions: [],
  curseforge: false,
  sys: null,
};

export async function refreshState(rerender = false): Promise<void> {  const s = await invoke("cmd_get_state");
  state.config = s.config;
  state.accounts = s.accounts;
  state.instances = s.instances;
  state.featured_versions = s.featured_versions;
  state.all_versions = s.all_versions || [];
  state.release_versions = s.release_versions || [];
  state.snapshot_versions = s.snapshot_versions || [];
  state.curseforge = s.curseforge;
  state.sys = s.sys;
  applyWorld();
  renderAccountPill();
  // Yerel skinden hesap kafasını tazele (uzak servis gecikmeden doğru yüz görünsün).
  void kafalariTazele();
  // Doğrulama özeti yerel kayıttan gelir; ilk kareyi bekletmesi gerekmez.
  void guvenlikOzetYukle(true);
  if (rerender) navigate(currentPage); // açık sayfayı anında tazele (ikon/kapak vb.)
}

// Eski isim uyumluluğu (sayfalar çağırıyorsa)
const renderUserCard = renderAccountPill;

/* ------------------------------------------------------------
   DÜNYA MOTORU
   config.theme artık bir DÜNYA adı: pano | sokum | anons | standart | custom
   Eski değerler eşlenir: dark→standart, neon→anons, light→pano.
   custom: pano zemini + kullanıcının vurgu rengi.
   ------------------------------------------------------------ */
export function applyWorld(): void {
  if (!state.config) return;
  const t = state.config.theme as string;
  const root = document.documentElement;
  const legacy: Record<string, string> = { dark: "modern", neon: "modern", light: "modern", orange: "modern", anons: "modern", pano: "modern", standart: "modern", oda: "modern", kumas: "modern", perde: "modern", buz: "modern", skala: "modern" };
  // "custom" eski bir değer: modern dünyada yaşar; bilinmeyen/boş → modern (varsayılan)
  const world = t === "custom" ? "modern" : (legacy[t] ?? t) || "modern";

  // Dünya başına özelleştirme: her temanın kendi vurgu rengi + köşesi olabilir.
  // (Eski global custom_accent yalnız "sahne" için geriye dönük yedek olarak kalır.)
  const ozel = (state.config.tema_ozel || {})[world] || {};
  const geriye = world === "sahne" ? state.config.custom_accent : "";
  const accent = String(ozel.accent || geriye || "").trim();
  root.setAttribute("data-world", world);
  if (accent && /^#[0-9a-fA-F]{3,8}$/.test(accent)) {
    root.setAttribute("data-world-custom", "1");
    root.style.setProperty("--custom-accent", accent);
  } else {
    root.removeAttribute("data-world-custom");
    root.style.removeProperty("--custom-accent");
  }
  // Köşe: keskin | yumusak | hap — boşsa dünyanın kendi köşe dili geçerli
  const radius = String(ozel.radius || "");
  const gecerliRadius = radius === "keskin" || radius === "yumusak" || radius === "hap";
  if (gecerliRadius) {
    root.setAttribute("data-radius", radius);
  } else {
    root.removeAttribute("data-radius");
  }
  // Açılış parlaması (v0.10.53): seçili dünya/renk/köşe ilk boyamadan ÖNCE
  // uygulanabilsin diye index.html'deki satır içi betik bu önbelleği okur.
  // state.config henüz gelmeden "Sahne" düzeni görünmesin.
  try {
    const gecerliAccent = accent && /^#[0-9a-fA-F]{3,8}$/.test(accent);
    localStorage.setItem(
      "yikim-tema-onbellek",
      JSON.stringify({
        world,
        accent: gecerliAccent ? accent : "",
        radius: gecerliRadius ? radius : "",
      }),
    );
  } catch { /* depolama kapalıysa sorun değil */ }
  // Ambiens parçacıklar + özel imleç — dünyaya ve ayarlara bağlı
  applyFx();
  applyCursor();
}

// Geriye dönük uyumluluk: settings.ts eski adı çağırıyorsa
export const applyTheme = applyWorld;

// ---------- Hesap & oyuncu kafası ----------

export function currentAccount() {
  return state.accounts.find((a) => a.id === state.config?.last_selected_account)
    || state.accounts[0] || null;
}

/// Hesabın YEREL skin'inden üretilen kafa (data URL) önbelleği — uuid → data URL.
/// Skin giyilince/değişince `kafalariTazele` yeniler; kayıt yoksa uzak servis kullanılır.
const yerelKafa = new Map<string, string>();

function kafaAnahtari(uuid: string): string {
  return String(uuid || "").replace(/-/g, "").toLowerCase();
}

/// Yerel skin'ten hesap kafasını tazeler ve ekrandaki kafa görsellerini günceller.
/// `sadeceId` verilirse yalnız o hesap yenilenir (skin giy/geri yükle sonrası).
export async function kafalariTazele(sadeceId?: string): Promise<void> {
  const hedefler = state.accounts.filter((a) => !sadeceId || a.id === sadeceId);
  let degisti = false;
  for (const acc of hedefler) {
    if (!acc.uuid) continue;
    const key = kafaAnahtari(acc.uuid);
    const eski = yerelKafa.get(key) || "";
    let yeni: string | null = null;
    try {
      yeni = ((await invoke("cmd_hesap_kafa", { uuid: acc.uuid })) as string | null) || null;
    } catch { /* komut yoksa uzak servise düşülür */ }
    if (yeni) {
      if (eski !== yeni) {
        yerelKafa.set(key, yeni);
        degisti = true;
      }
    } else if (eski) {
      yerelKafa.delete(key);
      degisti = true;
    }
    if (yeni) kafalariDomGuncelle(acc, eski, yeni);
  }
  if (degisti) renderAccountPill();
}

/// Sayfa içindeki (ana sayfa/ayarlar) hesap kafası <img>'lerini yerel data URL ile değiştir.
function kafalariDomGuncelle(acc: { uuid: string; name: string }, eski: string, yeni: string): void {
  const n = encodeURIComponent(acc.name);
  const uzaklar = [
    `mc-heads.net/avatar/${n}/`,
    `visage.surgeplay.com/head/64/${n}`,
    `crafatar.com/avatars/${acc.uuid}`,
  ];
  document.querySelectorAll<HTMLImageElement>("img").forEach((img) => {
    const src = img.getAttribute("src") || "";
    if ((eski && src === eski) || uzaklar.some((p) => src.includes(p))) {
      img.src = yeni;
      delete img.dataset.fb;
    }
  });
}

/// Minecraft skin yüzü — önce cihazdaki gerçek skin (yerel), yoksa uzak servis:
/// Tümü: mc-heads (isim) → visage (isim) → [MS: crafatar (uuid) | offline: steve]
export function headUrl(acc: { kind: string; uuid: string; name: string }): string {
  const yerel = yerelKafa.get(kafaAnahtari(acc.uuid));
  if (yerel) return yerel;
  const n = encodeURIComponent(acc.name);
  return `https://mc-heads.net/avatar/${n}/64`;
}

export function headFallbackUrl(acc: { kind: string; uuid: string; name: string }): string {
  const n = encodeURIComponent(acc.name);
  return acc.kind === "microsoft"
    ? `https://visage.surgeplay.com/head/64/${n}`
    : `https://crafatar.com/avatars/${acc.uuid}?overlay&size=64`;
}

/// onerror zinciri için hazır HTML attr (3 kaynak: url → fallback → gizle)
export function headAttrs(acc: { kind: string; uuid: string; name: string }): string {
  const fb1 = headFallbackUrl(acc);
  const fb2 = acc.kind === "microsoft"
    ? `https://crafatar.com/avatars/${acc.uuid}?overlay&size=64`
    : "";
  return `onerror="if(!this.dataset.fb){this.dataset.fb=1;this.src='${fb1}'}${
    fb2 ? `else if(this.dataset.fb==1){this.dataset.fb=2;this.src='${fb2}'}` : ""
  }else{this.style.visibility='hidden'}"`;
}

// Üst bar hapları kaldırıldı; fonksiyon geriye dönük uyumluluk için no-op
export function updateRamPill(): void {
  const elp = document.getElementById("pill-ram");
  if (!elp || !state.sys) return;
  const inst = state.instances[0];
  const allocMb = inst?.ram_mb || state.config?.default_ram_mb || 4096;
  const totalMb = state.sys.total_ram_mb || 16384;
  const pct = Math.min(100, Math.round((allocMb / totalMb) * 100));
  // kaskad sayaç: değer değişince hücresinde kayar, satır zıplamaz
  const val = elp.querySelector("#ram-pill-val") as HTMLElement | null;
  const next = `${(allocMb / 1024).toFixed(1)} GB`;
  if (val) cascadeText(val, next);
  else elp.innerHTML = `RAM <b id="ram-pill-val">${next}</b>&nbsp;/ ${(totalMb / 1024).toFixed(0)} GB
    <span class="ram-bar"><span style="transform:scaleX(${pct / 100})"></span></span>`;
  const bar = elp.querySelector<HTMLElement>(".ram-bar > span");
  if (bar) bar.style.transform = `scaleX(${pct / 100})`;
}

// ---------- Mini yardımcılar ----------
export const $ = (sel: string): HTMLElement | null => document.querySelector(sel);
export function el(html: string): HTMLElement {
  const t = document.createElement("template");
  t.innerHTML = html.trim();
  return t.content.firstElementChild as HTMLElement;
}
export function fmtBytes(n: number): string {
  if (!n) return "0 B";
  const u = ["B", "KB", "MB", "GB"];
  const i = Math.min(Math.floor(Math.log(n) / Math.log(1024)), 3);
  return `${(n / 1024 ** i).toFixed(i ? 1 : 0)} ${u[i]}`;
}
export function fmtDuration(ms: number): string {
  const mins = Math.floor(ms / 60000);
  if (mins < 60) return `${mins} dk`;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  if (h < 24) return m ? `${h} sa ${m} dk` : `${h} sa`;
  const d = Math.floor(h / 24);
  return `${d} gün ${h % 24} sa`;
}
export function fmtSpeed(bps: number): string {
  return bps > 0 ? `${(bps / 1048576).toFixed(1)} MB/s` : "";
}

/// Pilot lambası HTML'i — durum: ok (hazır) | warn (meşgule) | err | off
export function lamp(s: "ok" | "warn" | "err" | "off" = "ok", cls = ""): string {
  return `<span class="lamp ${s} ${cls}" aria-hidden="true"></span>`;
}

/// Oynanan kurulum (varsa) — lambalar warn yanar
export const launch: { activeId: string | null; sonOynananId: string | null } = { activeId: null, sonOynananId: null };

/** ÇOK OYUNLU: "İkinci kopya" ile açılan kurulumlar da oynanıyor sayılır.
 *  Tek değer yerine küme — iki (üç…) kopya aynı anda açık olabilir. */
export const kopyaOynuyor: Set<string> = new Set();

/** Kurulum şu an açık mı? (ana oyun VEYA ikinci kopya) */
export function oyunAcikMi(instanceId: string): boolean {
  return launch.activeId === instanceId || kopyaOynuyor.has(instanceId);
}

/** Kopya oyunu kapandı: arayüzde "oynuyor" işaretini kaldır. */
function kopyaKapandi(instanceId: string): void {
  if (kopyaOynuyor.delete(instanceId)) {
    vitrinOyunDurumu(kopyaOynuyor.size > 0);
    void refreshState(true);
  }
}

function vitrinOyunDurumu(aktif: boolean): void {
  window.dispatchEvent(new CustomEvent("yikim:oyun-durumu", { detail: { aktif } }));
}

// ---------- Toast ----------
export function toast(msg: string, kind: "ok" | "err" = "ok"): void {
  const t = el(`<div class="toast ${kind}" role="status">${msg}</div>`);
  document.body.appendChild(t);
  setTimeout(() => t.classList.add("show"), 10);
  setTimeout(() => {
    t.classList.remove("show");
    setTimeout(() => t.remove(), 300);
  }, 3200);
}

// ---------- Modal ----------
/** Açık modallar (en üstteki Escape ile kapanır). */
const modalYigin: HTMLElement[] = [];

export function openModal(contentHtml: string): { root: HTMLElement; close: () => void } {
  const backdrop = el(
    `<div class="modal-backdrop"><div class="modal" role="dialog" aria-modal="true">${contentHtml}</div></div>`,
  );
  document.body.appendChild(backdrop);
  modalYigin.push(backdrop);

  let kapandi = false;
  const close = () => {
    if (kapandi) return;
    kapandi = true;
    window.removeEventListener("keydown", tus);
    const i = modalYigin.indexOf(backdrop);
    if (i >= 0) modalYigin.splice(i, 1);
    backdrop.remove();
  };
  const tus = (e: KeyboardEvent) => {
    if (e.key !== "Escape") return;
    if (modalYigin[modalYigin.length - 1] !== backdrop) return;
    e.preventDefault();
    e.stopPropagation();
    close();
  };
  window.addEventListener("keydown", tus);
  backdrop.addEventListener("click", (e) => {
    if (e.target === backdrop) close();
  });
  requestAnimationFrame(() => {
    backdrop.querySelector<HTMLElement>("input, button, select, textarea, [tabindex]")?.focus();
  });
  return { root: backdrop.firstElementChild as HTMLElement, close };
}

// ---------- Sayfa yönetimi ----------
export const pages: Record<string, (root: HTMLElement) => void> = {};
export const nav: { param?: string } = {};
let activeNav = "home";
export let currentPage = "home";
// Navigasyon jetonu: hızlı geçişlerde (ör. Ayarlar → Paketler) önceki
// exitStage callback'i geç gelip yanlış sayfayı basmasın.
let navSeq = 0;

export function navigate(page: string, param?: string): void {
  const root = $("#content");
  if (!root) return;
  const seq = ++navSeq;
  currentPage = page;
  activeNav = page;
  nav.param = param;
  document.querySelectorAll(".rail-item").forEach((n) => {
    n.classList.toggle("active", (n as HTMLElement).dataset.page === activeNav);
  });
  // kısa çıkış sahnesi → temizle → çiz → giriş sahnesi
  exitStage(root, () => {
    if (seq !== navSeq) return; // daha yeni bir geçiş başladı
    root.innerHTML = "";
    const fn = pages[page];
    if (fn) fn(root);
    enterStage(root);
  });
}

// ---------- Kabuk: ikon rayı + üst bar ----------
/** Modern dünyanın üst sekme adları. Paketler = instances (mod paketleri). */
const MODERN_LABEL: Record<string, string> = {
  home: "Oyna",
  instances: "Paketler",
  kozmetik: "Kozmetik",
  explore: "Modlar",
  news: "Haberler",
  settings: "Ayarlar",
};
const RAIL = [
  { page: "home", icon: "home", label: "Ana Sayfa" },
  { page: "instances", icon: "grid", label: "Mod Paketleri" },
  // Skinler, Kozmetik'ten ÖNCE (kullanıcı isteği) — modern gezinmede de
  // world-modern.css order kuralı aynı sırayı verir.
  { page: "skins", icon: "shirt", label: "Skin Merkezi" },
  { page: "explore", icon: "compass", label: "Keşfet" },
  { page: "news", icon: "news", label: "Haberler" },
  // "Mesajlar" sayfası geçici olarak kaldırıldı (kullanıcı isteği 2026-12-10):
  // oyun içi sosyal sistem bu akışın yerini aldı.
  { page: "kozmetik", icon: "sparkle", label: "Kozmetikler" },
  { page: "settings", icon: "gear", label: "Ayarlar" },
];

export function setupShell(): void {
  const app = $("#app");
  if (!app) return;
  app.innerHTML = `
    <div class="titlebar">
      <div class="brand">
        <img class="logo-img" src="/logo.png" draggable="false" />
        <span><span class="brand-word">YIKIM</span><span class="brand-suffix">Lient</span></span>
      </div>
      <div class="tb-center"></div>
      <div class="tb-actions">
        <button class="tb-btn tb-pack" id="tb-pack" title="Kurulum durumu (mod paketi)" aria-label="Kurulum durumu">${WINDOW_CONTROLS.bell}<span class="tb-pack-dot" id="tb-pack-dot"></span></button>
        <button class="tb-btn" id="tb-min" title="Küçült" aria-label="Küçült">${WINDOW_CONTROLS.min}</button>
        <button class="tb-btn" id="tb-max" title="Ekranı Kapla" aria-label="Ekranı Kapla">${WINDOW_CONTROLS.max}</button>
        <button class="tb-btn close" id="tb-close" title="Kapat" aria-label="Kapat">${WINDOW_CONTROLS.close}</button>
      </div>
    </div>
    <div class="body-row">
      <nav class="rail">
        <div class="rail-logo"><img src="/logo.png" draggable="false" /></div>
        ${RAIL.map((r) => `
          <button class="rail-item" data-page="${r.page}" data-md="${MODERN_LABEL[r.page] || r.label}">
            ${icon(r.icon, "ri-icon")}
            <span class="ri-label">${r.label}</span>
          </button>`).join("")}
        <div class="rail-flex"></div>
        <button class="rail-account" id="rail-account" title="Hesap"></button>
      </nav>
      <main id="content" class="content"></main>
    </div>
  `;

  const win = T.window;
  const w = win.getCurrentWindow();
  $("#tb-min")?.addEventListener("click", () => w.minimize());
  $("#tb-max")?.addEventListener("click", () => w.toggleMaximize());
  // Oyun çalışırken X = KÜÇÜLT (uygulama hayatta kalır: restart/perde akışı ve
  // oyunun yeniden başlatılması buna bağlı; görev çubuğundan geri açılır).
  // Oyun kapalıyken normal kapat.
  const closeOrKeepAlive = () => {
    if (launch.activeId) {
      w.minimize();
      toast("Launcher küçültüldü — oyun kapanınca hazır; görev çubuğundan geri açabilirsin");
      return;
    }
    w.close();
  };
  $("#tb-close")?.addEventListener("click", closeOrKeepAlive);
  // Zil: kurulum durumu penceresini aç/kapa — karta tıkla ya da zile tıkla,
  // tam adım listesi acilir; kurulum yoksa sessizce yoksay.
  $("#tb-pack")?.addEventListener("click", () => {
    // Zil = GENEL bildirim kutusu (mod paketi dahil her haber burada).
    // Boşken "Şu an bir şey olmuyor." yazar; kurulum sürüyorsa bildirim düşer.
    bildirimAcKapa();
  });
  // Alt+F4 / görev çubuğu kapatması da aynı kurala düşsün
  try {
    w.onCloseRequested((e: any) => {
      if (launch.activeId) {
        e?.preventDefault?.();
        w.minimize();
        toast("Launcher küçültüldü — oyun kapanınca hazır; görev çubuğundan geri açabilirsin");
      }
    });
  } catch { /* eski API ise boşver */ }

  // --- Arka plan (simge durumu) izleme --------------------------------------
  // Kural: pencere EKRANDA görünürken sahne akıcı çalışır (odakta olmasa bile);
  // yalnızca gerçekten arka plana atılınca (simge durumu) sahne ve süs
  // animasyonları TAMAMEN durur. Böylece oyun açılırken launcher CPU/GPU yemez
  // ve pencere geri geldiğinde kaldığı yerden akıcı devam eder.
  let arkaPlanda = document.documentElement.classList.contains("arka-plan");
  const arkaPlanUygula = (arka: boolean): void => {
    const deger = arka || document.hidden;
    if (deger === arkaPlanda) return;
    arkaPlanda = deger;
    document.documentElement.classList.toggle("arka-plan", deger);
    window.dispatchEvent(new CustomEvent("yikim:pencere-arkaplan", { detail: { arka: deger } }));
  };
  // "Arka planda mı?" sorusunu TEK kaynağa bırakmak yanlış pozitife yol açtı:
  // `isMinimized()` ekranda sağlam duran pencerede bile true dönebiliyor; o
  // anda sahne DONUYOR ve kullanıcı pencereye tıklayınca (odak olayı) düzeliyordu
  // — "ekranda olmasına rağmen kasıyor, tıklayınca düzeliyor" şikâyetinin kök
  // nedeni buydu. Çapraz doğrulama: küçültülmüş pencere ekran dışında
  // (-32000,-32000) konumda görünür. "Küçültüldü" denmiş ama pencere ekranda
  // bir konumda duruyorsa bu rapor yanlıştır → arka plan SAYILMAZ.
  const gercektenArkaPlanda = async (): Promise<boolean> => {
    if (document.hidden) return true;
    try {
      const mini = await w.isMinimized();
      if (!mini) return false;
      try {
        const pos = await w.outerPosition();
        if (pos && (pos.x > -30000 || pos.y > -30000)) return false; // ekranda duruyor
      } catch { /* konum okunamazsa "küçültüldü" raporuna güven */ }
      return true;
    } catch {
      return document.hidden;
    }
  };
  const simgeDurumuKontrol = (): void => {
    void gercektenArkaPlanda().then(arkaPlanUygula, () => arkaPlanUygula(document.hidden));
  };
  document.addEventListener("visibilitychange", () => arkaPlanUygula(document.hidden));
  try {
    if (typeof (w as any).onFocusChanged === "function") {
      (w as any).onFocusChanged((e: any) => {
        // Odak kaybı = arka plan DEĞİL; yalnızca simge durumuna küçültüldüyse dur.
        if (e?.payload === false) setTimeout(simgeDurumuKontrol, 250);
        else arkaPlanUygula(false);
      });
    } else if (T.event?.listen) {
      void T.event.listen("tauri://blur", () => setTimeout(simgeDurumuKontrol, 250));
      void T.event.listen("tauri://focus", () => arkaPlanUygula(false));
    }
  } catch { /* pencere olayları yoksa yalnız visibilitychange kalır */ }
  // Boyut olayları sürükleme sırasında saniyede onlarca kez tetiklenir:
  // gerçek işi (IPC) kısa bir gecikmeyle birleştir.
  let boyutZaman = 0;
  const boyutDebounce = (fn: () => void) => () => {
    window.clearTimeout(boyutZaman);
    boyutZaman = window.setTimeout(fn, 180);
  };
  try {
    if (typeof (w as any).onResized === "function") (w as any).onResized(boyutDebounce(simgeDurumuKontrol));
  } catch { /* yoksay */ }
  simgeDurumuKontrol();
  // GÜVENLİK AĞI: pencere durumu 15 saniyede bir yeniden sorulur (eskiden 2
  // sn: dakikada 30 IPC çağrısı, boşta bile). Gizliyken hiç sorulmaz.
  setInterval(() => {
    if (!document.hidden) simgeDurumuKontrol();
  }, 15000);

  // --- Pencere odak durumu ---------------------------------------------------
  // Odak kaybı "arka plan" (simge) DEĞİLDİR; yukarıdaki arka-plan mantığına
  // dokunmaz. Yalnızca pahalı 3B/parçacık döngülerini ve blur/animasyon
  // kompozisyonunu odak dışındayken durdurur; launcher'a dönünce görünüm
  // aynen geri gelir. Hem DOM hem Tauri olayları aynı durumu günceller.
  let odakta: boolean | null = null;
  const odakUygula = (odak: boolean): void => {
    const deger = !!odak;
    if (deger === odakta) return;
    odakta = deger;
    document.documentElement.classList.toggle("odak-disi", !deger);
    window.dispatchEvent(new CustomEvent("yikim:pencere-odak", { detail: { odak: deger } }));
  };
  // İlk değer document.hasFocus() ile belirlenir; pencere açılışta odak
  // dışındaysa sınıf ve olay hemen uygulanır (dinleyiciler ilk durumu alır).
  odakUygula(document.hasFocus());
  window.addEventListener("focus", () => odakUygula(true));
  window.addEventListener("blur", () => odakUygula(false));
  try {
    if (typeof (w as any).onFocusChanged === "function") {
      (w as any).onFocusChanged((e: any) => odakUygula(e?.payload !== false));
    } else if (T.event?.listen) {
      void T.event.listen("tauri://blur", () => odakUygula(false));
      void T.event.listen("tauri://focus", () => odakUygula(true));
    }
  } catch { /* pencere odak olayları yoksa DOM focus/blur yeterli */ }

  // Maximize durumuna göre □ / ❐ glifi değişsin (Windows davranışı)
  // DİKKAT: TauriEvent enum'u T.event'te yaşar; T.window'tan erişilmeye çalışılırsa
  // TypeError fırlar ve setupShell yarıda kalır (boot çöker → boş ekran).
  try {
    const maxBtn = $("#tb-max");
    const setMaxGlyph = (maximized: boolean) => {
      if (!maxBtn) return;
      maxBtn.innerHTML = maximized ? WINDOW_CONTROLS.restore : WINDOW_CONTROLS.max;
      maxBtn.title = maximized ? "Geri Yükle" : "Ekranı Kapla";
      maxBtn.setAttribute("aria-label", maxBtn.title);
    };
    const syncGlyph = () => {
      void w.isMaximized().then(setMaxGlyph).catch(() => {});
    };
    const syncGlyphDebounce = boyutDebounce(syncGlyph);
    if (typeof (w as any).onResized === "function") {
      (w as any).onResized(syncGlyphDebounce);
    } else if (T.event?.listen) {
      void T.event.listen("tauri://resize", syncGlyphDebounce);
    }
    syncGlyph();
  } catch { /* pencere olayları desteklenmezse glif □ kalır — sorun değil */ }

  document.querySelectorAll(".rail-item").forEach((n) => {
    n.addEventListener("click", () => navigate((n as HTMLElement).dataset.page!));
  });

  renderAccountPill();
  $("#rail-account")?.addEventListener("click", () => {
    if (state.accounts.length) navigate("settings");
    else openLoginModal();
  });

  // açılış sahnesi: rail soldan devreye girer (tek seferlik)
  enterRows(Array.from(document.querySelectorAll(".rail-item")));
}

/** HTML kaçışı: kullanıcı/API kaynaklı metinleri şablona güvenle bas. */
export function kacisHtml(s: unknown): string {
  return String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c] as string));
}

export function renderAccountPill(): void {
  // Sol rayın en altındaki hesap bloğu (kurulum sayısı gösterilmez)
  const pill = $("#rail-account");
  if (!pill) return;
  const acc = currentAccount();
  if (!acc) {
    pill.innerHTML = `<span class="ra-head ph">${icon("user")}</span><span class="ra-name">Giriş yap</span>`;
    return;
  }
  pill.innerHTML = `
    <img class="ra-head" src="${headUrl(acc)}" draggable="false" ${headAttrs(acc)} />
    <span class="ra-name">${hesapCarpi(acc.id)}${kacisHtml(acc.name)}</span>
    <span class="pa-dot on"></span>`;
}

// ---------- Orijinal hesap ismi kapısı ----------
/** Girilen isim kayıtlı bir orijinal (Microsoft) hesaba mı ait? */
export async function orijDurumSor(name: string): Promise<{ gerekli: boolean; sifre_var?: boolean; ad?: string }> {
  try {
    const v = (await invoke("cmd_orijinal_durum", { ad: name })) as any;
    return { gerekli: !!v?.gerekli, sifre_var: v?.sifre_var !== false, ad: v?.ad ? String(v.ad) : undefined };
  } catch {
    // Sunucuya ulaşılamıyorsa eski davranış (kapı açık) korunur.
    return { gerekli: false };
  }
}

/** Orijinal hesabın YIKIMLient şifresini doğrula (cracked isim sahiplenme kapısı). */
export async function orijinalParolaDogrula(name: string, parola: string): Promise<{ tamam: boolean; hata?: string }> {
  try {
    const h = await parolaHash(parola);
    const v = (await invoke("cmd_orijinal_dogrula", { ad: name, parolaHash: h })) as any;
    if (v?.dogru) return { tamam: true };
    if (v?.kilitli) return { tamam: false, hata: "Çok fazla hatalı deneme - bu cihaz 24 saat kilitli." };
    if (v?.gerekli === false) return { tamam: true };
    if (v?.sifre_var === false) return { tamam: false, hata: "Bu isim için orijinal hesabın YIKIMLient şifresi yok." };
    const kalan = typeof v?.kalan === "number" ? v.kalan : null;
    return {
      tamam: false,
      hata: kalan != null ? `Şifre hatalı - ${kalan} hakkın kaldı.` : "Şifre hatalı - tekrar dene.",
    };
  } catch (e) {
    return { tamam: false, hata: String(e).replace(/^Error:\s*/, "") };
  }
}

// ---------- Giriş modalı (offline + MS device code) ----------
let girisModal: { root: HTMLElement; close: () => void } | null = null;

/** Aynı anda tek giriş modalı; ikinci çağrı mevcut olanı öne alır. */
export function openLoginModal(onSuccess?: () => void): void {
  if (girisModal) {
    girisModal.root.querySelector<HTMLInputElement>("#off-name")?.focus();
    return;
  }
  const temel = openModal(`
    <h2>Hesap Girişi</h2>
    <div class="sub">Microsoft hesabınla gir ya da çevrimdışı oyna.</div>
    <div style="display:flex; flex-direction:column; gap:14px;">
      <div>
        <label style="font-size:12px; color:var(--text-dim)">Offline Kullanıcı Adı</label>
        <div style="display:flex; gap:8px; margin-top:6px;">
          <input class="input" id="off-name" placeholder="OyuncuAdı" maxlength="16" />
          <button class="btn" id="off-go">Giriş</button>
        </div>
      </div>
      <div id="off-orij" style="display:none; margin-top:-4px;">
        <div id="off-orij-bilgi" style="font-size:12px; color:var(--text-dim); margin-bottom:6px; line-height:1.5"></div>
        <input class="input" id="off-orij-parola" type="password" placeholder="Orijinal hesabın YIKIMLient şifresi" autocomplete="off" style="width:100%" />
      </div>
      <div class="or-divider"><span>veya</span></div>
      <button class="btn primary lg" id="ms-go">${icon("globe")} Microsoft ile Giriş</button>
      <div id="ms-status" style="font-size:12.5px; color:var(--text-dim); display:none; text-align:center;"></div>
      <div style="font-size:11px; color:var(--text-faint); text-align:center">Resmî Microsoft oturum penceresi açılır; şifren launcher'a iletilmez.</div>
    </div>
  `);
  const root = temel.root;
  let acik = true;
  const close = () => {
    if (!acik) return;
    acik = false;
    girisModal = null;
    temel.close();
  };
  girisModal = { root, close };
  const offAdInput = root.querySelector("#off-name") as HTMLInputElement;
  const offBtn = root.querySelector("#off-go") as HTMLButtonElement;
  const orijRow = root.querySelector("#off-orij") as HTMLElement;
  const orijBilgi = root.querySelector("#off-orij-bilgi") as HTMLElement;
  const orijInput = root.querySelector("#off-orij-parola") as HTMLInputElement;
  // İsim değişirse orijinal-hesap şifre adımı sıfırlansın.
  offAdInput?.addEventListener("input", () => {
    if (orijRow.style.display === "none") return;
    orijRow.style.display = "none";
    orijInput.value = "";
    offBtn.textContent = "Giriş";
  });
  offBtn?.addEventListener("click", async () => {
    const name = offAdInput.value.trim();
    if (name.length < 3) return toast("İsim en az 3 karakter olmalı", "err");
    if (orijRow.style.display === "none") {
      const durum = await orijDurumSor(name);
      if (durum.gerekli) {
        if (durum.sifre_var === false) {
          return toast("Bu isim orijinal bir hesaba ait ama o hesabın YIKIMLient şifresi yok. Önce orijinal hesapla giriş yapıp şifre oluştur.", "err");
        }
        orijRow.style.display = "block";
        orijBilgi.textContent = `"${durum.ad || name}" bir orijinal hesaba ait. Bu isimle girmek için o hesabın YIKIMLient şifresini gir; doğrulanınca kozmetiklerin ve mesajların çalışır.`;
        offBtn.textContent = "Doğrula";
        orijInput.focus();
        return;
      }
    } else {
      const parola = orijInput.value;
      if (!parola) {
        orijInput.focus();
        return toast("Orijinal hesabın YIKIMLient şifresini gir", "err");
      }
      offBtn.disabled = true;
      const sonuc = await orijinalParolaDogrula(name, parola);
      offBtn.disabled = false;
      if (!sonuc.tamam) {
        orijInput.value = "";
        orijInput.focus();
        return toast(sonuc.hata || "Şifre hatalı", "err");
      }
    }
    try {
      await invoke("cmd_add_offline_account", { name });
      // rerender=true: açık sayfa (ör. Ayarlar hesap listesi) ANINDA tazelenir.
      await refreshState(true);
      renderUserCard();
      toast(`Hoş geldin, ${name}!`);
      close();
      onSuccess?.();
    } catch (e) {
      toast(String(e), "err");
    }
  });
  root.querySelector("#ms-go")?.addEventListener("click", async () => {
    const status = root.querySelector("#ms-status") as HTMLElement;
    const btn = root.querySelector("#ms-go") as HTMLButtonElement;
    btn.disabled = true;
    status.style.display = "block";
    status.innerHTML = `<span class="spinner"></span> Microsoft oturum penceresi açılıyor…`;
    try {
      const acc = await invoke("cmd_ms_login_begin");
      // rerender=true: açık sayfa (ör. Ayarlar hesap listesi) ANINDA tazelenir.
      await refreshState(true);
      renderUserCard();
      toast(`Hoş geldin, ${acc.name}!`);
      close();
      onSuccess?.();
    } catch (e) {
      status.textContent = String(e);
      btn.disabled = false;
    }
  });
}

// ---------- Başlatma akışı (progress modal) ----------
let launchSeq = 0;
/** Hızlı giriş: verilen sunucuya direkt girecek şekilde başlat. */
export async function launchInstance(instanceId: string, serverAddress?: string | null): Promise<void> {
  if (!state.accounts.length) {
    openLoginModal();
    return;
  }
  // ÇİFT BAŞLATMA KORUMASI: oyun zaten çalışıyorsa veya açılıyorsa yeni başlatma yok
  if (launch.activeId) {
    toast("Oyun zaten açık — önce mevcut oyunu kapat", "err");
    return;
  }
  const seq = ++launchSeq;
  launch.activeId = instanceId;
  // "En son girilen modpack" göstergesi LAUNCH anında değişir; kullanıcı başka
  // paket açtığında eski seçili profil kalmıyordu.
  launch.sonOynananId = instanceId;
  vitrinOyunDurumu(true);
  const { root, close } = openModal(`
    <h2>Oyun Başlatılıyor</h2>
    <div class="sub" id="lp-stage">Hazırlanıyor…</div>
    <div class="progressbar"><div id="lp-bar" style="transform:scaleX(0.02)"></div></div>
    <div class="progressbar-label" id="lp-detail" style="margin-top:10px"></div>
    <div id="lp-logs" style="margin-top:14px; max-height:180px; overflow-y:auto; font-family:var(--font-mono); font-size:11px; color:var(--text-faint); display:none; user-select:text;"></div>
  `);
  const bar = root.querySelector("#lp-bar") as HTMLElement;
  const stage = root.querySelector("#lp-stage") as HTMLElement;
  const detail = root.querySelector("#lp-detail") as HTMLElement;
  const logs = root.querySelector("#lp-logs") as HTMLElement;
  const off1 = await listen("launch-progress", (e: any) => {
    if (seq !== launchSeq) return;
    const p = e.payload;
    bar.style.transform = `scaleX(${Math.min(1, Math.max(0, p.percent / 100))})`;
    stage.textContent = stageName(p.stage);
    detail.textContent = p.detail || "";
  });
  const off2 = await listen("game-log", (e: any) => {
    if (seq !== launchSeq) return;
    const p = e.payload;
    // Yeni biçim: { instance_id, line } — yalnız bu kurulumun satırları.
    if (p && typeof p === "object" && p.instance_id && p.instance_id !== instanceId) return;
    const metin = p && typeof p === "object" ? String(p.line ?? "") : String(p ?? "");
    if (!metin) return;
    logs.style.display = "block";
    const line = document.createElement("div");
    line.textContent = metin;
    logs.appendChild(line);
    logs.scrollTop = logs.scrollHeight;
    if (logs.children.length > 200) logs.firstElementChild?.remove();
  });
  const off3 = await listen("game-exit", (e: any) => {
    if (seq !== launchSeq) return;
    launch.activeId = null;
    const code = e.payload?.exit_code ?? e.payload?.code ?? -1;
    if (code === 0) {
      stage.textContent = "Oyun kapatıldı";
      setTimeout(close, 1200);
    } else {
      stage.textContent = `Oyun hata ile kapandı (kod ${code})`;
      detail.textContent = "Canlı logdan detayları görebilirsin.";
    }
  });
  const cleanup = () => { off1(); off2(); off3(); };
  const mo = new MutationObserver(() => {
    if (!document.body.contains(root)) { cleanup(); mo.disconnect(); }
  });
  mo.observe(document.body, { childList: true });

  try {
    await invoke("cmd_launch_instance", { instanceId, server: serverAddress ?? null });
    // Oyun süreci başarıyla başladı → modal açık kalmasın.
    // (Eskiden yalnızca 'game-exit'te kapanıyordu; oyun çalıştığı sürece ekranda kalıyordu.)
    stage.textContent = "Oyun çalışıyor";
    detail.textContent = "İyi oyunlar!";
    bar.style.transform = "scaleX(1)";
    setTimeout(() => {
      cleanup();
      close();
    }, 1500);
    // rerender=true: kartlarda "Durdur" butonu ve "oynuyor" etiketi anında çıksın
    await refreshState(true);
  } catch (e) {
    launch.activeId = null;
    vitrinOyunDurumu(false);
    stage.textContent = "Başlatılamadı";
    detail.textContent = String(e);
    detail.style.color = "var(--danger)";
  }
}

/**
 * İKİNCİ KOPYA OLARAK AÇ: aynı mod paketinden aynı anda bir oyun daha.
 *
 * Normal `launchInstance` akışından farkı: `launch.activeId` KİLİDİ
 * dokunulmaz (çok oyunlu senaryo) ve launcher penceresi gizlenmez —
 * kullanıcı iki oyunu birlikte izler. Rust tarafı (`cmd_open_instance_copy`)
 * kurulumun kopyasını üretip kendi oturumuyla açar.
 */
export async function launchInstanceCopy(instanceId: string, serverAddress?: string | null): Promise<void> {
  if (!state.accounts.length) {
    openLoginModal();
    return;
  }
  const { root, close } = openModal(`
    <h2>İkinci Kopya Açılıyor</h2>
    <div class="sub" id="lp-stage">Kopya hazırlanıyor…</div>
    <div class="progressbar"><div id="lp-bar" style="transform:scaleX(0.02)"></div></div>
    <div class="progressbar-label" id="lp-detail" style="margin-top:10px"></div>
  `);
  const bar = root.querySelector("#lp-bar") as HTMLElement;
  const stage = root.querySelector("#lp-stage") as HTMLElement;
  const detail = root.querySelector("#lp-detail") as HTMLElement;
  const off = await listen("launch-progress", (e: any) => {
    const p = e.payload;
    bar.style.transform = `scaleX(${Math.min(1, Math.max(0, p.percent / 100))})`;
    stage.textContent = p.stage === "copy" ? "Kopya oluşturuluyor" : stageName(p.stage);
    detail.textContent = p.detail || "";
  });
  const kapat = () => { off(); close(); };
  try {
    const sonuc = (await invoke("cmd_open_instance_copy", { instanceId, server: serverAddress ?? null })) as {
      pid: number;
      instance_id?: string;
    };
    // Kopya kimliğini açık kümesine al → kartlar "oynuyor" göstersin
    if (sonuc?.instance_id) kopyaOynuyor.add(String(sonuc.instance_id));
    vitrinOyunDurumu(true);
    stage.textContent = "İkinci kopya çalışıyor";
    detail.textContent = "İki oyun da açık — iyi eğlenceler!";
    bar.style.transform = "scaleX(1)";
    // rerender=true: yeni kopya listede anında görünsün
    await refreshState(true);
    setTimeout(kapat, 1500);
  } catch (e) {
    stage.textContent = "Kopya açılamadı";
    detail.textContent = String(e);
    detail.style.color = "var(--danger)";
  }
}

/** Bu launcher'ın kendi hesap seçimini raporla (süreç-içi `--hesap` desteği). */
export async function aktifHesapAdi(): Promise<string> {
  try {
    return String(await invoke("cmd_aktif_hesap_secimi") || "");
  } catch {
    return "";
  }
}

/** Verilen hesapla İKİNCİ bir launcher penceresi aç (iki launcher = iki hesap). */
export async function openSecondLauncher(accountId: string): Promise<void> {
  try {
    await invoke("cmd_ikinci_launcher_ac", { accountId });
    toast("İkinci launcher açılıyor…", "ok");
  } catch (e) {
    toast(`İkinci launcher açılamadı: ${e}`, "err");
  }
}

function stageName(s: string): string {
  return ({
    manifest: "Sürüm bilgisi",
    download: "Dosyalar indiriliyor",
    java: "Java hazırlanıyor",
    mods: "Modlar hazırlanıyor",
    modpack: "Mod paketi kuruluyor",
    starting: "Başlatılıyor",
  } as Record<string, string>)[s] || s;
}

// Oyun kapandı → arayüzü tazele. Restart akışı Rust çekirdeğinde yürür.
// "game-started" = restart sonrası yeni oyun süreci → Play kilitli kalmalı
// "game-exit" yalnızca NORMAAL kapanışta activeId'i temizler.
let restartInProgress = false;
listen("curtain-status", (e: any) => {
  if (e.payload?.phase === "started") (window as any).__yikimRestart = true;
  if (e.payload?.phase === "closed") (window as any).__yikimRestart = false;
});

listen("game-started", (e: any) => {
  // restart sonrası yeni oyun süreci → Play kilitli kalsın
  launch.activeId = e.payload;
  // Restart sonrası da "son girilen paket" yeniden başlatılan paket olmalı.
  if (e.payload) launch.sonOynananId = String(e.payload);
  vitrinOyunDurumu(true);
  void refreshState(true);
});

listen("game-exit", async (e: any) => {
  // restart akışı devam ediyorsa activeId'i TEMİZLEME — oyun geri açılacak
  if ((window as any).__yikimRestart) return;
  const kapunan = String(e.payload?.instance_id || "");
  // Kapanan paket "en son girilen" olarak kalsın; eski seçili profil görünmesin.
  if (kapunan) launch.sonOynananId = kapunan;
  if (kapunan && kopyaOynuyor.has(kapunan)) {
    // kopya kapandı: ana oyun açıksa onun durumu kalsın
    kopyaKapandi(kapunan);
    return;
  }
  launch.activeId = null;
  kopyaOynuyor.clear();
  vitrinOyunDurumu(false);
  void refreshState(true);
});

// Global event'ler (mod kurulum + standart modlar bildirimleri)
listen("mod-install-progress", (e: any) => {
  const p = e.payload;
  if (p.phase === "done") toast(`Kuruldu: ${p.filename}`);
  if (p.phase === "error") toast(`Hata: ${p.filename}`, "err");
});
// Standart modlar canlı kurulum paneli: her indirilen mod anında listede görünür.
let smPanel: HTMLElement | null = null;
let smHideTimer: ReturnType<typeof setTimeout> | undefined;
listen("standard-mods-progress", (e: any) => {
  const p = e.payload;
  if (!p.total) return;
  if (!smPanel || !document.body.contains(smPanel)) {
    smPanel = document.createElement("div");
    smPanel.className = "sm-panel";
    smPanel.innerHTML = `
      <div class="sm-head">
        <span class="sm-title">Standart modlar kuruluyor</span>
        <span class="sm-count tnum" id="sm-count"></span>
      </div>
      <div class="progressbar sm-bar"><div id="sm-fill"></div></div>
      <div class="sm-list" id="sm-list"></div>
    `;
    document.body.appendChild(smPanel);
  }
  clearTimeout(smHideTimer);
  const count = smPanel.querySelector("#sm-count") as HTMLElement;
  const fill = smPanel.querySelector("#sm-fill") as HTMLElement;
  const list = smPanel.querySelector("#sm-list") as HTMLElement;
  count.textContent = `${p.done}/${p.total}`;
  fill.style.transform = `scaleX(${Math.min(1, p.done / p.total)})`;
  if (p.current) {
    const row = document.createElement("div");
    row.className = "sm-row done";
    row.textContent = `✓ ${p.current}`;
    list.appendChild(row);
    while (list.children.length > 8) list.firstElementChild?.remove();
    list.scrollTop = list.scrollHeight;
  }
  if (p.done >= p.total) {
    (smPanel.querySelector(".sm-title") as HTMLElement).textContent = "Standart modlar hazır";
    smHideTimer = setTimeout(() => { smPanel?.remove(); smPanel = null; }, 4000);
  }
});
// mod-install-progress: standart kurulum sırasında indirme başlangıçlarını da listeye yaz
listen("mod-install-progress", (e: any) => {
  const p = e.payload;
  if (p.phase !== "done" || !smPanel) return;
  // "✓ <ad>" satırları standard-mods-progress'ten geliyor; tekil kurulumlarda sessiz kal
});

// Oyun içi "Bağla" isteği: launcher açılır ve doğrulama kartına gidilir.
listen("yikim:sayfa", (e: any) => {
  const sayfa = String(e?.payload?.sayfa || "guvenlik");
  if (sayfa === "guvenlik" || sayfa === "settings") {
    navigate("settings");
    setTimeout(() => {
      document.getElementById("guvenlik-karti")?.scrollIntoView({ behavior: "smooth", block: "center" });
    }, 150);
  }
});

// Rust, rol/izin değişimini anında bildirir (`cmd_guvenlik_durum` emit eder).
// Arayüz yoklaması da aynı pencere olayını yayar → sayfalar tek yerden dinler.
listen("yikim:yetki", () => {
  // Önce yerel yetki özeti tazelenir (✕ rozeti, rol etiketi), sonra sayfalar.
  void guvenlikOzetYukle(true).finally(() => {
    renderAccountPill();
    window.dispatchEvent(new CustomEvent("yikim:yetki"));
  });
});

// ---------- Başlangıç ----------
export async function boot(): Promise<void> {
  try {
    // Kabuk ÖNCE çizilir: pencere ilk karede dolu görünür, durum okuması
    // arkada tamamlanır (açılış "beyaz ekran" hissi vermez).
    setupShell();
    await refreshState();
    registerPages();
    navigate("home");
    // İzin/doğrulama yoklaması: çizme izni düşünce kozmetikler ANINDA
    // kilitlenir (launcher + oyun), yeniden başlatma gerekmez.
    rolYoklamayiBaslat();
    // B maddesi: doğrulama/şifre hesap işlemleri sonrası Rust
    // `yikim:guvenlik` olayı yayar → ✕ işaretleri ve hesap listesi
    // ANINDA güncellenir (menü değiştirmeye gerek yok). Kota yakmaz:
    // yalnızca gerçek bir işlem olduğunda tetiklenir.
    guvenlikCanliDinleyici();
    // Sürükle-bırak + ilk kurulumda modern tema rehber turu (bir kez)
    startDropWatcher();
    maybeStartTour();
    // Otomatik güncelleme (v0.8.2): açılışta SESSİZ — güncelleme varsa kullanıcıya
    // sorulmaz, arka planda indirilip kurulur ve launcher kendini yeniden başlatır.
    // Linux .deb/.rpm kurulumlarında bu yapılamaz (paket yöneticisi izin ister) →
    // orada mevcut "paketi indir" akışına düşülür.
    void sessizGuncelleme();
    // Bildirim kutusu: zilin geçmişinden yeni-var noktası ilk açılışta dursun.
    bildirimKutuBaslat();
    bildirimZilIlkDurum();
    // .yikimpack çift tıklama: uygulama dışarıdan bir paketle açıldıysa
    // doğrudan "Paketler" sayfasına geç ve kurulumu kendiliğinden başlat.
    dinleYikimpackAc();
    dinlePaketHazir();
  } catch (e) {
    fatalBoot(e);
  }
}

/// .yikimpack çift tıklama: kayıtlı state tazeleme (döngüsel çözümleme
/// hatasını önlemek için doğrudan export edilmiş fonksiyona bakar).
const refreshStateRef = refreshState;

/// `.yikimpack` dosyasına çift tıklanınca çalışan akış.
/// Uygulama kapalıysa açılır ve paketi kendiliğinden kurar; açıksa doğrudan
/// "Paketler" sayfasına geçip yüklemeyi başlatır. Arayüzü MEŞGUL ETMEZ —
/// kurulum durumu sağ alttaki adım kartında canlı görünür.
///
/// Aynı anda BİRDEN FAZLA farklı paket kurulabilir: her kurulum kendi
/// kartını alır (`kimlik` = kurulum kimliği). Aynı paket iki kez açılırsa
/// sunucu reddeder (`paket_zaten_kuruluyor`) ve kullanıcıya söylenir.
async function dinleYikimpackAc(): Promise<void> {
  const { packKartBaslat, packKartHata, packKartTamam } = await import("./pack-kur");
  await listen("yikimpack-ac", async (e: any) => {
    const yol: string | undefined = e?.payload;
    if (!yol) return;
    const dosyaAdi = String(yol).split(/[\\/]/).pop() || String(yol);
    // Çift tıklama doğrudan kurulum başlatmaz: kullanıcı onaylar.
    const m = openModal(`
      <h3 style="margin-bottom:6px">Paket kurulacak</h3>
      <p><b id="yk-pack-ad"></b> yeni bir kurulum olarak kurulsun mu?<br />
      <span style="font-size:11px; color:var(--text-faint)">İçindeki sürüm listesi otomatik indirilir.</span></p>
      <div style="display:flex; gap:8px; margin-top:14px; justify-content:flex-end">
        <button class="btn ghost sm" id="yk-pack-no">İptal</button>
        <button class="btn primary sm" id="yk-pack-go">Paketi Kur</button>
      </div>`);
    const adEl = m.root.querySelector("#yk-pack-ad");
    if (adEl) adEl.textContent = dosyaAdi;
    let onay = false;
    m.root.querySelector("#yk-pack-no")?.addEventListener("click", () => m.close());
    m.root.querySelector("#yk-pack-go")?.addEventListener("click", () => { onay = true; m.close(); });
    await new Promise<void>((r) => {
      const iv = setInterval(() => {
        if (!document.body.contains(m.root)) { clearInterval(iv); r(); }
      }, 150);
    });
    if (!onay) { toast("Kurulum iptal edildi"); return; }
    const kimlik = `dosya:${yol}`;
    packKartBaslat("Paket açıldı — kurulum başlıyor", kimlik);
    navigate("instances");
    try {
      const inst = await invoke("cmd_import_pack_file", { path: yol, name: null });
      await refreshStateRef();
      packKartTamam(kimlik);
      toast(`${(inst as any).name || "Paket"} kuruldu ✓`, "ok");
      void (await import("./ram-uyari")).paketSonrasiRamUyarisi(inst);
    } catch (err) {
      const m = String(err);
      if (m.includes("paket_zaten_kuruluyor")) {
        toast("Bu paket şu anda zaten kuruluyor", "err");
        return;
      }
      packKartHata(m, kimlik);
    }
  });
}

/// Paket kurulumu BİTTİĞİNDE: o kurulumun LOG sayfasını kendiliğinden aç
/// + özel bildirim sesi çal (kullanıcı "ne oldu, indi mi?" diye sormasın).
async function dinlePaketHazir(): Promise<void> {
  const { packKartBitti } = await import("./pack-kur");
  await listen("pack-hazir", async (e: any) => {
    const instId: string | undefined = e?.payload?.instance_id;
    const ad: string = e?.payload?.ad || "paket";
    // Yeni kurulan paket de "son girilen" bilgisine yazılır; launcher açıldığında
    // kullanıcı ilk ekranda en yeni paketi görür.
    if (instId) launch.sonOynananId = instId;
    bitisSesi();
    bildirimEkle("kurulum", `${ad} hazır`, "Kurulum tamamlandı — log sayfası açıldı");
    packKartBitti(instId);
    if (instId) navigate("instances", `${instId}|log`);
    toast(`${ad} kuruldu — log sayfası açıldı`, "ok");
  });
}

/// İndirme/kurulum bitiş sesi (kısa, iki nota). Tarayıcı/launcher sesi kapalıysa
/// sessizce geçer — ses zorunlu DEĞİL, bildirim her zaman görünür.
function bitisSesi(): void {
  try {
    const Ctor = (window as any).AudioContext || (window as any).webkitAudioContext;
    if (!Ctor) return;
    const ctx = new Ctor();
    const cal = (t: number, frekans: number) => {
      const os = ctx.createOscillator();
      const kazanc = ctx.createGain();
      os.type = "sine";
      os.frequency.value = frekans;
      kazanc.gain.setValueAtTime(0.0001, t);
      kazanc.gain.exponentialRampToValueAtTime(0.14, t + 0.02);
      kazanc.gain.exponentialRampToValueAtTime(0.0001, t + 0.32);
      os.connect(kazanc).connect(ctx.destination);
      os.start(t);
      os.stop(t + 0.34);
    };
    const simdi = ctx.currentTime;
    cal(simdi, 660); // mi
    cal(simdi + 0.16, 990); // la
    setTimeout(() => ctx.close(), 900);
  } catch {
    // ses yoksa sorun değil
  }
}

/**
 * SESSİZ GÜNCELLEME (v0.8.2) — açılışta çalışır.
 *
 * KULLANICI İSTEĞİ: "Linux/Windows fark etmeksizin herkes anında, sormadan
 * güncellensin". Eski akış önce modal gösterip "İndir ve Kur"ü bekliyordu;
 * bu sayede güncellemeyen kullanıcı kalıyordu (ör. "Sonra"ya basıp
 * unutanlar). Artık:
 *
 *   Windows / macOS        → indir + kur + launcher'ı yeniden başlat (sormadan)
 *   Linux AppImage         → aynı şekilde sessiz
 *   Linux .deb / .rpm      → paket yöneticisi izin istediğinden kendini
 *                            güncelleyemez → sessiz yolda "paketi indir" akışına
 *                            devam eder (çünkü orada hiçbir seçenek yok)
 *   Zorunlu (minimum)      → aynı şekilde sessiz (kilit zaten vardı ama artık
 *                            onay da istenmiyor)
 *
 * Hata olursa SESSİZCE geçilir: güncelleme kontrolü açılışı asla bozmaz.
 */
async function sessizGuncelleme(): Promise<void> {
  try {
    const mod = await import("@tauri-apps/plugin-updater");
    const update = await mod.check();
    if (!update?.available) return;

    let bilgi: { os?: string; bundle?: string } = {};
    try {
      bilgi = (await invoke("cmd_guncelleme_bilgi")) as { os?: string; bundle?: string };
    } catch {
      /* eski çekirdek: bilgi yok sayılır */
    }
    const paketYonetimli =
      bilgi.os === "linux" && (bilgi.bundle === "deb" || bilgi.bundle === "rpm");
    if (paketYonetimli) {
      // Sessiz güncelleme mümkün değil → mevcut "paketi indir" penceresi.
      void checkForUpdate();
      return;
    }

    const surum = String((update as any)?.version ?? "");
    toast(`Yeni sürüm bulundu${surum ? ` (v${surum})` : ""} — arka planda indiriliyor…`);

    // İndirme yarıda kesilirse (bağlantı hatası / 1 GB gibi büyük dosyada
    // zaman aşımı) sessizce pes etme: temiz bir kontrolle en fazla 2 kez dene.
    // İlerleme GERÇEK bayt oranından hesaplanır (eskiden her parçada +1
    // sayıldığı için %75'te takılı görünüyordu).
    let kurulacak = update;
    let indirildi = false;
    for (let deneme = 1; deneme <= 2 && !indirildi; deneme++) {
      try {
        if (deneme > 1) {
          const yeni = await mod.check();
          if (!yeni?.available) return;
          kurulacak = yeni;
        }
        let gelen = 0;
        let toplam = 0;
        let sonEsik = -1;
        await kurulacak.download((event: any) => {
          if (event.event === "Started") {
            gelen = 0;
            toplam = Number(event.data?.contentLength ?? 0);
            sonEsik = -1;
          } else if (event.event === "Progress") {
            gelen += Number(event.data?.chunkLength ?? 0);
          } else if (event.event === "Finished") {
            if (toplam > 0) gelen = toplam;
          }
          if (toplam > 0) {
            const yuzde = Math.max(0, Math.min(100, Math.round((gelen / toplam) * 100)));
            const esik = Math.floor(yuzde / 25) * 25;
            if (esik > sonEsik && esik < 100) {
              sonEsik = esik;
              toast(`Güncelleme indiriliyor… %${yuzde}`);
            }
          }
        });
        indirildi = true;
      } catch {
        if (deneme < 2) await new Promise((r) => setTimeout(r, 3000));
      }
    }
    if (!indirildi) {
      toast("Güncelleme indirilemedi — sonraki açılışta tekrar denenecek", "err");
      return;
    }
    toast("Güncelleme kuruluyor — launcher yeniden başlıyor…");
    try {
      await kurulacak.install();
    } catch {
      toast("Güncelleme kurulamadı — sonraki açılışta tekrar denenecek", "err");
      return;
    }
    if (bilgi.os === "linux") {
      // Linux AppImage: eklenti dosyayı günceller ama süreci yeniden başlatmaz.
      // Yeni AppImage'ı ayrı süreç olarak aç; bu süreç kapanır (eskiden burada
      // yalnızca exit vardı — launcher kapanıp bir daha açılmıyordu).
      try {
        await invoke("cmd_guncelleme_sonrasi_ac");
        return;
      } catch (e) {
        toast(`Güncelleme kuruldu ama launcher yeniden başlatılamadı: ${String(e)}`, "err");
        return;
      }
    }
    // NSIS kurulumu exe'yi değiştirir; çağıran (biz) kapanmalı. Oyun ayrı süreç
    // olduğu için kesintiye uğramaz.
    setTimeout(() => {
      try {
        T.process.exit(0);
      } catch {
        window.location.reload();
      }
    }, 900);
  } catch {
    // çevrimdışı / endpoint yok / imza sorunu — sessizce geç, elle güncelleme
    // Ayarlar sayfasından yapılabilir.
  }
}

/// GitHub'dan yeni sürüm kontrolü → varsa "indir ve kur" onayı.
/// İmza doğrulaması Tauri updater içinde: geçersiz imza = kurulum REDDEDİLİR.
///
/// ZORUNLU GÜNCELLEME: `latest.json` içinde `minimum` alanı varsa ve kurulu
/// sürüm onun altındaysa "Sonra" düğmesi çıkmaz — kullanıcı güncellemeden
/// launcher'ı kullanamaz (kapatma tuşu da kapalıdır). Eski sürümler bu alanı
/// tanımaz; onlar için normal (isteğe bağlı) güncelleme penceresi görünür.
async function checkForUpdate(): Promise<void> {
  try {
    const mod = await import("@tauri-apps/plugin-updater");
    const update = await mod.check();
    if (!update?.available) return;
    const raw = (update as any)?.rawJson ?? {};
    const min = String(raw?.minimum ?? "").trim();
    const surumKarsilastir = (a: string, b: string): number => {
      const p = (s: string) => s.replace(/^v/i, "").split(".").map((n) => parseInt(n, 10) || 0);
      const x = p(a);
      const y = p(b);
      for (let i = 0; i < Math.max(x.length, y.length); i++) {
        const f = (x[i] ?? 0) - (y[i] ?? 0);
        if (f !== 0) return f;
      }
      return 0;
    };
    const mevcut = String((update as any)?.currentVersion ?? "");
    const zorunluHam = !!min && surumKarsilastir(mevcut, min) < 0;

    // Linux .deb / .rpm: paket yöneticisi yönetici izni ister, GUI'den çalışan
    // `sudo` çoğu masaüstünde başarısız olur → kendini güncelleyemez.
    // Bu yüzden ZORUNLU kilidi uygulanmaz (yoksa kullanıcı ne güncelleyebilir
    // ne de launcher'ı kullanabilir — kilitlenip kalırdı).
    let bilgi: { os?: string; bundle?: string } = {};
    try {
      bilgi = (await invoke("cmd_guncelleme_bilgi")) as { os?: string; bundle?: string };
    } catch {
      /* eski çekirdek: bilgi yok sayılır */
    }
    const paketYonetimli =
      bilgi.os === "linux" && (bilgi.bundle === "deb" || bilgi.bundle === "rpm");
    const zorunlu = zorunluHam && !paketYonetimli;

    if (paketYonetimli) {
      const rpm = bilgi.bundle === "rpm";
      const anahtar = rpm ? "linux-x86_64-rpm" : "linux-x86_64-deb";
      const platform =
        raw?.platforms?.[anahtar] ??
        raw?.platforms?.["linux-x86_64-deb"] ??
        raw?.platforms?.["linux-x86_64"];
      const url = String(
        platform?.url ||
          `https://github.com/YKSAMI1/yikimlient/releases/tag/v${update.version}`,
      );
      const { root, close } = openModal(`
        <h2>Güncelleme Var</h2>
        <div class="sub">YIKIMLient <b>v${update.version}</b> hazır. Değişiklik notları:</div>
        <div style="margin:12px 0; max-height:160px; overflow-y:auto; user-select:text; color:var(--text-dim); font-size:12.5px; line-height:1.55">
          ${(update.body || "Değişiklik notu yok.").split("\n").map((l: string) => `<div>${kacisHtml(l)}</div>`).join("")}
        </div>
        <p class="gv-mini" style="margin:0 0 10px; color:var(--text-dim); line-height:1.6">
          Bu kurulum <b>${rpm ? ".rpm" : ".deb"}</b> paketiyle yapıldı. Paket yöneticisi
          yönetici izni istediği için launcher kendini sessizce güncelleyemiyor.
          Yeni paketi indirip dosyayı çift tıkla (ya da
          <code>sudo ${rpm ? "rpm -U" : "dpkg -i"} dosya.${rpm ? "rpm" : "deb"}</code>) —
          ayarların ve hesapların korunur.
        </p>
        <div style="display:flex; gap:10px; justify-content:flex-end; margin-top:6px">
          <button class="btn ghost" id="upd-later">Sonra</button>
          <button class="btn primary" id="upd-indir">Paketi indir (${rpm ? ".rpm" : ".deb"})</button>
        </div>
      `);
      root.querySelector("#upd-later")?.addEventListener("click", () => close());
      root.querySelector("#upd-indir")?.addEventListener("click", async () => {
        try {
          await openExternal(url);
          close();
        } catch (e) {
          toast(`Bağlantı açılamadı: ${e}`, "err");
        }
      });
      return;
    }

    const baslik = zorunlu
      ? "Zorunlu Güncelleme"
      : "Güncelleme Var";
    const aciklama = zorunlu
      ? `Eski sürümdesin (v${mevcut}). Bu güncelleme zorunlu — launcher'ı kullanmaya devam etmek için v${update.version} olmalısın.`
      : `YIKIMLient <b>v${update.version}</b> hazır. Değişiklik notları:`;
    const { root, close } = openModal(`
      <h2>${baslik}</h2>
      <div class="sub">${aciklama}</div>
      <div style="margin:12px 0; max-height:180px; overflow-y:auto; user-select:text; color:var(--text-dim); font-size:12.5px; line-height:1.55">
        ${(update.body || "Değişiklik notu yok.").split("\n").map((l: string) => `<div>${kacisHtml(l)}</div>`).join("")}
      </div>
      <div style="display:flex; gap:10px; justify-content:flex-end; margin-top:6px">
        ${zorunlu ? "" : `<button class="btn ghost" id="upd-later">Sonra</button>`}
        <button class="btn ${zorunlu ? "danger" : "primary"}" id="upd-go">${zorunlu ? "Şimdi güncelle (zorunlu)" : "İndir ve Kur"}</button>
      </div>
      ${zorunlu ? `<p class="gv-mini" style="margin:8px 0 0; color:var(--text-faint)">Güncelleme indirilip kurulana kadar launcher kullanılamaz.</p>` : ""}
    `);
    // Zorunlu güncellemede modal kapatılamaz (boş alan / Esc tıklaması işe yaramaz).
    if (zorunlu) {
      root.addEventListener("click", (e) => e.stopPropagation());
    }
    root.querySelector("#upd-later")?.addEventListener("click", () => close());
    root.querySelector("#upd-go")?.addEventListener("click", async () => {
      const btn = root.querySelector("#upd-go") as HTMLButtonElement;
      btn.disabled = true;
      btn.textContent = "İndiriliyor…";
      try {
        let received = 0;
        let total = 0;
        await update.download((event: any) => {
          switch (event.event) {
            case "Started": total = event.data.contentLength ?? 0; break;
            case "Progress": received += event.data.chunkLength; break;
            case "Finished": btn.textContent = "Kuruluyor…"; break;
          }
          if (total > 0) btn.textContent = `İndiriliyor… %${Math.round((received / total) * 100)}`;
        });
        await update.install();
        toast("Güncelleme kuruldu — launcher yeniden başlıyor");
        setTimeout(() => { try { T.process.exit(0); } catch { window.location.reload(); } }, 900);
      } catch (e) {
        btn.disabled = false;
        btn.textContent = "İndir ve Kur";
        toast(`Güncelleme başarısız: ${e}`, "err");
      }
    });
  } catch {
    // güncelleme kontrolü sessizce atlanır (çevrimdışı / endpoint yok) — boot bozulmaz
  }
}

/// Açılış patlarsa ölü siyah pencere yerine hatayı EKRANDA göster.
function fatalBoot(e: unknown): void {
  const app = document.getElementById("app");
  const msg = e instanceof Error ? (e.stack || e.message) : String(e);
  console.error("boot hatası:", e);
  if (app) {
    app.innerHTML = `
      <div style="height:100%; display:flex; flex-direction:column; align-items:center; justify-content:center; gap:12px; padding:40px; text-align:center">
        <div style="font-size:13px; color:var(--text-dim)">Açılışta bir şeyler ters gitti:</div>
        <pre style="user-select:text; font-family:var(--font-mono); font-size:11.5px; color:var(--danger); white-space:pre-wrap; word-break:break-word; max-width:640px; background:var(--bg2); border:1px solid var(--hairline-strong); border-radius:var(--radius); padding:14px 18px; margin:0">${msg}</pre>
      </div>`;
  }
}

/// SICAK ARAYÜZ TAKİBİ — launcher AÇIKKEN yayınlanan yeni arayüz paketi
/// kendiliğinden uygulanır. `surum.txt` her istekte ETKİN arayüz klasöründen
/// sunulur (Rust `yikim_ui::etkin_dir`); sıcak paket indirilip aktif.json
/// yazılınca bu dosya değişir. Açılışta okuduğumuz sürümden farklıysa sayfa
/// tazelenir — böylece "kapat-aç" gerekmez.
function arayuzSurumIzle(): void {
  if (!(window as unknown as { __TAURI__?: unknown }).__TAURI__) return; // tarayıcı önizlemesi
  const oku = async (): Promise<string | null> => {
    try {
      const y = await fetch(`surum.txt?t=${Date.now()}`, { cache: "no-store" });
      if (!y.ok) return null;
      const t = (await y.text()).trim();
      return t || null;
    } catch {
      return null;
    }
  };
  void (async () => {
    const baslangic = await oku();
    if (!baslangic) return;
    const kontrol = async (): Promise<void> => {
      // Açık modal varken (örn. güncelleme onayı) tazeleme yapma.
      if (document.querySelector(".modal-backdrop")) return;
      const simdi = await oku();
      if (simdi && simdi !== baslangic) window.location.reload();
    };
    // Yalnız açılışta: sıcak paket indirildiyse birkaç saniye içinde uygula.
    // Sürekli yoklama YOK (internet/CPU tasarrufu) — istek yerel dosyaya gider.
    for (const ms of [4_000, 12_000, 30_000, 60_000]) setTimeout(() => void kontrol(), ms);
  })();
}

boot();
arayuzSurumIzle();
