import { el, fmtBytes, icon, invoke, launchInstance, nav, navigate, openExternal, openModal, state, toast } from "../main";
import { packKartBaslat, packKartHata, packKartTamam } from "../pack-kur";
import { ramUyarisiHtml } from "../ram-uyari";
import { mdToHtml } from "../md";
import { sonuclariSuz } from "../kesfet-suz";
import {
  filtreEtiketi,
  filtreKilitMesaji,
  filtreImza,
  filtreSec,
  modrinthFacetleri,
  yukleyiciAdi,
  yukleyiciNormalize,
  type ModFiltre,
} from "../mod-filtre";

interface SearchResult {
  source: string; id: string; slug: string; title: string; description: string;
  author: string; icon_url: string; downloads: number; kind: string; categories: string[];
}
interface RepoVersion {
  id: string; name: string; version_number: string; date: string;
  game_versions: string[]; loaders: string[];
  files: { url: string; filename: string; primary: boolean; size: number }[];
  source: string;
}
interface RepoProject {
  source: string; id: string; slug: string; title: string; description: string; body: string;
  author: string; icon_url: string; downloads: number; followers: number;
  categories: string[]; game_versions: string[]; loaders: string[];
  gallery: { url: string; title: string; featured: boolean }[];
  links: { label: string; url: string }[];
  license: string; updated: string;
}
interface ModrinthHit {
  project_id?: string; slug?: string; title?: string; description?: string;
  author?: string; icon_url?: string; downloads?: number;
  display_categories?: string[];
}

const TUR_AD: Record<string, string> = {
  mod: "Mod", modpack: "Mod Paketi", resourcepack: "Doku Paketi",
  shader: "Shader", world: "Dünya", datapack: "Datapack",
};

let kind = "mod";
let lastQuery = "";
let lastVersion = "";
let lastLoader = "";

/* --- "Mod ekle" kilidi (v0.10.x): Modpaketten mod ekleme akışı açıldığında
   Discover O modpaketin kurulumuna bağlı çalışır: hedef kurulum, onun MC
   sürümü ve mod loader'ı süzgeç olarak ZORUNLU gelir. Kullanıcı süzgeç
   kutularını değiştiremez (yanlış sürümlü modlar listelenmesin diye).

   Filtre tek nesnede tutulur (kurulumdan `filtreSec` ile türetilir) —
   ham yükleyici metni ("Fabric") kanonik "fabric"a indirilir; aksi halde
   Modrinth `categories:Fabric` süzgecini tanımaz ve liste BOŞ gelirdi. --- */
let kilit: ModFiltre | null = null;

/* --- Sürüm süzgeci: stabil sürümler her zaman görünür, snapshot'lar yalnız
   "Snapshot'ları göster" işaretliyken. Seçim sayfa yeniden çizilse de korunur. --- */
let snapshotGoster = false;

/// Sayısal sürüm karşılaştırması ("26.4" > "1.21.11", "1.21.11" > "1.21.9").
export function surumKarsilastir(a: string, b: string): number {
  const parca = (s: string) =>
    s.split(/[^0-9]+/).filter(Boolean).map((p) => parseInt(p, 10) || 0);
  const va = parca(a);
  const vb = parca(b);
  for (let i = 0; i < Math.max(va.length, vb.length); i++) {
    const x = va[i] ?? 0;
    const y = vb[i] ?? 0;
    if (x !== y) return x - y;
  }
  return a < b ? -1 : a > b ? 1 : 0;
}

/// Keşfet "Oyun sürümü" kutusunun seçenekleri (saf fonksiyon — test edilebilir).
///
/// `stabil` yeni → eski gelir; `snapshot` yalnız `snapshotlar` true ise eklenir.
/// Seçili sürüm gizlenen türden olsa bile (ör. snapshot seçiliyken tik
/// kaldırıldı) seçenek olarak KALIR — seçim sessizce sıfırlanmasın.
export function surumSecenekleri(
  stabil: string[],
  snapshot: string[],
  secili = "",
  snapshotlar = false
): string[] {
  const gorulen = new Set<string>();
  const liste: string[] = [];
  const ekle = (v: string) => {
    if (!v || gorulen.has(v)) return;
    gorulen.add(v);
    liste.push(v);
  };
  if (secili && !stabil.includes(secili) && (!snapshotlar || !snapshot.includes(secili))) {
    ekle(secili);
  }
  for (const v of stabil) ekle(v);
  if (snapshotlar) for (const v of snapshot) ekle(v);
  return liste;
}

/// Stabil (release) sürümler, yeni → eski.
///
/// Yeni backend `state.release_versions` verir (manifest türüne göre ayrılmış).
/// Eski launcher exe'lerinde bu alan yoktur: o durumda featured listesi + düz
/// listedeki "1.21.4 / 26.4" gibi sade kimlikler release sayılır ("25w45a",
/// "26.3-snapshot-1", "b1.7.3", "rd-132211" gibi kimlikler snapshot/eski).
function stabilSurumler(): string[] {
  if (state.release_versions.length) return state.release_versions;
  const sade = /^\d+\.\d+(\.\d+)?$/;
  const kaynak = [
    ...state.featured_versions,
    ...state.all_versions.filter((v) => sade.test(v)),
  ];
  return [...new Set(kaynak)].sort((a, b) => surumKarsilastir(b, a));
}

/// Snapshot + old_beta + old_alpha sürümler (yeni → eski).
function snapshotSurumler(): string[] {
  if (state.snapshot_versions.length) return state.snapshot_versions;
  const stabil = new Set(stabilSurumler());
  return state.all_versions.filter((v) => !stabil.has(v));
}

/* --- Yerel süzgeç — "Doku&Dünya" alanı (Doku Paketi / Shader / Dünya /
   Datapack): katalog ağdan gelir, süzgeç DEĞİŞİNCE liste yeniden ÇEKİLMEZ.
   Yüklenen kayıtlar başlık + açıklama anahtar kelimeleriyle client-side
   elenir; gereksiz istek atılmaz. --- */
const ICERIK_TURLER = ["resourcepack", "shader", "world", "datapack"];
let yerelSuzu = "";
let yerelSonuclar: SearchResult[] = [];
let yerelKartlar = new Map<string, HTMLElement>();

/* --- Sonsuz akış (v0.7.18): liste yukarıdan aşağı akar, dibe gelince
   bir sonraki sayfa kendiliğinden eklenir. --- */
const SAYFA_BOY = 24;
let akisSayfa: ((offset: number, limit: number) => Promise<SearchResult[]>) | null = null;
let akisOfset = 0;
let akisBusy = false;
let akisBitti = false;
let akisGoz: IntersectionObserver | null = null;
let akisId = 0;
let akisDinleyici = false;

/* --- Katalog önbelleği: aynı filtre (tür + arama + sürüm + yükleyici) ile
   sayfa yeniden çizildiğinde liste AĞ'A ÇIKILMADAN bekleyen sonuçlardan
   çizilir. Kök neden: proje sayfasına girip "Keşfet'e dön" değince katalog
   baştan indiriliyordu — her dönüşte yeni istek + beyaz liste. --- */
