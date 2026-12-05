package com.yikimlient.client.mixin;

import com.yikimlient.client.YikimAdapter;
import com.yikimlient.client.YikimKeys;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.Locale;
import net.minecraft.class_11908;
import net.minecraft.class_310;
import net.minecraft.class_437;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Sağ Shift'i lobi ve diğer arayüzlerde yakalar.
 *
 *  KURALLAR (kullanıcı şikayetlerine göre):
 *  1) Sohbet/yazı ekranı açıkken menü AÇILMAZ (T ile yazarken Shift basmak
 *     menüyü çağırıyordu).
 *  2) Menü zaten açıksa (OneConfig/YIKIM paneli) tekrar açma — çift tetik
 *     "önce bir menü, sonra diğeri, sonra kapanıyor" gibi davranıyordu.
 *  3) OneConfig (YIKIM Plus) kendi Sağ Shift eşlemesine sahipse TUŞU ONA
 *     BIRAKIRIZ: iki ayrı yüz aynı tuşa bastığı için iki menü açılıyordu.
 *     OneConfig yoksa (eski/yeni kurulumlar) kendi panelimiz açılır. */
@Mixin(class_437.class)
public abstract class GlobalMenuMixin {
    /** Aynı tuşa iki yüzün birden bastığını engellemek için kısa koruma. */
    private static long yikim$sonTetik = 0L;
    private static final long YIKIM$KORUMA_MS = 300L;

    @Inject(method = "method_25404", at = @At("HEAD"), cancellable = true)
    private void yikim$openPanel(class_11908 key, CallbackInfoReturnable<Boolean> cir) {
        if (key.comp_4795() != YikimKeys.MENU_TUS) {
            return;
        }
        long simdi = System.currentTimeMillis();
        if (simdi - yikim$sonTetik < YIKIM$KORUMA_MS) {
            // Aynı basışın ikinci yüzü (OneConfig + YIKIM aynı anda açıyordu).
            cir.setReturnValue(true);
            return;
        }
        class_310 client = class_310.method_1551();
        if (client == null || client.field_1755 == null) {
            return;
        }
        // 1) Sohbet/kitap/işaret ekranında Shift menü AÇMAZ.
        if (metinYaziliyor(client.field_1755)) {
            return;
        }
        // 2) Menü zaten açıkken tekrar açma (aç/kapa döngüsünü bozmasın).
        if (isOneConfigScreen(client.field_1755) || YikimAdapter.panelEkrani(client)) {
            return;
        }
        // 3) OneConfig kendi tuşunu yönetiyorsa ona bırak.
        if (oneConfigHazir()) {
            return;
        }
        yikim$sonTetik = simdi;
        YikimKeys.menuyuCalistir(client);
        cir.setReturnValue(true);
    }

    /** OneConfig (YIKIM Plus arayüzü) yüklü mü? Yüklüyse Sağ Shift onun. */
    private static boolean oneConfigHazir() {
        try {
            Class.forName("com.yikimlient.yikimplus.client.gui.YikimPlusOneConfigIntegration");
            return true;
        } catch (Throwable yok) {
            return false;
        }
    }

    /** Ekranda yazı yazılıyor mu? (sohbet, işaret, komut bloğu, odaklı kutu) */
    private static boolean metinYaziliyor(class_437 screen) {
        if (screen == null) {
            return false;
        }
        String ad = screen.getClass().getName().toLowerCase(Locale.ROOT);
        // Intermediary (modun derlendiği harita): ChatScreen = class_408,
        // işaret düzenleme = class_4081/class_4082, komut bloğu = class_467.
        // Mojang adları da (mojmap ile çalışan ortamlar için) korunur.
        if (ad.contains("chat") || ad.contains("signedit") || ad.contains("commandblock")
                || ad.contains("bookedit") || ad.contains("structure")
                || ad.contains("class_408") || ad.contains("class_467") || ad.contains("class_490")) {
            return true;
        }
        // Odaklı metin kutusu olan ekranlar (ör. özel isim ekranları).
        Class<?> tur = screen.getClass();
        for (int kedi = 0; tur != null && kedi < 4; kedi++) {
            for (Field alan : tur.getDeclaredFields()) {
                String alanAd = alan.getName().toLowerCase(Locale.ROOT);
                if (!alanAd.contains("edit") && !alanAd.contains("input") && !alanAd.contains("field_")) {
                    continue;
                }
                try {
                    alan.setAccessible(true);
                    Object deger = alan.get(screen);
                    if (deger == null || !deger.getClass().getName().contains("EditBox")) {
                        continue;
                    }
                    for (Method m : deger.getClass().getMethods()) {
                        if (m.getName().equals("isFocused") && m.getParameterCount() == 0) {
                            Object sonuc = m.invoke(deger);
                            if (sonuc instanceof Boolean && (Boolean) sonuc) {
                                return true;
                            }
                        }
                    }
                } catch (Throwable ignored) {
                    // alan okunamazsa sessizce geç
                }
            }
            tur = tur.getSuperclass();
        }
        return false;
    }

    private static boolean isOneConfigScreen(class_437 screen) {
        try {
            Class<?> ui = Class.forName("org.polyfrost.oneconfig.api.ui.v1.OneConfigUI");
            Method method = ui.getMethod("isOneConfigScreen", class_437.class);
            Object owner = java.lang.reflect.Modifier.isStatic(method.getModifiers()) ? null : ui.getField("INSTANCE").get(null);
            return (Boolean) method.invoke(owner, screen);
        } catch (Throwable ignored) {
            return false;
        }
    }
}