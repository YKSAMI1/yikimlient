import { $, currentAccount, el, fileSrc, fmtDuration, headAttrs, headUrl, icon, invoke, kacisHtml, lamp, launch, navigate, openExternal, openLoginModal, state, toast } from "../main";
import { hesapCarpi } from "../guvenlik";
import { enterRows, switchPress } from "../motion";
import { sahneGetir, sahneKapat } from "../sahne/karakter";
import { emoteParca } from "../sahne/emote";
import { SAHNE_ARTLARI, PIXEL_SAHNELERI, sahneArkaCiz, sahneArtiBul, rastgeleSahne } from "../sahne/arkaplan";

/** Menüde gösterilecek sahne: kullanıcı seçmediyse rastgele (her render'da yeni). */
function etkinSahne(): string {
  const kayitli = String(state.config?.sahne_arka || "nether");
  if (state.config?.sahne_arka_elle === true) return kayitli;
  if (kayitli === "ozel" && state.config?.sahne_arka_ozel) return "ozel";
  return rastgeleSahne(kayitli);
}
import wavingIcerik from "../orn/emote/waving.json?raw";

let selectedInstanceId: string | null = null;

/** Hızlı girişin/ilk ekranın göstereceği kurulum: en son AÇILAN paket.
 *  Eski kod yalnızca bellekteki `selectedInstanceId`'ye tutunuyordu; başka
 *  paket açıldığında ilk ekrandaki "son girilen" paket değişmiyordu. */
function varsayilanSonKurulum(): any | null {
  const liste = [...state.instances].sort((a, b) => (b.last_played || 0) - (a.last_played || 0));
  const son = launch.sonOynananId ? liste.find((i) => i.id === launch.sonOynananId) : null;
  return son || liste[0] || state.instances[0] || null;
}

const sahneDunyasi = (): boolean => document.documentElement.getAttribute("data-world") === "sahne";
const modernDunyasi = (): boolean => document.documentElement.getAttribute("data-world") === "modern";
const timeAgo = (t: number | null | undefined): string => {
  if (!t) return "hiç";
  const dk = Math.round((Date.now() - t) / 60000);
  if (dk < 1) return "şimdi";
  if (dk < 60) return `${dk} dk önce`;
  const sa = Math.round(dk / 60);
  if (sa < 24) return `${sa} saat önce`;
  return `${Math.round(sa / 24)} gün önce`;
};

