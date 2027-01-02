(() => {
  "use strict";

  const REPO = "YKSAMI1/yikimlient";
  const LATEST_API = `https://api.github.com/repos/${REPO}/releases/latest`;
  const LATEST_JSON = `https://github.com/${REPO}/releases/latest/download/latest.json`;
  const DOWNLOADS_JSON = `https://raw.githubusercontent.com/${REPO}/main/site/downloads.json`;
  const RELEASES_API = `https://api.github.com/repos/${REPO}/releases?per_page=100`;
  const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  document.documentElement.classList.add("js");

  // ---------------------------------------------------------------------------
  // işletim sistemi algılama
  // ---------------------------------------------------------------------------
  function detectOS() {
    const uaData = navigator.userAgentData;
    const platform = (uaData && uaData.platform) || navigator.platform || "";
    const ua = navigator.userAgent || "";
    const metin = `${platform} ${ua}`;
    if (/win/i.test(metin)) return { os: "windows", bilinen: true };
    if (/linux|x11/i.test(metin) && !/android/i.test(metin)) return { os: "linux", bilinen: true };
    return { os: "windows", bilinen: false };
  }

  const algilanan = detectOS();
  const durum = {
    os: algilanan.os,
    bilinen: algilanan.bilinen,
    surum: "",
    indirmeler: { windows: null, linuxAppImage: null, linuxDeb: null },
  };

  // ---------------------------------------------------------------------------
  // yardımcılar
  // ---------------------------------------------------------------------------
  function boyutYaz(bayt) {
    if (!Number.isFinite(bayt) || bayt <= 0) return "";
    const mb = bayt / (1024 * 1024);
    if (mb >= 1) return `${mb.toFixed(mb >= 100 ? 0 : 1)} MB`;
    return `${Math.max(1, Math.round(bayt / 1024))} KB`;
  }

  function extEsles(ad, uzantilar) {
    const kucuk = (ad || "").toLowerCase();
    return uzantilar.some((u) => kucuk.endsWith(u.toLowerCase()));
  }

  function assetBul(assetler, oncelik) {
    for (const grup of oncelik) {
      const bulunan = assetler.find((a) => extEsles(a.name, grup));
      if (bulunan) return bulunan;
    }
    return null;
  }

  // ---------------------------------------------------------------------------
  // indirme kartı
  // ---------------------------------------------------------------------------
  const el = {
    kicker: document.getElementById("dl-kicker"),
    version: document.getElementById("dl-version"),
    meta: document.getElementById("dl-meta"),
    main: document.getElementById("dl-main"),
    mainLabel: document.getElementById("dl-main-label"),
    alt: document.getElementById("dl-alt"),
    note: document.getElementById("dl-note"),
    count: document.getElementById("dl-count"),
    number: document.getElementById("dl-number"),
    tabs: Array.from(document.querySelectorAll(".os-tab")),
  };

  function tabGuncelle() {
    el.tabs.forEach((tab) => {
      const secili = tab.dataset.os === durum.os;
      tab.setAttribute("aria-selected", secili ? "true" : "false");
    });
    // Windows'a özel bölümler (SmartScreen rehberi) yalnız Windows seçiliyken görünür.
    document.querySelectorAll("[data-os-only]").forEach((bolum) => {
      bolum.hidden = bolum.dataset.osOnly !== durum.os;
    });
  }

  function dosyaUrl(ad) {
    return `https://github.com/${REPO}/releases/download/v${durum.surum}/${ad}`;
  }

  function hataGoster() {
    el.kicker.textContent = durum.os === "linux" ? "Linux için indir" : "Windows için indir";
    el.version.textContent = "İndirme bilgisi alınamadı";
    el.meta.textContent = "Sürüm bilgisi şu an alınamadı.";
    el.main.removeAttribute("href");
    el.main.removeAttribute("target");
    el.main.removeAttribute("rel");
    el.main.setAttribute("aria-disabled", "true");
    el.main.style.pointerEvents = "none";
    el.main.style.opacity = "0.55";
    el.mainLabel.textContent = "Bağlantı hazır değil";
    el.alt.hidden = true;
    el.note.textContent = "Sayfayı yenileyip tekrar dene.";
  }

  function kartiGuncelle() {
    tabGuncelle();
    const surum = durum.surum;
    const win = durum.indirmeler.windows;
    const app = durum.indirmeler.linuxAppImage;
    const deb = durum.indirmeler.linuxDeb;
    if (!surum || (!win && !app && !deb)) {
      hataGoster();
      return;
    }
    el.main.removeAttribute("aria-disabled");
    el.main.style.pointerEvents = "";
    el.main.style.opacity = "";

    const altHazirla = (hedef, metin) => {
      if (!hedef) {
        el.alt.hidden = true;
        return;
      }
      el.alt.hidden = false;
      el.alt.href = hedef.url;
      el.alt.removeAttribute("target");
      el.alt.removeAttribute("rel");
      el.alt.textContent = metin;
    };

    if (durum.os === "windows") {
      el.kicker.textContent = algilanan.bilinen ? "Windows algılandı" : "Windows sürümü";
      el.version.textContent = `YIKIMLient v${surum}`;
      if (win) {
        el.main.href = win.url;
        el.main.removeAttribute("target");
        el.main.removeAttribute("rel");
        el.mainLabel.textContent = "Windows kurulumunu indir";
        el.meta.textContent = win.ad + (win.boyut ? ` · ${boyutYaz(win.boyut)}` : "");
        el.alt.hidden = true;
        el.note.textContent = "Kurulum .exe dosyası tıklayınca doğrudan iner.";
      } else {
        hataGoster();
      }
      return;
    }

    el.kicker.textContent = algilanan.bilinen ? "Linux algılandı" : "Linux sürümü";
    el.version.textContent = `YIKIMLient v${surum}`;
    if (app) {
      el.main.href = app.url;
      el.main.removeAttribute("target");
      el.main.removeAttribute("rel");
      el.mainLabel.textContent = "Linux (.AppImage) indir";
      el.meta.textContent = app.ad + (app.boyut ? ` · ${boyutYaz(app.boyut)}` : "");
      altHazirla(deb, `veya .deb indir${deb && deb.boyut ? ` (${boyutYaz(deb.boyut)})` : ""}`);
      el.note.textContent = "AppImage tek dosya çalıştırılabilirdir; .deb Debian/Ubuntu içindir. Tıklayınca doğrudan iner.";
    } else if (deb) {
      el.main.href = deb.url;
      el.main.removeAttribute("target");
      el.main.removeAttribute("rel");
      el.mainLabel.textContent = "Linux (.deb) indir";
      el.meta.textContent = deb.ad + (deb.boyut ? ` · ${boyutYaz(deb.boyut)}` : "");
      el.alt.hidden = true;
      el.note.textContent = "Debian/Ubuntu paketi tıklayınca doğrudan iner.";
    } else {
      hataGoster();
    }
  }

  async function zamanAsimliJson(url, basliklar) {
    const kontrol = new AbortController();
    const zaman = setTimeout(() => kontrol.abort(), 12000);
    try {
      const yanit = await fetch(url, {
        headers: basliklar,
        signal: kontrol.signal,
        cache: "no-store",
      });
      if (!yanit.ok) throw new Error(`HTTP ${yanit.status}`);
      return await yanit.json();
    } finally {
      clearTimeout(zaman);
    }
  }

  function apiSonucuIsle(veri) {
    const surum = String(veri.tag_name || veri.version || "").replace(/^v/, "");
    if (!surum) throw new Error("sürüm yok");
    const assetler = Array.isArray(veri.assets) ? veri.assets : [];
    const win = assetBul(assetler, [[".exe"], [".msi"]]);
    const app = assetBul(assetler, [[".appimage"]]);
    const deb = assetBul(assetler, [[".deb"]]);
    durum.surum = surum;
    durum.indirmeler = {
      windows: win ? { url: win.browser_download_url, ad: win.name, boyut: win.size } : null,
      linuxAppImage: app ? { url: app.browser_download_url, ad: app.name, boyut: app.size } : null,
      linuxDeb: deb ? { url: deb.browser_download_url, ad: deb.name, boyut: deb.size } : null,
    };
  }

  function latestJsonIsle(veri) {
    const surum = String(veri.version || "").replace(/^v/, "");
    if (!surum) throw new Error("sürüm yok");
    durum.surum = surum;
    const platformlar = veri.platforms || {};
    const adlar = {
      windows: `YIKIMLient_${surum}_x64-setup.exe`,
      linuxAppImage: `YIKIMLient_${surum}_amd64.AppImage`,
      linuxDeb: `YIKIMLient_${surum}_amd64.deb`,
    };
    const kaynak = (anahtar, ad) => {
      const p = platformlar[anahtar];
      return { url: (p && p.url) || dosyaUrl(ad), ad, boyut: 0 };
    };
    durum.indirmeler = {
      windows: kaynak("windows-x86_64", adlar.windows),
      linuxAppImage: kaynak("linux-x86_64", adlar.linuxAppImage),
      linuxDeb: kaynak("linux-x86_64-deb", adlar.linuxDeb),
    };
  }

  async function releaseYukle() {
    try {
      const veri = await zamanAsimliJson(LATEST_API, { Accept: "application/vnd.github+json" });
      apiSonucuIsle(veri);
      kartiGuncelle();
      return;
    } catch (hata) {
      // API sınırı veya ağ hatası: latest.json üzerinden sürümü öğren
    }
    try {
      const veri = await zamanAsimliJson(LATEST_JSON, { Accept: "application/json" });
      latestJsonIsle(veri);
      kartiGuncelle();
      return;
    } catch (hata) {
      durum.surum = "";
      durum.indirmeler = { windows: null, linuxAppImage: null, linuxDeb: null };
      kartiGuncelle();
    }
  }

  el.tabs.forEach((tab) => {
    tab.addEventListener("click", () => {
      durum.os = tab.dataset.os === "linux" ? "linux" : "windows";
      algilanan.bilinen = algilanan.os === durum.os;
      kartiGuncelle();
    });
  });

  // ---------------------------------------------------------------------------
  // SmartScreen popup - Windows kurulumu tiklaninca hemen acilir
  // ---------------------------------------------------------------------------
  const ssModal = document.getElementById("ss-modal");
  let ssSonOdak = null;

  function ssAc() {
    if (!ssModal || !ssModal.hidden) return;
    ssSonOdak = document.activeElement;
    ssModal.hidden = false;
    document.body.classList.add("ss-modal-open");
    const kapat = ssModal.querySelector(".ss-modal-close");
    if (kapat && typeof kapat.focus === "function") kapat.focus();
  }

  function ssKapat() {
    if (!ssModal || ssModal.hidden) return;
    ssModal.hidden = true;
    document.body.classList.remove("ss-modal-open");
    if (ssSonOdak && typeof ssSonOdak.focus === "function") ssSonOdak.focus();
  }

  if (ssModal) {
    ssModal.querySelectorAll("[data-ss-close]").forEach((dugme) => {
      dugme.addEventListener("click", ssKapat);
    });
    document.addEventListener("keydown", (olay) => {
      if (olay.key === "Escape" && !ssModal.hidden) ssKapat();
    });
  }

  if (el.main) {
    el.main.addEventListener("click", () => {
      if (durum.os !== "windows") return;
      const hedef = el.main.getAttribute("href") || "";
      if (!hedef || hedef.startsWith("#")) return;
      // Indirme baslar; hemen ardindan SmartScreen rehberi acilir.
      ssAc();
    });
  }

  tabGuncelle();
  releaseYukle();

  // ---------------------------------------------------------------------------
  // toplam indirme sayısı (.exe asset'lerinin GitHub indirme sayıları)
  // ---------------------------------------------------------------------------
  function sayiYaz(n) {
    if (!el.count || !el.number) return;
    const sayi = Number(n);
    if (!Number.isFinite(sayi) || sayi < 0) return;
    el.number.textContent = `${sayi.toLocaleString("tr-TR")} kişi`;
    el.count.textContent = "indirip bize katıldı — sen de katıl! 🧡";
  }

  function kurulumMu(ad) {
    const kucuk = String(ad || "").toLowerCase();
    return kucuk.endsWith(".exe") || kucuk.endsWith(".appimage") || kucuk.endsWith(".deb");
  }

  async function apiIndirmeToplami() {
    let toplam = 0;
    let sayfa = 1;
    while (sayfa <= 10) {
      const veri = await zamanAsimliJson(`${RELEASES_API}&page=${sayfa}`, {
        Accept: "application/vnd.github+json",
      });
      if (!Array.isArray(veri) || veri.length === 0) break;
      for (const rel of veri) {
        for (const asset of rel.assets || []) {
          if (kurulumMu(asset.name)) toplam += Number(asset.download_count) || 0;
        }
      }
      if (veri.length < 100) break;
      sayfa++;
    }
    return toplam;
  }

  async function indirmeSayisiYukle() {
    if (!el.count) return;
    try {
      const veri = await zamanAsimliJson(DOWNLOADS_JSON, { Accept: "application/json" });
      const toplam = Number.isFinite(Number(veri.total))
        ? Number(veri.total)
        : (Number(veri.windows) || 0) + (Number(veri.linux) || 0);
      sayiYaz(toplam);
      return;
    } catch (hata) {
      // raw dosya alınamadıysa GitHub API'den hesapla
    }
    try {
      sayiYaz(await apiIndirmeToplami());
    } catch (hata) {
      // sessizce geç; sayaç boş kalır
    }
  }

  indirmeSayisiYukle();

  // ---------------------------------------------------------------------------
  // navigasyon
  // ---------------------------------------------------------------------------
  const nav = document.getElementById("nav");
  const navToggle = document.getElementById("nav-toggle");
  const navLinks = document.querySelector(".nav-links");

  function navDurum() {
    if (!nav) return;
    nav.classList.toggle("scrolled", window.scrollY > 24);
  }
  navDurum();
  window.addEventListener("scroll", navDurum, { passive: true });

  if (navToggle && navLinks) {
    navToggle.addEventListener("click", () => {
      const acik = navLinks.classList.toggle("open");
      navToggle.setAttribute("aria-expanded", acik ? "true" : "false");
    });
    navLinks.querySelectorAll("a").forEach((a) => {
      a.addEventListener("click", () => {
        navLinks.classList.remove("open");
        navToggle.setAttribute("aria-expanded", "false");
      });
    });
  }

  // ---------------------------------------------------------------------------
  // kaydırınca belirme
  // ---------------------------------------------------------------------------
  const revealOgeler = document.querySelectorAll(".reveal");
  if ("IntersectionObserver" in window && !reducedMotion) {
    const gozlemci = new IntersectionObserver(
      (girdiler) => {
        girdiler.forEach((girdi) => {
          if (girdi.isIntersecting) {
            girdi.target.classList.add("visible");
            gozlemci.unobserve(girdi.target);
          }
        });
      },
      { threshold: 0.12, rootMargin: "0px 0px -40px 0px" }
    );
    revealOgeler.forEach((oge) => gozlemci.observe(oge));
  } else {
    revealOgeler.forEach((oge) => oge.classList.add("visible"));
  }

  // ---------------------------------------------------------------------------
  // sayaç animasyonu
  // ---------------------------------------------------------------------------
  function sayacCalistir(oge) {
    const hedef = Number(oge.dataset.count);
    if (!Number.isFinite(hedef) || hedef <= 0) return;
    if (reducedMotion) {
      oge.textContent = String(hedef);
      return;
    }
    const baslangic = performance.now();
    const sure = 1100;
    function adim(an) {
      const t = Math.min(1, (an - baslangic) / sure);
      const kolay = 1 - Math.pow(1 - t, 3);
      oge.textContent = String(Math.round(hedef * kolay));
      if (t < 1) requestAnimationFrame(adim);
    }
    requestAnimationFrame(adim);
  }
  const sayaclar = document.querySelectorAll("[data-count]");
  if ("IntersectionObserver" in window) {
    const sayacGozlemci = new IntersectionObserver(
      (girdiler) => {
        girdiler.forEach((girdi) => {
          if (girdi.isIntersecting) {
            sayacCalistir(girdi.target);
            sayacGozlemci.unobserve(girdi.target);
          }
        });
      },
      { threshold: 0.5 }
    );
    sayaclar.forEach((s) => sayacGozlemci.observe(s));
  }

  // ---------------------------------------------------------------------------
  // özellik kartlarında imleç ışığı
  // ---------------------------------------------------------------------------
  document.querySelectorAll(".feature").forEach((kart) => {
    kart.addEventListener("pointermove", (e) => {
      const r = kart.getBoundingClientRect();
      kart.style.setProperty("--mx", `${e.clientX - r.left}px`);
      kart.style.setProperty("--my", `${e.clientY - r.top}px`);
    });
  });

  // ---------------------------------------------------------------------------
  // imleç parıltısı
  // ---------------------------------------------------------------------------
  const parilti = document.getElementById("cursor-glow");
  if (parilti && !reducedMotion && window.matchMedia("(pointer: fine)").matches) {
    let px = window.innerWidth / 2;
    let py = window.innerHeight / 2;
    let hedefX = px;
    let hedefY = py;
    window.addEventListener(
      "pointermove",
      (e) => {
        hedefX = e.clientX;
        hedefY = e.clientY;
      },
      { passive: true }
    );
    (function dongu() {
      px += (hedefX - px) * 0.12;
      py += (hedefY - py) * 0.12;
      parilti.style.transform = `translate3d(${px}px, ${py}px, 0)`;
      requestAnimationFrame(dongu);
    })();
  } else if (parilti) {
    parilti.style.display = "none";
  }

  // ---------------------------------------------------------------------------
  // arka plan parçacıkları
  // ---------------------------------------------------------------------------
  const tuval = document.getElementById("bg-canvas");
  if (tuval && !reducedMotion) {
    const ctx = tuval.getContext("2d");
    let genislik = 0;
    let yukseklik = 0;
    let oran = Math.min(window.devicePixelRatio || 1, 2);
    let parcalar = [];

    function boyutlandir() {
      genislik = window.innerWidth;
      yukseklik = window.innerHeight;
      oran = Math.min(window.devicePixelRatio || 1, 2);
      tuval.width = Math.floor(genislik * oran);
      tuval.height = Math.floor(yukseklik * oran);
      tuval.style.width = `${genislik}px`;
      tuval.style.height = `${yukseklik}px`;
      ctx.setTransform(oran, 0, 0, oran, 0, 0);
      const adet = Math.min(70, Math.max(22, Math.floor((genislik * yukseklik) / 26000)));
      parcalar = Array.from({ length: adet }, () => ({
        x: Math.random() * genislik,
        y: Math.random() * yukseklik,
        vx: (Math.random() - 0.5) * 0.22,
        vy: (Math.random() - 0.5) * 0.22,
        r: 1 + Math.random() * 1.8,
        a: 0.12 + Math.random() * 0.38,
      }));
    }

    function ciz() {
      ctx.clearRect(0, 0, genislik, yukseklik);
      for (let i = 0; i < parcalar.length; i++) {
        const p = parcalar[i];
        p.x += p.vx;
        p.y += p.vy;
        if (p.x < -10) p.x = genislik + 10;
        if (p.x > genislik + 10) p.x = -10;
        if (p.y < -10) p.y = yukseklik + 10;
        if (p.y > yukseklik + 10) p.y = -10;
        ctx.beginPath();
        ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2);
        ctx.fillStyle = `rgba(255, 138, 52, ${p.a})`;
        ctx.fill();
        for (let j = i + 1; j < parcalar.length; j++) {
          const q = parcalar[j];
          const dx = p.x - q.x;
          const dy = p.y - q.y;
          const d2 = dx * dx + dy * dy;
          if (d2 < 13000) {
            const alfa = (1 - d2 / 13000) * 0.1;
            ctx.strokeStyle = `rgba(255, 122, 24, ${alfa})`;
            ctx.lineWidth = 0.6;
            ctx.beginPath();
            ctx.moveTo(p.x, p.y);
            ctx.lineTo(q.x, q.y);
            ctx.stroke();
          }
        }
      }
      requestAnimationFrame(ciz);
    }

    boyutlandir();
    window.addEventListener("resize", boyutlandir, { passive: true });
    requestAnimationFrame(ciz);
  }
})();
