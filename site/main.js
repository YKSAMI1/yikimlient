(() => {
  "use strict";

  const REPO = "YKSAMI1/yikimlient";
  const RELEASES_URL = `https://github.com/${REPO}/releases`;
  const LATEST_API = `https://api.github.com/repos/${REPO}/releases/latest`;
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
    release: null,
    assetler: { windows: null, linuxAppImage: null, linuxDeb: null },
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
    tabs: Array.from(document.querySelectorAll(".os-tab")),
  };

  function tabGuncelle() {
    el.tabs.forEach((tab) => {
      const secili = tab.dataset.os === durum.os;
      tab.setAttribute("aria-selected", secili ? "true" : "false");
    });
  }

  function fallbackGoster() {
    el.kicker.textContent = durum.os === "linux" ? "Linux için indir" : "Windows için indir";
    el.version.textContent = "En son sürümü GitHub'dan indir";
    el.meta.textContent = "Sürüm bilgisi şu an alınamadı — Releases sayfası açılır.";
    el.main.href = RELEASES_URL + "/latest";
    el.mainLabel.textContent = "GitHub Releases'a git";
    el.alt.hidden = true;
  }

  function kartiGuncelle() {
    tabGuncelle();
    if (!durum.release) {
      fallbackGoster();
      return;
    }
    const r = durum.release;
    const surum = (r.tag_name || "").replace(/^v/, "");
    const win = durum.assetler.windows;
    const app = durum.assetler.linuxAppImage;
    const deb = durum.assetler.linuxDeb;

    if (durum.os === "windows") {
      el.kicker.textContent = algilanan.bilinen
        ? "Windows algılandı"
        : "Windows sürümü";
      el.version.textContent = surum ? `YIKIMLient v${surum}` : r.name || "YIKIMLient";
      if (win) {
        el.main.href = win.browser_download_url;
        el.mainLabel.textContent = "Windows için indir";
        el.meta.textContent = `${win.name} · ${boyutYaz(win.size)}`;
        el.alt.hidden = true;
        el.note.textContent = "Kurulum .exe dosyası doğrudan GitHub Releases'ten iner.";
      } else {
        fallbackGoster();
      }
    } else {
      el.kicker.textContent = algilanan.bilinen
        ? "Linux algılandı"
        : "Linux sürümü";
      el.version.textContent = surum ? `YIKIMLient v${surum}` : r.name || "YIKIMLient";
      if (app) {
        el.main.href = app.browser_download_url;
        el.mainLabel.textContent = "Linux (.AppImage) indir";
        el.meta.textContent = `${app.name} · ${boyutYaz(app.size)}`;
        if (deb) {
          el.alt.hidden = false;
          el.alt.href = deb.browser_download_url;
          el.alt.textContent = `veya .deb indir (${boyutYaz(deb.size) || "Debian/Ubuntu"})`;
        } else {
          el.alt.hidden = true;
        }
        el.note.textContent = "AppImage çalıştırılabilir tek dosyadır; .deb Debian/Ubuntu içindir.";
      } else if (deb) {
        el.main.href = deb.browser_download_url;
        el.mainLabel.textContent = "Linux (.deb) indir";
        el.meta.textContent = `${deb.name} · ${boyutYaz(deb.size)}`;
        el.alt.hidden = true;
        el.note.textContent = "Debian/Ubuntu paketi doğrudan GitHub Releases'ten iner.";
      } else {
        fallbackGoster();
      }
    }
  }

  async function releaseYukle() {
    try {
      const kontrol = new AbortController();
      const zaman = setTimeout(() => kontrol.abort(), 12000);
      const yanit = await fetch(LATEST_API, {
        headers: { Accept: "application/vnd.github+json" },
        signal: kontrol.signal,
        cache: "no-store",
      });
      clearTimeout(zaman);
      if (!yanit.ok) throw new Error(`HTTP ${yanit.status}`);
      const veri = await yanit.json();
      const assetler = Array.isArray(veri.assets) ? veri.assets : [];
      durum.release = veri;
      durum.assetler = {
        windows: assetBul(assetler, [[".exe"], [".msi"]]),
        linuxAppImage: assetBul(assetler, [[".appimage"]]),
        linuxDeb: assetBul(assetler, [[".deb"]]),
      };
      kartiGuncelle();
    } catch (hata) {
      durum.release = null;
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

  tabGuncelle();
  releaseYukle();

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