/** IMPERIAL USLÜBÜ home (Sahne dünyası): banner + ortada karakter + sağda haberler/hızlı giriş */
function impHome(root: HTMLElement): void {
  const lastInstance = varsayilanSonKurulum();
  selectedInstanceId = lastInstance?.id || null;
  const sel = state.instances.find((i) => i.id === selectedInstanceId);
  const acc = currentAccount();
  const iconIsFile = (v: string) => !!v && (v.includes("/") || v.includes("\\"));
  const sonOynananlar = [...state.instances].sort((a, b) => (b.last_played || 0) - (a.last_played || 0));
  const hizli = sonOynananlar[0] || null;
  const profiller = sonOynananlar.slice(0, 5);

  root.innerHTML = `
    <div class="imp-root">
      <div class="imp-main">
        <div class="imp-brand">
          <div class="imp-brand-orta">
            <span class="imp-chip imp-sari">YIKIM</span>
            <span class="imp-chip imp-gri">LIENT</span>
          </div>
          <span class="imp-counter">${state.instances.length} kurulum</span>
        </div>

        <div class="imp-banner${sel?.cover ? " kapakli" : ""}"${sel?.cover ? ` style="background-image:url('${fileSrc(sel.cover)}')"` : ""}>
          <div class="vitrin"><canvas id="sahne-arka" class="sahne-arka"></canvas><canvas id="sahne-katman"></canvas></div>
          <button class="imp-ad-chip" id="i-ad" title="Hesap yönetimi">
            ${acc?.name ? `<img src="${headUrl(acc)}" alt="" draggable="false" ${headAttrs(acc)}><b>${hesapCarpi(acc.id)}${kacisHtml(acc.name)}</b><small>hesabı yönet</small>` : `<b>hesap yok</b><small>giriş yap</small>`}
          </button>
          ${sel ? `<button class="imp-buyut" id="i-menu" title="${sel.name}">${icon("gear")}</button>` : ""}
        </div>

        <div class="imp-profil-baslik">
          <span>${icon("grid")} SON OYNANAN PROFİLLER</span>
          <span class="imp-pill">
            <span class="pill sel">${sel?.mod_loader ? loaderName(sel.mod_loader) : "Java"}</span>
            <span class="pill">${sel?.mc_version || "—"}</span>
          </span>
        </div>
        <div class="imp-profiller" id="i-profil-satirlar"></div>

        <div class="imp-alt">
          <button class="imp-tam imp-sari-tam" id="i-yonet">${icon("grid")} TÜM PROFİLLERİ YÖNET</button>
          <button class="imp-tam imp-gri-tam" id="i-mod">${icon("plus")} MOD EKLE</button>
        </div>
      </div>

      <div class="imp-yan">
        <div class="imp-news-head">
          <b>● SON HABERLER</b>
          <button class="imp-link" id="i-haber-tumu">Tümü →</button>
        </div>
        <div class="imp-news" id="i-news"><div class="imp-news-kart yukleniyor"></div></div>

        <div class="imp-hizli">
          <div class="imp-hizli-bas">${icon("play")} HIZLI GİRİŞ</div>
          ${hizli ? `
          <button class="imp-hizli-satir${launch.activeId === hizli.id ? " durdur" : ""}" id="i-hizli-oyla" ${launch.activeId && launch.activeId !== hizli.id ? "disabled data-kilitli=\"1\"" : ""}>
            <b>${hizli.last_server ? hizli.last_server : hizli.name}${launch.activeId === hizli.id ? " — AÇIK" : ""}</b>
            <small>${hizli.last_server ? `${hizli.name} · ${loaderName(hizli.mod_loader)} · ${hizli.mc_version}` : `${loaderName(hizli.mod_loader)} · ${hizli.mc_version}`}</small>
          </button>
          <button class="imp-hizli-satir pas" id="i-hizli-liste">Tümünü gör →</button>` : `
          <button class="imp-hizli-satir pas" id="i-hizli-liste">İlk kurulumu oluştur</button>`}
        </div>
      </div>
    </div>
  `;

  // profil satırları (Imperial: ikon + piksel isim + yeşil OYNA + dişli)
  const satirHost = root.querySelector("#i-profil-satirlar") as HTMLElement;
  for (const inst of profiller) {
    const row = el(`
      <div class="imp-satir${launch.activeId === inst.id ? " oyunda" : ""}${inst.id === selectedInstanceId ? " secili" : ""}" role="button" tabindex="0" data-id="${inst.id}">
        <span class="imp-satir-ikon">${iconIsFile(inst.icon)
          ? `<img src="${fileSrc(inst.icon)}" draggable="false" />`
          : `<span class="emoji">${inst.icon || "🔥"}</span>`}</span>
        <span class="imp-satir-yazi">
          <b class="imp-satir-ad">${inst.name}</b>
          <small>${loaderName(inst.mod_loader)} · ${inst.mc_version} — ${timeAgo(inst.last_played)}</small>
        </span>
        <button class="imp-oyla${launch.activeId === inst.id ? " durdur" : ""}" ${launch.activeId && launch.activeId !== inst.id ? "disabled data-kilitli=\"1\"" : ""}
          title="${launch.activeId === inst.id ? "Oyunu kapat" : `${inst.name} — OYNA`}">${icon(launch.activeId === inst.id ? "stop" : "play")} ${launch.activeId === inst.id ? "DURDUR" : "OYNA"}</button>
        <button class="imp-diyis" title="Düzenle">${icon("gear")}</button>
      </div>
    `);
    row.addEventListener("click", (e) => {
      const id = inst.id;
      if ((e.target as HTMLElement).closest(".imp-diyis")) {
        navigate("instances", id);
        return;
      }
      if ((e.target as HTMLElement).closest(".imp-oyla")) {
        if (launch.activeId === inst.id) void stopOyun();
        return;
      }
      selectedInstanceId = id;
      // Manuel seçim de "son girilen" bilgisine yazılır; geri dönüldüğünde
      // kullanıcının seçtiği paket görünmeye devam eder.
      launch.sonOynananId = id;
      navigate("instances", id);
    });
    row.querySelector(".imp-oyla")?.addEventListener("click", (e) => e.stopPropagation());
    satirHost.appendChild(row);
  }
  // OYNA butonlarını ayrıca bağla (satır click'i yürümesin)
  satirHost.querySelectorAll(".imp-satir").forEach((row) => {
    const id = (row as HTMLElement).dataset.id || "";
    row.querySelector(".imp-oyla")?.addEventListener("click", async (e) => {
      e.stopPropagation();
      if (launch.activeId === id) return stopOyun();
      if (!state.accounts.length) return openLoginModal();
      const { launchInstance } = await import("../main");
      void launchInstance(id);
    });
  });

  // üst şerit ve alt butonlar
  root.querySelector("#i-yonet")?.addEventListener("click", () => navigate("instances"));
  root.querySelector("#i-mod")?.addEventListener("click", () => navigate("explore"));
  root.querySelector("#i-menu")?.addEventListener("click", () => { if (selectedInstanceId) navigate("instances", selectedInstanceId); });
  root.querySelector("#i-ad")?.addEventListener("click", () => openLoginModal());
  root.querySelector("#i-haber-tumu")?.addEventListener("click", () => navigate("news"));
  root.querySelector("#i-hizli-liste")?.addEventListener("click", () => navigate("instances"));
  root.querySelector("#i-hizli-oyla")?.addEventListener("click", async () => {
    if (!hizli) return;
    if (launch.activeId === hizli.id) return stopOyun();
    if (!state.accounts.length) return openLoginModal();
    const { launchInstance } = await import("../main");
    // HIZLI GİRİŞ: oyunu en son kapattığımızda içinde olduğumuz sunucu varsa
    // o paketle o sunucuya direkt gir (mod adresi .yikim/son-sunucu.txt'e yazar).
    void launchInstance(hizli.id, hizli.last_server || null);
  });

  // vitrin motoru + skin + emote (eski akışla aynı)
  void baslatVitrin(root, acc);
}

/** Çalışan oyunu kapatır ve arayüzü tazeler (satır OYNA/DURDUR + hızlı giriş ortak). */
async function stopOyun(): Promise<void> {
  try { await invoke("cmd_kill_game"); } catch { /* zaten kapalıysa sorun değil */ }
  const { refreshState } = await import("../main");
  await refreshState(true);
}