let katalogImza = "";
let katalogBaslik = "En çok indirilenler";
let katalogSaglayici: ((offset: number, limit: number) => Promise<SearchResult[]>) | null = null;
let katalogKartlar: SearchResult[] = [];
let katalogBitti = false;

/// Açık proje (Modrinth'teki gibi tam sayfa). null → liste görünümü.
let acikProje: SearchResult | null = null;
let kok: HTMLElement | null = null;

export function renderExplore(root: HTMLElement): void {
  kok = root;
  let presetInstance = nav.param;
  let istenenKind: string | null = null;
  // Parametre ";" ile çoklu olabilir: "<kurulum-id>;kind:resourcepack"
  // (Doku&Dünya'dan "Keşfet'te Ara": doğru sekme + paketin MC sürümü kilidi).
  if (presetInstance) {
    const parcalar = presetInstance.split(";").map((p) => p.trim()).filter(Boolean);
    presetInstance = undefined;
    for (const parca of parcalar) {
      if (parca.startsWith("kind:")) {
        const k = parca.slice(5);
        if (Object.keys(TUR_AD).includes(k)) istenenKind = k;
      } else if (state.instances.some((i) => i.id === parca)) {
        presetInstance = parca;
      }
    }
    // Parametreli girişte eski (kilitsiz) katalog önbelleği kullanılmasın.
    katalogKartlar = [];
    katalogSaglayici = null;
    katalogImza = "";
    lastQuery = "";
    lastVersion = "";
    lastLoader = "";
  }
  // "Mod ekle" / içerik ekle akışı: parametre bir KURULUM kimliğidir. O
  // kurulumun MC sürümü ve loader'ı Discover'a zorunlu süzgeç olarak bağlanır.
  // Sekme, istenen tür verildiyse o; yoksa "Mod" olur.
  const modEkle = !!presetInstance;
  kilitSifirla();
  if (modEkle) {
    kind = istenenKind && istenenKind !== "mod" ? istenenKind : "mod";
    const hedef = state.instances.find((i) => i.id === presetInstance!)!;
    kilit = filtreSec(hedef);
    presetInstance = undefined;
  } else if (istenenKind) {
    kind = istenenKind;
  }
  nav.param = undefined;
  if (acikProje) {
    void buildProject(acikProje);
    return;
  }
  buildList(!!presetInstance);
}

/// "Mod ekle" kilidini kaldır (normal Keşfet gezintisi).
function kilitSifirla(): void {
  kilit = null;
}

/* ============================================================
   LİSTE GÖRÜNÜMÜ
   ============================================================ */
function buildList(_preset = false): void {
  const root = kok!;
  // Sayfa yeniden çizildiğinde yerel süzgeç temiz başlar (kutu da boş gelir).
  yerelSuzu = "";
  yerelSonuclar = [];
  yerelKartlar = new Map<string, HTMLElement>();
  root.innerHTML = `
    <div class="page-wrap xp-wrap">
      <div class="xp-head anim-fade-up">
        <div>
          <h1>Keşfet</h1>
          <p>Modrinth ve CurseForge — bir içeriğe tıkla, sayfası açılsın, sürümünü seç ve kur.</p>
        </div>
        <div class="xp-head-badges">
          <span class="chip green">● Modrinth</span>
          <span class="chip ${state.curseforge ? "green" : "gray"}" title="CurseForge (resmî API veya anahtarsız genel ayna)">● CurseForge</span>
        </div>
      </div>

      <div class="xp-search-row anim-fade-up">
        <div class="xp-search">
          ${icon("search")}
          <input id="exp-q" placeholder="Ara: sodium, pvp, shaders…" autocomplete="off" spellcheck="false" />
          <button class="btn primary" id="exp-go">Ara</button>
        </div>
      </div>

      <div class="xp-tabs anim-fade-up" role="tablist">
        ${Object.entries(TUR_AD).map(([k, ad]) =>
          `<button class="xp-tab ${kind === k ? "sel" : ""}" data-k="${k}">${ad}</button>`).join("")}
      </div>

      <div class="xp-filters anim-fade-up">
        <label class="xp-field"><span>Oyun sürümü</span>
          <select class="input" id="exp-ver" ${kilit?.surum ? "disabled" : ""}></select>
        </label>
        <label style="display:flex; align-items:center; gap:7px; height:36px; font-size:12.5px; color:var(--text-dim); cursor:pointer; user-select:none; white-space:nowrap">
          <input type="checkbox" id="exp-snap" ${snapshotGoster ? "checked" : ""} />
          Snapshot'ları göster
        </label>
        <label class="xp-field"><span>Yükleyici</span>
          <select class="input" id="exp-loader" ${kilit?.loader ? "disabled" : ""}>
            <option value="">hepsi</option>
            ${kilit?.loader && !["fabric", "quilt", "forge", "neoforge"].includes(kilit.loader)
              ? `<option value="${kilit.loader}" selected>${yukleyiciAdi(kilit.loader) || kilit.loader}</option>` : ""}
          ${["fabric", "quilt", "forge", "neoforge"].map((l) =>
            `<option value="${l}" ${kilit?.loader === l ? "selected" : ""}>${yukleyiciAdi(l)}</option>`).join("")}
          </select>
        </label>
        ${kilit ? `<span class="chip gray xp-lock" id="exp-lock" title="Bu liste paketin kurulumuna göre süzüldü; süzgeçleri bu ekranda değiştiremezsin.">${icon("lock")} Kilitli</span>` : ""}
        <span class="xp-hint" id="exp-hint">${kilit ? filtreKilitMesaji(kilit) : "Sonuçlar iki kaynaktan birleştirilir."}</span>
      </div>

      <div class="xp-yerel anim-fade-up" id="xp-yerel" hidden>
        <div class="xp-yerel-kutu">
          ${icon("search")}
          <input id="xp-yerel-q" placeholder="Yüklü sonuçlarda süz: başlık veya açıklama…" autocomplete="off" spellcheck="false" />
          <button class="btn ghost sm" id="xp-yerel-temiz">${icon("eraser")} Temizle</button>
        </div>
        <span class="xp-yerel-sayac" id="xp-yerel-sayac"></span>
      </div>

      <div class="xp-section-head xp-flow-head anim-fade-up"><h2 id="exp-baslik">En çok indirilenler</h2></div>

      <div class="xp-grid" id="exp-results"></div>
      <div class="xp-son" id="exp-son"><div class="spinner"></div></div>
    </div>
  `;

  root.querySelectorAll(".xp-tab").forEach((b) =>
    b.addEventListener("click", () => {
      kind = (b as HTMLElement).dataset.k!;
      root.querySelectorAll(".xp-tab").forEach((x) => x.classList.remove("sel"));
      b.classList.add("sel");
      // Sekme değişince kayıt kümesi tamamen yenilenir: yerel süzgeç de
      // baştan başlar (eski yazı yeni türde anlamsız kalmasın).
      yerelSuzu = "";
      const yi = root.querySelector("#xp-yerel-q") as HTMLInputElement | null;
      if (yi) yi.value = "";
      yerelSatirGuncelle();
      if (lastQuery) doSearch(lastQuery);
      else populerBaslat();
    })
  );

  const q = root.querySelector("#exp-q") as HTMLInputElement;
  let deb: ReturnType<typeof setTimeout>;
  q.addEventListener("input", () => {
    clearTimeout(deb);
    deb = setTimeout(() => doSearch(q.value.trim()), 400);
  });
  q.addEventListener("keydown", (e) => { if (e.key === "Enter") doSearch(q.value.trim()); });
  root.querySelector("#exp-go")?.addEventListener("click", () => doSearch(q.value.trim()));

  // Yerel süzgeç (Doku&Dünya alanı): yazılan metne göre YÜKLENMİŞ sonuçlar
  // başlık/açıklama anahtar kelimeleriyle süzülür — katalog yeniden çekilmez.
  const yerelInput = root.querySelector("#xp-yerel-q") as HTMLInputElement;
  const yerelTemiz = root.querySelector("#xp-yerel-temiz") as HTMLButtonElement;
  yerelInput.addEventListener("input", () => {
    yerelSuzu = yerelInput.value;
    yerelSuzgecUygula();
  });
  yerelInput.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && yerelSuzu) yerelTemiz.click();
  });
  yerelTemiz.addEventListener("click", () => {
    yerelSuzu = "";
    yerelInput.value = "";
    yerelSuzgecUygula();
    yerelInput.focus();
  });
  // Süzgeç satırı yalnız içerik türlerinde (Doku Paketi / Shader / Dünya /
  // Datapack) görünür; sayaç da ilk yüklemede dolsun.
  yerelSatirGuncelle();

  // Sürüm kutusu tek kaynaktan doldurulur: stabil sürümler (yeni → eski) +
  // isteğe bağlı snapshot'lar. Seçim her yeniden çizimde korunur.
  const verSel = root.querySelector("#exp-ver") as HTMLSelectElement | null;
  const snapChk = root.querySelector("#exp-snap") as HTMLInputElement | null;
  const surumDoldur = (secimiKoru = true): void => {
    if (!verSel) return;
    const secili = kilit?.surum || (secimiKoru ? verSel.value : "");
    const opts = surumSecenekleri(stabilSurumler(), snapshotSurumler(), secili, snapshotGoster);
    verSel.innerHTML =
      `<option value="">hepsi</option>` +
      opts.map((v) => `<option value="${v}">${v}</option>`).join("");
    verSel.value = secili && opts.includes(secili) ? secili : "";
  };
  surumDoldur(false);
  snapChk?.addEventListener("change", () => {
    snapshotGoster = !!snapChk?.checked;
    // Yalnız seçenekler değişir; süzgeç değeri aynı kaldığı için arama
    // yeniden başlatılmaz.
    surumDoldur();
  });

  root.querySelector("#exp-ver")?.addEventListener("change", () => {
    if (lastQuery) doSearch(lastQuery); else populerBaslat();
  });
  root.querySelector("#exp-loader")?.addEventListener("change", () => {
    if (lastQuery) doSearch(lastQuery); else populerBaslat();
  });
  root.addEventListener("click", (e) => {
    const a = (e.target as HTMLElement).closest("a[data-ext]") as HTMLAnchorElement | null;
    if (a) { e.preventDefault(); openExternal(a.href); }
  });

  akisGoz?.disconnect();
  akisGoz = null;
  if (!akisDinleyici) {
    // IntersectionObserver'a ek olarak kaydırma yedeği (bazı ortamlarda IO
    // bildirimi gecikebiliyor; kullanıcı dibe gelince mutlaka tetiklensin).
    document.addEventListener("scroll", akisKaydirma, true);
    window.addEventListener("resize", akisKaydirma);
    akisDinleyici = true;
  }
  const son = root.querySelector("#exp-son");
  if (son && "IntersectionObserver" in window) {
    akisGoz = new IntersectionObserver(
      (girisler) => { if (girisler.some((g) => g.isIntersecting)) void akisEkle(); },
      { root: null, rootMargin: "600px 0px", threshold: 0 }
    );
    akisGoz.observe(son);
  }
  // Aynı filtre ile yeniden çizildiyse (proje sayfasından dönüş) katalog
  // önbellekten gelir — gereksiz istek atılmaz.
  if (!katalogGeriYukle()) populerBaslat();
}

