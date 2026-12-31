import { el, fmtBytes, fmtDuration, fileSrc, icon, invoke, kopyaOynuyor, lamp, launch, listen, nav, navigate, openLoginModal, openModal, oyunAcikMi, state, toast } from "../main";
import { packKartBaslat, packKartHata, packKartTamam } from "../pack-kur";
import { paketSonrasiRamUyarisi, ramUyarisiHtml } from "../ram-uyari";
import { bildirimEkle } from "../bildirim";
import { enterRows } from "../motion";
import { loaderIcon } from "../loader-icons";

let selectedId: string | null = null;

/// Tarayıcı `confirm` yerine uygulama içi "Emin misin?" onay penceresi.
function onaySor(baslik: string, govde: string, onayMetni = "Sil"): Promise<boolean> {
  return new Promise((coz) => {
    const { root, close } = openModal(`
      <h2>${baslik}</h2>
      <div class="sub" style="margin-bottom:16px">${govde}</div>
      <div style="display:flex; gap:10px; justify-content:flex-end">
        <button class="btn" id="on-vazgec">Vazgeç</button>
        <button class="btn danger" id="on-tamam">${onayMetni}</button>
      </div>`);
    let bitti = false;
    const tus = (e: KeyboardEvent) => {
      if (e.key === "Escape") bitir(false);
    };
    const bitir = (v: boolean) => {
      if (bitti) return;
      bitti = true;
      window.removeEventListener("keydown", tus);
      close();
      coz(v);
    };
    window.addEventListener("keydown", tus);
    root.querySelector("#on-vazgec")?.addEventListener("click", () => bitir(false));
    root.querySelector("#on-tamam")?.addEventListener("click", () => bitir(true));
    const arka = root.parentElement as HTMLElement | null;
    arka?.addEventListener("click", (e) => {
      if (e.target === arka) bitir(false);
    });
  });
}

const kacisHtml = (s: string): string =>
  String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/// Kapak render — MP4/GIF (animasyonlu) + PNG/JPG (statik).
/// MP4: <video> ile sonsuz döngü, sessiz, ekran dolduran.
/// GIF: <img> (tarayıcı natif döngü yapar).
/// Optimizasyon: IntersectionObserver — ekranda DEĞİLSE video dururulur.
function renderCover(cover: string): string {
  const src = fileSrc(cover);
  const lower = cover.toLowerCase();
  if (lower.endsWith(".mp4") || lower.endsWith(".webm")) {
    return `<div class="inst-cover video-cover"><video src="${src}" autoplay loop muted playsinline disablepictureinpicture preload="metadata"></video></div>`;
  }
  if (lower.endsWith(".gif")) {
    return `<div class="inst-cover gif-cover"><img src="${src}" draggable="false" alt="" /></div>`;
  }
  return `<div class="inst-cover" style="background-image:url('${src}')"></div>`;
}

/// Ekranda görünmeyen MP4'leri durdur — CPU/RAM tasarrufu.
function optimizeVideos(root: HTMLElement): void {
  const videos = root.querySelectorAll(".video-cover video");
  if (!videos.length) return;
  const obs = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      const v = entry.target as HTMLVideoElement;
      if (entry.isIntersecting) {
        v.play().catch(() => {});
      } else {
        v.pause();
      }
    }
  }, { threshold: 0.05 });
  videos.forEach((v) => obs.observe(v));
}

/** Ağ çağrısı süresinde dönmezse null döner — arayüz spinner'da kilitlenmesin. */
function zamanAsimi<T>(p: Promise<T>, ms: number): Promise<T | null> {
  return Promise.race([
    p.catch(() => null),
    new Promise<null>((coz) => setTimeout(() => coz(null), ms)),
  ]);
}

export function renderInstances(root: HTMLElement): void {
  // "Kurulumu Yönet" / "paket hazır → log sayfası" gibi dış bağlantılarla
  // gelindiyse hedefi al. Hedef "kimlik|sekme" biçiminde olabilir:
  // paket kurulumu bitince launcher doğrudan LOG sekmesini açar.
  let ilkSekme: TabId | undefined;
  if (nav.param && nav.param.includes("|")) {
    const [kimlik, sekme] = nav.param.split("|");
    nav.param = kimlik;
    ilkSekme = sekme as TabId;
  }
  if (nav.param && state.instances.find((i) => i.id === nav.param)) {
    selectedId = nav.param;
    nav.param = undefined;
    renderDetail(root, selectedId, ilkSekme);
    return;
  }
  if (selectedId && state.instances.find((i) => i.id === selectedId)) {
    renderDetail(root, selectedId, ilkSekme);
    return;
  }
  renderGrid(root);
}

function renderGrid(root: HTMLElement): void {
  root.innerHTML = `
    <div class="page-wrap">
    <div class="page-header anim-fade-up row-between">
      <div>
        <h1>Paketler</h1>
        <p>Kurulumlarını yönet, yeni profiller oluştur.</p>
      </div>
      <div style="display:flex; gap:8px">
        <button class="btn ghost" id="btn-import" title=".yikimpack / .mrpack / .zip paket dosyası içe aktar">${icon("box")} Paket İçe Aktar</button>
        <button class="btn ghost" id="btn-export" title="Bu kurulumu .yikimpack olarak paylaş">${icon("share")} Paketi Paylaş</button>
        <button class="btn primary" id="btn-new">${icon("plus")} Yeni Kurulum</button>
      </div>
    </div>
    <div class="inst-grid" id="inst-grid"></div>
    <div class="exp-popular" id="inst-popular">
      <div class="section-head">
        <h2 class="dim-cap">EN ÇOK İNDİRİLEN PAKETLER</h2>
      </div>
      <div class="popular-strip" id="popular-strip"><div class="spinner" style="margin:26px auto"></div></div>
    </div>
    </div>
  `;
  const grid = root.querySelector("#inst-grid") as HTMLElement;
  if (!state.instances.length) {
    grid.innerHTML = `
      <div class="empty-state">
        ${icon("play")}
        <h3 style="margin-top:14px">İlk kurulumunu oluştur</h3>
        <p style="margin:8px 0 16px">Sürüm ve modloader'ı seç — Java dahil gerisini biz hallederiz.</p>
        <button class="btn primary lg" id="empty-new">Kurulum Oluştur</button>
      </div>`;
    grid.querySelector("#empty-new")?.addEventListener("click", () => openCreateWizard());
  } else {
    for (const inst of state.instances) {
      const iconIsFile = inst.icon && (inst.icon.includes("/") || inst.icon.includes("\\"));
      const iconHtml = iconIsFile
        ? `<img src="${fileSrc(inst.icon)}" draggable="false" onerror="window.__iconFallback && window.__iconFallback(this,'mod-fallback','play')" />`
        : (inst.icon || "🔥");
      const playing = oyunAcikMi(inst.id);
      const anaOyun = launch.activeId === inst.id;
      const card = el(`
        <div class="inst-card card hover ${inst.cover ? "has-cover" : ""}" data-id="${inst.id}" title="${inst.name} — yönet">
          ${inst.cover ? renderCover(inst.cover) : ""}
          <div class="inst-top">
            <div class="inst-icon">${iconHtml}</div>
            <div class="inst-info">
              <h3>${inst.name}</h3>
              <div class="inst-meta">
                <span class="chip gray">${loaderName(inst.mod_loader)} ${inst.mc_version}</span>
                ${playing ? `<span class="chip green">oynuyor</span>` : ""}
              </div>
            </div>
            ${lamp(playing ? "warn" : "ok", "card-lamp")}
          </div>
          <div class="inst-stats tnum">
            <span title="Bellek">${inst.ram_mb} MB</span>
            <span title="Son oynanış">Son: ${inst.last_played ? new Date(inst.last_played).toLocaleDateString("tr-TR") : "hiç"}</span>
            <span title="Toplam süre">${fmtDuration(inst.playtime_ms)}</span>
          </div>
          <div class="inst-actions">
            <button class="btn primary card-play" ${launch.activeId ? "disabled" : ""}>
              ${launch.activeId ? `${icon("clock")} Açık` : `${icon("play")} Oyna`}
            </button>
            ${anaOyun ? `<button class="btn danger card-stop" title="Oyunu kapat">${icon("stop")} Durdur</button>` : ""}
            <button class="btn ghost card-manage">Yönet</button>
          </div>
        </div>
      `);
      card.addEventListener("click", async (e) => {
        if ((e.target as HTMLElement).closest(".card-play")) {
          if (!state.accounts.length) return openLoginModal();
          const { launchInstance } = await import("../main");
          launchInstance(inst.id);
          return;
        }
        if ((e.target as HTMLElement).closest(".card-stop")) {
          // Durdur ANINDA yanıt versin: arayüz durumu hemen temizlenir, komut
          // arka planda süreçleri kapatır (v0.10.53).
          launch.activeId = null;
          kopyaOynuyor.delete(inst.id);
          try { await invoke("cmd_kill_game"); } catch { /* zaten kapalıysa sorun değil */ }
          const { refreshState } = await import("../main");
          await refreshState(true);
          return;
        }
        selectedId = inst.id;
        renderDetail(root, inst.id);
      });
      grid.appendChild(card);
    }
    enterRows(Array.from(grid.querySelectorAll(".inst-card")));
  optimizeVideos(grid); // ekranda olmayan videoları durdur
  }
  root.querySelector("#btn-new")?.addEventListener("click", () => openCreateWizard());
  root.querySelector("#btn-import")?.addEventListener("click", () => importPackFile().catch(() => {}));
  root.querySelector("#btn-export")?.addEventListener("click", () => exportPickInstance());

  // Popüler mod paketleri — tıklayınca Keşfet'te o paket açılır
  loadPopularPacks();
}

