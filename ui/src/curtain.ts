const $ = (id) => document.getElementById(id);
const listEl = $("list"), phTitle = $("ph-title"), phSub = $("ph-sub"),
      statusEl = $("status"), barEl = $("bar"), fillEl = $("bar-fill"),
      closeBtn = $("close-btn"), tbSub = $("tb-sub"), tbLabel = $("tb-label");
const tauri = (window as any).__TAURI__;
const { invoke } = tauri.core;
const { listen } = tauri.event;

let closed = false;
let planLoaded = false;
let total = 0, doneCount = 0;
const rows = new Map();

const setStatus = (s, cls = "") => {
  if (!s) return;
  statusEl.style.opacity = "0";
  setTimeout(() => {
    statusEl.textContent = s;
    statusEl.className = "status " + cls;
    statusEl.style.opacity = "1";
  }, 150);
};
const closeCurtain = async () => {
  if (closed) return;
  closed = true;
  try { await invoke("cmd_curtain_ready"); } catch {}
};

// ---------- satırlar ----------
const rowKey = (p) => p.phase === "install" ? `i:${p.id}` : `t:${p.file || p.id}`;
const prettify = (id) => (id || "").replace(/[-_]([a-z0-9])/g, (_, c) => " " + c.toUpperCase())
  .replace(/^./, (c) => c.toUpperCase());

const mkRow = (kind, id, file, on, display, note) => {
  if (!listEl.querySelector(".row")) listEl.innerHTML = "";
  const el = document.createElement("div");
  el.className = "row";
  // GERÇEK AD: mod kimliği yerine katalogdan gelen başlık yazılır
  // ("P7dR8mSH" gibi karma kimlikler yalnız yedek olarak kalır).
  const name = display || (id ? prettify(id) : (file || "").replace(/\.jar$/, ""));
  const tag = note || (kind === "install" ? "KUR" : (on ? "AÇ" : "KAPAT"));
  const st = document.createElement("span");
  st.className = "st";
  const nameEl = document.createElement("span");
  nameEl.className = "name";
  nameEl.appendChild(document.createTextNode(name + " "));
  const fileEl = document.createElement("span");
  fileEl.className = "file";
  fileEl.textContent = `${file ? file + " " : ""}· ${tag}`;
  nameEl.appendChild(fileEl);
  const stateEl = document.createElement("span");
  stateEl.className = "state";
  stateEl.textContent = "bekliyor";
  el.append(st, nameEl, stateEl);
  listEl.appendChild(el);
  rows.set(rowKey({ phase: kind, id, file }), { el, stateEl: el.querySelector(".state") });
  total++;
  fillEl.style.transform = `scaleX(${Math.min(1, doneCount / Math.max(1, total))})`;
};

const setRow = (key, text, cls) => {
  const r = rows.get(key);
  if (!r) return;
  r.stateEl.textContent = text;
  r.stateEl.className = "state" + (cls ? " " + cls : "");
  r.el.className = "row" + (cls ? " " + cls : "");
};
const bump = () => {
  doneCount++;
  fillEl.style.transform = `scaleX(${Math.min(1, doneCount / Math.max(1, total))})`;
};

// oyun içi menülerle aynı vurgu rengi (perde teması uyumu)
const rgba = (hex, a) => {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex || "");
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${a})`;
};
const hex6 = (v) => (typeof v === "string" && /^#[0-9a-fA-F]{6}$/.test(v)) ? v : "";
const applyTheme = (plan) => {
  const kok = document.documentElement.style;
  const accent = hex6(plan.accent);
  const accent2 = hex6(plan.accent2);
  if (accent) kok.setProperty("--accent", accent);
  if (accent2) kok.setProperty("--accent-soft", accent2);
  const dim = rgba(accent, 0.14);
  if (dim) kok.setProperty("--accent-dim", dim);
  const cam = rgba(accent, 0.5);
  if (cam) kok.setProperty("--accent-glow", cam);
};

const renderPlan = (plan) => {
  planLoaded = true;
  applyTheme(plan);
  phTitle.textContent = plan.label || "Değişiklikler uygulanıyor";
  phSub.textContent = "";
  const instEl = document.createElement("b");
  instEl.textContent = plan.instance_name || "";
  phSub.append(instEl, document.createTextNode(" için oyun içi değişiklikler uygulanıyor…"));
  if (plan.toggles?.length || plan.installs?.length) {
    listEl.innerHTML = "";
    for (const t of plan.toggles) mkRow("toggle", t.id, t.file, t.on);
    for (const i of plan.installs) mkRow("install", i.id, "", true, i.name, "KURULACAK");
  }
};

// planı çek (Rust pencereyi açmadan önce state'e koydu → race yok; yine de birkaç deneme)
(async () => {
  for (let i = 0; i < 12 && !planLoaded; i++) {
    try {
      const v = await invoke("cmd_get_curtain_plan");
      if (v) { renderPlan(v); return; }
    } catch {}
    await new Promise((r) => setTimeout(r, 250));
  }
  setTimeout(() => { if (!planLoaded) closeCurtain(); }, 4000);
})();

// ---------- canlı akış ----------
await listen("curtain-status", (e) => {
  const p = e.payload || {};
  const key = rowKey(p);
  if (p.phase === "toggle") {
    if (p.state === "start") setRow(key, p.on ? "açılıyor…" : "kapatılıyor…", "busy");
    else {
      setRow(key, p.ok ? (p.on ? "açıldı" : "kapatıldı") : (p.note || "atlandı"), p.ok ? "ok" : "err");
      bump();
    }
  } else if (p.phase === "install") {
    if (p.state === "start") setRow(key, "kuruluyor…", "busy");
    else {
      setRow(key, p.ok ? "kuruldu" : (p.note || "hata"), p.ok ? "ok" : "err");
      bump();
    }
  } else if (p.phase === "applied") {
    rows.forEach((r, k) => {
      if (r.stateEl.textContent === "bekliyor") setRow(k, "tamam", "ok");
    });
    const parts = [];
    if (p.toggles) parts.push(`${p.toggles} mod değişti`);
    if (p.installs) parts.push(`${p.installs} mod kuruldu`);
    setStatus(parts.length ? `Uygulandı — ${parts.join(", ")}` : "Uygulandı");
  } else if (p.phase === "relaunching") {
    barEl.classList.add("indet");
    tbSub.textContent = "— oyun yeniden açılıyor";
    tbLabel.textContent = "BAŞLATILIYOR";
    setStatus(`${p.instance || "Oyun"} yeniden açılıyor…`);
  } else if (p.phase === "relaunch-failed") {
    barEl.classList.remove("indet");
    tbLabel.textContent = "HATA";
    setStatus(`Oyun yeniden açılamadı: ${p.error || "bilinmeyen hata"}`, "err");
    closeBtn.classList.add("show");
    setTimeout(closeCurtain, 5000);
  }
});

closeBtn.addEventListener("click", closeCurtain);
setTimeout(() => { if (!closed) closeBtn.classList.add("show"); }, 10000);
