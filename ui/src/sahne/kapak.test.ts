// Kapak (pelerin/elitra kucuk resim) mantik testleri - canvas gerekmeden,
// saf bolge secimi dogrulanir.
//
// KOK NEDEN NOTU: Skin Merkezi'ndeki kapak kartlari gorseli Tauri asset
// protokolunden (asset.localhost) yukleyip getImageData ile okuyordu. Bu adres
// ana pencerenin kokeninden (yikim.localhost) FARKLI oldugu icin canvas
// "tainted" sayilir ve getImageData SecurityError firlatir. Hata img.onload
// icinde patladigindan kart HIC cizilmez - kullaniciya BOS GRI KUTU gorunur.
// Mojang pelerinleri, YIKIM pelerinleri ve YIKIM elitralari ayni yoldan
// gectigi icin UC SERIT birden etkileniyordu.
//
// Bu test duzeltmenin dayanagi olan SAF mantigi kilitler (kapak.ts):

import { strict as assert } from "node:assert";
import test from "node:test";
import { ELITRA_BOLGELERI, PELERIN_BOLGELERI, disBolge } from "./kozmetik-pafta.ts";
import type { KozBolge } from "./kozmetik-pafta.ts";
import { kapakBolgesiSec } from "./kapak.ts";

/** Verilen id'leri "dolu" sayan sahte okuyucu; digerleri bos. */
function doluOkuyucu(doluIdler: string[]): (b: KozBolge) => boolean {
  return (b) => doluIdler.includes(b.id);
}

/** Her zaman bos: atlas hicbir yuz gostermiyor. */
function hicDolu(): boolean {
  return false;
}

/** Sinir okuyucu: testte elle verilen bolgeyi doner. */
function sinir(bolge: KozBolge | null): () => KozBolge | null {
  return () => bolge;
}

test("ana bolge doluysa onu verir (pelerin 1,1 paneli)", () => {
  const ana = disBolge("pelerin");
  const secim = kapakBolgesiSec("pelerin", ana, doluOkuyucu([ana.id]), sinir(null));
  assert.deepEqual(secim, ana);
  // Pelic d=1, h=16 -> 10x16 panel, oyunda ARKADAN gorunen yuz
  assert.deepEqual([ana.x, ana.y, ana.w, ana.h], [1, 1, 10, 16]);
});

test("ana bolge bosken DOLU ilk alte yuze duser", () => {
  const ana = disBolge("pelerin");
  const ic = PELERIN_BOLGELERI.find((b) => b.id === "p-ic")!;
  const secim = kapakBolgesiSec("pelerin", ana, doluOkuyucu([ic.id]), sinir(null));
  assert.equal(secim?.id, "p-ic");
  assert.deepEqual([secim!.x, secim!.y], [12, 1]);
});

test("elitrada ana bolge (36,2) - dolu ise dogru panel", () => {
  const ana = disBolge("kanat");
  assert.deepEqual([ana.x, ana.y, ana.w, ana.h], [36, 2, 10, 20]);
  const secim = kapakBolgesiSec("kanat", ana, doluOkuyucu([ana.id]), sinir(null));
  assert.deepEqual(secim, ana);
});

test("elitrada ana bolge bos, ic yuz dolu", () => {
  const ana = disBolge("kanat");
  const secim = kapakBolgesiSec("kanat", ana, doluOkuyucu(["e-ic"]), sinir(null));
  assert.equal(secim?.id, "e-ic");
});

test("hicbir yuz dolu degil, atlas siniri dolu ise ona duser", () => {
  const ana = disBolge("pelerin");
  const atlas: KozBolge = { id: "atlas", ad: "Atlas", x: 3, y: 5, w: 8, h: 12 };
  const secim = kapakBolgesiSec("pelerin", ana, hicDolu, sinir(atlas));
  assert.deepEqual(secim, atlas);
});

test("tamamen bos atlas -> null (cagiran markalli yer tutucu cizer)", () => {
  const ana = disBolge("pelerin");
  const secim = kapakBolgesiSec("pelerin", ana, hicDolu, sinir(null));
  assert.equal(secim, null);
  // Elitrada da ayni kural gecerli
  const anaK = disBolge("kanat");
  assert.equal(kapakBolgesiSec("kanat", anaK, hicDolu, sinir(null)), null);
});

test("bolge tablolari atlasi tasmaz (0..64 / 0..32)", () => {
  for (const b of [...PELERIN_BOLGELERI, ...ELITRA_BOLGELERI]) {
    assert.ok(b.x >= 0 && b.x + b.w <= 64, b.id + " yatay tasma");
    assert.ok(b.y >= 0 && b.y + b.h <= 32, b.id + " dikey tasma");
  }
});