/// Yerel .mrpack / CurseForge .zip paket dosyasını içe aktar.
/// Dosya seçici Rust tarafında (dialog plugin) açılır; format otomatik algılanır.
/// Canlı adım kartı (sağ alt): tüm kurulum aşamalarını gösterir.
async function importPackFile(): Promise<void> {
  const path = await invoke("cmd_pick_pack_file");
  if (!path) return; // kullanıcı iptal etti
  packKartBaslat("Yerel paket kurulumu");
  try {
    const inst = await invoke("cmd_import_pack_file", { path });
    const { refreshState } = await import("../main");
    await refreshState();
    packKartTamam();
    toast(`${(inst as any).name || "Paket"} kuruldu!`, "ok");
    navigate("instances");
    void paketSonrasiRamUyarisi(inst);
  } catch (e) {
    packKartHata(String(e));
    toast(`Paket içe aktarılamadı: ${e}`, "err");
  }
}

/// Hangi kurulumun paylaşılacağını SORAR (varsayılan olarak seçili kurulum),
/// sonra içerik kutularını gösterir. Artık "en üstteki paket" otomatik seçilmez.
async function exportPickInstance(): Promise<void> {
  const { openModal, toast } = await import("../main");
  const { root, close } = openModal(`
    <h2>Paketi Paylaş</h2>
    <div class="sub">Hangi kurulumu paylaşmak istiyorsun?</div>
    <div class="share-picker">
      ${state.instances.map((i) => `
        <button class="share-pick ${i.id === (selectedId || state.instances[0]?.id) ? "sel" : ""}" data-id="${i.id}">
          <span class="sp-ik">${i.mod_loader === "fabric" ? "🧵" : i.mod_loader === "neoforge" ? "⚙️" : "📦"}</span>
          <span class="sp-ad">${i.name}</span>
          <span class="sp-meta">${i.mod_loader} ${i.mc_version}</span>
        </button>`).join("")}
    </div>
    <div style="display:flex; gap:8px; margin-top:16px">
      <button class="btn primary" id="sh-devam">Devam</button>
      <button class="btn ghost" id="sh-no">İptal</button>
    </div>
  `);
  root.querySelector("#sh-no")?.addEventListener("click", close);
  let secilen = selectedId || state.instances[0]?.id || "";
  root.querySelectorAll(".share-pick").forEach((b) => {
    b.addEventListener("click", () => {
      root.querySelectorAll(".share-pick").forEach((x) => x.classList.remove("sel"));
      b.classList.add("sel");
      secilen = (b as HTMLElement).dataset.id!;
    });
  });
  root.querySelector("#sh-devam")?.addEventListener("click", () => {
    const hedef = state.instances.find((i) => i.id === secilen);
    if (!hedef) { toast("Bir kurulum seç", "err"); return; }
    close();
    exportPackFile(hedef.id, hedef.name);
  });
}

/// Kurulumu `.yikimpack` olarak paylaş.
/// Modlar HER ZAMAN gider; dünyalar/dokular/ayarlar kullanıcı onaylı ekler.
/// `ultraHafif` (varsayılan): modlar paketİNE gömülmez, sürüm numarası
 /// Modrinth'ten çözülüp indirme bağlantısı yazılır — paket birkaç MB olur.
/// `tam`: her mod bayt olarak gömülür (modlar dağıtım sitesinden kalkmışsa
/// kurulum yine de çalışsın diye). İki mod aynı ekranda seçilir.
async function exportPackFile(instanceId: string, instAd?: string): Promise<void> {
  const inst = state.instances.find((i) => i.id === instanceId);
  if (!inst) return;
  const { openModal, toast } = await import("../main");
  const { root, close } = openModal(`
    <h2>Paketi Paylaş</h2>
    <div class="sub"><b>${instAd || inst.name}</b> — .yikimpack dosyası oluştur. Bu dosyaya çift tıklayan
    herkes YIKIMLient ile kurulumu yapabilir.</div>
    <div class="share-modlar">
      <button class="share-mod sel" data-ultra="1">
        <b>Küçük paket</b>
        <em>Modlar gömülmez, Modrinth bağlantısı yazılır — birkaç MB. (Modrinth'e erişim şart.)</em>
      </button>
      <button class="share-mod" data-ultra="0">
        <b>Tam paket</b>
        <em>Tüm mod dosyaları gömülür — büyük olur ama bağlantı önemli değil.</em>
      </button>
    </div>
    <div class="share-kutular">
      <label class="share-kutu kapali"><input type="checkbox" checked disabled /><span>Modlar<em>her zaman</em></span></label>
      <label class="share-kutu"><input type="checkbox" id="sh-config" checked /><span>Yapılandırma dosyaları<em>config/</em></span></label>
      <label class="share-kutu"><input type="checkbox" id="sh-saves" /><span>Dünyalar<em>saves/</em></span></label>
      <label class="share-kutu"><input type="checkbox" id="sh-rp" /><span>Doku paketleri<em>resourcepacks/</em></span></label>
      <label class="share-kutu"><input type="checkbox" id="sh-sp" /><span>Shader paketleri<em>shaderpacks/</em></span></label>
      <label class="share-kutu"><input type="checkbox" id="sh-opts" /><span>Oyun ayarları<em>options.txt, sunucu listesi</em></span></label>
    </div>
    <p class="share-not">Masaüstüne kaydedilir. "Küçük paket"te sadece ayarlar/dünyalar dosya olarak gider.</p>
    <div style="display:flex; gap:8px; margin-top:16px">
      <button class="btn primary" id="sh-go">Oluştur</button>
      <button class="btn ghost" id="sh-no">İptal</button>
    </div>
  `);
  let ultra = true;
  root.querySelectorAll(".share-mod").forEach((b) => {
    b.addEventListener("click", () => {
      root.querySelectorAll(".share-mod").forEach((x) => x.classList.remove("sel"));
      b.classList.add("sel");
      ultra = (b as HTMLElement).dataset.ultra === "1";
    });
  });
  root.querySelector("#sh-no")?.addEventListener("click", close);
  root.querySelector("#sh-go")?.addEventListener("click", async () => {
    const secenek = {
      config: (root.querySelector("#sh-config") as HTMLInputElement).checked,
      saves: (root.querySelector("#sh-saves") as HTMLInputElement).checked,
      resourcepacks: (root.querySelector("#sh-rp") as HTMLInputElement).checked,
      shaderpacks: (root.querySelector("#sh-sp") as HTMLInputElement).checked,
      options: (root.querySelector("#sh-opts") as HTMLInputElement).checked,
      ultraHafif: ultra,
    };
    close();
    // Kimlikli kart: paylaşım da kendi ilerleme kartına sahip (kurulum
    // kartlarıyla çakışmasın).
    packKartBaslat(`${instAd || inst.name} paketleniyor`, `aktar:${instanceId}`);
    try {
      const yol = await invoke("cmd_export_yikimpack", { instanceId, secenek }) as string;
      packKartTamam(`aktar:${instanceId}`);
      bildirimEkle("kurulum", "Paylaşım paketi hazır", `${instAd || inst.name}.yikimpack — ${yol}`);
      toast(`Paket hazır: ${yol}`, "ok");
    } catch (e) {
      packKartHata(String(e), `aktar:${instanceId}`);
      bildirimEkle("sistem", "Paket oluşturulamadı", String(e));
    }
  });
}

async function loadPopularPacks(): Promise<void> {
  const strip = document.querySelector("#popular-strip") as HTMLElement | null;
  if (!strip) return;
  try {
    const popular: any[] = await invoke("cmd_repos_popular", { kind: "modpack", loader: "" });
    strip.innerHTML = "";
    for (const r of popular) {
      const card = el(`
        <div class="card hover popular-card">
          ${r.icon_url
            ? `<img class="pc-icon" src="${r.icon_url}" loading="lazy" draggable="false" onerror="window.__iconFallback && window.__iconFallback(this,'pc-icon ph','box')" />`
            : `<div class="pc-icon ph">${icon("box")}</div>`}
          <div class="pc-body">
            <div class="pc-title">${r.title}</div>
            <div class="pc-meta">${icon("dl")} ${fmtDownloads(r.downloads)}</div>
          </div>
        </div>
      `);
      card.addEventListener("click", () => navigate("explore", "kind:modpack"));
      strip.appendChild(card);
    }
  } catch {
    strip.innerHTML = `<p class="pc-fail">Popüler paketler yüklenemedi.</p>`;
  }
}

function fmtDownloads(n: number): string {
  if (n >= 1e6) return `${(n / 1e6).toFixed(1)}M`;
  if (n >= 1e3) return `${(n / 1e3).toFixed(0)}K`;
  return String(n);
}

function loaderName(l: string): string {
  return { vanilla: "Vanilla", fabric: "Fabric", forge: "Forge" }[l] || l;
}

// ==================== Detay görünümü ====================

type TabId = "mods" | "content" | "java" | "log" | "analytics" | "settings";