/* ---------- Sonsuz akış ---------- */

function akisBasliklar(): HTMLElement | null {
  return kok?.querySelector("#exp-baslik") as HTMLElement | null;
}

/// Önbellekten geri yükle: aynı filtre ile (proje sayfasından dönüş, sekme
/// değiştirip geri gelme…) sayfa yeniden çizildiyse katalog YENİDEN ÇEKİLMEZ,
/// bekleyen sonuçlar anında çizilir; sonsuz akış kaldığı sayfadan sürer.
///
/// Filtre değişmişse `false` döner → çağıran ağa çıkar (yeni istek).
function katalogGeriYukle(): boolean {
  if (!katalogSaglayici || !katalogKartlar.length) return false;
  if (katalogImza !== filtreImza(kind, lastQuery, lastVersion, lastLoader)) return false;
  const grid = kok?.querySelector("#exp-results") as HTMLElement | null;
  if (!grid) return false;
  akisId++;
  akisSayfa = katalogSaglayici;
  akisOfset = katalogKartlar.length;
  akisBusy = false;
  akisBitti = katalogBitti;
  // Yerel süzgeç (Doku&Dünya alanı) da hazır: kart haritası baştan kurulur ki
  // geri yüklü kayıtlar da anahtar kelimelerle elenebilsin.
  yerelSonuclar = [...katalogKartlar];
  yerelKartlar = new Map<string, HTMLElement>();
  grid.innerHTML = "";
  for (const r of katalogKartlar) {
    const kart = resultCard(r);
    yerelKartlar.set(`${r.source}:${r.id}`, kart);
    grid.appendChild(kart);
  }
  const h = akisBasliklar();
  if (h) h.textContent = katalogBaslik;
  yerelSayacCiz(katalogKartlar.length, katalogKartlar.length);
  akisDurum(akisBitti ? "Hepsi bu kadar." : null);
  // Başlık "Arama: ..." yazıyorsa arama kutusu da o metni geri göstersin.
  const q = kok?.querySelector("#exp-q") as HTMLInputElement | null;
  if (q) q.value = lastQuery;
  // Kısa içerik: sentinör hâlâ ekrandaysa kaldığı sayfadan devam et.
  if (!akisBitti) setTimeout(akisKaydirma, 80);
  return true;
}

function akisDurum(yazi: string | null): void {
  const son = kok?.querySelector("#exp-son") as HTMLElement | null;
  if (!son) return;
  son.innerHTML = yazi === null ? `<div class="spinner"></div>` : `<span>${yazi}</span>`;
  son.classList.toggle("bos", yazi !== null);
}

/* ---------- Yerel süzgeç (Doku&Dünya alanı) ---------- */

/// Süzgeç satırı yalnız içerik türlerinde görünür (Doku Paketi / Shader /
/// Dünya / Datapack) — mod paketlerinde üstteki arama kutusu zaten var.
function yerelSatirGuncelle(): void {
  const satir = kok?.querySelector("#xp-yerel") as HTMLElement | null;
  if (satir) satir.hidden = !ICERIK_TURLER.includes(kind);
}