async function impNewsYukle(root: HTMLElement): Promise<void> {
  const host = root.querySelector("#i-news") as HTMLElement | null;
  if (!host) return;
  try {
    const items: any[] = await invoke("cmd_list_yikim_news");
    items.sort((a: any, b: any) => (b.pinned ? 1 : 0) - (a.pinned ? 1 : 0) || b.date.localeCompare(a.date));
    host.innerHTML = "";
    for (const a of items.slice(0, 2)) {
      const kart = el(`
        <div class="imp-news-kart" role="button" tabindex="0">
          <div class="imp-news-img"${a.image ? ` style="background-image:url('${a.image}')"` : ""}></div>
          <div class="imp-news-govde">
            <span class="imp-news-chip${a.pinned ? " sar" : ""}">${a.pinned ? "DUYURU" : "YIKIM"}</span>
            <b>${a.title}</b>
            <small>${a.date}</small>
          </div>
        </div>
      `);
      kart.addEventListener("click", () => navigate("news"));
      host.appendChild(kart);
    }
  } catch { /* çevrimdışı: sessiz geç */ }
}

/** MODERN ana sayfa: tam ekran piksel sahne + sağ cam kart + alt durum çubuğu.
 *  Karakter sahneye yürüyerek girer (CSS), ardından el sallama emotesi oynar. */