function renderDetail(root: HTMLElement, id: string, ilkSekme?: TabId): void {
  const inst = state.instances.find((i) => i.id === id);
  if (!inst) { selectedId = null; renderGrid(root); return; }
  const iconIsFile = inst.icon && (inst.icon.includes("/") || inst.icon.includes("\\"));
  const iconHtml = iconIsFile
    ? `<img src="${fileSrc(inst.icon)}" draggable="false" onerror="window.__iconFallback && window.__iconFallback(this,'mod-fallback','play')" />`
    : (inst.icon || "🔥");
  root.innerHTML = `
    <div class="detail-header anim-fade-up">
      <button class="btn ghost back-btn" title="Geri">${icon("back")}</button>
      <div class="inst-icon xl">${iconHtml}</div>
      <div>
        <h1>${inst.name}</h1>
        <div class="inst-meta">
          <span class="chip gray">${loaderName(inst.mod_loader)} ${inst.mc_version}</span>
          <span class="chip gray">${inst.ram_mb} MB RAM</span>
          <span class="chip gray">${fmtDuration(inst.playtime_ms)} oynanış</span>
        </div>
      </div>
      <div style="flex:1"></div>
      <button class="btn primary lg" id="detail-play" ${launch.activeId ? "disabled" : ""}>${launch.activeId ? `${icon("clock")} Oyun Açık` : `${icon("play")} Oyna`}</button>
      ${launch.activeId === inst.id ? `<button class="btn danger lg" id="detail-stop" title="Oyunu kapat">${icon("stop")} Durdur</button>` : ""}
    </div>
    <div class="tabs anim-fade-up">
      <button class="tab active" data-tab="mods">${icon("puzzle")} Modlar</button>
      <button class="tab" data-tab="content">${icon("box")} Doku & Dünya</button>
      <button class="tab" data-tab="java">${icon("mug")} Java</button>
      <button class="tab" data-tab="log">${icon("term")} Log</button>
      <button class="tab" data-tab="analytics">${icon("chart")} Analiz</button>
      <button class="tab" data-tab="settings">${icon("gear")} Ayarlar</button>
    </div>
    <div class="tab-content" id="tab-content"></div>
  `;
  root.querySelector(".back-btn")?.addEventListener("click", () => {
    selectedId = null;
    renderGrid(root);
  });
  root.querySelector("#detail-play")?.addEventListener("click", async () => {
    if (!state.accounts.length) return openLoginModal();
    const { launchInstance } = await import("../main");
    launchInstance(inst.id);
    // Oyun açılınca doğrudan Log sekmesi: kullanıcı "başladı mı, hata var mı?"
    // sorusunun cevabını sekmeleri karıştırmadan görsün.
    (root.querySelector('.tab[data-tab="log"]') as HTMLElement | null)?.click();
  });
  root.querySelector("#detail-stop")?.addEventListener("click", async () => {
    // Durdur ANINDA yanıt versin: arayüz durumu hemen temizlenir, komut
    // arka planda süreçleri kapatır (v0.10.53).
    launch.activeId = null;
    kopyaOynuyor.delete(inst.id);
    const btn = root.querySelector("#detail-stop") as HTMLButtonElement | null;
    if (btn) { btn.disabled = true; btn.innerHTML = `${icon("stop")} Durduruluyor…`; }
    try { await invoke("cmd_kill_game"); } catch { /* zaten kapalıysa sorun değil */ }
    const { refreshState } = await import("../main");
    await refreshState(true);
  });
  const SEKME_SIRA: TabId[] = ["mods", "content", "java", "log", "analytics", "settings"];
  root.querySelectorAll(".tab").forEach((t) => {
    t.addEventListener("click", () => {
      root.querySelectorAll(".tab").forEach((x) => x.classList.remove("active"));
      t.classList.add("active");
      const tab = (t as HTMLElement).dataset.tab as TabId;
      const content = root.querySelector("#tab-content") as HTMLElement;
      ({ mods: tabMods, content: tabContent, java: tabJava, log: tabLog, analytics: tabAnalytics, settings: tabSettings })[tab](content, inst);
    });
  });
  // Varsayılan sekme MODLAR (kullanıcı isteği): paket kurulunca modlar ve
  // görselleri doğrudan görünsün. Yeni kurulumda gelen `ilkSekme` öncelikli.
  const hedefSekme = ilkSekme && SEKME_SIRA.includes(ilkSekme) ? ilkSekme : "mods";
  const hedef = [...root.querySelectorAll<HTMLElement>(".tab")].find((t) => t.dataset.tab === hedefSekme)
    ?? (root.querySelectorAll(".tab")[0] as HTMLElement);
  hedef.click();
}

// ---------- Doku & Dünya sekmesi ----------

/// Seçili içerik türü sekme değişimlerinde korunsun.
type ContentKind = "resourcepacks" | "shaderpacks" | "saves";
let contentKind: ContentKind = "resourcepacks";
/// Yerel süzgeç metni — liste yeniden çizilse (ekleme/silme sonrası) korunur,
/// içerik türü değişince sıfırlanır. Dosyalar bir kez çekilir; yazılan metne
/// göre client-side süzülür.
let contentFiltre = "";

const CONTENT_KINDS: Array<{ id: ContentKind; label: string; hint: string }> = [
  { id: "resourcepacks", label: "Texturepackler", hint: "Kaynak paketleri (.zip)" },
  { id: "shaderpacks", label: "Shaderlar", hint: "Iris/OptiFine shader'ları (.zip)" },
  { id: "saves", label: "Dünyalar", hint: "Tek oyunculu dünyalar (klasör)" },
];

async function tabContent(content: HTMLElement, inst: any): Promise<void> {
  const kindMeta = () => CONTENT_KINDS.find((k) => k.id === contentKind)!;
  content.innerHTML = `<div class="log-hint" style="padding:24px 4px">İçerik yükleniyor…</div>`;

  const draw = async (): Promise<void> => {
    let files: any[] = [];
    try {
      files = (await zamanAsimi(invoke("cmd_list_content_files", { instanceId: inst.id, kind: contentKind }), 10000)) as any[] ?? [];
    } catch { /* klasör yok */ }
    const meta = kindMeta();
    content.innerHTML = `
      <div class="mods-toolbar" style="flex-wrap:wrap">
        <div class="kind-toggle" id="content-kinds">
          ${CONTENT_KINDS.map((k) => `<button class="kt ${k.id === contentKind ? "sel" : ""}" data-k="${k.id}">${k.label}</button>`).join("")}
        </div>
        <input class="input search-in" id="content-filtre" placeholder="Doku paketi / dünya ara…" autocomplete="off" spellcheck="false" />
        <button class="btn ghost sm" id="content-filtre-temizle" title="Süzgeci temizle">${icon("eraser")} Temizle</button>
        <span style="flex:1"></span>
        <span id="content-filtre-sayac" style="font-size:11.5px; color:var(--text-faint); white-space:nowrap"></span>
        <button class="btn ghost sm" id="content-open">${icon("folder")} Klasörü Aç</button>
        <button class="btn ghost sm" id="content-search" title="Modrinth'te ara ve indir">${icon("search")} Keşfet'te Ara</button>
        <button class="btn primary sm" id="content-add">${icon("plus")} ${meta.id === "saves" ? "Dünya Ekle" : "Paket Ekle"}</button>
      </div>
      <div class="mod-list" id="content-list"></div>
    `;
    content.querySelectorAll("#content-kinds .kt").forEach((b) => {
      b.addEventListener("click", () => {
        contentKind = (b as HTMLElement).dataset.k as ContentKind;
        // Tür değişince kayıt kümesi tamamen yenilenir: süzgeç baştan başlar.
        contentFiltre = "";
        draw();
      });
    });
    content.querySelector("#content-open")?.addEventListener("click", () =>
      invoke("cmd_open_content_folder", { instanceId: inst.id, kind: contentKind }).catch(() => {}));
    content.querySelector("#content-search")?.addEventListener("click", () => {
      // Keşfet sayfasını bu içerik türüyle ve kurulumun MC sürümüyle kilitli aç.
      const exploreKind = contentKind === "resourcepacks" ? "resourcepack"
        : contentKind === "shaderpacks" ? "shader" : "world";
      navigate("explore", `${inst.id};kind:${exploreKind}`);
    });
    content.querySelector("#content-add")?.addEventListener("click", async () => {
      try {
        await invoke("cmd_add_content_file", { instanceId: inst.id, kind: contentKind });
        await draw();
      } catch (e) {
        toast(`Eklenemedi: ${e}`, "err");
      }
    });
    const list = content.querySelector("#content-list") as HTMLElement;
    const filtreInput = content.querySelector("#content-filtre") as HTMLInputElement;
    filtreInput.value = contentFiltre; // süzgeç sekme yeniden çizimlerinde korunsun
    const filtreTemiz = content.querySelector("#content-filtre-temizle") as HTMLButtonElement;
    const filtreSayac = content.querySelector("#content-filtre-sayac") as HTMLElement;
    const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;");
    /// Yerel kayıtlarda açıklama alanı yok — isme göre süzülür (hepsi geçmeli).
    const eslesen = (): any[] => {
      const q = contentFiltre.trim().toLowerCase();
      if (!q) return files;
      const kelimeler = q.split(/\s+/).filter(Boolean);
      return files.filter((f) => {
        const havuz = String(f.name || "").toLowerCase();
        return kelimeler.every((k) => havuz.includes(k));
      });
    };
    const sayacCiz = (gosterilen: number): void => {
      filtreSayac.textContent = gosterilen === files.length
        ? `${files.length} kayıt`
        : `${gosterilen} / ${files.length} kayıt`;
    };
    filtreInput.addEventListener("input", () => {
      contentFiltre = filtreInput.value;
      listeyiCiz();
    });
    filtreInput.addEventListener("keydown", (e) => {
      if (e.key === "Escape" && contentFiltre) filtreTemiz.click();
    });
    filtreTemiz.addEventListener("click", () => {
      contentFiltre = "";
      filtreInput.value = "";
      listeyiCiz();
      filtreInput.focus();
    });
    // ---- Yerel süzgeç: dosyalar BİR kez çekilir; yazılan metne göre liste
    // client-side süzülür (her tuşta klasör yeniden OKUNMAZ). ----
    function listeyiCiz(): void {
      const liste = eslesen();
      list.innerHTML = "";
      if (!files.length) {
        list.innerHTML = `<div class="card" style="text-align:center; padding:34px">
          <p>${meta.hint}<br /><span style="color:var(--text-faint); font-size:12px">Henüz içerik yok — yukarıdan ekleyebilir ya da dosyayı bu sayfaya sürükleyip bırakabilirsin.</span></p></div>`;
        sayacCiz(0);
        return;
      }
      if (!liste.length) {
        list.innerHTML = `<div class="card" style="text-align:center; padding:34px">
          <p>"${esc(contentFiltre.trim())}" ile eşleşen kayıt yok — <b>Temizle</b> ile tümünü görebilirsin.</p></div>`;
        sayacCiz(0);
        return;
      }
      for (const f of liste) {
      // Kapağı varsa göster: dünya (icon.png) ya da doku/shader (zip içindeki pack.png)
      const face = f.icon
        ? `<img alt="" draggable="false" class="row-face" width="40" height="40" src="${fileSrc(f.icon)}" />`
        : `<div style="font-size:22px">${f.is_dir ? "🌍" : "📦"}</div>`;
      const row = el(`
        <div class="card mod-row" style="display:flex; align-items:center; gap:12px; padding:12px 14px">
          ${face}
          <div style="flex:1; min-width:0">
            <div style="font-weight:600; font-size:13px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap">${f.name}</div>
            <div style="color:var(--text-faint); font-size:11.5px">${f.is_dir ? "dünya" : fmtBytes(f.size)}</div>
          </div>
          <button class="btn ghost sm" data-del="${f.name}" title="Sil">${icon("trash")}</button>
        </div>
      `);
      row.querySelector("[data-del]")?.addEventListener("click", async (e) => {
        const name = (e.currentTarget as HTMLElement).dataset.del as string;
        if (!(await onaySor("Sil", `"${kacisHtml(name)}" silinsin mi?`, "Sil"))) return;
        try {
          await invoke("cmd_delete_content_file", { instanceId: inst.id, kind: contentKind, name });
          await draw();
        } catch (err) {
          toast(`Silinemedi: ${err}`, "err");
        }
      });
      list.appendChild(row);
    }
      sayacCiz(liste.length);
    }
  };
  await draw();
}

