// Benzersiz kurulum (kurulum_id) sayısını güvenlik Worker'ından alır ve
// site/downloads.json dosyasına yazar. GitHub release asset indirme sayıları
// KULLANILMAZ: her güncelleme indirmesi sayıyı şişiriyordu.

import { writeFileSync } from "node:fs";

const KURULUM_API = "https://yikim-guvenlik.yikimlient.workers.dev/v1/kurulum";

const res = await fetch(KURULUM_API, {
  headers: { Accept: "application/json", "User-Agent": "yikimlient-downloads" },
});
if (!res.ok) throw new Error(`Kurulum API hatasi: HTTP ${res.status}`);
const veri = await res.json();
const toplam = Number(veri.kurulum ?? veri.toplam ?? veri.count);
if (!Number.isFinite(toplam) || toplam < 0) {
  throw new Error("Kurulum API beklenmeyen yanit dondurdu");
}

const cikti = {
  total: toplam,
  updated: new Date().toISOString(),
};

writeFileSync(new URL("../site/downloads.json", import.meta.url), JSON.stringify(cikti, null, 2) + "\n", "utf8");
console.log(`Benzersiz kurulum: ${toplam}`);
