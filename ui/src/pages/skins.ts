// SKİN MERKEZİ — premium katalog, pelerin şeridi ve editör girişi.
//
// Akış: karta tıkla → 3D önizleme o skine döner + "SEÇİLİ" rozeti;
// "Bu Skini Giy" → Mojang hesabına yazar. Çift tık = hemen giy.
// Pelerin kartına tıklandığında anında uygulanır (geri alınabilir).

import { currentAccount, fileSrc, icon, invoke, kafalariTazele, navigate, openLoginModal, openModal, toast } from "../main";
import { hesapDogrulandi, hesapRolYol } from "../guvenlik";
import { sahneGetir, sahneKapat } from "../sahne/karakter";
import { PikselPafta } from "../sahne/piksel-pafta";
import { KOZ_G, KOZ_Y, disBolge } from "../sahne/kozmetik-pafta";
import type { KozBolge } from "../sahne/kozmetik-pafta";
// Kapak (pelerin/elitra küçük resmi) yardımcıları: görseli AYNI KÖKENLİ adrese
// çevirip okur (tainted canvas güvenlik hatasını kökten çözer) ve bulunamazsa
// boş gri kutu yerine markalı "YIKIM" yer tutucusu bırakır.
import { kapakAtlas, kapakBolgesi, kapakYok, kapakYolu } from "../sahne/kapak";
import { KART_TUVAL_GENISLIK, KART_TUVAL_YUKSEKLIK, kartCiz } from "../sahne/skin-kart";
import type { SkinHub, SkinKayit } from "../sahne/skin-tipleri";
import { openSkinEditor } from "./skins-editor";

interface Secim {
  tur: "kayit" | "varsayilan";
  id: string;
  dosya: string;
  slim: boolean;
  ad: string;
}

let hub: SkinHub | null = null;
let secili: Secim | null = null;
let giyiliId: string | null = null;
let mesgul = false;
let sonPelerin: string | null = null;
/** Kozmetikte ÖZEL pelerin takılıysa katalogda görsel gösterilmez: oyunda
 *  Mojang pelerini özel pelerinin ALTINDA kalıyor, küçük resim yanıltıyor.
 *  Kullanıcı isteği: "hangi pelerin seçilmiş olursa olsun görünmesin,
 *  sadece TAKILI yazsın". */
let ozelPelerinAktif = false;
let kok: HTMLElement | null = null;
/** Oyun kapanıp launcher öne geldiğinde skini tazelemek için (v0.7.15):
 *  oyun içi seçim hesaba yazılıyor, launcher açıkken de görünmeli. */
let canliKok: HTMLElement | null = null;
let canliDinleyici = false;
/** Çevrimdışı bildirimi her odaklanmada tekrarlanmasın diye son durum. */
let sonCevrimdisi = false;

/** YIKIM kozmetik kataloğu (çoklu pelerin/elitra). */
interface KozKayit {
  id: string;
  ad: string;
  tur: string;
  hd: boolean;
  genislik: number;
  yukseklik: number;
  tarih: number;
  dosya: string;
}
interface KozKatalog {
  kayitlar: KozKayit[];
  aktif: { pelerin: string | null; kanat: string | null };
}
let koz: KozKatalog | null = null;

const kacis = (s: string): string =>
  s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c] as string));

export function renderSkins(root: HTMLElement): void {
  sahneKapat();
  hub = null;
  secili = null;
  giyiliId = null;
  sonPelerin = null;
  koz = null;
  const acc = currentAccount();
  if (!acc) {
    kapiCiz(root, false);
    return;
  }
  // ÇATLAK (offline) hesap artık KAPI değil: skin sayfası doğrudan açılır,
  // üstte yalnız bir uyarı şeridi olur (v0.9.2). Mojang hesabı olmayan
  // oyuncu da kendi skinini çizip YIKIMLient kullanan herkese
  // gösterebilsin diye kapı tamamen kaldırıldı.
  const yerel = acc.kind !== "microsoft";
  root.innerHTML = iskelet(acc.name, yerel);
  baglantilar(root, acc.id);
  canliKok = root;
  if (!canliDinleyici) {
    canliDinleyici = true;
    document.addEventListener("visibilitychange", () => {
      if (document.visibilityState !== "visible") return;
      const r = canliKok;
      if (!r || !r.isConnected) return;
      const a = currentAccount();
      if (a) void hubYukle(r, a.id, false);
    });
    // Hesap değişti (oyun içi hesap değişimi veya launcher'da seçim):
    // Skin Merkezi yeni hesabın skini ve peleriniyle yeniden çizilir.
    window.addEventListener("yikim:hesap", () => {
      const r = canliKok;
      if (!r || !r.isConnected) return;
      renderSkins(r);
    });
    // YIKM etiketi kalktı/geri geldi: katalog ve önizleme ANINDA varsayılan
    // YIKIM pelerini/elitrasına (etiket geldiyse özel tasarıma) döner;
    // pencereyi aç/kapa yapmaya gerek kalmaz.
    window.addEventListener("yikim:yetki", () => {
      const r = canliKok;
      if (!r || !r.isConnected) return;
      void kozYukle(r).then(() => sahneKozmetik(false));
    });
  }
  void hubYukle(root, acc.id, true);
}

/**
 * ÇATLAK (offline) hesap: KAPI KALKTI (v0.9.2) — skin sayfası doğrudan açılır,
 * sayfanın üstünde yalnız bilinçlendirme şeridi olur.
 *
 * Skin artık YIKIMLient kullanan herkese görünür (pelerin/elıtra sistemi ile
 * aynı yol: presence paylaşımı). Mojang hesabı olmayan oyuncunun skini artık
 * yalnız kendi bilgisayarında kalmıyor.
 */
function kapiCiz(root: HTMLElement, yerel: boolean): void {
  root.innerHTML = `
    <div class="page-wrap skin-kapi-sar">
      <div class="skin-kapi">
        <div class="skin-kapi-ikon">${icon("lock")}</div>
        <h1>${yerel ? "Offline (cracked) hesap · yerel skin" : "Orijinal hesap ile girmen lazım"}</h1>
        <p>${yerel
          ? "Skinini çizebilir ve bu bilgisayarda giyebilirsin. Sunucularda başkalarına görünmesi için Microsoft hesabı gerekir."
          : "Skin değiştirmek ve pelerin takmak için Microsoft hesabı gerekir."}</p>
        <div class="skin-kapi-aksiyon">
          ${yerel
            ? `<button class="btn primary lg" id="sk-ciz">${icon("brush")} Skin Çiz</button>`
            : `<button class="btn primary lg" id="sk-ms">${icon("globe")} Microsoft ile Giriş</button>`}
          <button class="btn" id="sk-hesap">Hesapları Yönet</button>
        </div>
      </div>
    </div>`;
  root.querySelector("#sk-ciz")?.addEventListener("click", () => {
    // Yerel skin modu: aynı sayfada editör açılır (ağ özellikleri kapalı)
    const acc = currentAccount();
    if (acc) yerelSkinModu(acc.id);
  });
  root.querySelector("#sk-ms")?.addEventListener("click", () => {
    openLoginModal(() => renderSkins(root));
  });
  root.querySelector("#sk-hesap")?.addEventListener("click", () => navigate("settings"));
}