// ---------- Modlar sekmesi ----------
async function tabMods(content: HTMLElement, inst: any): Promise<void> {
  // v0.10.53: dönen gösterge (spinner) YOK. Araç çubuğu + liste iskeleti anında
  // çizilir; mod listesi gelince satırlar doldurulur.
  let icons: Record<string, string> = {};
  let updates: Record<string, any> = {};
  // ÖNEMLİ: filtre değişince SADECE liste yeniden çizilir; toolbar (arama kutusu)
  // DOM'da kalır — her tuşta kutu yeniden kurulursa yazma sırası bozuluyor (ters yazma).
  content.innerHTML = `
    <div class="mods-toolbar">
      <input class="input search-in" id="mod-search" placeholder="Mod ara…" />
      <button class="btn primary" id="mod-add">${icon("plus")} Mod Ekle</button>
      <button class="btn upd-all" id="mod-upd-all" hidden>${icon("refresh")} Tümünü Güncelle</button>
    </div>
    <div class="mod-list" id="mod-list"><div class="log-hint" style="padding:20px 4px">Modlar yükleniyor…</div></div>
  `;
  let mods: any[] = [];
  try {
    mods = (await zamanAsimi(invoke("cmd_list_mods", { instanceId: inst.id }), 8000)) as any[] ?? [];
  } catch { /* yok */ }
  const render = (filter: string) => {
    const list = mods.filter((m) => m.filename.toLowerCase().includes(filter.toLowerCase()));
    const listEl = content.querySelector("#mod-list") as HTMLElement;
    listEl.innerHTML = "";
    if (!list.length) {
      listEl.innerHTML = `<div class="card" style="text-align:center; padding:34px">
        <p>${filter ? "Eşleşen mod yok." : "Bu kurulumda henüz mod yok."}</p></div>`;
    }
    for (const m of list) {
      const iconUrl = icons[m.filename];
      const iconHtml = iconUrl
        ? `<img class="mod-logo" src="${iconUrl}" loading="lazy" draggable="false" onerror="window.__iconFallback && window.__iconFallback(this,'mod-logo ph','puzzle')" />`
        : `<span class="mod-logo ph">${icon("puzzle")}</span>`;
      const row = el(`
        <div class="mod-row card">
          <span class="dot ${m.enabled ? "on" : "off"}"></span>
          ${iconHtml}
          <div class="mod-name">
            <div class="mn">${m.filename.replace(".jar", "")}</div>
            <div class="ms">${fmtBytes(m.size)}</div>
          </div>
          <div style="flex:1"></div>
          ${updates[m.filename]
            ? `<button class="btn primary sm upd-mod" data-fn="${m.filename}" data-url="${updates[m.filename].url}" data-ad="${updates[m.filename].yeni_ad}" title="Yeni sürüm: ${updates[m.filename].surum}">Güncelle</button>`
            : ""}
          <div class="switch ${m.enabled ? "on" : ""}" data-fn="${m.filename}" data-en="${m.enabled}"></div>
          <button class="btn danger sm del-mod" data-fn="${m.filename}">Sil</button>
        </div>
      `);
      row.querySelector(".switch")?.addEventListener("click", async (e) => {
        const sw = e.currentTarget as HTMLElement;
        const fn = sw.dataset.fn!;
        const en = sw.dataset.en !== "true";
        await invoke("cmd_toggle_mod", { instanceId: inst.id, filename: fn, enabled: en });
        m.enabled = en;
        render((content.querySelector("#mod-search") as HTMLInputElement).value);
      });
      row.querySelector(".upd-mod")?.addEventListener("click", async (e) => {
        const b = e.currentTarget as HTMLButtonElement;
        b.disabled = true;
        b.textContent = "Güncelleniyor…";
        try {
          await invoke("cmd_update_mod", {
            instanceId: inst.id,
            filename: b.dataset.fn,
            url: b.dataset.url,
            yeniAd: b.dataset.ad,
          });
          toast("Mod güncellendi");
          await tabMods(content, inst);
        } catch (err) {
          b.disabled = false;
          b.textContent = "Güncelle";
          toast(`Güncellenemedi: ${err}`, "err");
        }
      });
      row.querySelector(".del-mod")?.addEventListener("click", async () => {
        if (!(await onaySor("Modu Sil", `"${kacisHtml(m.filename)}" silinsin mi?`, "Sil"))) return;
        await invoke("cmd_delete_mod", { instanceId: inst.id, filename: m.filename });
        mods = mods.filter((x) => x.filename !== m.filename);
        render((content.querySelector("#mod-search") as HTMLInputElement).value);
        toast("Mod silindi");
      });
      listEl.appendChild(row);
    }
  };
  content.querySelector("#mod-search")?.addEventListener("input", (e) => {
    render((e.target as HTMLInputElement).value);
  });
  content.querySelector("#mod-add")?.addEventListener("click", () => {
    navigate("explore", inst.id);
  });
  render("");

  // Liste çoktan ekranda. Şimdi logolar + güncellemeler arka planda gelir.
  if (!mods.length) return;
  const filtre = (): string =>
    (content.querySelector("#mod-search") as HTMLInputElement | null)?.value ?? "";
  void (async () => {
    const logo = await zamanAsimi(
      invoke("cmd_resolve_mod_icons", {
        filenames: mods.map((m) => m.filename),
        instanceId: inst.id,
      }) as Promise<Record<string, string>>,
      60000,
    );
    if (logo && Object.keys(logo).length) {
      icons = logo;
      render(filtre());
    }
    const guncel = await zamanAsimi(
      invoke("cmd_check_mod_updates", { instanceId: inst.id }) as Promise<any[]>,
      15000,
    );
    if (guncel) {
      updates = Object.fromEntries(guncel.map((u: any) => [u.filename, u]));
      render(filtre());
      tumunuGuncelleBagla(updates, inst);
    }
  })();
}

/// "Tümünü Güncelle" düğmesi: yalnızca güncelleme VARSA görünür; çalışırken
/// adım sayacı yazar (ör. "2/5 güncelleniyor…").
function tumunuGuncelleBagla(updates: Record<string, any>, inst: any): void {
  const sayac = () => Object.keys(updates).length;
  const btn = document.querySelector<HTMLButtonElement>("#mod-upd-all");
  if (!btn) return;
  // DİKKAT: başlık HTML ikon içerir — textContent SVG'yi metin olarak basar.
  const etiket = (n: number) => `${icon("refresh")} Tümünü Güncelle (${n})`;
  btn.hidden = sayac() === 0;
  if (btn.hidden) return;
  btn.innerHTML = etiket(sayac());
  btn.onclick = async () => {
    if (btn.disabled) return;
    btn.disabled = true;
    const ilk = btn.innerHTML;
    document.querySelectorAll<HTMLButtonElement>(".upd-mod, #mod-add").forEach((b) => (b.disabled = true));
    // İlerleme olayı (mock harness'ta sessizce yok sayılır).
    let off: (() => void) | null = null;
    try {
      off = (await listen("mod-updates-progress", (e: any) => {
        const p = e?.payload ?? {};
        if (!p.total) return;
        btn.innerHTML = p.done >= p.total
          ? `${icon("refresh")} Bitiyor…`
          : `${icon("refresh")} ${p.done + 1}/${p.total} güncelleniyor…`;
      })) ?? null;
    } catch { /* olay olmadan da çalışır */ }
    try {
      const sonuc: any = await invoke("cmd_update_all_mods", { instanceId: inst.id });
      if (sonuc?.bos) {
        toast("Güncellenecek mod yok");
      } else if (sonuc?.hata > 0) {
        toast(`${sonuc.basarili} mod güncellendi, ${sonuc.hata} mod başarısız`, "err");
      } else {
        toast(`${sonuc?.basarili ?? "?"} mod güncellendi ✓`);
      }
      const host = document.querySelector("#inst-content") as HTMLElement | null;
      if (host) await tabMods(host, inst);
    } catch (err) {
      toast(`Güncellenemedi: ${err}`, "err");
    } finally {
      try { off?.(); } catch { /* yok */ }
      btn.disabled = false;
      btn.innerHTML = ilk;
      document.querySelectorAll<HTMLButtonElement>(".upd-mod, #mod-add").forEach((b) => (b.disabled = false));
    }
  };
}

