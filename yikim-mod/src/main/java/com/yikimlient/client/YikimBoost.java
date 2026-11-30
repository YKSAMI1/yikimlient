package com.yikimlient.client;

import java.util.function.Function;
import net.fabricmc.fabric.api.client.networking.v1.ClientPlayNetworking;
import net.fabricmc.fabric.api.networking.v1.PayloadTypeRegistry;
import net.minecraft.class_2960;
import net.minecraft.class_310;
import net.minecraft.class_8710;
import net.minecraft.class_9129;
import net.minecraft.class_9139;

/**
 * YIKIM Boost el sıkışması (protokol v2 — gizli anahtarlı).
 *
 * <p>YikimFFA sunucusu Velocity proxy arkasında; plugin mesajları Velocity
 * üzerinden geçer. Böylece mod, sunucunun yolladığı "gizli anahtarı" tanırsa
 * yanıt verir — tanımazsa sessiz kalır. Mesaj plugin kanalında geçtiği için
 * sohbette hiç görünmez.
 *
 * <pre>
 * yikimlient:dogrula   sunucu → mod   gizli anahtar (soru)
 * yikimlient:yanit     mod → sunucu  gizli-anahtar + "|" + sürüm (cevap)
 * yikimlient:bilgi     sunucu → mod  boost miktarı (opsiyonel, HUD bildirimi)
 * </pre>
 *
 * <p>Para/tab/intro mantığı burada YOKTUR; hepsi sunucu eklentisindedir.
 *
 * <p>Küçük harf + {@code namespace:path} (1.20.5+ kuralı) kullanılır.
 */
public final class YikimBoost {
    /**
     * GİZLİ ANAHTAR — kullanıcı atayacak.
     *
     * <p>Değiştirilmesi gereken tek yer burasıdır: sunucu eklentisindeki
     * ({@code plugins/YikimFFA/config.yml → boost.gizli-anahtar}) değerle
     * <b>birebir aynı</b> olmalıdır. Anahtarı bilmeyen bir mod/oyuncu sahte
     * "ben client'im" diyemez.
     *
     * <p>NOT: Bu anahtar log'a/sohbete YAZILMAZ.
     */
    public static final String GIZLI_ANAHTAR = "yikimffayklientyksaminekadarzoranahtardemi";

    /** Mod sürümü — cevabın sürüm kısmı. {@link YikimClient#MOD_VERSION}. */
    public static final String SURUM = YikimClient.MOD_VERSION;

    /** Kanal kimlikleri — hepsi küçük harf. */
    public static final class_8710.class_9154<Dogrulama> DOGRULA =
        new class_8710.class_9154<Dogrulama>(class_2960.method_60655("yikimlient", "dogrula"));
    public static final class_8710.class_9154<Yanit> YANIT =
        new class_8710.class_9154<Yanit>(class_2960.method_60655("yikimlient", "yanit"));
    public static final class_8710.class_9154<Bilgi> BILGI =
        new class_8710.class_9154<Bilgi>(class_2960.method_60655("yikimlient", "bilgi"));

    private YikimBoost() {
    }

    /** Yanıt denemesi için sayaca (tick başına 1 azalır). */
    private static int geriSayim;
    /** Kaç kez denendi (en çok 5). */
    private static int denemeSayisi;

    // ------------------------------------------------------------------ kurulum

    /** İstemci tarafı: payload türleri + alıcılar. YikimClient.onInitializeClient'tan çağrılır. */
    public static void clientInit() {
        registerTypes();
        try {
            // (1) SORU: sunucu gizli anahtarı yolladı.
            ClientPlayNetworking.registerGlobalReceiver(DOGRULA, (payload, ctx) -> {
                try {
                    final String gelen = payload.metin();
                    if (gelen == null) {
                        return;
                    }
                    // Eşleşmiyorsa HİÇBİR ŞEY yapma (sessiz kal).
                    if (!GIZLI_ANAHTAR.equals(gelen)) {
                        return;
                    }
                    denemeSayisi = 0;
                    cevabiGonder();
                }
                catch (Throwable ignored) {
                    // yanıt verilemez — sessiz
                }
            });
        }
        catch (Throwable problem) {
            YikimClient.LOGGER.warn("YIKIM Boost el sikismasi kurulamadi (oyun devam eder): {}", problem.toString());
        }
        try {
            // (2) OPSİYONEL BİLGİ: boost miktarı — HUD bildirimi olarak göster.
            //      Sunucu bunu zaten kendisi de gösterir; bu yüzden çift
            //      bildirim korkusu yoksa sessiz bir destek olarak kalır.
            ClientPlayNetworking.registerGlobalReceiver(BILGI, (payload, ctx) -> {
                try {
                    final String json = payload.metin();
                    if (json == null || json.isEmpty()) {
                        return;
                    }
                    final int ekOdul = YikimJson.number(json, "ek_odul", 0);
                    final String mesaj = YikimJson.string(json, "mesaj");
                    bilgiGoster(ekOdul, mesaj);
                }
                catch (Throwable ignored) {
                    // bozuk bilgi — sessiz
                }
            });
        }
        catch (Throwable problem) {
            YikimClient.LOGGER.warn("YIKIM Boost bilgi alicisi kurulamadi: {}", problem.toString());
        }
    }

    /** Payload türlerini kaydet (hem istemci hem sunucu çağırır — çift kayıt yutulur). */
    public static void registerTypes() {
        try {
            PayloadTypeRegistry.playS2C().register(DOGRULA, metinCodec(Dogrulama::new));
        }
        catch (Throwable ignored) {
            // zaten kayıtlı
        }
        try {
            PayloadTypeRegistry.playC2S().register(YANIT, metinCodec(Yanit::new));
        }
        catch (Throwable ignored) {
            // zaten kayıtlı
        }
        try {
            PayloadTypeRegistry.playS2C().register(BILGI, metinCodec(Bilgi::new));
        }
        catch (Throwable ignored) {
            // zaten kayıtlı
        }
    }