/// Yüklenen kayıtları yerel süzgeçle göster/gizle — AĞ İSTEĞİ YOK.
///
/// Kartlar bir kez kurulur; süzgeç yalnız görünürlüğünü değiştirir. İkonlar
/// yeniden yüklenmez, kaydırma konumu korunur. Süzgeç hiçbir kaydı
/// göstermiyorsa kısa bir "eşleşen sonuç yok" notu eklenir.
function yerelSuzgecUygula(): void {
  const grid = kok?.querySelector("#exp-results") as HTMLElement | null;
  if (!grid) return;
  const q = yerelSuzu.trim();
  const suzulen = new Set(
    sonuclariSuz(yerelSonuclar, q).map((r) => `${r.source}:${r.id}`)
  );
  let gorunen = 0;
  for (const [anahtar, kart] of yerelKartlar) {
    const goster = suzulen.has(anahtar);
    kart.hidden = !goster;
    if (goster) gorunen++;
  }
  let not = grid.querySelector(".xp-yerel-bos") as HTMLElement | null;
  if (!gorunen && yerelSonuclar.length) {
    if (!not) {
      not = el(`
        <div class="xp-empty xp-yerel-bos">
          <div class="xp-empty-ic">${icon("search")}</div>
          <h3>Eşleşen sonuç yok</h3>
          <p></p>
        </div>
      `);
      grid.appendChild(not);
    }
    (not.querySelector("p") as HTMLElement).textContent =
      `"${q}" ile eşleşen kayıt bulunamadı — Temizle ile tüm listeyi geri getirebilirsin.`;
  } else if (not) {
    not.remove();
  }
  yerelSayacCiz(yerelSonuclar.length ? gorunen : 0, yerelSonuclar.length);
}

/// Sonuç sayacı: süzgeç yokken "48 sonuç", süzgeç varken "12 / 48 sonuç".
function yerelSayacCiz(gosterilen: number, toplam: number): void {
  const sayac = kok?.querySelector("#xp-yerel-sayac") as HTMLElement | null;
  if (!sayac) return;
  sayac.textContent = gosterilen === toplam
    ? `${toplam} sonuç`
    : `${gosterilen} / ${toplam} sonuç`;
}

/// v0.7.18 — tek akış: popüler liste + arama aynı mekanizmayı kullanır.
function akisBaslat(
  saglayici: (offset: number, limit: number) => Promise<SearchResult[]>,
  baslik: string
): void {
  akisId++;
  akisSayfa = saglayici;
  akisOfset = 0;
  akisBusy = false;
  akisBitti = false;
  // Önbellek bu akışa ait: filtre imzası + sağlayıcı burada bağlanır, kartlar
  // `akisEkle` içinde birikerek saklanır.
  katalogSaglayici = saglayici;
  katalogKartlar = [];
  katalogBitti = false;
  katalogImza = filtreImza(kind, lastQuery, lastVersion, lastLoader);
  katalogBaslik = baslik;
  // Akış sıfırlanınca yerel süzgeç de sıfırlanır: yeni kayıt kümesi için
  // kart haritası ve sonuç listesi baştan kurulur.
  yerelSonuclar = [];
  yerelKartlar = new Map<string, HTMLElement>();
  const grid = kok?.querySelector("#exp-results") as HTMLElement | null;
  if (grid) grid.innerHTML = "";
  const h = akisBasliklar();
  if (h) h.textContent = baslik;
  akisDurum(null);
  void akisEkle();
}

function akisKaydirma(): void {
  if (!akisSayfa || akisBitti || akisBusy) return;
  const son = kok?.querySelector("#exp-son") as HTMLElement | null;
  if (!son) return;
  const r = son.getBoundingClientRect();
  if (r.top < window.innerHeight + 500) void akisEkle();
}

async function akisEkle(): Promise<void> {
  if (akisBusy || akisBitti || !akisSayfa) return;
  const benim = akisId;
  akisBusy = true;
  const grid = kok?.querySelector("#exp-results") as HTMLElement | null;
  akisDurum(null);
  try {
    const parca = await akisSayfa(akisOfset, SAYFA_BOY);
    if (benim !== akisId) return;
    if (!parca.length) {
      akisBitti = true;
      katalogBitti = true;
      akisDurum(akisOfset === 0 ? "Sonuç yok." : "Hepsi bu kadar.");
      return;
    }
    const mevcut = new Set(
      Array.from(grid?.querySelectorAll<HTMLElement>(".xp-card") || []).map(
        (c) => c.dataset.id || ""
      )
    );
    let eklenen = 0;
    for (const r of parca) {
      if (mevcut.has(`${r.source}:${r.id}`)) continue;
      yerelSonuclar.push(r);
      const kart = resultCard(r);
      yerelKartlar.set(`${r.source}:${r.id}`, kart);
      grid?.appendChild(kart);
      eklenen++;
    }
    akisOfset += parca.length;
    for (const r of parca) {
      const anahtar = `${r.source}:${r.id}`;
      if (!katalogKartlar.some((k) => `${k.source}:${k.id}` === anahtar)) katalogKartlar.push(r);
    }
    // Kısmi sayfa "bitti" demek DEĞİL: eski backend'ler istenen limitin
    // altında dönebiliyor (ör. popüler uçta 12). Gerçek son, yeni kart
    // gelmeyen sayfadır.
    if (eklenen === 0) akisBitti = true;
    katalogBitti = akisBitti;
    akisDurum(akisBitti ? "Hepsi bu kadar." : null);
    // Süzgeç açıksa yeni gelen kayıtlar da eleme tabi tutulur; kapalıysa
    // yalnız sonuç sayacı tazelenir.
    if (yerelSuzu.trim()) yerelSuzgecUygula();
    else yerelSayacCiz(yerelSonuclar.length, yerelSonuclar.length);
    // Sentinör hâlâ ekranda ise (kısa içerik) bir sayfa daha çek.
    setTimeout(() => {
      const son = kok?.querySelector("#exp-son") as HTMLElement | null;
      if (!son || eklenen === 0) return;
      const r = son.getBoundingClientRect();
      if (!akisBitti && r.top < window.innerHeight + 600) void akisEkle();
    }, 60);
  } catch (e) {
    if (benim !== akisId) return;
    akisBitti = true;
    akisDurum(`Yüklenemedi: ${String(e)}`);
  } finally {
    if (benim === akisId) akisBusy = false;
  }
}

/// En çok indirilenler — doğrudan Modrinth (index=downloads, offset'li).
///
/// Neden backend değil? `cmd_repos_popular`'ın `page` parametresi yeni
/// eklendi; eski launcher exe'lerinde komut bu parametreyi yok sayıp her
/// çağrıda ilk 12 kaydı döndürüyordu → sıcak UI 12 < 24 görüp "Hepsi bu
/// kadar." diyordu. Liste burada doğrudan çekilince exe güncellemesi
/// gerekmeden gerçek sayfa sayfa akış çalışır (API CORS'a açık).
async function modrinthPopuler(offset: number, limit: number): Promise<SearchResult[]> {
  // "Mod ekle" kilidi: kurulumun MC sürümü + yükleyicisi ZORUNLU süzgeç olarak
  // Modrinth sorgusuna girer — yanlış sürümlü modlar listede hiç görünmez.
  // Facet'lar saf yardımcıda üretilir (test: mod-filtre.test.ts).
  const facets = modrinthFacetleri(kind, lastLoader, lastVersion);
  const url =
    "https://api.modrinth.com/v2/search?query=&index=downloads" +
    `&facets=${encodeURIComponent(JSON.stringify(facets))}` +
    `&offset=${offset}&limit=${limit}`;
  const yanit = await fetch(url, { headers: { Accept: "application/json" } });
  if (!yanit.ok) throw new Error(`Modrinth ${yanit.status}`);
  const js = (await yanit.json()) as { hits?: ModrinthHit[] };
  return (js.hits || []).map((h) => ({
    source: "modrinth",
    id: String(h.project_id || ""),
    slug: String(h.slug || ""),
    title: String(h.title || ""),
    description: String(h.description || ""),
    author: String(h.author || "Modrinth"),
    icon_url: String(h.icon_url || ""),
    downloads: Number(h.downloads || 0),
    kind,
    categories: Array.isArray(h.display_categories) ? h.display_categories : [],
  }));
}

