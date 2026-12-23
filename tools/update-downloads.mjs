// Tum GitHub release'lerindeki Windows kurulum (.exe) asset'lerinin indirme
// sayilarini toplar ve site/downloads.json dosyasina yazar.
// Site ve GitHub indirmeleri ayni release asset URL'sinden gectigi icin
// GitHub'in asset download_count degeri ikisini birlikte kapsar.

import { writeFileSync } from "node:fs";

const REPO = "YKSAMI1/yikimlient";
const token = process.env.GITHUB_TOKEN || "";
const headers = {
  Accept: "application/vnd.github+json",
  "User-Agent": "yikimlient-downloads",
};
if (token) headers.Authorization = `Bearer ${token}`;

let toplam = 0;
let surumSayisi = 0;
let sayfa = 1;

while (sayfa <= 50) {
  const res = await fetch(`https://api.github.com/repos/${REPO}/releases?per_page=100&page=${sayfa}`, { headers });
  if (!res.ok) throw new Error(`GitHub API hatasi: HTTP ${res.status}`);
  const veri = await res.json();
  if (!Array.isArray(veri) || veri.length === 0) break;
  for (const rel of veri) {
    surumSayisi++;
    for (const asset of rel.assets || []) {
      const ad = String(asset.name || "").toLowerCase();
      if (ad.endsWith(".exe")) toplam += Number(asset.download_count) || 0;
    }
  }
  if (veri.length < 100) break;
  sayfa++;
}

const cikti = {
  windows: toplam,
  releases: surumSayisi,
  updated: new Date().toISOString(),
};

writeFileSync(new URL("../site/downloads.json", import.meta.url), JSON.stringify(cikti, null, 2) + "\n", "utf8");
console.log(`Windows .exe indirme toplami: ${toplam} (${surumSayisi} surum)`);