function modernHome(root: HTMLElement): void {
  const lastInstance = varsayilanSonKurulum();
  selectedInstanceId = lastInstance?.id || null;
  const sel = state.instances.find((i) => i.id === selectedInstanceId) || null;
  const acc = currentAccount();
  const iconIsFile = (v: string) => !!v && (v.includes("/") || v.includes("\\"));
  const son = [...state.instances].sort((a, b) => (b.last_played || 0) - (a.last_played || 0));
  // Sahne metni de gerçekten çizilenle aynı olsun (rastgele seçim uyumsuzluğu vardı)
    const art = sahneArtiBul(etkinSahne());
  const toplamMb = state.sys?.total_ram_mb || 16384;
  const ramPct = sel ? Math.min(100, Math.round((sel.ram_mb / toplamMb) * 100)) : 0;
  const durdur = !!sel && launch.activeId === sel.id;
  const selIkon = sel
    ? (iconIsFile(sel.icon)
        ? `<img src="${fileSrc(sel.icon)}" alt="" draggable="false" />`
        : `<span class="emoji">${sel.icon || "🔥"}</span>`)
    : "";

  root.innerHTML = `
    <div class="md-root">
      <div class="md-stage" aria-hidden="true">
        <canvas id="sahne-arka" class="sahne-arka"></canvas>
        <div class="md-scrim"></div>
        <canvas id="sahne-katman"></canvas>
      </div>

      <div class="md-main">
        <div class="md-stage-head">
          <span class="md-kicker">YIKIM Lient · Modern</span>
          <h1>${acc ? `${hesapCarpi(acc.id)}${kacisHtml(acc.name)}` : "Hoş geldin"}</h1>
          <p>${art.ad} — ${art.etiket}</p>
          <button class="md-scene" id="md-scene" title="Sahneyi değiştir">
            ${icon("image")} <span>Sahneyi değiştir</span>
          </button>
        </div>

        <aside class="md-card" aria-label="Kurulum kartı">
          <div class="md-tabs" role="tablist">
            <button class="md-tab on" data-mdtab="kurulum" role="tab" aria-selected="true">Kurulumlar</button>
            <button class="md-tab" data-mdtab="son" role="tab" aria-selected="false">Son Oynanan</button>
          </div>

          <div class="md-pane on" data-mdpane="kurulum">
            ${sel ? `
              <div class="md-inst">
                <span class="md-inst-icon">${selIkon}</span>
                <span class="md-inst-text">
                  <b>${sel.name}</b>
                  <small>${loaderName(sel.mod_loader)} · ${sel.mc_version}</small>
                </span>
                ${durdur ? `<span class="md-live">AÇIK</span>` : ""}
              </div>
              <div class="md-meters">
                <div class="md-mrow"><span>Bellek</span><b>${(sel.ram_mb / 1024).toFixed(1)} GB / ${(toplamMb / 1024).toFixed(0)} GB</b></div>
                <div class="md-bar"><span style="width:${ramPct}%"></span></div>
                <div class="md-mrow"><span>Mod seti</span><b>${sel.standard_mods ? "Optimize" : "Sade"}</b></div>
                <div class="md-mrow"><span>Son oyun</span><b>${sel.last_played ? new Date(sel.last_played).toLocaleDateString("tr-TR") : "—"}</b></div>
              </div>
              ${durdur
                ? `<button class="md-play md-stop" id="h-stop">${icon("stop")} DURDUR</button>`
                : `<button class="md-play" id="h-play" ${launch.activeId ? "disabled" : ""}>${icon("play")} ${launch.activeId ? "OYUN AÇIK" : "OYNA"}</button>`}
              <div class="md-links">
                <button class="md-link" id="h-manage">${icon("gear")} Yönet</button>
                <button class="md-link" id="h-new">${icon("plus")} Yeni</button>
                <button class="md-link" id="h-all">${icon("grid")} Tümü</button>
              </div>
            ` : `
              <p class="md-empty-p">Henüz kurulum yok. İlk kurulumunu oluştur — sürümü seç,
                gerisini YIKIM halleder.</p>
              <button class="md-play" id="h-new">${icon("plus")} KURULUM OLUŞTUR</button>
            `}
          </div>

          <div class="md-pane" data-mdpane="son">
            ${son.length ? son.slice(0, 5).map((i) => {
              const ik = iconIsFile(i.icon)
                ? `<img src="${fileSrc(i.icon)}" alt="" draggable="false" />`
                : `<span class="emoji">${i.icon || "🔥"}</span>`;
              return `
              <button class="md-recent" data-id="${i.id}">
                <span class="md-recent-icon">${ik}</span>
                <span class="md-recent-text">
                  <b>${i.name}</b>
                  <small>${loaderName(i.mod_loader)} · ${i.mc_version}</small>
                </span>
                <span class="md-recent-time">${timeAgo(i.last_played)}</span>
                <span class="md-recent-play" role="button" title="Oyna">${icon("play")}</span>
              </button>`;
            }).join("") : `<p class="md-empty-p">Henüz oynanmış kurulum yok.</p>`}
          </div>
        </aside>
      </div>

      <footer class="md-status">
        <button class="md-acc" id="md-acc" title="Hesabı yönet">
          ${acc
            ? `<img src="${headUrl(acc)}" alt="" draggable="false" ${headAttrs(acc)} />`
            : `<span class="md-acc-ph">${icon("user")}</span>`}
          <span>${acc ? `${hesapCarpi(acc.id)}${kacisHtml(acc.name)}` : "Giriş yap"}</span>
        </button>
        <span class="md-dot" data-durum="${launch.activeId ? "oyun" : "hazir"}"></span>
        <span class="md-hint">${launch.activeId
          ? "Oyun açık — pencereyi kapatmak launcher'ı küçültür."
          : "Sağ Shift: oyun içi menü · Sağ Ctrl: HUD"}</span>
        <span class="md-grow"></span>
        <button class="md-discord" id="md-discord" title="Discord sunucumuza katıl" aria-label="Discord'a katıl">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M20.317 4.37a19.79 19.79 0 0 0-4.885-1.515.074.074 0 0 0-.079.037c-.21.375-.444.864-.608 1.25a18.27 18.27 0 0 0-5.487 0 12.64 12.64 0 0 0-.617-1.25.077.077 0 0 0-.079-.037A19.736 19.736 0 0 0 3.677 4.37a.07.07 0 0 0-.032.027C.533 9.046-.32 13.58.099 18.057a.082.082 0 0 0 .031.057 19.9 19.9 0 0 0 5.993 3.03.078.078 0 0 0 .084-.028c.462-.63.874-1.295 1.226-1.994a.076.076 0 0 0-.041-.106 13.107 13.107 0 0 1-1.872-.892.077.077 0 0 1-.008-.128c.126-.094.252-.192.372-.291a.074.074 0 0 1 .077-.01c3.928 1.793 8.18 1.793 12.062 0a.074.074 0 0 1 .078.01c.12.099.246.198.373.292a.077.077 0 0 1-.006.127 12.299 12.299 0 0 1-1.873.892.077.077 0 0 0-.041.107c.36.698.772 1.362 1.225 1.993a.076.076 0 0 0 .084.028 19.839 19.839 0 0 0 6.002-3.03.077.077 0 0 0 .032-.054c.5-5.177-.838-9.674-3.549-13.66a.061.061 0 0 0-.031-.03zM8.02 15.33c-1.183 0-2.157-1.085-2.157-2.419 0-1.333.956-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.333-.956 2.418-2.157 2.418zm7.975 0c-1.183 0-2.157-1.085-2.157-2.419 0-1.333.955-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.333-.946 2.418-2.157 2.418z"/></svg>
          <span>Discord'a Katıl</span>
        </button>
        <span class="md-meta" title="Benzersiz kurulum sayısı">Topluluk: <b id="cs-downloads">…</b></span>
        <span class="md-meta">${state.instances.length} kurulum</span>
        <span class="md-meta">RAM <b>${sel ? `${(sel.ram_mb / 1024).toFixed(1)} GB` : "—"}</b></span>
        <span class="md-meta" id="md-ver">v?</span>
      </footer>
    </div>
  `;

  // sürüm etiketi: Tauri'nin kendi getVersion'ından (yoksa "v?")
  try {
    const app = (window as any).__TAURI__?.app;
    if (app?.getVersion) {
      app.getVersion().then((v: string) => {
        const ver = root.querySelector("#md-ver");
        if (ver) ver.textContent = `v${v}`;
      }).catch(() => { /* sessiz */ });
    }
  } catch { /* sessiz */ }

  wireModern(root);
  modernTopluluk(root);
  void baslatVitrin(root, acc);
}