function populerBaslat(): void {
  lastQuery = "";
  const ver = (kok?.querySelector("#exp-ver") as HTMLSelectElement | null)?.value || "";
  const ldr = (kok?.querySelector("#exp-loader") as HTMLSelectElement | null)?.value || "";
  lastVersion = ver;
  lastLoader = ["resourcepack", "shader", "world", "datapack"].includes(kind) ? "" : ldr;
  akisBaslat(async (offset, limit) => {
    // Dünyalar Modrinth'te ayrı tür değil: CurseForge (classId 17) + Modrinth
    // birleşik listesi backend'den gelir.
    if (kind === "world") {
      const resp = (await invoke("cmd_repos_search", {
        query: "", kind: "world", versions: lastVersion ? [lastVersion] : [], loader: "", offset, limit,
      })) as { results: SearchResult[] };
      return resp.results || [];
    }
    try {
      return await modrinthPopuler(offset, limit);
    } catch {
      // Çevrimdışı / API erişimi yok: eski backend yoluna düş.
      const page = Math.floor(offset / SAYFA_BOY);
      const r: SearchResult[] = await invoke("cmd_repos_popular", {
        kind, loader: lastLoader, versions: lastVersion ? [lastVersion] : [], page,
      });
      return r.slice(0, limit);
    }
  }, "En çok indirilenler");
}

/// Arama da aynı sonsuz akışa düşer: sorgu değişince akış sıfırlanır.
async function doSearch(query: string): Promise<void> {
  const grid = kok?.querySelector("#exp-results") as HTMLElement | null;
  if (!grid) return;
  if (!query) { populerBaslat(); return; }
  lastQuery = query;
  const verSel = kok!.querySelector("#exp-ver") as HTMLSelectElement;
  const loaderSel = kok!.querySelector("#exp-loader") as HTMLSelectElement;
  lastVersion = verSel?.value || "";
  const rawLoader = loaderSel?.value || "";
  const isContent = ["resourcepack", "shader", "world", "datapack"].includes(kind);
  lastLoader = isContent ? "" : rawLoader;
  akisBaslat(async (offset, limit) => {
    const resp = await invoke("cmd_repos_search", {
      query, kind, versions: lastVersion ? [lastVersion] : [], loader: lastLoader, offset, limit,
    });
    return resp.results as SearchResult[];
  }, `Arama: ${query}`);
}

/** Dış API metinlerini HTML şablonlarına güvenle basmak için kaçış. */
const esc = (s: unknown): string =>
  String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c] as string));

function resultCard(r: SearchResult): HTMLElement {
  const card = el(`
    <button class="xp-card" data-id="${esc(r.source)}:${esc(r.id)}">
      <span class="xp-card-icon">${r.icon_url
        ? `<img src="${esc(r.icon_url)}" loading="lazy" draggable="false" onerror="window.__iconFallback && window.__iconFallback(this,'xp-card-icon ph','puzzle')" />`
        : icon(r.kind === "modpack" ? "box" : "puzzle")}</span>
      <span class="xp-card-body">
        <span class="xp-card-t">${esc(r.title)}</span>
        <span class="xp-card-a">${esc(r.author || (r.source === "modrinth" ? "Modrinth" : "CurseForge"))}</span>
        <span class="xp-card-d">${esc(r.description)}</span>
        <span class="xp-card-foot">
          <span class="xp-card-stat">${icon("dl")} ${fmtDownloads(r.downloads)}</span>
          ${(r.categories || []).slice(0, 3).map((c) => `<span class="xp-tag">${esc(c)}</span>`).join("")}
        </span>
      </span>
    </button>
  `);
  card.addEventListener("click", () => openProject(r));
  return card;
}

function fmtDownloads(n: number): string {
  if (n >= 1e9) return `${(n / 1e9).toFixed(1)}B`;
  if (n >= 1e6) return `${(n / 1e6).toFixed(1)}M`;
  if (n >= 1e3) return `${(n / 1e3).toFixed(0)}K`;
  return String(n);
}

function openProject(r: SearchResult): void {
  acikProje = r;
  void buildProject(r);
  kok?.scrollTo({ top: 0 });
}

/* ============================================================
   PROJE SAYFASI (Modrinth tarzı)
   ============================================================ */
