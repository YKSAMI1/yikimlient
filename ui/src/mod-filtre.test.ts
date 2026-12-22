// MOD EKLE FİLTRESİ testleri — "mod ekle" kilidinin saf mantığı.
//
// ÇALIŞTIRMA:
//   node --test ui/src/mod-filtre.test.ts
//
// Kilitlenen davranış: bir mod paketinden "Mod Ekle" seçildiğinde Keşfet
// kataloğu o kurulumun MC sürümüne + yükleyicisine göre süzülür ve kullanıcıya
// kilit etiketi gösterilir. Ayrıca: HAM yükleyici metni ("Fabric") kanonik
// kimliğe iner (aksi halde Modrinth süzgeci boş liste veriyordu).

import { strict as assert } from "node:assert";
import test from "node:test";
import {
  filtreEtiketi,
  filtreImza,
  filtreKilitMesaji,
  filtreSec,
  modrinthFacetleri,
  yukleyiciAdi,
  yukleyiciNormalize,
} from "./mod-filtre.ts";

test("yükleyici normalleştirme: 'Fabric' / 'FABRIC' / 'fabric-loader' → fabric", () => {
  assert.equal(yukleyiciNormalize("Fabric"), "fabric");
  assert.equal(yukleyiciNormalize("FABRIC"), "fabric");
  assert.equal(yukleyiciNormalize(" fabric-loader "), "fabric");
  assert.equal(yukleyiciNormalize("Neo Forge"), "neoforge");
  assert.equal(yukleyiciNormalize("quilt"), "quilt");
  assert.equal(yukleyiciNormalize("forge"), "forge");
});

test("vanilla ve bilinmeyen yükleyici süzgeçsüz kalır", () => {
  assert.equal(yukleyiciNormalize("vanilla"), "");
  assert.equal(yukleyiciNormalize(""), "");
  assert.equal(yukleyiciNormalize("   "), "");
  assert.equal(yukleyiciNormalize("liteloader"), "");
});

test("filtre kurulumdan okunur: sürüm + kanonik yükleyici", () => {
  const f = filtreSec({ id: "abc", mc_version: "1.21.11", mod_loader: "Fabric" });
  assert.deepEqual(f, { instanceId: "abc", surum: "1.21.11", loader: "fabric" });
});

test("sürüm ve yükleyici yoksa kilit oluşmaz (normal Keşfet)", () => {
  assert.equal(filtreSec({ id: "abc", mc_version: "", mod_loader: "vanilla" }), null);
  assert.equal(filtreSec({ id: "" }), null);
  assert.equal(filtreSec(null), null);
});

test("yalnızca sürümü olan kurulumda sürüm süzgeci yine kilitlenir", () => {
  const f = filtreSec({ id: "abc", mc_version: "1.20.1" })!;
  assert.equal(f.surum, "1.20.1");
  assert.equal(f.loader, "");
  assert.equal(filtreEtiketi(f), "Sürüm 1.20.1");
});

test("filtre etiketi: 'Sürüm 1.21.11 • Fabric'", () => {
  const f = filtreSec({ id: "abc", mc_version: "1.21.11", mod_loader: "fabric" })!;
  assert.equal(filtreEtiketi(f), "Sürüm 1.21.11 • Fabric");
  assert.equal(filtreKilitMesaji(f), "Sürüm 1.21.11 • Fabric — kurulumun ayarlarına göre kilitli");
});

test("etiket kilit yokken boş kalır", () => {
  assert.equal(filtreEtiketi(null), "");
  assert.equal(filtreKilitMesaji(null), "");
});

test("Modrinth facet'leri: tür + yükleyici + sürüm", () => {
  assert.deepEqual(modrinthFacetleri("mod", "Fabric", "1.21.11"), [
    ["project_type:mod"],
    ["categories:fabric"],
    ["versions:1.21.11"],
  ]);
});

test("Modrinth facet'leri: boş süzgeçler eklenmez", () => {
  assert.deepEqual(modrinthFacetleri("mod", "", ""), [["project_type:mod"]]);
  assert.deepEqual(modrinthFacetleri("resourcepack", "", "1.21.11"), [
    ["project_type:resourcepack"],
    ["versions:1.21.11"],
  ]);
});

test("filtre imzası: filtre değişmedikçe katalog yeniden çekilmez", () => {
  const a = filtreImza("mod", "", "1.21.11", "Fabric");
  const b = filtreImza("mod", "", "1.21.11", "fabric");
  assert.equal(a, b); // harf duyarsız
  assert.notEqual(a, filtreImza("mod", "", "1.21.11", "quilt"));
  assert.notEqual(a, filtreImza("mod", "", "1.20.1", "fabric"));
  assert.notEqual(a, filtreImza("resourcepack", "", "1.21.11", "fabric"));
});

test("yükleyici adı kullanıcıya okunur gösterilir", () => {
  assert.equal(yukleyiciAdi("fabric"), "Fabric");
  assert.equal(yukleyiciAdi("neoforge"), "NeoForge");
  assert.equal(yukleyiciAdi("vanilla"), "");
  assert.equal(yukleyiciAdi(""), "");
});