/** Modern ana sayfanın olayları — OYNA/DURDUR, sekmeler, sahne değiştirme. */
function wireModern(root: HTMLElement): void {
  root.querySelector("#h-play")?.addEventListener("click", async () => {
    if (!selectedInstanceId) { navigate("instances"); return; }
    if (!state.accounts.length) { openLoginModal(); return; }
    const btn = root.querySelector(".md-play") as HTMLElement | null;
    if (btn) switchPress(btn);
    const { launchInstance } = await import("../main");
    void launchInstance(selectedInstanceId);
  });
  root.querySelector("#h-stop")?.addEventListener("click", () => void stopOyun());
  root.querySelector("#h-manage")?.addEventListener("click", () => {
    navigate("instances", selectedInstanceId || undefined);
  });
  root.querySelector("#h-new")?.addEventListener("click", () => navigate("instances"));
  root.querySelector("#h-all")?.addEventListener("click", () => navigate("instances"));
  root.querySelector("#md-acc")?.addEventListener("click", () => {
    if (state.accounts.length) navigate("settings");
    else openLoginModal();
  });
  root.querySelector("#md-discord")?.addEventListener("click", () => {
    void openExternal("https://discord.gg/3zTCpMzeNq").catch(() => {});
  });

  root.querySelectorAll<HTMLElement>(".md-tab").forEach((t) =>
    t.addEventListener("click", () => {
      root.querySelectorAll<HTMLElement>(".md-tab").forEach((x) => {
        const on = x === t;
        x.classList.toggle("on", on);
        x.setAttribute("aria-selected", String(on));
      });
      root.querySelectorAll<HTMLElement>(".md-pane").forEach((p) => {
        p.classList.toggle("on", p.dataset.mdpane === t.dataset.mdtab);
      });
    })
  );

  root.querySelectorAll<HTMLElement>(".md-recent").forEach((row) =>
    row.addEventListener("click", async (e) => {
      const id = row.dataset.id || "";
      if ((e.target as HTMLElement).closest(".md-recent-play")) {
        if (!state.accounts.length) { openLoginModal(); return; }
        const { launchInstance } = await import("../main");
        void launchInstance(id);
        return;
      }
      navigate("instances", id);
    })
  );

  // Sahne arkası: Nether → hazır manzaralar arasında tek tıkla döner.
  // Döngü YALNIZCA piksel sahnelerde; fotoğraf/rastgele kartına çıkmaz ve
  // bu düğmeye basmak bilinçli seçim demektir (artık sahne sabit kalır).
  root.querySelector("#md-scene")?.addEventListener("click", async () => {
    const simdiki = etkinSahne();
    const i = PIXEL_SAHNELERI.findIndex((a) => a.id === simdiki);
    const art = PIXEL_SAHNELERI[(i + 1) % PIXEL_SAHNELERI.length];
    state.config.sahne_arka = art.id;
    state.config.sahne_arka_elle = true;
    const arka = root.querySelector("#sahne-arka") as HTMLCanvasElement | null;
    if (arka) sahneArkaCiz(arka, art.id);
    const p = root.querySelector(".md-stage-head p");
    if (p) p.textContent = `${art.ad} — ${art.etiket}`;
    try {
      await invoke("cmd_save_settings", { config: state.config });
    } catch { /* oturumluk değişiklik yeter */ }
    toast(`Sahne: ${art.ad}`);
  });
}