// ---------- Java & Args sekmesi ----------
async function tabJava(content: HTMLElement, inst: any): Promise<void> {
  content.innerHTML = `<div class="log-hint" style="padding:24px 4px">Java ayarları yükleniyor…</div>`;
  const presets: any[] =
    (await zamanAsimi(invoke("cmd_list_java_arg_presets"), 8000)) as any[] ?? [];
  // Bellek uyarısı: mod sayısı yerel klasörden okunur (hızlı). Okunamazsa
  // uyarı gösterilmez - sekme asla bozulmaz.
  let modSayisi = 0;
  try {
    const modlar = (await zamanAsimi(invoke("cmd_list_mods", { instanceId: inst.id }), 5000)) as any[] | undefined;
    if (Array.isArray(modlar)) modSayisi = modlar.length;
  } catch { /* yok */ }
  const ozelAcik = inst.java_preset_id === "ozel";
  const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;");
  const ozelCmds = inst.custom_vm_args ?? (presets.find((p) => p.id === "balanced")?.args ?? []).join("\\n");
  content.innerHTML = `
    <div class="java-grid">
      <div class="card">
        <h3>${icon("cpu")} Bellek</h3>
        <div class="ram-row">
          <input type="range" min="1024" max="16384" step="512" value="${inst.ram_mb}" id="ram-range" style="flex:1" />
          <span class="chip" id="ram-val">${inst.ram_mb} MB</span>
        </div>
        <p style="margin-top:8px; font-size:12px; color:var(--text-dim)">Sistem RAM'inin en fazla yarısını ayır. 4 GB çoğu modlu paket için yeterli.</p>
        <div id="ram-uyari-kutu">${ramUyarisiHtml(modSayisi, inst.ram_mb, state.sys?.total_ram_mb || 0, "ayar")}</div>
      </div>
      <div class="card">
        <h3>${icon("args")} Java Argüman Presetleri</h3>
        <p style="margin-bottom:12px">FPS'e doğrudan etki eden JVM ayarları. Açıklamalarını okuyarak seç.</p>
        <div class="preset-list">
          ${presets.map((p) => `
            <div class="preset-row card hover ${inst.java_preset_id === p.id ? "sel" : ""}" data-id="${p.id}">
              <div class="preset-head">
                <b>${p.name}</b>
                ${inst.java_preset_id === p.id ? `<span class="chip">aktif</span>` : ""}
                <span class="chip gray">${p.recommended_ram_mb} MB öneri</span>
              </div>
              <p>${p.description}</p>
              ${p.args.length
                ? `<details><summary>JVM bayraklarını göster</summary><pre>${p.args.join("\n").replace(/\{ram_mb\}/g, String(inst.ram_mb))}</pre></details>`
                : `<div style="font-size:11.5px; color:var(--text-faint); margin-top:6px">JVM bayrağı yok — istisnasız her şey oyunun kendi varsayılanında.</div>`}
            </div>`).join("")}
            ${inst.java_preset_id === "hicbir" ? `<div class="warn-box" style="margin-top:10px">"Hiçbiri" seçili: launcher <b>-Xmx / -Xms</b> bile eklemez. RAM sürgüsü ve chunk mesafesi bu ölçüde kullanılmaz; Java güvenli varsayılanıyla (fiziksel RAM'in bir bölümü) açılır. Mod paketi kendi başlatma argümanlarını zorunlu kılıyorsa bu doğru seçimdir.</div>` : ""}
            ${inst.java_preset_id === "ozel" ? `<div class="warn-box" style="margin-top:10px">"Özel" seçili: RAM, chunk mesafesi ve JVM argümanlarını aşağıdan sen yazarsın. Launcher hiçbir bayrak eklemez — yazdıkların bozuksa oyun açılmaz, buradan düzeltebilirsin.</div>` : ""}
        </div>
      </div>
      <div class="card" id="ozel-card" ${ozelAcik ? "" : 'style="opacity:0.55"'}>
        <h3>${icon("args")} Özel${ozelAcik ? ' <span class="chip" style="margin-left:8px">aktif — launcher karışmaz</span>' : ' <span class="chip gray" style="margin-left:8px">"Özel" preset seçince aktif</span>'}</h3>
        <div class="ozel-grid">
          <label class="ozel-alan">
            <span style="font-size:12px; color:var(--text-dim); display:block; margin-bottom:6px">Chunk mesafesi (renderDistance)</span>
            <input class="input" type="number" min="2" max="32" value="${inst.view_distance ?? 12}" id="ozel-vd" ${ozelAcik ? "" : "disabled"} />
          </label>
          <div class="ozel-alan">
            <span style="font-size:12px; color:var(--text-dim); display:block; margin-bottom:6px">JVM argümanları — boşluk veya her satıra bir bayrak; {ram_mb} = RAM sürgüsü</span>
            <textarea class="input" id="ozel-args" rows="7" spellcheck="false" style="width:100%; resize:vertical; font-family:var(--font-mono); font-size:11.5px" ${ozelAcik ? "" : "disabled"}>${esc(ozelCmds)}</textarea>
          </div>
        </div>
        <div style="display:flex; gap:10px; justify-content:flex-end; margin-top:10px">
          <button class="btn ghost sm" id="ozel-sifirla" ${ozelAcik ? "" : "disabled"}>Varsayılana dön</button>
          <button class="btn primary sm" id="ozel-kaydet" ${ozelAcik ? "" : "disabled"}>Özel Ayarları Kaydet</button>
        </div>
      </div>
    </div>
  `;
  const range = content.querySelector("#ram-range") as HTMLInputElement;
  const uyariKutu = content.querySelector("#ram-uyari-kutu") as HTMLElement | null;
  const toplamRam = state.sys?.total_ram_mb || 0;
  range.addEventListener("input", () => {
    const mb = parseInt(range.value);
    (content.querySelector("#ram-val") as HTMLElement).textContent = `${mb} MB`;
    // Bellek uyarısı sürgüyle canlı güncellenir: eşiğe ulaşınca kendiliğinden
    // kaybolur, düşürülünce geri gelir (RAM ASLA otomatik değiştirilmez).
    if (uyariKutu) uyariKutu.innerHTML = ramUyarisiHtml(modSayisi, mb, toplamRam, "ayar");
  });
  range.addEventListener("change", async () => {
    await invoke("cmd_set_instance_ram", { id: inst.id, ramMb: parseInt(range.value) });
    inst.ram_mb = parseInt(range.value);
    toast("RAM güncellendi");
  });
  content.querySelectorAll(".preset-row").forEach((r) => {
    // detay açma/kapama (summary) tıklamaları preset seçimini tetiklemesin
    const details = r.querySelector("details");
    details?.addEventListener("click", (e) => e.stopPropagation());
    details?.querySelector("summary")?.addEventListener("click", (e) => e.stopPropagation());
    // yalnızca head/açıklama alanı seçim yapsın; details alanı hariç
    r.addEventListener("click", async (e) => {
      if ((e.target as HTMLElement).closest("details")) return;
      const pid = (r as HTMLElement).dataset.id!;
      await invoke("cmd_set_instance_java_preset", { id: inst.id, presetId: pid });
      inst.java_preset_id = pid;
      // seçimi yeniden çiz ama açık details'leri koru
      const openIds = new Set(
        Array.from(content.querySelectorAll(".preset-row details[open]"))
          .map((d) => (d.closest(".preset-row") as HTMLElement).dataset.id),
      );
      tabJava(content, inst);
      content.querySelectorAll(".preset-row").forEach((row) => {
        if (openIds.has((row as HTMLElement).dataset.id)) {
          (row.querySelector("details") as HTMLDetailsElement).open = true;
        }
      });
      toast("Preset seçildi");
    });
  });
  // "Özel" editörı — kaydet / sıfırla
  const ozelSave = content.querySelector("#ozel-kaydet");
  ozelSave?.addEventListener("click", async () => {
    const vdEl = content.querySelector("#ozel-vd") as HTMLInputElement;
    const argsEl = content.querySelector("#ozel-args") as HTMLTextAreaElement;
    const vdText = vdEl.value.trim();
    const vd = vdText === "" ? null : Math.max(2, Math.min(32, parseInt(vdText) || 12));
    const args = argsEl.value.trim();
    await invoke("cmd_set_instance_custom", { id: inst.id, viewDistance: vd, customVmArgs: args || null });
    inst.view_distance = vd;
    inst.custom_vm_args = args || null;
    toast("Özel ayarlar kaydedildi — bir sonraki açılışta geçerli");
  });
  const ozelReset = content.querySelector("#ozel-sifirla");
  ozelReset?.addEventListener("click", () => {
    const argsEl = content.querySelector("#ozel-args") as HTMLTextAreaElement;
    argsEl.value = (presets.find((p) => p.id === "balanced")?.args ?? []).join("\n");
  });
}

// ---------- Log sekmesi ----------
async function tabLog(content: HTMLElement, inst: any): Promise<void> {
  content.innerHTML = `
    <div class="card log-card">
      <div class="log-head">
        <h3>${icon("term")} Log — ${inst.name}</h3>
        <span class="chip gray" id="log-count">0 satır</span>
      </div>
      <div class="log-toolbar">
        <select class="input" id="log-file"><option value="live">Canlı Akış (oyun açıkken)</option></select>
        <input class="input" id="log-search" placeholder="Loglarda ara…" />
      </div>
      <div class="live-log" id="live-log"><div class="log-hint">Yükleniyor…</div></div>
    </div>
  `;
  const logEl = content.querySelector("#live-log") as HTMLElement;
  const countEl = content.querySelector("#log-count") as HTMLElement;
  const select = content.querySelector("#log-file") as HTMLSelectElement;
  const search = content.querySelector("#log-search") as HTMLInputElement;

  let view = "live";
  let lines = 0;                 // bu canlı oturumda gelen satır sayısı
  const liveLines: string[] = []; // canlı akış satırları (sekmeler arası geçiş için tutulur)
  let histLines: string[] = [];   // seçili geçmiş logun satırları

  const setCount = (total: number, shown?: number) => {
    countEl.textContent = shown !== undefined && shown !== total ? `${shown}/${total} satır` : `${total} satır`;
  };

  const lineDiv = (l: string): HTMLElement => {
    const div = document.createElement("div");
    div.textContent = l;
    if (l.includes("ERROR") || l.includes("Exception")) div.classList.add("err");
    else if (l.includes("WARN")) div.classList.add("warn");
    return div;
  };

  const renderHist = () => {
    const q = search.value.trim().toLowerCase();
    const shown = q ? histLines.filter((l) => l.toLowerCase().includes(q)) : histLines;
    logEl.innerHTML = "";
    if (!shown.length) {
      logEl.innerHTML = `<div class="log-hint">${q ? "Eşleşen satır yok." : "Log boş görünüyor."}</div>`;
    } else {
      const frag = document.createDocumentFragment();
      for (const l of shown) frag.appendChild(lineDiv(l));
      logEl.appendChild(frag);
    }
    setCount(histLines.length, shown.length);
  };

  const showLive = () => {
    view = "live";
    histLines = [];
    logEl.innerHTML = "";
    if (!liveLines.length) {
      logEl.innerHTML = `<div class="log-hint">Oyun başlatıldığında loglar buraya canlı akar…</div>`;
    } else {
      const frag = document.createDocumentFragment();
      for (const l of liveLines) frag.appendChild(lineDiv(l));
      logEl.appendChild(frag);
      logEl.scrollTop = logEl.scrollHeight;
    }
    setCount(lines);
  };

  const loadFile = async (fileId: string) => {
    view = fileId;
    logEl.innerHTML = `<div class="log-hint">Yükleniyor…</div>`;
    try {
      const text: string = await invoke("cmd_read_log", { instanceId: inst.id, fileId });
      histLines = text.split("\n");
      renderHist();
      logEl.scrollTop = 0;
    } catch (e) {
      logEl.innerHTML = `<div class="log-hint">Log yüklenemedi: ${String(e)}</div>`;
    }
  };

  // Geçmiş log dosyalarını listele (tarih gruplu, en yeni üstte)
  let files: any[] = [];
  try {
    files = await invoke("cmd_list_logs", { instanceId: inst.id });
    const groups = new Map<string, any[]>();
    for (const f of files) {
      if (!groups.has(f.date)) groups.set(f.date, []);
      groups.get(f.date)!.push(f);
    }
    for (const [date, items] of groups) {
      const og = document.createElement("optgroup");
      og.label = date;
      for (const f of items) {
        const o = document.createElement("option");
        o.value = f.id;
        // uzun etiketleri kısalt: "Oturum 2026-10-08-1" → "#1" (tarih zaten grup başlığında)
        const short = f.label.startsWith("Oturum ")
          ? "#" + (f.label.split("-").pop() || f.label)
          : f.label;
        o.textContent = `${f.time !== "-" ? f.time + " — " : ""}${short} (${fmtBytes(f.size)})`;
        og.appendChild(o);
      }
      select.appendChild(og);
    }
  } catch { /* liste alınamadıysa yalnızca canlı akış kalır */ }

  // Oyun kapalıyken açıldıysa doğrudan en yeni geçmiş logu göster
  if (launch.activeId !== inst.id && files.length) {
    select.value = files[0].id;
    void loadFile(files[0].id);
  } else {
    showLive();
  }

  select.addEventListener("change", () => {
    if (select.value === "live") showLive();
    else void loadFile(select.value);
  });

  search.addEventListener("input", () => {
    if (view !== "live") renderHist();
  });

  const off = await listen("game-log", (e: any) => {
    const p = e.payload;
    // Yeni biçim: { instance_id, line }. Başka kurulumun logu bu sekmeye düşmesin.
    if (p && typeof p === "object" && p.instance_id && p.instance_id !== inst.id) return;
    const satir = p && typeof p === "object" ? String(p.line ?? "") : String(p ?? "");
    if (!satir) return;
    // Oyun başlatıldıysa geçmiş logdan otomatik canlı akışa geç
    if (view !== "live") {
      select.value = "live";
      showLive();
    }
    if (logEl.querySelector(".log-hint")) logEl.innerHTML = "";
    liveLines.push(satir);
    lines++;
    if (liveLines.length > 500) liveLines.shift();
    logEl.appendChild(lineDiv(satir));
    setCount(lines);
    logEl.scrollTop = logEl.scrollHeight;
    if (logEl.children.length > 500) logEl.firstElementChild?.remove();
  });
  const obs = new MutationObserver(() => {
    if (!document.body.contains(logEl)) { off(); obs.disconnect(); }
  });
  obs.observe(document.body, { childList: true, subtree: true });
}

// ---------- Analiz sekmesi ----------
async function tabAnalytics(content: HTMLElement, inst: any): Promise<void> {
  content.innerHTML = `<div class="log-hint" style="padding:24px 4px">İstatistikler yükleniyor…</div>`;
  const resp: any = await zamanAsimi(invoke("cmd_get_stats"), 8000);
  if (!resp?.snapshot) {
    content.innerHTML = `<div class="card" style="text-align:center; padding:30px"><p>İstatistikler şu an yüklenemedi — sekmeyi yeniden açmayı dene.</p></div>`;
    return;
  }
  const s = resp.snapshot;
  const myMs = s.per_instance_ms[inst.id] || 0;
  const mySessions = s.sessions ? Math.round((myMs / s.total_playtime_ms) * s.sessions) : 0;
  const myServers: Record<string, number> = {};
  // sunucu verisi instance bazlı kaydedilmiyor; genel listeyi göster
  content.innerHTML = `
    <div class="stats-cards stagger">
      <div class="card stat-big"><div class="sv">${fmtDuration(myMs)}</div><div class="sl">Bu Kurulumda</div></div>
      <div class="card stat-big"><div class="sv">~${mySessions}</div><div class="sl">Tahmini Oturum</div></div>
      <div class="card stat-big"><div class="sv">${inst.last_played ? new Date(inst.last_played).toLocaleDateString("tr-TR") : "—"}</div><div class="sl">Son Giriş</div></div>
      <div class="card stat-big"><div class="sv">${inst.created_at ? new Date(inst.created_at).toLocaleDateString("tr-TR") : "—"}</div><div class="sl">Kurulum Tarihi</div></div>
    </div>
    <div class="card" style="margin-top:18px">
      <h3>${icon("globe")} Sunucu Geçmişi <span style="font-weight:400; color:var(--text-faint); font-size:11.5px">tüm kurulumlar</span></h3>
      ${s.servers.length ? s.servers.slice(0, 10).map((srv: any, i: number) => `
        <div class="server-row">
          <span class="rank">#${i + 1}</span>
          <span class="host">${srv.host}</span>
          <span class="chip gray">${srv.visits} giriş</span>
          <span class="dur">${fmtDuration(srv.total_ms)}</span>
        </div>`).join("") : `<p style="color:var(--text-dim)">Henüz sunucu geçmişi yok.</p>`}
    </div>
    <div class="card" style="margin-top:18px">
      <h3>${icon("chart")} Günlük Dağılım <span style="font-weight:400; color:var(--text-faint); font-size:11.5px">son 14 gün</span></h3>
      <div class="barchart small">
        ${last14(s.daily_ms).map((d) => `
          <div class="bar-col tooltip-host">
            <div class="bar" style="height:${Math.max((d.ms / Math.max(...last14(s.daily_ms).map((x) => x.ms), 1)) * 100, d.ms ? 5 : 2)}%"></div>
            <div class="bar-lbl">${d.label}</div>
            <div class="tooltip">${d.full} — ${fmtDuration(d.ms)}</div>
          </div>`).join("")}
      </div>
    </div>
  `;
}

function last14(daily: Record<string, number>) {
  const out: { label: string; ms: number; full: string }[] = [];
  const now = new Date();
  for (let i = 13; i >= 0; i--) {
    const d = new Date(now.getFullYear(), now.getMonth(), now.getDate() - i);
    const key = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
    out.push({ label: d.getDate() % 3 === 0 ? String(d.getDate()) : "", ms: daily[key] || 0, full: key });
  }
  return out;
}

// ---------- Ayarlar sekmesi ----------
async function tabSettings(content: HTMLElement, inst: any): Promise<void> {
  const isFilePath = (v: string) => v.includes("/") || v.includes("\\");
  const iconPreview = inst.icon && isFilePath(inst.icon)
    ? `<img src="${fileSrc(inst.icon)}" draggable="false" onerror="window.__iconFallback && window.__iconFallback(this,'mod-fallback','play')" />`
    : (inst.icon || "🔥");
  content.innerHTML = `
    <div class="card">
      <h3>${icon("gear")} Kurulum Ayarları</h3>
      <div style="display:flex; flex-direction:column; gap:14px; margin-top:12px">
        <div class="row-between">
          <span>Kurulum adı</span>
          <input class="input" id="set-name" style="width:240px" value="${inst.name}" />
        </div>
        <div class="row-between">
          <div class="set-icon-cell">
            <span>İkon</span>
            <span class="set-icon-hint">dosya seç veya emoji yaz</span>
          </div>
          <div style="display:flex; gap:8px; align-items:center">
            <div class="inst-icon inst-icon-preview" id="icon-preview">${iconPreview}</div>
            <button class="btn ghost sm" id="pick-icon">${icon("image")} Dosyadan Seç</button>
            <input class="input" id="set-icon" style="width:150px" value="${inst.icon && !isFilePath(inst.icon) ? inst.icon : ""}" maxlength="4" placeholder="emoji" />
          </div>
        </div>
        <div class="row-between">
          <div class="set-icon-cell">
            <span>Kapak fotoğrafı</span>
            <span class="set-icon-hint">kurulum kartının arka planı</span>
          </div>
          <div style="display:flex; gap:8px; align-items:center">
            ${inst.cover ? `<img class="cover-thumb" src="${fileSrc(inst.cover)}" onerror="this.style.visibility='hidden'" />` : `<span class="cover-thumb empty">—</span>`}
            <button class="btn ghost sm" id="pick-cover">${inst.cover ? icon("image") + " Değiştir" : icon("image") + " Fotoğraf Seç"}</button>
            ${inst.cover ? `<button class="btn danger sm" id="clear-cover">Kaldır</button>` : ""}
          </div>
        </div>
        <div class="row-between">
          <button class="btn ghost" id="open-folder">${icon("folder")} Klasörü Aç</button>
          <button class="btn ghost" id="open-mods">${icon("puzzle")} mods Klasörü</button>
        </div>
        <div class="row-between">
          <button class="btn ghost" id="dup-inst">${icon("copy")} Kopyala</button>
          <button class="btn danger" id="del-inst">${icon("trash")} Kurulumu Sil</button>
        </div>
        <div class="row-between">
          <button class="btn primary" id="share-inst">${icon("box")} Paketi Paylaş (.yikimpack)</button>
        </div>
        <p class="set-sub">Bu kurulumu başkalarının çift tıklayıp YIKIMLient ile açabileceği tek dosya haline getirir.</p>
      </div>
    </div>
  `;
  const save = async () => {
    const name = (content.querySelector("#set-name") as HTMLInputElement).value.trim() || inst.name;
    const iconInput = (content.querySelector("#set-icon") as HTMLInputElement).value.trim();
    await invoke("cmd_rename_instance", { id: inst.id, name });
    // emoji alanı boşsa ve dosya ikonu yoksa default emoji
    if (iconInput) await invoke("cmd_set_instance_icon", { id: inst.id, icon: iconInput });
    await import("../main").then((m) => m.refreshState());
  };
  content.querySelector("#set-name")?.addEventListener("change", save);
  content.querySelector("#set-icon")?.addEventListener("change", save);
  content.querySelector("#set-icon")?.addEventListener("input", () => {
    const v = (content.querySelector("#set-icon") as HTMLInputElement).value.trim();
    if (v) (content.querySelector("#icon-preview") as HTMLElement).textContent = v;
  });
  content.querySelector("#pick-icon")?.addEventListener("click", async () => {
    try {
      await invoke("cmd_pick_instance_icon", { instanceId: inst.id });
      await import("../main").then((m) => m.refreshState(true)); // anında yeniden çiz
      toast("İkon güncellendi");
    } catch { /* iptal */ }
  });
  content.querySelector("#pick-cover")?.addEventListener("click", async () => {
    try {
      await invoke("cmd_pick_instance_cover", { instanceId: inst.id });
      await import("../main").then((m) => m.refreshState(true));
      toast("Kapak fotoğrafı eklendi");
    } catch { /* iptal */ }
  });
  content.querySelector("#clear-cover")?.addEventListener("click", async () => {
    await invoke("cmd_set_instance_cover", { id: inst.id, cover: null });
    await import("../main").then((m) => m.refreshState(true));
    toast("Kapak kaldırıldı");
  });
  content.querySelector("#open-folder")?.addEventListener("click", () => invoke("cmd_open_instance_folder", { instanceId: inst.id }));
  content.querySelector("#open-mods")?.addEventListener("click", () => invoke("cmd_open_mods_folder", { instanceId: inst.id }));
  content.querySelector("#dup-inst")?.addEventListener("click", async () => {
    await invoke("cmd_duplicate_instance", { id: inst.id });
    await import("../main").then((m) => m.refreshState());
    toast("Kurulum kopyalandı");
    renderDetail(content.parentElement as HTMLElement, selectedId!);
  });
  content.querySelector("#del-inst")?.addEventListener("click", async () => {
    if (!(await onaySor(
      "Kurulumu Sil",
      `"${kacisHtml(inst.name)}" kurulumu ve TÜM dosyaları silinecek. Emin misin?`,
      "Sil",
    ))) return;
    await invoke("cmd_delete_instance", { id: inst.id });
    await import("../main").then((m) => m.refreshState());
    selectedId = null;
    renderGrid(content.parentElement as HTMLElement);
    toast("Kurulum silindi");
  });
  // Paket ayarlarından da paylaşım: kullanıcı kart menüsüne gitmek
  // zorunda kalmadan, kurulumun AYARLAR sekmesindeyken de paylaşabilsin.
  content.querySelector("#share-inst")?.addEventListener("click", () => {
    exportPackFile(inst.id, inst.name);
  });
}

// ==================== Oluşturma sihirbazı ====================

async function openCreateWizard(): Promise<void> {
  const versionsResp = await invoke("cmd_list_versions");
  const all: string[] = versionsResp.all;
  const presets: any[] = await invoke("cmd_list_java_arg_presets");
  const stdMods: any[] = await invoke("cmd_list_standard_mods");

  const { root, close } = (await import("../main")).openModal(`
    <h2>Yeni Kurulum</h2>
    <div class="sub">Sürümü ve modloader'ı seç — YIKIM çekirdeği, Java'yı, kütüphaneleri, asset'leri biz indiriyoruz.</div>

    <label class="wiz-label">Kurulum adı</label>
    <input class="input" id="w-name" placeholder="Örn: PVP Paketim" />

    <label class="wiz-label">Minecraft sürümü</label>
    <select class="input" id="w-version">
      ${all.slice(0, 100).map((v) => `<option value="${v}">${v}</option>`).join("")}
    </select>

    <label class="wiz-label">Mod Loader</label>
    <div class="loader-cards">
      <button class="loader-card sel" data-l="fabric">
        <div class="lc-icon">${loaderIcon("fabric")}</div><b>Fabric</b><span>Hafif, hızlı, modern — YIKIM çekirdeği dahil</span>
      </button>
      <button class="loader-card" data-l="vanilla">
        <div class="lc-icon">${loaderIcon("vanilla")}</div><b>Vanilla</b><span>Modsuz sade oyun</span>
      </button>
      <button class="loader-card" data-l="forge">
        <div class="lc-icon">${loaderIcon("forge")}</div><b>Forge</b><span>Mod paketleri &amp; klasik modlar — ilk oyun açılışında kurulur</span>
            </button>
      <button class="loader-card" data-l="neoforge">
        <div class="lc-icon">${loaderIcon("neoforge")}</div><b>NeoForge</b><span>Modern Forge yerine geçen yükleyici — sürümünü aşağıdan seçersin</span>
      </button>
    </div>
    <div class="wiz-hint" id="w-loader-uyari" hidden></div>

    <!-- Loader'in KENDİ sürümü: yalnız Forge/NeoForge'da görünür. Fabric her
         zaman en güncel kararlı loader'ı kullanır (kutucuk orisme göreksiz). -->
    <div class="wiz-loader-surum" id="w-loader-surum-wrap" hidden>
      <label class="wiz-label">Loader sürümü</label>
      <select class="input" id="w-loader-ver" disabled>
        <option value="">Yükleniyor…</option>
      </select>
      <div class="wiz-hint" id="w-loader-hint">Forge/NeoForge build'leri Minecraft sürümüne göre değişir.</div>
    </div>

    <label class="wiz-label">Bellek</label>
    <div class="ram-row">
      <input type="range" min="1024" max="16384" step="512" value="4096" id="w-ram" style="flex:1" />
      <span class="chip" id="w-ram-val">4096 MB</span>
    </div>

    <label class="wiz-label">Java Argüman Preseti</label>
    <select class="input" id="w-preset">
      ${presets.map((p) => `<option value="${p.id}">${p.name} — ${p.description}</option>`).join("")}
    </select>

    <div class="std-mods-row">
      <div class="std-mods-text">
        <b>Hazır mod paketi (standart modlar)</b>
        <div class="std-mods-desc">Varsayılan olarak kapalı gelir; modlar yine de indirilir (kapalı dosyalar). Açarsan performans, PVP ve görünüm modları etkin başlar; sonra tek tek açıp kapatabilirsin.</div>
      </div>
      <label class="switch" id="w-std-switch"></label>
    </div>
    <details class="std-mods-details">
      <summary>Hangi modlar indirilecek? (${stdMods.length} mod)</summary>
      ${["performans", "pvp", "gorunum", "yardarci"].map((cat) => `
        <div class="std-cat">
          <div class="std-cat-label">${cat === "performans" ? "Performans" : cat === "pvp" ? "PVP" : cat === "yardarci" ? "Yardımcı" : "Görünüm"}</div>
          <div class="std-chips">
            ${stdMods.filter((m) => m.category === cat).map((m) => `<span class="chip ${m.enabled_by_default ? "" : "gray"}" title="${m.description}">${m.name}</span>`).join("")}
          </div>
        </div>`).join("")}
    </details>

    <div style="display:flex; gap:10px; margin-top:20px">
      <button class="btn ghost" id="w-cancel" style="flex:1">Vazgeç</button>
      <button class="btn primary lg" id="w-create" style="flex:2">Kurulumu Oluştur</button>
    </div>
  `);

  let loader = "fabric";
  let stdOn = false;

  // ---- Loader'ın KENDİ sürümü (yalnız Forge/NeoForge) ----
  // Forge/NeoForge'da her Minecraft sürümünün build'leri ayrıdır; kullanıcı
  // isterse "en güncel" yerine eski/kararlı bir build seçebilir. Fabric
  // yükleyicisi her zaman en güncel kararlı sürümü alır.
  const surumKutu = root.querySelector("#w-loader-surum-wrap") as HTMLElement | null;
  const loaderVer = root.querySelector("#w-loader-ver") as HTMLSelectElement | null;
  const loaderIpucu = root.querySelector("#w-loader-hint") as HTMLElement | null;
  const loaderUyari = root.querySelector("#w-loader-uyari") as HTMLElement | null;
  const surumKutuSec = root.querySelector("#w-version") as HTMLSelectElement;
  const loaderSurumGerekli = (l: string): boolean => l === "forge" || l === "neoforge";
  let surumIstekNo = 0;

  // Sürüm–loader uyumu: Fabric 1.14+, NeoForge 1.20.1+ (1.12.2'de Fabric meta 400).
  const surumDizisi = (v: string): number[] =>
    v.split(/[^0-9]+/).filter(Boolean).map((x) => parseInt(x, 10));
  const fabricUygun = (v: string): boolean => {
    const p = surumDizisi(v);
    if (!p.length) return true;
    if (p[0] > 1) return true;
    if (p[0] !== 1) return false;
    return (p[1] ?? 0) >= 14;
  };
  const neoforgeUygun = (v: string): boolean => {
    const p = surumDizisi(v);
    if (!p.length) return true;
    if (p[0] > 1) return true;
    if (p[0] !== 1) return false;
    const yan = p[1] ?? 0;
    const yama = p[2] ?? 0;
    return yan > 20 || (yan === 20 && yama >= 1);
  };

  function loaderKartlariniGuncelle(): void {
    const mc = surumKutuSec.value;
    const kurallar: Record<string, { uygun: boolean; neden: string }> = {
      fabric: { uygun: fabricUygun(mc), neden: "Fabric 1.14+ ister" },
      neoforge: { uygun: neoforgeUygun(mc), neden: "NeoForge 1.20.1+ ister" },
      forge: { uygun: true, neden: "" },
      vanilla: { uygun: true, neden: "" },
    };
    root.querySelectorAll<HTMLElement>(".loader-card").forEach((c) => {
      const l = c.dataset.l || "";
      const k = kurallar[l] || { uygun: true, neden: "" };
      c.classList.toggle("disabled", !k.uygun);
      (c as HTMLButtonElement).disabled = !k.uygun;
      if (!k.uygun) {
        c.title = `${mc} için ${k.neden} — seçilemez`;
        c.classList.remove("sel");
      } else {
        c.removeAttribute("title");
      }
    });
    // Seçili loader artık uyumsuzsa uygun olana düşür (önce Forge, sonra Vanilla).
    if (!(kurallar[loader]?.uygun ?? true)) {
      loader = ["forge", "vanilla"].find((x) => kurallar[x].uygun) || "vanilla";
      root.querySelectorAll<HTMLElement>(".loader-card").forEach((x) =>
        x.classList.toggle("sel", x.dataset.l === loader));
    }
    const kapali = ["fabric", "neoforge"].filter((l) => !(kurallar[l]?.uygun ?? true));
    if (loaderUyari) {
      if (kapali.length) {
        loaderUyari.hidden = false;
        loaderUyari.textContent =
          `${mc}: ${kapali.map((l) => (l === "fabric" ? "Fabric 1.14+" : "NeoForge 1.20.1+")).join(", ")} ister. ` +
          `Bu sürümde ${loader === "forge" ? "Forge" : "Vanilla"} seçili.`;
      } else {
        loaderUyari.hidden = true;
        loaderUyari.textContent = "";
      }
    }
    void loaderSurumleriYenile();
  }

  async function loaderSurumleriYenile(): Promise<void> {
    if (!surumKutu || !loaderVer) return;
    if (!loaderSurumGerekli(loader)) {
      surumKutu.hidden = true;
      return;
    }
    surumKutu.hidden = false;
    const mc = (root.querySelector("#w-version") as HTMLSelectElement).value;
    const istek = ++surumIstekNo;
    loaderVer.disabled = true;
    loaderVer.innerHTML = `<option value="">Yükleniyor…</option>`;
    if (loaderIpucu) loaderIpucu.textContent = "Sürüm listesi alınıyor…";
    try {
      const r: any = await invoke("cmd_list_loader_versions", { loader, mcVersion: mc });
      if (istek !== surumIstekNo) return; // eski seçim/istek gelmişse at
      const liste: string[] = Array.isArray(r?.versions) ? r.versions : [];
      const enYeni: string = String(r?.latest || "");
      loaderVer.innerHTML =
        `<option value="">${enYeni ? `En güncel (${enYeni})` : "En güncel (önerilen)"}</option>` +
        liste
          .slice(0, 50)
          .map((v) => `<option value="${v}">${v}${enYeni && v === enYeni ? " · önerilen" : ""}</option>`)
          .join("");
      loaderVer.disabled = false;
      if (loaderIpucu) {
        loaderIpucu.textContent = liste.length
          ? `${loader === "forge" ? "Forge" : "NeoForge"} ${mc} için ${liste.length} build var — boş bırakırsan en günceli kurulur.`
          : `Bu Minecraft sürümü için ${loader === "forge" ? "Forge" : "NeoForge"} build bulunamadı — en güncel denenir.`;
      }
    } catch {
      if (istek !== surumIstekNo) return;
      loaderVer.innerHTML = `<option value="">En güncel (önerilen)</option>`;
      loaderVer.disabled = false;
      if (loaderIpucu) loaderIpucu.textContent = "Liste alınamadı — en güncel sürüm kurulacak.";
    }
  }

  root.querySelectorAll(".loader-card").forEach((c) => {
    c.addEventListener("click", () => {
      if ((c as HTMLElement).classList.contains("disabled")) return;
      root.querySelectorAll(".loader-card").forEach((x) => x.classList.remove("sel"));
      c.classList.add("sel");
      loader = (c as HTMLElement).dataset.l!;
      void loaderSurumleriYenile();
    });
  });
  // Minecraft sürümü değişirse loader uygunluğu + build listesi değişir.
  surumKutuSec.addEventListener("change", () => {
    loaderKartlariniGuncelle();
  });
  const ramRange = root.querySelector("#w-ram") as HTMLInputElement;
  ramRange.addEventListener("input", () => {
    (root.querySelector("#w-ram-val") as HTMLElement).textContent = `${ramRange.value} MB`;
  });
  root.querySelector("#w-std-switch")?.addEventListener("click", (e) => {
    stdOn = !stdOn;
    (e.currentTarget as HTMLElement).classList.toggle("on", stdOn);
  });
  root.querySelector("#w-cancel")?.addEventListener("click", close);
  root.querySelector("#w-create")?.addEventListener("click", async () => {
    const btn = root.querySelector("#w-create") as HTMLButtonElement;
    btn.disabled = true;
    btn.innerHTML = `<span class="spinner"></span> Oluşturuluyor…`;
    const name = (root.querySelector("#w-name") as HTMLInputElement).value.trim() || "Yeni Kurulum";
    const version = (root.querySelector("#w-version") as HTMLSelectElement).value;
    const preset = (root.querySelector("#w-preset") as HTMLSelectElement).value;
    try {
      const resp = await invoke("cmd_create_instance", {
        instance: {
          name, mc_version: version, mod_loader: loader, ram_mb: parseInt(ramRange.value),
          java_preset_id: preset, standard_mods: stdOn && loader === "fabric",
          // Forge/NeoForge'da kullanıcı build seçmişse onu, seçmediyse (boş)
          // sunucu tarafında en güncel build alınır.
          loader_version:
            loaderSurumGerekli(loader) && loaderVer ? loaderVer.value : "",
        },
      });
      await import("../main").then((m) => m.refreshState());
      close();
      toast(`"${name}" oluşturuldu`);
      const newId: string = resp.instance.id;
      selectedId = newId;
      if (state.instances.length) {
        const contentRoot = document.querySelector("#content") as HTMLElement;
        renderDetail(contentRoot, newId);
      }
    } catch (e) {
      toast(String(e), "err");
      btn.disabled = false;
      btn.textContent = "Kurulumu Oluştur";
    }
  });

  // Açılışta ilk sürüm için loader kartlarını uyumlu hale getir.
  loaderKartlariniGuncelle();
  void listen;
}