async function buildProject(r: SearchResult): Promise<void> {
  const root = kok!;
  const isContent = ["resourcepack", "shader", "world", "datapack"].includes(r.kind);
  // Mod paketi HER ZAMAN yeni bir kurulum oluşturur; hedef kurulum seçimi anlamsız
  // (mod paketi, mod paketinin içine kurulamaz).
  const isPack = r.kind === "modpack";
  root.innerHTML = `
    <div class="page-wrap xp-wrap xp-detail">
      <button class="xp-back" id="xp-back">${icon("back")} Keşfet'e dön</button>

      <div class="xp-hero anim-fade-up">
        <div class="xp-hero-icon">
          ${r.icon_url
            ? `<img src="${esc(r.icon_url)}" draggable="false" onerror="window.__iconFallback && window.__iconFallback(this,'xp-hero-icon ph','puzzle')" />`
            : icon(r.kind === "modpack" ? "box" : "puzzle")}
        </div>
        <div class="xp-hero-main">
          <div class="xp-hero-kicker">${esc(TUR_AD[r.kind] || r.kind)} · ${r.source === "modrinth" ? "Modrinth" : "CurseForge"}</div>
          <h1 class="xp-hero-title">${esc(r.title)}</h1>
          <p class="xp-hero-sub">${esc(r.description)}</p>
          <div class="xp-hero-chips" id="xp-hero-chips">
            <span class="xp-tag">${icon("dl")} ${fmtDownloads(r.downloads)}</span>
            ${r.author ? `<span class="xp-tag">${esc(r.author)}</span>` : ""}
            ${(r.categories || []).slice(0, 5).map((c) => `<span class="xp-tag">${esc(c)}</span>`).join("")}
          </div>
        </div>
      </div>

      <div class="xp-cols">
        <div class="xp-main">
          <div class="xp-panel" id="xp-gallery-panel" hidden>
            <div class="xp-panel-h">Galeri</div>
            <div class="xp-gallery" id="xp-gallery"></div>
          </div>
          <div class="xp-panel">
            <div class="xp-panel-h">Açıklama</div>
            <div class="xp-prose" id="xp-body"><div class="spinner" style="margin:26px auto"></div></div>
          </div>
        </div>

        <aside class="xp-side">
          <div class="xp-panel xp-install">
            <div class="xp-panel-h">Kur</div>
            ${kilit ? `<p class="xp-note xp-note-sm">${icon("lock")} ${filtreKilitMesaji(kilit)}</p>` : ""}
            ${isPack ? `
              <p class="xp-note">Bu paket için <b>yeni bir kurulum</b> oluşturulacak. Paket kendi Minecraft sürümünü ve yükleyicisini getirir; hedef kurulum seçilmez.</p>
              <div class="xp-ver-list" id="xp-vers"><div class="spinner" style="margin:22px auto"></div></div>
            ` : state.instances.length ? `
              <label class="xp-field"><span>Hedef kurulum</span>
                <select class="input" id="xp-inst">
                  ${state.instances.map((i) => `<option value="${esc(i.id)}">${esc(i.name)} · ${esc(i.mod_loader)} ${esc(i.mc_version)}</option>`).join("")}
                </select>
              </label>
              <div class="xp-two">
                <label class="xp-field"><span>Oyun sürümü</span><select class="input" id="xp-mc"></select></label>
                <label class="xp-field"><span>Yükleyici</span><select class="input" id="xp-loader" ${isContent ? "disabled" : ""}></select></label>
              </div>
              <div class="xp-ver-list" id="xp-vers"><div class="spinner" style="margin:22px auto"></div></div>
            ` : `
              <p class="xp-note">Mod kurmak için bir kurulum gerekiyor.</p>
              <button class="btn primary" id="xp-new-inst">Kurulum oluştur</button>
            `}
          </div>
          <div class="xp-panel" id="xp-links-panel" hidden>
            <div class="xp-panel-h">Bağlantılar</div>
            <div class="xp-links" id="xp-links"></div>
          </div>
        </aside>
      </div>
    </div>
  `;

  root.querySelector("#xp-back")?.addEventListener("click", () => {
    acikProje = null;
    buildList();
  });
  root.querySelector("#xp-new-inst")?.addEventListener("click", () => navigate("instances"));

  // proje detayı + tüm sürümler paralel
  void (async () => {
    let proje: RepoProject | null = null;
    try {
      proje = await invoke("cmd_repos_project", { source: r.source, projectId: r.id, kind: r.kind });
    } catch { /* ayrıntı gelmezse özet kartıyla devam */ }

    if (proje) {
      const chips = root.querySelector("#xp-hero-chips") as HTMLElement | null;
      if (chips) {
        chips.innerHTML = `
          <span class="xp-tag">${icon("dl")} ${fmtDownloads(proje.downloads || r.downloads)}</span>
          ${proje.followers ? `<span class="xp-tag">♥ ${fmtDownloads(proje.followers)}</span>` : ""}
          ${proje.author ? `<span class="xp-tag">${esc(proje.author)}</span>` : ""}
          ${proje.license ? `<span class="xp-tag">${esc(proje.license)}</span>` : ""}
          ${proje.updated ? `<span class="xp-tag">${esc(proje.updated.slice(0, 10))}</span>` : ""}
          ${(proje.categories || []).slice(0, 5).map((c) => `<span class="xp-tag">${esc(c)}</span>`).join("")}
        `;
      }
      const body = root.querySelector("#xp-body") as HTMLElement;
      if (proje.body && proje.body.trim()) {
        body.innerHTML = mdToHtml(proje.body);
        body.querySelectorAll("a[data-ext]").forEach((a) =>
          a.addEventListener("click", (e) => { e.preventDefault(); openExternal((a as HTMLAnchorElement).href); })
        );
      } else {
        body.innerHTML = `<p class="xp-note">Bu proje için açıklama verisi yok.</p>`;
      }
      if (proje.gallery?.length) {
        const gal = root.querySelector("#xp-gallery") as HTMLElement;
        (root.querySelector("#xp-gallery-panel") as HTMLElement).hidden = false;
        gal.innerHTML = proje.gallery.map((g) =>
          `<button class="xp-shot" data-u="${esc(g.url)}"><img src="${esc(g.url)}" loading="lazy" referrerpolicy="no-referrer" alt="${esc(g.title || "")}" /></button>`
        ).join("");
        gal.querySelectorAll(".xp-shot").forEach((b) =>
          b.addEventListener("click", () => lightbox((b as HTMLElement).dataset.u!))
        );
      }
      if (proje.links?.length) {
        const lp = root.querySelector("#xp-links-panel") as HTMLElement;
        lp.hidden = false;
        (root.querySelector("#xp-links") as HTMLElement).innerHTML = proje.links
          .map((l) => `<button class="xp-link" data-u="${esc(l.url)}">${esc(l.label)} ${icon("globe")}</button>`)
          .join("");
        root.querySelectorAll(".xp-link").forEach((b) =>
          b.addEventListener("click", () => openExternal((b as HTMLElement).dataset.u!))
        );
      }
    } else {
      (root.querySelector("#xp-body") as HTMLElement).innerHTML =
        `<p class="xp-note">Açıklama yüklenemedi — sürüm listesi kullanılabilir.</p>`;
    }
  })();

  // Mod paketi hedef kurulum GEREKTİRMEZ (kendi kurulumunu oluşturur).
  if (!isPack && !state.instances.length) return;

  const instSel = root.querySelector("#xp-inst") as HTMLSelectElement | null;
  const mcSel = root.querySelector("#xp-mc") as HTMLSelectElement | null;
  const loadSel = root.querySelector("#xp-loader") as HTMLSelectElement | null;
  // Kilidi akışta kurulumun sürümü/loader'ı elle değiştirilemez
  if (mcSel) mcSel.disabled = !!kilit?.surum;
  if (loadSel) loadSel.disabled = !!kilit?.loader;
  const list = root.querySelector("#xp-vers") as HTMLElement;

  let tumVersiyonlar: RepoVersion[] = [];
  let lastVerSayfa = 8;
  // "Mod ekle" kilidi: hedef kurulum önceden seçili gelir ve değiştirilemez
  if (instSel) {
    if (kilit?.instanceId && state.instances.some((i) => i.id === kilit!.instanceId)) {
      instSel.value = kilit.instanceId;
    }
    instSel.disabled = !!kilit?.instanceId;
  }
  const inst = () =>
    isPack ? null : state.instances.find((i) => i.id === instSel?.value) || state.instances[0];

  // kurulum seçimi değişince sürüm/loader'ı o kuruluma otomatik çek.
  // Kilidi akışta kurulumun sürümü/loader'ı ZORUNLU ön seçim olur.
  const instUygula = () => {
    const i = inst();
    const mc = kilit?.surum || i?.mc_version || "";
    const ld = kilit?.loader || yukleyiciNormalize(i?.mod_loader || "") || "fabric";
    if (mcSel) {
      if (![...mcSel.options].some((o) => o.value === mc)) {
        mcSel.appendChild(new Option(mc, mc));
      }
      mcSel.value = mc;
    }
    if (loadSel) {
      if (![...loadSel.options].some((o) => o.value === ld)) {
        loadSel.appendChild(new Option(ld, ld));
      }
      loadSel.value = ld;
    }
    cizVers();
  };
  instSel?.addEventListener("change", instUygula);
  mcSel?.addEventListener("change", () => { lastVerSayfa = 8; cizVers(); });
  loadSel?.addEventListener("change", () => { lastVerSayfa = 8; cizVers(); });

  function cizVers(): void {
    const i = inst();
    // Mod paketinde sürüm listesi hedef kuruluma göre süzülmez; paket kendi
    // Minecraft sürümünü getirir.
    const mc = isPack ? "" : (mcSel?.value || kilit?.surum || i?.mc_version || "");
    // Yükleyici kanonik kimliğe indirilir: "vanilla"/bilinmeyen değer süzgeç
    // olarak kullanılmaz (aksi halde vanilla kurulumda TÜM sürümler "uyumsuz"
    // görünüyordu).
    const ldHam = isPack ? "" : (isContent ? "" : (loadSel?.value || kilit?.loader || i?.mod_loader || ""));
    const ld = yukleyiciNormalize(ldHam);
    const uygun = tumVersiyonlar.filter((v) => uyumluMu(v, mc, ld, isContent));
    const digerleri = tumVersiyonlar.filter((v) => !uygun.includes(v));

    const siral = [...uygun].sort((a, b) => (b.date || "").localeCompare(a.date || ""));
    const goster = siral.slice(0, lastVerSayfa);

    if (!tumVersiyonlar.length) {
      list.innerHTML = `<p class="xp-note">Sürüm listesi boş.</p>`;
      return;
    }

    // Uyumlu sürüm yoksa (kurulumun MC sürümü projede yok): boş liste göstermek
    // yerine en yeni sürümleri "uyumsuz" etiketiyle öne çıkar — kullanıcı yine
    // kurabilsin (Modrinth de böyle davranır).
    const yedek = siral.length
      ? []
      : [...tumVersiyonlar].sort((a, b) => (b.date || "").localeCompare(a.date || "")).slice(0, 4);

    list.innerHTML = `
      ${siral.length ? goster.map((v) => verRow(v, true)).join("") : `
        <p class="xp-note">${filtreEtiketi({ instanceId: "", surum: mc, loader: ld }) || "Seçilen süzgeç"} için uyumlu sürüm yok — en yeni sürümler aşağıda (uyumsuz).</p>
        ${yedek.map((v) => verRow(v, false)).join("")}`}
      ${siral.length > goster.length
        ? `<button class="btn ghost sm xp-more" id="xp-more">Daha eski sürümler (${siral.length - goster.length})</button>` : ""}
      ${(() => {
        const kalan = digerleri.filter((v) => !yedek.includes(v));
        return kalan.length ? `
        <details class="xp-others">
          <summary>Uyumsuz sürümler (${kalan.length})</summary>
          ${kalan.slice(0, 25).map((v) => verRow(v, false)).join("")}
        </details>` : "";
      })()}
      ${i ? `<p class="xp-note xp-note-sm">Hedef: <b>${i.name}</b> · ${yukleyiciAdi(i.mod_loader || "") || yukleyiciAdi(kilit?.loader || "")} ${i.mc_version}${kilit ? " (kilitli)" : ""}</p>` : ""}
    `;

    list.querySelector("#xp-more")?.addEventListener("click", () => {
      lastVerSayfa += 12;
      cizVers();
    });
    list.querySelectorAll<HTMLButtonElement>(".xp-ver-kur").forEach((btn) => {
      btn.addEventListener("click", () => {
        const v = tumVersiyonlar.find((x) => x.id === btn.dataset.id);
        if (!v) return;
        const islem = btn.dataset.islem || "kur";
        // Mod paketi: kurulu sürüm en son sürümse indirmeden doğrudan aç;
        // eski sürümse yalnız değişen dosyaları güncelle ve aç.
        if (r.kind === "modpack" && islem === "ac") {
          void launchInstance(btn.dataset.inst || "");
          return;
        }
        if (r.kind === "modpack" && islem === "guncelle") {
          void guncelleVeAc(r, v, btn.dataset.inst || "", btn);
          return;
        }
        void kurVersion(r, v, instSel?.value || "", btn);
      });
    });
  }

  /// Bu paketten kurulu kurulumu bul: aynı sürümse "ac", eski sürümse
  /// "guncelle"; hiç kurulu değilse null.
  function paketDurumu(v: RepoVersion): { inst: any; durum: "ac" | "guncelle" | null } {
    const anahtar = `${r.source}:${r.id}`;
    const eslesen = state.instances.filter((i) => i.source_pack === anahtar);
    const guncel = eslesen.find((i) => i.source_version_id === v.id);
    if (guncel) return { inst: guncel, durum: "ac" };
    if (eslesen.length) return { inst: eslesen[0], durum: "guncelle" };
    return { inst: null, durum: null };
  }

  function verRow(v: RepoVersion, uyumlu: boolean): string {
    const boyut = v.files[0]?.size || 0;
    const pd = r.kind === "modpack" ? paketDurumu(v) : { inst: null as any, durum: null as "ac" | "guncelle" | null };
    const etiket = pd.durum === "ac"
      ? "Aç"
      : pd.durum === "guncelle"
        ? "Güncelle ve Aç"
        : (r.kind === "modpack" || !isContent ? "Kur" : "İndir");
    return `
      <div class="xp-ver ${uyumlu ? "" : "dim"}">
        <div class="xp-ver-head">
          <b>${v.version_number || v.name}</b>
          ${pd.durum === "ac" ? `<span class="xp-ver-ok">kurulu</span>` : uyumlu ? `<span class="xp-ver-ok">uyumlu</span>` : ""}
        </div>
        ${v.name && v.name !== v.version_number ? `<div class="xp-ver-name">${v.name}</div>` : ""}
        <div class="xp-ver-meta">
          <span>${(v.game_versions || []).slice(0, 3).join(", ")}${v.game_versions.length > 3 ? "…" : ""}</span>
          ${!isContent && v.loaders?.length ? `<span>${v.loaders.slice(0, 2).join(" · ")}</span>` : ""}
          <span>${v.date ? v.date.slice(0, 10) : ""}</span>
          ${boyut ? `<span>${fmtBytes(boyut)}</span>` : ""}
        </div>
        <button class="btn ${uyumlu || pd.durum === "ac" ? "primary" : "ghost"} sm xp-ver-kur" data-id="${v.id}" data-islem="${pd.durum || "kur"}" data-inst="${pd.inst?.id || ""}">
          ${etiket}
        </button>
      </div>
    `;
  }

  try {
    tumVersiyonlar = await invoke("cmd_repos_get_versions", {
      source: r.source, projectId: r.id, kind: r.kind, loader: "", gameVersion: "",
    });
  } catch (e) {
    list.innerHTML = `<p class="xp-note">Sürümler alınamadı — bağlantını kontrol edip tekrar dene.</p>`;
    return;
  }

  // oyun sürümü seçenekleri: projede olanlar + kurulumun sürümü
  if (mcSel) {
    const surumler = new Set<string>();
    for (const v of tumVersiyonlar) for (const g of v.game_versions || []) surumler.add(g);
    const sirali = [...surumler].sort((a, b) => b.localeCompare(a, undefined, { numeric: true }));
    mcSel.innerHTML = sirali.map((s) => `<option value="${s}">${s}</option>`).join("") || `<option value="">—</option>`;
  }

  if (loadSel) {
    const yukleyiciler = new Set<string>();
    for (const v of tumVersiyonlar) for (const l of v.loaders || []) yukleyiciler.add(l);
    const yl = ["fabric", "quilt", "forge", "neoforge", "rift"].filter((l) => yukleyiciler.has(l));
    loadSel.innerHTML = (yl.length ? yl : [...yukleyiciler]).map((l) => `<option value="${l}">${l}</option>`).join("") ||
      `<option value="">—</option>`;
  }

  if (isPack) cizVers();
  else instUygula();
}