export function renderHome(root: HTMLElement): void {
  sahneKapat(); // eski canvas/renderer'ı temizle (sayfa yenileniyor)
  if (sahneDunyasi()) {
    impHome(root);
    void impNewsYukle(root);
    return;
  }
  if (modernDunyasi()) {
    modernHome(root);
    return;
  }
  const lastInstance = varsayilanSonKurulum();
  selectedInstanceId = lastInstance?.id || null;
  const sel = state.instances.find((i) => i.id === selectedInstanceId);
  const acc = currentAccount();
  const iconIsFile = (v: string) => !!v && (v.includes("/") || v.includes("\\"));
  const heroIcon = sel
    ? (iconIsFile(sel.icon)
        ? `<img class="hero-inst-icon" src="${fileSrc(sel.icon)}" draggable="false" />`
        : `<span class="hero-inst-icon emoji">${sel.icon || "🔥"}</span>`)
    : "";
  // Sahne dünyasında (piksel manzara) kapak GÖSTERİLMEZ: GIF/fotoğraf
  // pixel-art katmanının boşluklarından sızıp "bozuk tema" gibi görünüyordu.
  // Kapak yalnız kurulum listesi kartında kalır.
  const heroKapak = !!sel?.cover && !sahneDunyasi();
  const heroCover = heroKapak ? ` style="background-image:url('${fileSrc(sel!.cover!)}')"` : "";
  const heroLamp = sel
    ? (launch.activeId === sel.id ? "warn" : "ok")
    : "off";
  const others = state.instances.filter((i) => i.id !== sel?.id);

  root.innerHTML = `
    <div class="page-wrap">
    <!-- HERO HAT: seçili kurulum tek satırda — lamba, ad, ölçümler, OYNA şalteri -->
    <section class="home-hero${heroKapak ? " has-cover" : ""}${sel ? " secili-var" : ""}"${heroCover}>
      <div class="vitrin" aria-label="Karakter vitrini">
        <canvas id="sahne-arka" class="sahne-arka"></canvas>
        <canvas id="sahne-katman"></canvas>
        <div class="vitrin-isim">${acc ? `${kacisHtml(acc.name)} — SAHNE` : "SAHNE"}</div>
      </div>
      <div class="hero-content">
        ${sel ? `
          <div class="hero-badge">${lamp(heroLamp)} ${heroIcon} ${sel.mc_version} · ${loaderName(sel.mod_loader)}</div>
          <h1>${sel.name}</h1>
          <div class="hero-meters">
            <div class="meter">
              <div class="meter-cap">BELLEK</div>
              <div class="meter-val">${(sel.ram_mb / 1024).toFixed(0)} <small>GB / ${(state.sys?.total_ram_mb || 16384) / 1024} GB</small></div>
              <div class="meter-bar"><span style="width:${Math.min(100, Math.round((sel.ram_mb / (state.sys?.total_ram_mb || 16384)) * 100))}%"></span></div>
            </div>
            <div class="meter">
              <div class="meter-cap">MODLAR</div>
              <div class="meter-val">${sel.standard_mods ? "Optimize set" : "Sade"}<small>${sel.source_pack ? " · paket" : ""}</small></div>
            </div>
            <div class="meter">
              <div class="meter-cap">SON OYUN</div>
              <div class="meter-val">${sel.last_played ? new Date(sel.last_played).toLocaleDateString("tr-TR") : "—"}</div>
              <div class="meter-bar"><span style="width:0%"></span></div>
            </div>
          </div>
          <div class="hero-actions">
            <button class="btn ghost" id="h-manage">${icon("gear")} Yönet</button>
            <button class="btn ghost" id="h-new">${icon("plus")} Kurulum Oluştur</button>
          </div>
        ` : `
          <div class="hero-badge"><img src="/logo.png" draggable="false" /> YIKIMLient</div>
          <h1>Panoya hoş geldin</h1>
          <p style="color:var(--text-dim); max-width:460px; line-height:1.6; margin-bottom:16px">
            Panoda henüz devre yok. İlk kurulumunu oluştur — sürümü seç, gerisini pano halleder.
          </p>
          <div class="hero-actions">
            <button class="btn primary lg" id="h-new">${icon("plus")} İlk Kurulumu Oluştur</button>
          </div>
        `}
      </div>
      ${sel ? `
      <div class="play-ring-wrap">
        <button class="play-ring ${launch.activeId ? "disabled" : ""}" id="h-play"
          title="${launch.activeId ? "Oyun zaten açık" : `${sel.name} — OYNA`}"
          ${launch.activeId ? "disabled" : ""}>
          <span class="pr-icon">${launch.activeId ? icon("clock") : icon("play")}</span>
          <span class="pr-label">${launch.activeId ? "AÇIK" : "OYNA"}</span>
          <span class="pr-sub">${launch.activeId ? "çalışıyor" : sel.name}</span>
        </button>
        ${launch.activeId === sel.id ? `
        <button class="stop-ring" id="h-stop" title="Oyunu kapat">
          ${icon("stop")}
          <span class="sr-label">DURDUR</span>
        </button>` : ""}
      </div>` : ""}
    </section>

    <!-- HAT DEFTERİ: diğer kurulumlar cetvelle bölünmüş satırlar -->
    ${others.length ? `
    <section class="home-section" aria-label="Diğer kurulumlar">
      <div class="ledger">
        <div class="ledger-head">
          <span class="ledger-title">DİĞER HATLAR</span>
          <button class="btn ghost sm" id="h-all">${icon("grid")} Tümü</button>
        </div>
        <div id="ledger-rows"></div>
      </div>
    </section>` : ""}

    <!-- HESAP HATASI: hesap yoksa pano uyarır -->
    ${!acc ? `
    <section class="home-section">
      <div class="ledger">
        <div class="ledger-row" id="h-account-row" role="button" tabindex="0">
          ${lamp("err")}
          <span class="lr-name">Hesap bağlı değil</span>
          <span class="lr-grow"></span>
          <span class="lr-meta">Oynamak için hesap gerekli <span class="sep">→</span></span>
        </div>
      </div>
    </section>` : ""}

    <!-- Duyurular (yalnızca geliştiricinin imzalı feed'i) -->
    <section class="home-section" ${state.config?.show_news === false ? 'hidden' : ''}>
      <div class="section-head">
        <h2 class="dim-cap">YIKIM DUYURULARI</h2>
        <button class="btn ghost sm" id="news-all">Tümü</button>
      </div>
      <div class="news-strip" id="home-news"><div class="spinner" style="margin:30px auto"></div></div>
    </section>

    <!-- Topluluk -->
    <section class="home-section">
      <div class="section-head">
        <h2 class="dim-cap">TOPLULUK</h2>
      </div>
      <div class="community-stats" id="community-stats">
        <div class="card hover community-card">
          <div class="cs-val" id="cs-downloads">…</div>
          <div class="cs-label">Kurulum</div>
        </div>
        <div class="card hover community-card">
          <div class="cs-val" id="cs-stars">…</div>
          <div class="cs-label">GitHub Yıldız</div>
        </div>
        <div class="card hover community-card" id="cs-github-link" style="cursor:pointer">
          <div class="cs-val">${icon("globe")}</div>
          <div class="cs-label">GitHub'da Aç</div>
        </div>
      </div>
    </section>
    </div>
  `;

  // hat defteri satırları
  const rowsHost = root.querySelector("#ledger-rows") as HTMLElement | null;
  if (rowsHost) {
    for (const inst of others) {
      const iconIsFile2 = iconIsFile(inst.icon);
      const row = el(`
        <button class="ledger-row" data-id="${inst.id}">
          ${lamp(launch.activeId === inst.id ? "warn" : "ok")}
          <span class="lr-name">${inst.name}</span>
          <span class="lr-grow"></span>
          <span class="lr-meta">
            ${loaderName(inst.mod_loader)} ${inst.mc_version}
            <span class="sep">·</span>
            Son: ${inst.last_played ? new Date(inst.last_played).toLocaleDateString("tr-TR") : "hiç"}
          </span>
          <span class="lr-play" title="Oyna">${icon("play")}</span>
        </button>
      `);
      (row.querySelector(".lr-play") as HTMLElement).innerHTML = icon("play");
      row.addEventListener("click", async (e) => {
        if ((e.target as HTMLElement).closest(".lr-play")) {
          if (!state.accounts.length) return openLoginModal();
          switchPress(row);
          const { launchInstance } = await import("../main");
          launchInstance(inst.id);
          return;
        }
        navigate("instances", inst.id);
      });
      rowsHost.appendChild(row);
    }
    enterRows(Array.from(rowsHost.children));
  }

  wireHome(root);
  loadHomeNews();
  loadCommunityStats(root);
  void baslatVitrin(root, acc);
}