/// Çatlak hesapta yerel skin modu (ağ isteği YOK, Mojang'a çıkmaz).
let yerelModAcik = false;
function yerelSkinModu(hesapId: string): void {
  toast("Yerel skin: çizim kaydedince bu bilgisayarda görünür", "ok");
  yerelModAcik = true;
  void hesapId;
  const kok = document.querySelector("#content") as HTMLElement | null;
  if (kok) renderSkins(kok);
}

function iskelet(ad: string, yerel: boolean): string {
  return `
    <div class="page-wrap skin-sayfa">
      <div class="page-header skin-baslik">
        <div>
          <h1>Skin Merkezi</h1>
          <p class="sub">${yerel
            ? "Skinini çiz, yükle ve giy — YIKIMLient kullanan herkes görür."
            : "Skinlerini seç, giy; pelerinini tak. Giyilen skin sunucularda görünür."}</p>
        </div>
        <div class="skin-ust-aksiyon">
          ${yerel
            ? `<span class="skin-premium" style="color:var(--warn)">${icon("user")} Yerel skin</span>`
            : `<span class="skin-premium">${icon("check")} Orijinal hesap</span>`}
          <button class="btn primary" id="sk-duzenle">${icon("brush")} Skin Düzenle</button>
        </div>
      </div>
      ${yerel ? `
      <p class="skin-cracked-uyari">
        <span class="skin-cracked-ikon">${icon("info")}</span>
        <span><b>Çatlak (offline) hesap:</b> skinini buradan çizip yükleyebilirsin ve artık
        <b>YIKIMLient kullanan herkeste</b> görünür (pelerin/elitra paylaşımı gibi). Microsoft
        hesabın olmadığı için skini Mojang'a yüklenmez — oyunu <i>orijinal hesap</i> olarak
        giren oyuncular (YIKIMLient dışı) klasik skini görür.</span>
      </p>` : ""}
      <div id="sk-serit"></div>
      <div class="skin-govde">
        <section class="skin-sahne">
          <canvas id="skin-canvas"></canvas>
          <div class="skin-sahne-alt">
            <div class="skin-kimlik">
              <b>${kacis(ad)}</b>
              <span id="sk-aktif-ad">yükleniyor…</span>
            </div>
            <div class="skin-eylemler">
              <button class="btn primary" id="sk-giy" disabled>Bu Skini Giy</button>
              <button class="btn" id="sk-yedek" style="display:none">${icon("undo")} Yedeği Geri Yükle</button>
            </div>
          </div>
        </section>
        <aside class="skin-yan">
          <div class="skin-bolum">
            <div class="skin-bolum-ust"><h3>Kayıtlı Skinler</h3><span id="sk-adet" class="skin-adet"></span></div>
            <div id="sk-kitaplik" class="skin-izgara"></div>
          </div>
          <div class="skin-bolum">
            <div class="skin-ekle dropzone" id="sk-ekle" tabindex="0" role="button">
              ${icon("plus")}
              <b>Skin Ekle</b>
              <span>PNG sürükle ya da tıkla</span>
            </div>
            <input type="file" id="sk-dosya" accept="image/png" style="display:none" />
          </div>
          <div class="skin-bolum">
            <div class="skin-bolum-ust"><h3>Varsayılan</h3></div>
            <div id="sk-varsayilan" class="skin-izgara"></div>
          </div>
          <div class="skin-bolum">
            <div class="skin-bolum-ust"><h3>Pelerinlerin</h3></div>
            <div id="sk-pelerin" class="skin-pelerin-serit"></div>
          </div>
          <div class="skin-bolum">
            <div class="skin-bolum-ust"><h3>YIKIM Pelerinlerim</h3><span id="sk-koz-adet" class="skin-adet"></span></div>
            <div id="sk-koz-pelerin" class="skin-pelerin-serit"></div>
          </div>
          <div class="skin-bolum">
            <div class="skin-bolum-ust"><h3>YIKIM Elitralarım</h3><span id="sk-koz-kanat-adet" class="skin-adet"></span></div>
            <div id="sk-koz-kanat" class="skin-pelerin-serit"></div>
          </div>
          ${yerel ? `
          <div class="skin-bolum skin-sr" id="sk-sr">
            <div class="skin-bolum-ust"><h3>Sunucu Skini · Deneysel</h3><span class="skin-adet">SkinsRestorer</span></div>
            <p class="skin-sr-not">
              <b>SkinsRestorer</b> kurulu sunucularda çalışır. <b>Doğrudan PNG adresi</b> gerekir
              (örn. <code>https://i.imgur.com/xxxx.png</code>); imgur sayfa adresi
              (<code>https://imgur.com/...</code>) çalışmaz. Komutu oyunda
              <code>/skin</code> yazıp sohbete yapıştırman yeterli.
            </p>
            <input class="input skin-sr-girdi" id="sk-sr-url" type="url"
                   placeholder="https://i.imgur.com/xxxx.png" spellcheck="false" autocomplete="off" />
            <div class="skin-sr-alt">
              <select class="input" id="sk-sr-model" aria-label="Skin modeli">
                <option value="classic">Klasik (wide)</option>
                <option value="slim">Slim (ince)</option>
              </select>
            </div>
            <code class="skin-sr-komut" id="sk-sr-komut">/skin url "..." classic</code>
            <p class="skin-sr-uyari" id="sk-sr-uyari" style="display:none"></p>
            <button class="btn sm" id="sk-sr-kopyala" disabled>${icon("copy")} Komutu Kopyala</button>
          </div>` : ""}
        </aside>
      </div>
    </div>`;
}

function baglantilar(root: HTMLElement, hesapId: string): void {
  root.querySelector("#sk-duzenle")?.addEventListener("click", () => void editorAc(root, hesapId));
  // Kozmetikler ayrı sayfa ama Skin Merkezi'nin altında keşfedilsin.
  root.querySelector("#sk-kozmetik")?.addEventListener("click", () => navigate("kozmetik"));
  root.querySelector("#sk-giy")?.addEventListener("click", () => void giy(root, hesapId));
  root.querySelector("#sk-yedek")?.addEventListener("click", () => void yedekGeri(root, hesapId));

  const ekle = root.querySelector("#sk-ekle") as HTMLElement;
  const dosya = root.querySelector("#sk-dosya") as HTMLInputElement;
  ekle.addEventListener("click", () => dosya.click());
  ekle.addEventListener("keydown", (e) => {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      dosya.click();
    }
  });
  dosya.addEventListener("change", () => {
    const f = dosya.files?.[0];
    if (f) void dosyaEkle(root, hesapId, f);
    dosya.value = "";
  });
  ekle.addEventListener("dragover", (e) => {
    e.preventDefault();
    ekle.classList.add("uzerinde");
  });
  ekle.addEventListener("dragleave", () => ekle.classList.remove("uzerinde"));
  ekle.addEventListener("drop", (e) => {
    e.preventDefault();
    ekle.classList.remove("uzerinde");
    const f = e.dataTransfer?.files?.[0];
    if (f) void dosyaEkle(root, hesapId, f);
  });

  const kartTik = (kapsayici: string, cift: () => void) => {
    const k = root.querySelector(kapsayici) as HTMLElement;
    k?.addEventListener("click", (e) => {
      const kart = (e.target as HTMLElement).closest<HTMLElement>(".skin-kart");
      if (!kart || (e.target as HTMLElement).closest(".skin-sil")) return;
      kartSec(root, kart);
    });
    k?.addEventListener("dblclick", (e) => {
      const kart = (e.target as HTMLElement).closest<HTMLElement>(".skin-kart");
      if (!kart || (e.target as HTMLElement).closest(".skin-sil")) return;
      kartSec(root, kart);
      cift();
    });
  };
  kartTik("#sk-kitaplik", () => void giy(root, hesapId));
  kartTik("#sk-varsayilan", () => void giy(root, hesapId));

  root.querySelector("#sk-kitaplik")?.addEventListener("click", (e) => {
    const sil = (e.target as HTMLElement).closest<HTMLElement>(".skin-sil");
    if (!sil) return;
    e.stopPropagation();
    const kart = sil.closest<HTMLElement>(".skin-kart");
    if (kart?.dataset.id) void skinSil(root, hesapId, kart.dataset.id, kart.dataset.ad || "Skin");
  });

  root.querySelector("#sk-pelerin")?.addEventListener("click", (e) => {
    const kart = (e.target as HTMLElement).closest<HTMLElement>(".skin-pelerin");
    if (!kart) return;
    const id = kart.dataset.id || null;
    void pelerinTak(root, hesapId, id);
  });

  // YIKIM kataloğu: karta tıkla → giy + karakter arkaya döner.
  const kozTik = (secici: string, tur: "pelerin" | "kanat") => {
    root.querySelector(secici)?.addEventListener("click", (e) => {
      const hedef = e.target as HTMLElement;
      const kart = hedef.closest<HTMLElement>(".skin-pelerin");
      if (!kart) return;
      if (hedef.closest(".koz-sil")) {
        e.stopPropagation();
        void kozSil(root, tur, kart.dataset.id || "", kart.dataset.ad || "Kayıt");
        return;
      }
      void kozSec(root, tur, kart.dataset.id || null);
    });
  };
  kozTik("#sk-koz-pelerin", "pelerin");
  kozTik("#sk-koz-kanat", "kanat");

  root.querySelector("#sk-serit")?.addEventListener("click", (e) => {
    if (!(e.target as HTMLElement).closest("#sk-yenile")) return;
    void hubYukle(root, hesapId, false);
  });

  // Deneysel SkinsRestorer kartı (yalnız çatlak hesap): doğrudan PNG adresi +
  // model → `/skin url "<adres>" [classic|slim]` komutu üret, panoya kopyala.
  const srUrl = root.querySelector("#sk-sr-url") as HTMLInputElement | null;
  const srModel = root.querySelector("#sk-sr-model") as HTMLSelectElement | null;
  const srKomut = root.querySelector("#sk-sr-komut") as HTMLElement | null;
  const srKopya = root.querySelector("#sk-sr-kopyala") as HTMLButtonElement | null;
  const srUyari = root.querySelector("#sk-sr-uyari") as HTMLElement | null;
  const srGuncelle = () => {
    if (!srUrl || !srKomut || !srKopya) return;
    const { komut, gecerli, uyari } = srKomutUret(srUrl.value, srModel?.value ?? "classic");
    srKomut.textContent = komut || '/skin url "..." classic';
    srKopya.disabled = !gecerli;
    if (srUyari) {
      srUyari.textContent = uyari;
      srUyari.style.display = uyari ? "" : "none";
    }
  };
  srUrl?.addEventListener("input", srGuncelle);
  srModel?.addEventListener("change", srGuncelle);
  srGuncelle();
  srKopya?.addEventListener("click", () => {
    if (!srUrl) return;
    const { komut, gecerli } = srKomutUret(srUrl.value, srModel?.value ?? "classic");
    if (!gecerli) {
      toast("Doğrudan PNG adresi gir (örn. https://i.imgur.com/xxxx.png).", "err");
      return;
    }
    const kopyala = async () => {
      try {
        await navigator.clipboard.writeText(komut);
        toast("Komut kopyalandı — oyunda /skin yazıp sohbete yapıştır.");
      } catch {
        toast("Panoya kopyalanamadı — komutu elle seçip kopyala.", "err");
      }
    };
    void kopyala();
  });
}

/** SkinsRestorer komutu: yalnız doğrudan PNG adresi kabul eder. */
function srKomutUret(
  urlHam: string,
  model: string,
): { komut: string; gecerli: boolean; uyari: string } {
  // Tırnak/boşluk komutu bozmasın diye temizlenir.
  const url = urlHam.trim().replace(/["'\s]/g, "");
  if (!url) return { komut: "", gecerli: false, uyari: "" };
  const komut = `/skin url "${url}" ${model === "slim" ? "slim" : "classic"}`;
  if (!/^https?:\/\/\S+$/i.test(url)) {
    return { komut, gecerli: false, uyari: "Adres http:// veya https:// ile başlamalı." };
  }
  if (!/\.png(\?.*)?$/i.test(url)) {
    return {
      komut,
      gecerli: false,
      uyari: "Adres doğrudan bir .png dosyasına gitmeli (örn. i.imgur.com/xxxx.png).",
    };
  }
  return { komut, gecerli: true, uyari: "" };
}

async function hubYukle(root: HTMLElement, hesapId: string, sahneKur: boolean): Promise<void> {
  try {
    const gelen = (await invoke("cmd_skin_hub", { id: hesapId })) as SkinHub;
    hub = gelen;
    secili = secili ?? aktifSecim();
    ciz(root);
    if (sahneKur) sahneBaslat(root);
    else sahneSecimUygula(root);
    sahnePelerin();
    void kozYukle(root).then(() => sahneKozmetik(false));
    if (hub.cevrimdisi) {
      if (!sonCevrimdisi) toast("Çevrimdışısın — son bilinen skin gösteriliyor");
      sonCevrimdisi = true;
    } else {
      sonCevrimdisi = false;
      if (hub.hata) {
        // v0.10.45: cooldown/429 artık kullanımı engellemez; yükleme kuyruğa
        // alınır. Kuyruk bilgisi hata değil bilgi tonunda gösterilir.
        const kuyruk = hub.hata.startsWith("Skin cihazda seçildi");
        toast(hub.hata, kuyruk ? "ok" : "err");
      }
    }
  } catch (e) {
    toast(String(e), "err");
    const yan = root.querySelector("#sk-kitaplik") as HTMLElement;
    if (yan) yan.innerHTML = `<div class="skin-bos">Yüklenemedi. <button class="btn" id="sk-yenile">Yeniden dene</button></div>`;
  }
}

function aktifSecim(): Secim | null {
  if (!hub) return null;
  // v0.7.15 — oyun içi panelden seçilen deri launcher'da da "SEÇİLİ" görünsün:
  // hesabın aktif dokusu önbellekte olduğu için kitaplık kimliğiyle eşleşmiyordu.
  if (hub.secili) {
    const k = hub.kitaplik.find((x) => x.id === hub!.secili);
    if (k) return kayitSecim(k);
  }
  if (hub.aktif) {
    return {
      tur: "kayit",
      id: `aktif:${hub.aktif.dosya}`,
      dosya: hub.aktif.dosya,
      slim: hub.aktif.slim,
      ad: "Aktif skin",
    };
  }
  const ilk = hub.kitaplik[0];
  if (ilk) return kayitSecim(ilk);
  const v = hub.varsayilanlar[0];
  if (v) return { tur: "varsayilan", id: `varsayilan:${v.ad}`, dosya: v.dosya, slim: v.slim, ad: v.ad };
  return null;
}

function kayitSecim(k: SkinKayit): Secim {
  return { tur: "kayit", id: k.id, dosya: k.dosya, slim: k.slim, ad: k.ad };
}

function ciz(root: HTMLElement): void {
  if (!hub) return;
  kok = root;

  // üst şerit
  const serit = root.querySelector("#sk-serit") as HTMLElement;
  if (serit) {
    serit.innerHTML = hub.cevrimdisi
      ? `<div class="skin-serit-cevrimdisi">${icon("info")} Çevrimdışısın — son bilinen skin ve pelerinler gösteriliyor.
          <button class="btn ghost" id="sk-yenile">Yeniden dene</button></div>`
      : "";
  }

  // kayıtlı skinler
  const kitaplik = root.querySelector("#sk-kitaplik") as HTMLElement;
  if (kitaplik) {
    if (!hub.kitaplik.length) {
      kitaplik.innerHTML = `<div class="skin-bos">Henüz kayıtlı skin yok.<br />Sağ üstten <b>Skin Düzenle</b> ile çiz ya da PNG ekle.</div>`;
    } else {
      kitaplik.innerHTML = hub.kitaplik.map((k) => kartHtml(k)).join("");
      kitaplik.querySelectorAll<HTMLCanvasElement>(".skin-yuz").forEach((c) => {
        const yol = c.dataset.dosya;
        if (yol) kartKarakterCiz(c, yol, c.dataset.slim === "1");
      });
    }
    const adet = root.querySelector("#sk-adet") as HTMLElement;
    if (adet) adet.textContent = hub.kitaplik.length ? `${hub.kitaplik.length}` : "";
  }

  // varsayılanlar
  const vars = root.querySelector("#sk-varsayilan") as HTMLElement;
  if (vars) {
    vars.innerHTML = (hub.varsayilanlar || [])
      .map(
        (v) => `
      <div class="skin-kart" data-tur="varsayilan" data-id="varsayilan:${kacis(v.ad)}" data-dosya="${kacis(v.dosya)}"
           data-slim="${v.slim ? 1 : 0}" data-ad="${kacis(v.ad)}">
        <div class="skin-yuz-sar">
          <canvas class="skin-yuz" width="${KART_TUVAL_GENISLIK}" height="${KART_TUVAL_YUKSEKLIK}"
                  data-dosya="${kacis(v.dosya)}" data-slim="${v.slim ? 1 : 0}"></canvas>
          <span class="skin-model">${v.slim ? "Slim" : "Wide"}</span>
        </div>
        <div class="skin-kart-ad">${kacis(v.ad)}</div>
      </div>`,
      )
      .join("");
    vars.querySelectorAll<HTMLCanvasElement>(".skin-yuz").forEach((c) => {
      const yol = c.dataset.dosya;
      if (yol) kartKarakterCiz(c, yol, c.dataset.slim === "1");
    });
  }

  pelerinSeritCiz(root);
  kozCiz(root);

  // Çizme izni olmayan hesap katalogdan BAŞKA kayıt giyemez
  // (yalnız aç/kapa). Rust kapısı da aynı kuralı uygular; burada görsel
  // olarak da belirtilsin ki kullanıcı hatayla karşılaşmasın.
  const acc = currentAccount();
  const rolsuz = !!acc && hesapDogrulandi(acc.id) && !hesapRolYol(acc.id);
  const kozSerit = root.querySelector("#sk-koz-pelerin")?.previousElementSibling;
  let not = root.querySelector("#sk-koz-rol-not") as HTMLElement | null;
  if (rolsuz) {
    if (!not) {
      not = document.createElement("p");
      not.id = "sk-koz-rol-not";
      not.className = "skin-bos";
      not.textContent = "Launcher'da giriş yaptığın hesap doğruludur; hesabının çizme izni açık olmalı — şimdilik yalnız aç/kapa yapabilirsin.";
      kozSerit?.after(not);
    }
    root.querySelectorAll<HTMLButtonElement>(".skin-pelerin[data-id]:not(.cikar)").forEach((b) => {
      b.disabled = true;
      b.title = "Launcher'da giriş yaptığın hesabın çizme izni gerekir";
    });
  } else {
    not?.remove();
  }

  // sahne alt bilgisi / butonlar
  const aktifAd = root.querySelector("#sk-aktif-ad") as HTMLElement;
  if (aktifAd) {
    const k = secili;
    aktifAd.textContent = hub.cevrimdisi
      ? "çevrimdışı önizleme"
      : k
        ? `${k.ad} · ${k.slim ? "Slim" : "Wide"}`
        : "skin seç";
  }
  const giyBtn = root.querySelector("#sk-giy") as HTMLButtonElement;
  if (giyBtn) {
    giyBtn.disabled = !secili || mesgul;
    giyBtn.textContent = mesgul ? "Bekle…" : "Bu Skini Giy";
  }
  const yedekBtn = root.querySelector("#sk-yedek") as HTMLButtonElement;
  if (yedekBtn) yedekBtn.style.display = hub.yedek_var ? "" : "none";

  // seçim rozetleri
  root.querySelectorAll<HTMLElement>(".skin-kart").forEach((k) => {
    const sec = secili && k.dataset.id === secili.id;
    k.classList.toggle("secili", !!sec);
    const eski = k.querySelector(".skin-rozet.secim");
    if (sec && !eski) {
      const r = document.createElement("span");
      r.className = "skin-rozet secim";
      r.textContent = giyiliId && k.dataset.id === giyiliId ? "GİYİLİ" : "SEÇİLİ";
      k.appendChild(r);
    } else if (!sec && eski) {
      eski.remove();
    } else if (sec && eski) {
      eski.textContent = giyiliId && k.dataset.id === giyiliId ? "GİYİLİ" : "SEÇİLİ";
    }
  });
}

/** Pelerin şeridi — özel pelerin takılıyken küçük resim ÇİZİLMEZ. */
function pelerinSeritCiz(root: HTMLElement): void {
  if (!hub) return;
  const pelerinler = root.querySelector("#sk-pelerin") as HTMLElement;
  if (!pelerinler) return;
  if (!hub.pelerinler.length) {
    pelerinler.innerHTML = `<div class="skin-bos">Hesabında pelerin yok — Mojang pelerinleri etkinliklerden kazanılır.</div>`;
    return;
  }
  const aktif = hub.pelerinler.find((p) => p.aktif);
  // Not: özel (kozmetik) pelerin takılı olsa bile Mojang pelerinlerinin
  // küçük resimleri ÇİZİLİR — kullanıcı isteği: "katalogda pelerin
  // dokuları görünsün". Özel pelerin ayrımı kozmetik sayfasında yapılıyor.
  pelerinler.innerHTML =
    hub.pelerinler
      .map((p) =>
        `<button class="skin-pelerin ${p.aktif ? "aktif" : ""}" data-id="${kacis(p.id)}" title="${kacis(p.ad)}">
           <canvas class="skin-pelerin-tuval" width="40" height="64" data-dosya="${kacis(p.dosya || "")}" data-ad="${kacis(p.ad)}"></canvas>
           <span class="skin-pelerin-ad">${kacis(p.ad)}</span>
           ${p.aktif ? `<span class="skin-rozet aktif">TAKILI</span>` : ""}
         </button>`,
      )
      .join("") +
    (aktif
      ? `<button class="skin-pelerin cikar" data-id="" title="Pelerini çıkar">
           <span class="skin-pelerin-yok">✕</span><span class="skin-pelerin-ad">Pelerini çıkar</span>
         </button>`
      : "");
  pelerinler.querySelectorAll<HTMLCanvasElement>(".skin-pelerin-tuval").forEach((c) => {
    const yol = c.dataset.dosya ?? "";
    // Dosya kaydı boş olabilir (pelerin indirilememiş) → markalı yer tutucu.
    void pelerinCiz(c, yol, "pelerin", c.dataset.ad ?? "");
  });
}

function kartHtml(k: SkinKayit): string {
  return `
    <div class="skin-kart" data-tur="kayit" data-id="${kacis(k.id)}" data-dosya="${kacis(k.dosya)}"
         data-slim="${k.slim ? 1 : 0}" data-ad="${kacis(k.ad)}">
      <div class="skin-yuz-sar">
        <canvas class="skin-yuz" width="${KART_TUVAL_GENISLIK}" height="${KART_TUVAL_YUKSEKLIK}"
                data-dosya="${kacis(k.dosya)}" data-slim="${k.slim ? 1 : 0}"></canvas>
        <span class="skin-model">${k.slim ? "Slim" : "Wide"}</span>
      </div>
      <div class="skin-kart-ad">${kacis(k.ad)}</div>
      <button class="skin-sil" title="Sil">${icon("trash")}</button>
    </div>`;
}

function kartSec(root: HTMLElement, kart: HTMLElement): void {
  secili = {
    tur: (kart.dataset.tur as "kayit" | "varsayilan") || "kayit",
    id: kart.dataset.id || "",
    dosya: kart.dataset.dosya || "",
    slim: kart.dataset.slim === "1",
    ad: kart.dataset.ad || "Skin",
  };
  sahneSecimUygula(root);
  ciz(root);
}

function sahneBaslat(root: HTMLElement): void {
  const canvas = root.querySelector("#skin-canvas") as HTMLCanvasElement | null;
  if (!canvas) return;
  const sahne = sahneGetir();
  sahne.kur(canvas);
  sahneSecimUygula(root);
}

function sahneSecimUygula(root: HTMLElement): void {
  void root;
  const sahne = sahneGetir();
  if (!secili) return;
  void sahne.skin({ url: fileSrc(secili.dosya), slim: secili.slim });
}

/** Eski launcher uyumluluğu: Mojang paftasını olduğu gibi göster.
 *
 *  Panel devretmeye GEREK YOK — vitrin artık oyunla aynı paneli kullanır
 *  (pelerinde görünen yüz (1,1); model 180° döndürülür). */
function sahnePelerin(): void {
  if (!hub) return;
  const aktif = hub.pelerinler.find((p) => p.aktif && p.dosya);
  const yol = aktif?.dosya || null;
  if (yol === sonPelerin) return;
  sonPelerin = yol;
  if (!yol) {
    void sahneGetir().pelerin(null);
    return;
  }
  void sahneGetir().pelerin({ url: fileSrc(yol) });
}

/** KATALOG: kayıtlı pelerin/elitralar + hangisi giyili. */
async function kozYukle(root: HTMLElement): Promise<void> {
  try {
    koz = (await invoke("cmd_kozm_katalog")) as KozKatalog;
  } catch {
    koz = { kayitlar: [], aktif: { pelerin: null, kanat: null } };
  }
  kozCiz(root);
}

/** İki YIKIM şeridi: pelerinler ve elitralar (her biri ayrı seçilir). */
function kozCiz(root: HTMLElement): void {
  if (!koz) return;
  const cizim = (kapsayici: string, tur: "pelerin" | "kanat") => {
    const el = root.querySelector(kapsayici) as HTMLElement | null;
    if (!el) return;
    const liste = koz!.kayitlar.filter((k) => k.tur === tur);
    const aktifId = koz!.aktif[tur];
    if (!liste.length) {
      const ad = tur === "pelerin" ? "Pelerin" : "Elitra";
      el.innerHTML = `<div class="skin-bos">${ad} kaydı yok — <b>Kozmetik</b> sayfasında fotoğraftan oluştur, burada birikir.</div>`;
      return;
    }
    el.innerHTML =
      liste
        .map(
          (k) => `
        <button class="skin-pelerin ${k.id === aktifId ? "aktif" : ""}" data-id="${kacis(k.id)}" data-ad="${kacis(k.ad)}" title="${kacis(k.ad)}${k.hd ? " · HD" : ""}">
          <canvas class="skin-pelerin-tuval" width="40" height="64" data-dosya="${kacis(k.dosya)}" data-ad="${kacis(k.ad)}"></canvas>
          <span class="skin-pelerin-ad">${kacis(k.ad)}</span>
          <span class="skin-sil koz-sil" title="Kaydı sil">${icon("trash")}</span>
          ${k.id === aktifId ? `<span class="skin-rozet aktif">TAKILI</span>` : ""}
        </button>`,
        )
        .join("") +
      (aktifId
        ? `<button class="skin-pelerin cikar" data-id="" title="YIKIM kozmetiğini kapat">
             <span class="skin-pelerin-yok">✕</span><span class="skin-pelerin-ad">Kapat</span>
           </button>`
        : "");
    el.querySelectorAll<HTMLCanvasElement>(".skin-pelerin-tuval").forEach((c) => {
      const yol = c.dataset.dosya ?? "";
      // Adı da taş: görsel yoksa "YIKIM" etiketli isimli yer tutucu çizilsin.
      void pelerinCiz(c, yol, tur, c.dataset.ad ?? "");
    });
  };
  cizim("#sk-koz-pelerin", "pelerin");
  cizim("#sk-koz-kanat", "kanat");
  const adetP = root.querySelector("#sk-koz-adet") as HTMLElement | null;
  if (adetP) {
    const n = koz.kayitlar.filter((k) => k.tur === "pelerin").length;
    adetP.textContent = n ? `${n} kayıt` : "";
  }
  const adetK = root.querySelector("#sk-koz-kanat-adet") as HTMLElement | null;
  if (adetK) {
    const n = koz.kayitlar.filter((k) => k.tur === "kanat").length;
    adetK.textContent = n ? `${n} kayıt` : "";
  }
}

/** Vitrinde YIKIM kozmetiğini göster: elitra varsa kanatlar örter, yoksa
 *  pelerin; ikisi de yoksa Mojang pelerini kalır. `arka` → karakter döner. */
async function sahneKozmetik(arka: boolean): Promise<void> {
  const sahne = sahneGetir();
  const pelerin = koz?.kayitlar.find((k) => k.id === koz?.aktif.pelerin && k.dosya) || null;
  const kanat = koz?.kayitlar.find((k) => k.id === koz?.aktif.kanat && k.dosya) || null;
  try {
    if (kanat) {
      await sahne.pelerin(null);
      await sahne.kanat({ url: fileSrc(kanat.dosya) });
    } else {
      await sahne.kanat(null);
      if (pelerin) {
        await sahne.pelerin({ url: fileSrc(pelerin.dosya) });
      } else {
        // YIKIM pelerini kapatıldı → Mojang pelerini YENİDEN uygulanmalı;
        // `sahnePelerin` aynı yolu "zaten yüklü" sanıp atlardı.
        sonPelerin = null;
        sahnePelerin();
      }
    }
    if (arka && (pelerin || kanat)) sahne.bakisaAyarla(2.5, 0.1);
  } catch {
    // kozmetik yüklenemezse vitrin olduğu gibi kalır
  }
}

/** Katalogdan kayıt giy (id null → o türü kapat). */
async function kozSec(root: HTMLElement, tur: "pelerin" | "kanat", id: string | null): Promise<void> {
  if (mesgul || !koz) return;
  mesgul = true;
  try {
    const sonuc = (await invoke("cmd_kozm_sec", { tur, id })) as {
      aktif: KozKatalog["aktif"];
      yuklendi: boolean;
      hata: string;
    };
    koz.aktif = sonuc.aktif;
    window.dispatchEvent(new CustomEvent("yikim:kozmetik"));
    const kayit = koz.kayitlar.find((k) => k.id === id);
    if (id) {
      toast(`${kayit?.ad || "Kozmetik"} takıldı — oyunda görünecek.`);
      if (sonuc.hata) toast(`Diğer oyunculara yüklenemedi: ${sonuc.hata}`, "err");
    } else {
      toast("YIKIM kozmetiği kapatıldı — vanilla görünüm.");
    }
    await sahneKozmetik(true);
  } catch (e) {
    toast(String(e), "err");
  } finally {
    mesgul = false;
    ciz(root);
  }
}

/** Katalog kaydını sil (dosyası da gider; oyunda takılıysa vanilla'ya döner). */
async function kozSil(root: HTMLElement, tur: "pelerin" | "kanat", id: string, ad: string): Promise<void> {
  if (mesgul || !id) return;
  const onay = await onaySor(
    "Kaydı sil",
    `<b>${kacis(ad)}</b> katalogdan silinsin mi? Bu işlem geri alınamaz.`,
    "Sil",
  );
  if (!onay) return;
  mesgul = true;
  try {
    const sonuc = (await invoke("cmd_kozm_sil", { tur, id })) as { kayitlar: KozKayit[]; aktif: KozKatalog["aktif"] };
    if (koz) {
      koz.kayitlar = sonuc.kayitlar;
      koz.aktif = sonuc.aktif;
    }
    window.dispatchEvent(new CustomEvent("yikim:kozmetik"));
    toast("Kayıt silindi.");
    await sahneKozmetik(false);
  } catch (e) {
    toast(String(e), "err");
  } finally {
    mesgul = false;
    ciz(root);
  }
}

async function giy(root: HTMLElement, hesapId: string): Promise<void> {
  if (!secili || mesgul) return;
  const sec = secili;
  const yerel = currentAccount()?.kind !== "microsoft";
  const onay = await onaySor(
    "Skini giy",
    yerel
      ? `<b>${kacis(sec.ad)}</b> bu cihazda hemen uygulanacak ve YIKIMLient kullanan herkeste görünecek. Mojang'a yüklenmez; SkinsRestorer'lı sunucularda görünmesi için sağdaki <b>Sunucu Skini</b> komutunu kullanabilirsin. Onaylıyor musun?`
      : `<b>${kacis(sec.ad)}</b> önce bu cihazda hemen uygulanacak, sonra Mojang hesabına yazılacak. Mojang yazmayı reddederse (bekleme süresi) skin yine görünür ve 1 dakika içinde otomatik tekrar denenir. Onaylıyor musun?`,
    "Giy",
  );
  if (!onay) return;
  mesgul = true;
  ciz(root);
  try {
    let yeni: SkinHub;
    if (sec.tur === "kayit" && hub?.kitaplik.some((k) => k.id === sec.id)) {
      yeni = (await invoke("cmd_skin_giy_kitaplik", { id: hesapId, kayitId: sec.id })) as SkinHub;
    } else {
      const veri = await dosyaBaytlari(sec.dosya);
      yeni = (await invoke("cmd_skin_giy", {
        id: hesapId,
        veri,
        slim: sec.slim,
        ad: null,
      })) as SkinHub;
    }
    hub = yeni;
    giyiliId = sec.tur === "kayit" ? sec.id : null;
    void kafalariTazele(hesapId);
    const kuyruk = yeni.hata || "";
    if (kuyruk) {
      toast(kuyruk, kuyruk.startsWith("Skin cihazda seçildi") ? "ok" : "err");
    } else if (yerel) {
      toast("Skin giyildi — bu cihazda ve YIKIMLient kullananlarda görünecek.");
    } else {
      toast("Skin giyildi — sunucularda görünecek.");
    }
  } catch (e) {
    toast(String(e), "err");
  } finally {
    mesgul = false;
    ciz(root);
  }
}

async function yedekGeri(root: HTMLElement, hesapId: string): Promise<void> {
  if (mesgul) return;
  const onay = await onaySor(
    "Yedeği geri yükle",
    "Son giymeden önceki skin Mojang hesabına geri yazılacak. Onaylıyor musun?",
    "Geri Yükle",
  );
  if (!onay) return;
  mesgul = true;
  try {
    hub = (await invoke("cmd_skin_yedek_geri_yukle", { id: hesapId })) as SkinHub;
    giyiliId = null;
    void kafalariTazele(hesapId);
    toast("Yedek skin geri yüklendi.");
  } catch (e) {
    toast(String(e), "err");
  } finally {
    mesgul = false;
    ciz(root);
    sahnePelerin();
    void sahneKozmetik(false);
  }
}

async function pelerinTak(root: HTMLElement, hesapId: string, capeId: string | null): Promise<void> {
  if (mesgul || !hub) return;
  if (capeId === null && !hub.pelerinler.some((p) => p.aktif)) return;
  mesgul = true;
  try {
    hub = (await invoke("cmd_skin_pelerin", { id: hesapId, capeId })) as SkinHub;
    toast(capeId ? "Pelerin takıldı." : "Pelerin çıkarıldı.");
    sahnePelerin();
    void sahneKozmetik(false);
  } catch (e) {
    toast(String(e), "err");
  } finally {
    mesgul = false;
    ciz(root);
  }
}

async function skinSil(root: HTMLElement, hesapId: string, id: string, ad: string): Promise<void> {
  const onay = await onaySor("Skini sil", `<b>${kacis(ad)}</b> kitaplıktan silinsin mi? (Hesabındaki skin değişmez.)`, "Sil");
  if (!onay) return;
  try {
    await invoke("cmd_skin_sil", { kayitId: id });
    if (secili?.id === id) secili = null;
    toast("Skin silindi.");
    await hubYukle(root, hesapId, false);
  } catch (e) {
    toast(String(e), "err");
  }
}

async function dosyaEkle(root: HTMLElement, hesapId: string, f: File): Promise<void> {
  try {
    const veri = Array.from(new Uint8Array(await f.arrayBuffer()));
    const ad = f.name.replace(/\.png$/i, "").slice(0, 48) || "Skin";
    const slim = await modelSor(ad);
    if (slim === null) return;
    await invoke("cmd_skin_kaydet", { ad, veri, slim });
    toast(`Skin kitaplığa eklendi · ${slim ? "Slim" : "Wide"}`);
    await hubYukle(root, hesapId, false);
  } catch (e) {
    toast(String(e), "err");
  }
}

/** Dosyadan eklerken model seçimi: wide (klasik 4px kol) / slim (ince 3px kol). */
function modelSor(ad: string): Promise<boolean | null> {
  return new Promise((coz) => {
    const { root, close } = openModal(`
      <h2>Skin türü</h2>
      <div class="sub" style="margin-bottom:14px"><b>${kacis(ad)}</b> hangi model için çizildi?</div>
      <div class="skin-model-secim">
        <button class="skin-model-btn" id="sm-wide">
          ${icon("user")}
          <b>Wide</b>
          <span>Klasik model — 4px kol</span>
        </button>
        <button class="skin-model-btn" id="sm-slim">
          ${icon("user")}
          <b>Slim</b>
          <span>İnce model — 3px kol (Alex)</span>
        </button>
      </div>
      <div style="display:flex; justify-content:flex-end; margin-top:12px">
        <button class="btn ghost" id="sm-iptal">Vazgeç</button>
      </div>`);
    let bitti = false;
    // Escape / arka plan tıklaması modali kapatır; söz de iptal olarak çözülür,
    // yoksa `dosyaEkle` sonsuza kadar bekler.
    const tus = (e: KeyboardEvent) => {
      if (e.key === "Escape") bitir(null);
    };
    const bitir = (v: boolean | null) => {
      if (bitti) return;
      bitti = true;
      window.removeEventListener("keydown", tus);
      close();
      coz(v);
    };
    root.querySelector("#sm-wide")?.addEventListener("click", () => bitir(false));
    root.querySelector("#sm-slim")?.addEventListener("click", () => bitir(true));
    root.querySelector("#sm-iptal")?.addEventListener("click", () => bitir(null));
    const arka = root.parentElement as HTMLElement | null;
    arka?.addEventListener("click", (e) => {
      if (e.target === arka) bitir(null);
    });
    window.addEventListener("keydown", tus);
  });
}

async function editorAc(root: HTMLElement, hesapId: string): Promise<void> {
  const kaynak = secili?.dosya || hub?.aktif?.dosya || hub?.varsayilanlar[0]?.dosya;
  if (!kaynak) {
    toast("Önce bir skin seç.", "err");
    return;
  }
  let pafta: PikselPafta;
  try {
    pafta = await paftaCoz(await dosyaBaytlari(kaynak));
  } catch (e) {
    toast(String(e), "err");
    return;
  }
  const simdi = new Date();
  const varsayilanAd = `Skinim ${String(simdi.getDate()).padStart(2, "0")}.${String(simdi.getMonth() + 1).padStart(2, "0")}`;
  let kaydedildi = false;
  openSkinEditor(
    root,
    { pafta, slim: secili?.slim ?? false, ad: varsayilanAd },
    async (cikti, giyMi) => {
      // Önce kitaplığa yaz: kimliği elimizde tutup doğrudan o kaydı giyiyoruz.
      const kayit = (await invoke("cmd_skin_kaydet", {
        ad: cikti.ad,
        veri: cikti.veri,
        slim: cikti.slim,
      })) as SkinKayit;
      if (giyMi) {
        hub = (await invoke("cmd_skin_giy_kitaplik", {
          id: hesapId,
          kayitId: kayit.id,
        })) as SkinHub;
        giyiliId = kayit.id;
        void kafalariTazele(hesapId);
        const kuyruk = hub.hata || "";
        if (kuyruk) {
          toast(kuyruk, kuyruk.startsWith("Skin cihazda seçildi") ? "ok" : "err");
        } else if (currentAccount()?.kind !== "microsoft") {
          toast("Skin giyildi — bu cihazda ve YIKIMLient kullananlarda görünecek.");
        } else {
          toast("Skin giyildi — sunucularda görünecek.");
        }
      } else {
        hub = (await invoke("cmd_skin_hub", { id: hesapId })) as SkinHub;
        toast("Kitaplığa kaydedildi.");
      }
      secili = kayitSecim(kayit);
      kaydedildi = true;
    },
    () => {
      if (!kaydedildi) {
        renderSkins(root);
        return;
      }
      // Editör sahneyi kapattı; ana sayfa sahnesini SIFIRDAN kur ve seçimi koru.
      // (Tekil örneği de yenile: eski döngü/renderer kalırsa karakter iki kez çizilir.)
      ciz(root);
      sahneKapat();
      sonPelerin = null; // yeni sahne pelerinsiz doğar; bilinen yol yeniden uygulanmalı
      sahneBaslat(root);
      sahnePelerin();
    void sahneKozmetik(false);
    },
  );
}

async function paftaCoz(veri: number[]): Promise<PikselPafta> {
  const blob = new Blob([new Uint8Array(veri)], { type: "image/png" });
  const url = URL.createObjectURL(blob);
  try {
    const img = await new Promise<HTMLImageElement>((res, rej) => {
      const i = new Image();
      i.onload = () => res(i);
      i.onerror = () => rej(new Error("Skin dosyası okunamadı."));
      i.src = url;
    });
    const c = document.createElement("canvas");
    c.width = 64;
    c.height = 64;
    const g = c.getContext("2d") as CanvasRenderingContext2D;
    g.imageSmoothingEnabled = false;
    // 64 pikselden büyük dosya (HD skin) kırpılmasın: 64 ızgarasına indir.
    // 64×32 eski pafta ise üst yarıda kalır (dikey esnetilmez).
    const kaynak = atlasHazirla(img);
    const eski = img.naturalHeight === 32;
    g.drawImage(kaynak, 0, 0, 64, eski ? 32 : 64);
    return new PikselPafta(new Uint8ClampedArray(g.getImageData(0, 0, 64, 64).data));
  } finally {
    URL.revokeObjectURL(url);
  }
}

async function dosyaBaytlari(yol: string): Promise<number[]> {
  const r = await fetch(fileSrc(yol));
  if (!r.ok) throw new Error("Skin dosyası okunamadı.");
  return Array.from(new Uint8Array(await r.arrayBuffer()));
}

/** Atlas 64 piksel ızgarasına göre okunur; dosya daha büyükse (HD skin)
 *  doğrudan çizmek yakınlaşıp sadece bir kareyi gösterir. Bu yüzden kaynak
 *  her zaman 64×64 (veya 64×32) ızgarasına indirgenir. */
function atlasHazirla(img: HTMLImageElement): CanvasImageSource {
  const w = img.naturalWidth || img.width;
  const h = img.naturalHeight || img.height;
  if (w === 64) return img;
  const c = document.createElement("canvas");
  c.width = 64;
  c.height = Math.max(1, Math.round((h / w) * 64));
  const g = c.getContext("2d");
  if (!g) return img;
  g.imageSmoothingEnabled = false;
  g.drawImage(img, 0, 0, c.width, c.height);
  return c;
}

function kartKarakterCiz(canvas: HTMLCanvasElement, yol: string, slim: boolean): void {
  const img = new Image();
  img.onload = () => {
    const g = canvas.getContext("2d");
    if (!g) return;
    kartCiz(g, atlasHazirla(img), slim);
  };
  img.src = fileSrc(yol);
}

/** Katalog küçük resmi: kozmetiğin oyunda GÖRÜNEN yüzünü çizer.
 *
 *  - Piksel tasarım (64×32) → keskin (nearest), 40×64 tuval.
 *  - HD fotoğraf → yumuşak küçültme ve 4× tuval çözünürlüğü; tuvalin
 *    `image-rendering` değeri `auto` olur. CSS `.skin-pelerin-tuval` kuralı
 *    `pixelated` olduğu için HD pelerin kartta mozaik gibi görünüyordu.
 *  - `tur === "kanat"` → elitra paneli (36,2 10×20) çizilir. Eskiden pelerin
 *    paneli (12,1) kesildiği için elitra kartları BOŞ görünüyordu.
 *
 *  KÖK NEDEN DÜZELTMESİ (2026-12-15): görsel doğrudan `asset.localhost`
 *  adresinden yüklenip canvasa çizilince `getImageData` (bölge seçimi için)
 *  "tainted canvas" SecurityError fırlatıyordu; hata `img.onload` içinde
 *  patladığı için kart HİÇ çizilmiyor, kullanıcıya BOŞ GRİ KUTU görünüyordu.
 *  Şimdi görsel `kapakYolu` ile aynı kökene (blob:) alınıyor — üç şeridin
 *  tamamı (Mojang "Pelerinlerin", "YIKIM Pelerinlerim", "YIKIM Elitralarım")
 *  bu yoldan geçtiği için üçü de birden düzeliyor.
 */
async function pelerinCiz(
  canvas: HTMLCanvasElement,
  yol: string,
  tur: "pelerin" | "kanat" = "pelerin",
  ad = "",
): Promise<void> {
  if (!yol) {
    // Dosya kaydı yok (pelerin indirilememiş): markalı yer tutucu.
    kapakYok(canvas, ad);
    return;
  }
  // AYNI KÖKENLİ adres: tuvali kirletmez → bölge okuması güvenli.
  const img = new Image();
  img.onload = () => {
    try {
      const g = canvas.getContext("2d");
      if (!g) return;
      const gw = img.naturalWidth || KOZ_G;
      const gh = img.naturalHeight || KOZ_Y;
      const hd = gw > KOZ_G || gh > KOZ_Y;
      // ÖNİZLEME = OYUN: kart her zaman oyunun ARKADAN gördüğü yüzü (dış
      // yüz) gösterir. Eskiden iç astar boş dış yüze düşülüyordu — bu, oyunda
      // BOŞ görünen pelerinde "dolu" bir kart göstermekti (kullanıcı şikayeti).
      // Elitrada panel sabittir.
      const b: KozBolge = disBolge(tur);
      // Ana bölge tamamen saydamsa kart BOŞ kalmasın: DOLU bir bölgeye düşer.
      // Okuma yine de başarısız olursa (tainted canvas) try/catch ana bölgeye
      // düşer — kart yine de çizilir, asla boş kalmaz.
      let secim: KozBolge | null = b;
      const atlas = kapakAtlas(img);
      if (atlas) secim = kapakBolgesi(atlas, tur, b);
      if (!secim) {
        // Hiçbir bölgede çizim yok: boş gri kutu DEĞİL, markalı yer tutucu.
        kapakYok(canvas, ad);
        return;
      }
      // HD'de tuval 4× çözünürlükte tutulur (kart genişliği ~64 px) → detay korunur.
      canvas.width = hd ? 160 : 40;
      canvas.height = hd ? 256 : 64;
      canvas.style.imageRendering = hd ? "auto" : "pixelated";
      g.imageSmoothingEnabled = hd;
      g.imageSmoothingQuality = "high";
      g.clearRect(0, 0, canvas.width, canvas.height);
      // En-boy korunur: pelerin paneli 10×16, elitra paneli 10×20.
      const olcek = Math.min(canvas.width / secim.w, canvas.height / secim.h);
      const dw = secim.w * olcek;
      const dh = secim.h * olcek;
      const ax = gw / KOZ_G;
      const ay = gh / KOZ_Y;
      g.drawImage(
        img,
        secim.x * ax,
        secim.y * ay,
        secim.w * ax,
        secim.h * ay,
        (canvas.width - dw) / 2,
        (canvas.height - dh) / 2,
        dw,
        dh,
      );
    } catch {
      // Herhangi bir okuma hatası: kartı BOŞ BIRAKMA, markalı yer tutucu çiz.
      kapakYok(canvas, ad);
    }
  };
  img.onerror = () => kapakYok(canvas, ad);
  img.src = await kapakYolu(fileSrc(yol));
}

function onaySor(baslik: string, govde: string, onayMetni: string): Promise<boolean> {
  return new Promise((coz) => {
    const { root, close } = openModal(`
      <h2>${baslik}</h2>
      <div class="sub" style="margin-bottom:16px">${govde}</div>
      <div style="display:flex; gap:10px; justify-content:flex-end">
        <button class="btn" id="on-vazgec">Vazgeç</button>
        <button class="btn primary" id="on-tamam">${onayMetni}</button>
      </div>`);
    let bitti = false;
    const tus = (e: KeyboardEvent) => {
      if (e.key === "Escape") bitir(false);
    };
    const bitir = (v: boolean) => {
      if (bitti) return;
      bitti = true;
      window.removeEventListener("keydown", tus);
      close();
      coz(v);
    };
    window.addEventListener("keydown", tus);
    root.querySelector("#on-vazgec")?.addEventListener("click", () => bitir(false));
    root.querySelector("#on-tamam")?.addEventListener("click", () => bitir(true));
    const arka = root.parentElement as HTMLElement | null;
    arka?.addEventListener("click", (e) => {
      if (e.target === arka) bitir(false);
    });
  });
}