function uyumluMu(v: RepoVersion, mc: string, loader: string, isContent: boolean): boolean {
  const mcOk = !mc || (v.game_versions || []).includes(mc);
  if (!mcOk) return false;
  if (isContent || !loader) return true;
  const yukler = (v.loaders || []).map((l) => l.toLowerCase());
  if (!yukler.length) return true;
  const l = loader.toLowerCase();
  if (yukler.includes(l)) return true;
  // eşdeğer yükleyiciler
  if (l === "quilt" && yukler.includes("fabric")) return true;
  if (l === "neoforge" && yukler.includes("forge")) return true;
  return false;
}

async function kurVersion(r: SearchResult, v: RepoVersion, instanceId: string, btn: HTMLButtonElement): Promise<void> {
  // Mod paketi: hedef kurulum GEREKMEZ — her zaman yeni kurulum oluşturur.
  if (r.kind === "modpack") {
    await installPack(r, v);
    return;
  }
  // "Mod ekle" kilidi: kurulum seçimi değiştirilemez, hedef her zaman o kurulum
  const hedefId = kilit?.instanceId || instanceId;
  if (!hedefId) {
    toast("Önce bir kurulum oluştur", "err");
    navigate("instances");
    return;
  }
  const eski = btn.innerHTML;
  btn.disabled = true;
  btn.innerHTML = `<span class="spinner"></span>`;
  try {
    const isContent = ["resourcepack", "shader", "world", "datapack"].includes(r.kind);
    if (isContent) {
      await invoke("cmd_repos_install_content", {
        instanceId: hedefId, source: r.source, projectId: r.id, versionId: v.id, kind: r.kind,
      });
    } else {
      await invoke("cmd_repos_install", { instanceId: hedefId, source: r.source, projectId: r.id, versionId: v.id });
    }
    const hedef: Record<string, string> = {
      resourcepack: "Doku paketleri klasörüne indirildi",
      shader: "Shader klasörüne indirildi",
      world: "Dünyalar klasörüne indirildi",
      datapack: "Datapacks klasörüne indirildi",
    };
    toast(hedef[r.kind] || `Kuruldu: ${r.title}`);
    btn.innerHTML = `${icon("check")} Kuruldu`;
    btn.classList.remove("primary");
    btn.classList.add("ghost");
    setTimeout(() => { btn.innerHTML = eski; btn.classList.add("primary"); btn.classList.remove("ghost"); btn.disabled = false; }, 2200);
  } catch (e) {
    toast(String(e), "err");
    btn.disabled = false;
    btn.innerHTML = eski;
  }
}