/** Modern ana sayfadaki topluluk/kurulum sayacını tazele. */
function modernTopluluk(root: HTMLElement): void {
  void invoke("cmd_get_community_stats").then((stats: any) => {
    const el = root.querySelector("#cs-downloads");
    if (el) el.textContent = (stats?.downloads || 0).toLocaleString("tr-TR");
  }).catch(() => {
    const el = root.querySelector("#cs-downloads");
    if (el) el.textContent = "—";
  });
}

/** Karakter vitrinini başlat: skin + emote paketleri sahneye bağlanır. */
/** Ana menü vitrinindeki pelerini diskteki güncel duruma göre yenile.
 *
 *  Rol kilidinde Rust ana kopyayı gömülü varsayılana çevirir; aç/kapa kapalıysa
 *  `pelerin_aktif` false olur → pelerin tamamen kalkar. */
async function vitrinPelerin(): Promise<void> {
  if (!document.getElementById("sahne-katman")) return;
  try {
    const koz = (await invoke("cmd_kozmetik_oku")) as {
      pelerin_dosya: string | null;
      pelerin_aktif?: boolean;
    };
    const sah = sahneGetir();
    if (koz?.pelerin_dosya && koz.pelerin_aktif !== false) {
      await sah.pelerin({ url: fileSrc(String(koz.pelerin_dosya)) });
    } else {
      await sah.pelerin(null);
    }
  } catch {
    // kozmetik okunamazsa pelerinsiz vitrin
  }
}

// Rol düştü/verildi: ana menü açıksa pelerin ANINDA güncellenir.
window.addEventListener("yikim:yetki", () => {
  void vitrinPelerin();
});

// Kozmetik sayfasında yeni tasarım yüklendi/seçildi/kapatıldı: ana menü
// vitrini açıksa pelerin HD haliyle ANINDA tazelenir.
window.addEventListener("yikim:kozmetik", () => {
  void vitrinPelerin();
});

// Hesap değişti (oyun içi hesap değişimi veya başka launcher penceresi):
// ana menü vitrinindeki karakter yeni hesabın skiniyle anında tazelenir.
window.addEventListener("yikim:hesap", () => {
  if (!document.getElementById("sahne-katman")) return;
  const acc = currentAccount();
  const sah = sahneGetir();
  void (async () => {
    try {
      const skin = await invoke("cmd_get_account_skin", { id: acc?.id || "" });
      if (skin?.dosya) {
        await sah.skin({ url: fileSrc(String(skin.dosya)), slim: !!skin.slim });
      } else {
        await sah.skin(null);
      }
    } catch {
      await sah.skin(null);
    }
    await vitrinPelerin();
  })();
});

async function baslatVitrin(root: HTMLElement, acc: { id: string; name: string } | null | undefined): Promise<void> {
  const canvas = root.querySelector("#sahne-katman") as HTMLCanvasElement | null;
  if (!canvas) return;
  // Piksel manzara: Sahne (varsayılan kiraz) ve Modern (varsayılan Nether).
  const dunya = document.documentElement.getAttribute("data-world");
  const arka = root.querySelector("#sahne-arka") as HTMLCanvasElement | null;
  if (arka && (dunya === "sahne" || dunya === "modern")) {
    // Kullanıcı ayarlardan elle seçim yapmadıysa her menü açılışında rastgele
    // bir piksel sahne; seçtiyse onu koru (sahne_arka_elle = true).
    const art = etkinSahne();
    if (art === "ozel" && state.config?.sahne_arka_ozel) {
      // KULLANICI FOTOĞRAFI: tam çözünürlükte. 128×96 tuvaline çizilmek kaliteyi
      // mahsul ediyordu (şikayet bu ydi); fotoğraf doğrudan resim olarak tam
      // ekrana yayılır — tarayıcı kırpmayı kendisi yapar (cover).
      const yolu = fileSrc(String(state.config.sahne_arka_ozel));
      const img = new Image();
      img.onload = () => {
        arka.style.backgroundImage = `url("${yolu}")`;
        arka.style.backgroundSize = "cover";
        arka.style.backgroundPosition = "center";
      };
      img.src = yolu;
    } else {
      // Fotoğraftan piksel sahneye dönüldüyse eski arka plan görselini temizle.
      arka.style.backgroundImage = "";
      arka.style.backgroundSize = "";
      arka.style.backgroundPosition = "";
      sahneArkaCiz(arka, art);
      arka.style.imageRendering = "";
    }
    arka.classList.add("on");
  }
  const sah = sahneGetir();
  // Kozmetik/skin editöründen dönüldüğünde "etkileşim kapalı" bayrağı
  // sızabiliyordu → ana menüde karakter döndürülemiyordu. Burada açık zorla.
  sah.etkilesimKapali = false;
  sah.kur(canvas);
  canvas.classList.add("on");
  try {
    const skin = await invoke("cmd_get_account_skin", { id: acc?.id || "" });
    if (skin?.dosya) {
      await sah.skin({ url: fileSrc(String(skin.dosya)), slim: !!skin.slim });
    } else {
      await sah.skin(null);
    }
  } catch {
    await sah.skin(null);
  }
  // Kozmetik: özel pelerin varsa ve etkinse ana menüde de görünsün (rozet gibi).
  await vitrinPelerin();
  // Ayarlar → Animasyonlar: kapalıysa vitrin sadece idle durur.
  if (state.config?.menu_animasyon === false) {
    sah.emoteleriKur([]);
    return;
  }
  // Dışarıdan içe aktarılan mod paketlerinde (kendi menüleri/karakteri var)
  // emote çalıştırmayalım — varsayılan olarak YALNIZCA bizim kurulumlarımızda.
  if (state.config?.menu_animasyon_sadece_bizim !== false) {
    const secili = state.instances.find((i) => i.id === selectedInstanceId);
    if (secili && secili.source_pack) {
      sah.emoteleriKur([]);
      return;
    }
  }
  const tempo: Record<string, number> = { sakin: 0.6, normal: 1, canli: 1.8 };
  const hiz = tempo[String(state.config?.menu_animasyon_hiz || "normal")] || 1;
  try {
    const emotes: { adi: string; icerik: string }[] = await invoke("cmd_list_emotes");
    const liste = [];
    for (const e of emotes) {
      try { liste.push(emoteParca(e.icerik)); } catch { /* bozuk emote atlanır */ }
    }
    // Normal emote'lar el sallaması bitince başlasın (açılışta sırayla oynasın).
    sah.emoteleriKur(liste, hiz, dunya === "modern" ? 3.2 : 0);
    // Modern açılış: karakter sahneye yürüdükten hemen sonra bir kez el sallar.
    if (dunya === "modern") {
      let dalga = liste.find((e) => /wave|sall|el ?salla/i.test(`${e.adi} ${e.aciklama}`)) || null;
      // Kullanıcı listesinde el sallama yoksa gömülü waving.json devreye girer.
      if (!dalga) {
        try { dalga = emoteParca(wavingIcerik); } catch { dalga = null; }
      }
      if (dalga) {
        window.setTimeout(() => {
          if (canvas.isConnected) sah.emoteOynat(dalga);
        }, 380);
      }
    }
  } catch {
    sah.emoteleriKur([]);
  }
}

