// KEŞFET YEREL SÜZGEÇ testleri — Doku&Dünya alanındaki arama/filtre kutusunun
// saf mantığı.
//
// ÇALIŞTIRMA:
//   node --test ui/src/kesfet-suz.test.ts
//
// Kilitlenen davranış: katalog bir kez çekilir; yazılan metne göre kayıtlar
// başlık + açıklama anahtar kelimeleriyle client-side süzülür (ağ isteği yok).

import { strict as assert } from "node:assert";
import test from "node:test";
import { anahtarKelimeler, sonuclariSuz } from "./kesfet-suz.ts";

interface Kayit {
  id: string;
  title: string;
  description?: string;
}

const liste: Kayit[] = [
  { id: "a", title: "Faithful 32x", description: "Klasik Minecraft görünümü" },
  { id: "b", title: "Realism Gerçekçi 16x", description: "Yüksek çözünürlükte gerçekçi dokular" },
  { id: "c", title: "Dünya Kayıtları", description: "Tek oyunculu keşif dünyası" },
];

test("boş sorgu liste olduğu gibi döner", () => {
  assert.deepEqual(sonuclariSuz(liste, ""), liste);
  assert.deepEqual(sonuclariSuz(liste, "   "), liste);
});

test("başlık anahtar kelimesiyle süzme", () => {
  const s = sonuclariSuz(liste, "faithful");
  assert.equal(s.length, 1);
  assert.equal(s[0].id, "a");
});

test("açıklama anahtar kelimesiyle süzme", () => {
  const s = sonuclariSuz(liste, "gerçekçi");
  assert.equal(s.length, 1);
  assert.equal(s[0].id, "b");
});

test("büyük/küçük harf duyarsız", () => {
  assert.equal(sonuclariSuz(liste, "FAITHFUL")[0].id, "a");
  assert.equal(sonuclariSuz(liste, "GeRçEkÇi")[0].id, "b");
});

test("birden çok kelime: hepsi başlık/açıklamada geçmeli", () => {
  // "16x" başlıkta, "gerçekçi" açıklamada → eşleşir
  assert.equal(sonuclariSuz(liste, "16x gerçekçi").length, 1);
  // saçma ikinci kelime → hiçbir kayıt kalmaz
  assert.equal(sonuclariSuz(liste, "faithful xyz").length, 0);
});

test("eşleşme yoksa boş liste", () => {
  assert.deepEqual(sonuclariSuz(liste, "shaderpaketi"), []);
});

test("kelimelere ayırma yardımcısı", () => {
  assert.deepEqual(anahtarKelimeler("  16x   gerçekçi "), ["16x", "gerçekçi"]);
  assert.deepEqual(anahtarKelimeler(""), []);
});

test("yerel içerik kaydı (açıklamasız) ada göre süzülür", () => {
  const dosyalar = [
    { id: "1", title: "stayin_alive.zip" },
    { id: "2", title: "survival_adasi" },
  ];
  assert.equal(sonuclariSuz(dosyalar, "survival").length, 1);
  assert.equal(sonuclariSuz(dosyalar, "zip")[0].id, "1");
});