/// Kurulu mod paketini yeni sürüme güncelle, sonra doğrudan başlat.
async function guncelleVeAc(
  r: SearchResult,
  v: RepoVersion,
  instanceId: string,
  btn: HTMLButtonElement,
): Promise<void> {
  const eski = btn.innerHTML;
  btn.disabled = true;
  btn.innerHTML = `<span class="spinner"></span>`;
  packKartBaslat(r.title);
  try {
    await invoke("cmd_update_pack", {
      instanceId, source: r.source, projectId: r.id, versionId: v.id,
    });
    await import("../main").then((m) => m.refreshState());
    packKartTamam();
    btn.disabled = false;
    btn.innerHTML = eski;
    await launchInstance(instanceId);
  } catch (e) {
    packKartHata(String(e));
    toast(String(e), "err");
    btn.disabled = false;
    btn.innerHTML = eski;
  }
}

function lightbox(url: string): void {
  if (!/^https?:\/\//i.test(url)) return;
  const { root, close } = openModal(`
    <div class="xp-light">
      <img src="${url}" alt="" referrerpolicy="no-referrer" />
    </div>
    <div style="display:flex; justify-content:flex-end; margin-top:10px">
      <button class="btn ghost" id="lb-close">Kapat</button>
    </div>
  `);
  root.querySelector("#lb-close")?.addEventListener("click", close);
}

/// Paket kurulumu + ilk açılışta java preset sorusu.
/// Canlı adım kartı (sağ alt): "pack-step" olayları `pack-kur.ts` çizer —
/// paket indirilirken/çözümlenirken ekranda akış görünür, "yarıda kesildi"
/// hissi olmaz.
async function installPack(r: SearchResult, v: RepoVersion): Promise<void> {
  packKartBaslat(r.title);
  try {
    const inst = await invoke("cmd_install_pack_files", {
      source: r.source, projectId: r.id, versionId: v.id, packName: r.title, icon: null, iconUrl: r.icon_url || null,
    });
    await import("../main").then((m) => m.refreshState());
    packKartTamam();
    // Bellek uyarısı için mod sayısı: kurulum bitti, mods/ hazır. Okunamazsa
    // uyarı gösterilmez (kurulum akışı asla bloklanmaz).
    let modSayisi = 0;
    try {
      const modlar = (await invoke("cmd_list_mods", { instanceId: inst.id })) as any[] | undefined;
      if (Array.isArray(modlar)) modSayisi = modlar.length;
    } catch { /* mod listesi okunamadı - uyarı yok */ }
    await askJavaPreset(inst, modSayisi);
    navigate("instances");
  } catch (e) {
    packKartHata(String(e));
  }
}

async function askJavaPreset(inst: any, modSayisi = 0): Promise<void> {
  const presets: any[] = await invoke("cmd_list_java_arg_presets");
  const { root, close } = openModal(`
    <h2>Özel Java argümanı eklensin mi?</h2>
    <div class="sub">Bu paket için FPS odaklı hazır ayarlardan birini seç. Sonra her zaman değiştirebilirsin.</div>
    ${ramUyarisiHtml(modSayisi, inst.ram_mb, state.sys?.total_ram_mb || 0, "kurulum")}
    <div class="preset-list">
      ${presets.map((p) => `
        <div class="preset-row card hover" data-id="${p.id}">
          <div class="preset-head"><b>${p.name}</b><span class="chip gray">${p.recommended_ram_mb} MB öneri</span></div>
          <p>${p.description}</p>
        </div>`).join("")}
      <div class="preset-row card hover" data-id="__skip">
        <div class="preset-head"><b>Atla — varsayılan dengeli kalsın</b></div>
      </div>
    </div>
  `);
  root.querySelectorAll(".preset-row").forEach((row) => {
    row.addEventListener("click", async () => {
      const id = (row as HTMLElement).dataset.id!;
      if (id !== "__skip") {
        await invoke("cmd_set_instance_java_preset", { id: inst.id, presetId: id });
        toast(`Preset: ${presets.find((p) => p.id === id)?.name}`);
      }
      close();
    });
  });
}