    // ------------------------------------------------------------------ bilgi

    /**
     * Cevabı gönderir. Sunucu yanıt kanalını (yikimlient:yanit) girish aninda
     * HENÜZ ilan etmemiş olabilir (Velocity/Paper zamanlaması) — o durumda
     * 1 saniye aralıklarla en çok 5 kez dener. Sessizce vazgeçer.
     */
    private static void cevabiGonder() {
        try {
            if (!ClientPlayNetworking.canSend(YANIT)) {
                if (denemeSayisi < 5) {
                    ++denemeSayisi;
                    geriSayim = 20; // ~1 saniye (tick başına 20 adım)
                }
                return;
            }
            ClientPlayNetworking.send(new Yanit(GIZLI_ANAHTAR + "|" + SURUM));
            geriSayim = 0;
            denemeSayisi = 0;
        }
        catch (Throwable ignored) {
            // kanal yok/hatalı — sessiz
        }
    }

    /** YikimClient.tick'ten çağrılır: bekleyen yanıt denemelerini sayar. */
    public static void tick() {
        try {
            final class_310 client = class_310.method_1551();
            final boolean oyunda = client != null && client.field_1724 != null;
            if (oyunda && !oyundaydi) {
                // v3: sunucu sormadan da ilan et (sunucu bu kanalı zaten dinliyor).
                oyundaydi = true;
                denemeSayisi = 0;
                cevabiGonder();
                yenidenSayac = 600; // ~30 sn
            }
            else if (!oyunda && oyundaydi) {
                oyundaydi = false;
            }
            if (geriSayim > 0) {
                --geriSayim;
                if (geriSayim == 0) {
                    cevabiGonder();
                }
                return;
            }
            if (oyundaydi && --yenidenSayac <= 0) {
                yenidenSayac = 600; // ~30 sn tekrar
                denemeSayisi = 0;
                cevabiGonder();
            }
        }
        catch (Throwable ignored) {
            // tick'te asla patlamayalım
        }
    }

    /** Dünyada mıyız (her tick'te bir kez kontrol edilir). */
    private static boolean oyundaydi;
    /** Yeniden ilan sayacı (tick). */
    private static int yenidenSayac;

    /** Boost bilgisini HUD bildirimi olarak göster (sık yazma, değiştiğinde bak). */
    private static void bilgiGoster(int ekOdul, String mesaj) {
        if (mesaj == null && ekOdul == 0) {
            return;
        }
        StringBuilder satir = new StringBuilder(96);
        if (ekOdul > 0) {
            satir.append("Yikim Boost: +").append(ekOdul);
            if (mesaj != null && !mesaj.isEmpty()) {
                satir.append(" — ").append(mesaj);
            }
        }
        else if (mesaj != null && !mesaj.isEmpty()) {
            satir.append("Yikim Boost: ").append(mesaj);
        }
        if (satir.length() == 0) {
            return;
        }
        YikimMetrics.notify(satir.toString());
    }

    /**
     * UTF-8 metin taşıyan codec — aynı sınıf farklı kanallarda kullanılır.
     *
     * <p>KRİTİK (v1.38.5): bu codec eskiden {@code readUtf/writeUtf} kullanıyordu.
     * Sunucu (Paper/Bukkit eklentisi) plugin mesajına <b>çıplak UTF-8 byte</b>
     * yazıyor ({@code anahtar.getBytes(UTF_8)}) — uzunluk öneki YOK. Biz varint
     * uzunluk okumaya çalışınca ilk byte'i veri sanıp
     * {@code DecoderException: custom_payload} hatası veriyor ve İSTEMCİ
     * DÜŞÜYORDU. Artık iki taraf da çıplak byte yazıp okuyor.
     */
    private static <T extends class_8710 & Metinli> class_9139<class_9129, T> metinCodec(Function<String, T> kurucu) {
        return new class_9139<class_9129, T>() {
            public T decode(class_9129 buf) {
                byte[] bayt = new byte[buf.readableBytes()];
                buf.readBytes(bayt);
                return kurucu.apply(new String(bayt, java.nio.charset.StandardCharsets.UTF_8));
            }

            public void encode(class_9129 buf, T payload) {
                buf.writeBytes(payload.metin().getBytes(java.nio.charset.StandardCharsets.UTF_8));
            }
        };
    }

    // ------------------------------------------------------------------ payload

    private interface Metinli {
        String metin();
    }

    /** S2C: sunucu → mod (gizli anahtar). */
    public static final class Dogrulama implements class_8710, Metinli {
        private final String metin;

        public Dogrulama(String metin) {
            this.metin = metin == null ? "" : metin;
        }

        public String metin() {
            return metin;
        }

        public class_8710.class_9154<? extends class_8710> method_56479() {
            return DOGRULA;
        }
    }

    /** C2S: mod → sunucu (gizli anahtar + "|" + sürüm). */
    public static final class Yanit implements class_8710, Metinli {
        private final String metin;

        public Yanit(String metin) {
            this.metin = metin == null ? "" : metin;
        }

        public String metin() {
            return metin;
        }

        public class_8710.class_9154<? extends class_8710> method_56479() {
            return YANIT;
        }
    }

    /** S2C: sunucu → mod (boost miktarı, opsiyonel). */
    public static final class Bilgi implements class_8710, Metinli {
        private final String metin;

        public Bilgi(String metin) {
            this.metin = metin == null ? "" : metin;
        }

        public String metin() {
            return metin;
        }

        public class_8710.class_9154<? extends class_8710> method_56479() {
            return BILGI;
        }
    }
}