async function loadCommunityStats(root: HTMLElement): Promise<void> {
  try {
    const stats = await invoke("cmd_get_community_stats");
    const dl = root.querySelector("#cs-downloads");
    const st = root.querySelector("#cs-stars");
    if (dl) dl.textContent = (stats.downloads || 0).toLocaleString("tr-TR");
    if (st) st.textContent = (stats.stars || 0).toLocaleString("tr-TR");
  } catch {
    const dl = root.querySelector("#cs-downloads");
    const st = root.querySelector("#cs-stars");
    if (dl) dl.textContent = "—";
    if (st) st.textContent = "—";
  }
  root.querySelector("#cs-github-link")?.addEventListener("click", () => {
    import("../main").then((m) => m.openExternal("https://github.com/YKSAMI1/yikimlient").catch(() => {}));
  });
}

function loaderName(l: string): string {
  return { vanilla: "Vanilla", fabric: "Fabric", forge: "Forge" }[l] || l;
}

function wireHome(root: HTMLElement): void {
  root.querySelector("#h-play")?.addEventListener("click", async () => {
    if (!selectedInstanceId) { navigate("instances"); return; }
    if (!state.accounts.length) { openLoginModal(); return; }
    switchPress(root.querySelector(".play-ring") as HTMLElement);
    const { launchInstance } = await import("../main");
    launchInstance(selectedInstanceId);
  });
  root.querySelector("#h-stop")?.addEventListener("click", async () => {
    try { await invoke("cmd_kill_game"); } catch { /* zaten kapalıysa sorun değil */ }
    const { refreshState } = await import("../main");
    await refreshState(true);
  });
  root.querySelector("#h-manage")?.addEventListener("click", () => {
    navigate("instances", selectedInstanceId || undefined);
  });
  root.querySelector("#h-new")?.addEventListener("click", () => navigate("instances"));
  root.querySelector("#h-all")?.addEventListener("click", () => navigate("instances"));
  root.querySelector("#news-all")?.addEventListener("click", () => navigate("news"));
  root.querySelector("#h-account-row")?.addEventListener("click", () => openLoginModal());
}

async function loadHomeNews(): Promise<void> {
  const strip = $("#home-news");
  if (!strip) return;
  try {
    // YALNIZCA geliştiricinin imzalı duyuruları (Minecraft haber akışı kaldırıldı).
    const items: any[] = await invoke("cmd_list_yikim_news");
    strip.innerHTML = "";
    if (!items.length) {
      strip.innerHTML = `<div class="card"><p>Duyuru yok — yenilikler burada belirecek.</p></div>`;
      return;
    }
    items.sort((a: any, b: any) => (b.pinned ? 1 : 0) - (a.pinned ? 1 : 0) || b.date.localeCompare(a.date));
    for (const a of items.slice(0, 4)) {
      const card = el(`
        <div class="news-card card hover">
          ${a.image ? `<div class="news-img" style="background-image:url('${a.image}')"></div>` : `<div class="news-img noimg">${icon("news")}</div>`}
          <div class="news-body">
            <div class="chip orange">${a.pinned ? "DUYURU" : "YIKIM"} · ${a.date}</div>
            <h3>${a.title}</h3>
          </div>
        </div>
      `);
      // kart tıklaması dış bağlantı AÇMAZ — Duyurular sayfasına götürür
      card.addEventListener("click", () => navigate("news"));
      strip.appendChild(card);
    }
  } catch {
    strip.innerHTML = `<div class="card"><p>Duyurular şimdilik yüklenemedi — çevrimdışı olabilirsin.</p></div>`;
  }
}
