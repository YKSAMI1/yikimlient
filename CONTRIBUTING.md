# Katkı Rehberi

> English: [CONTRIBUTING.en.md](CONTRIBUTING.en.md)

YIKIMLient'a ilgi gösterdiğin için teşekkürler! Hata bildirimleri, öneriler ve
pull request'ler memnuniyetle kabul edilir. Katılmadan önce lütfen
[Davranış Kuralları](CODE_OF_CONDUCT.md) dosyasını okuyun.

## Hata bildirimi ve öneriler

- Hata için [Issues](https://github.com/YKsami1/yikimlient/issues) üzerinden
  hata şablonunu kullanın.
- Öneriler için fikir/öneri şablonunu kullanın veya Discord topluluğunda
  ([discord.gg/3zTCpMzeNq](https://discord.gg/3zTCpMzeNq)) yazın.
- Hata bildirirken launcher sürümünü, işletim sistemini ve mümkünse log
  parçasını ekleyin.
- Güvenlik açıkları için lütfen **herkese açık issue açmayın**;
  [SECURITY.md](SECURITY.md) dosyasındaki yolu izleyin.

## Kod katkısı

1. Depoyu forklayın ve değişiklikleriniz için yeni bir dal açın.
2. Değişikliği ilgili modülde küçük ve odaklı tutun; ilgisiz yeniden
   düzenlemelerden kaçının.
3. Göndermeden önce kontrolleri çalıştırın:
   - `npm run check` (arayüz tip/derleme kontrolü)
   - `cargo test --lib` (Rust çekirdek testleri; `src-tauri` altında)
4. Yeni özellikleri README'ye veya ilgili dokümana ekleyin.
5. Pull request açıklamasında neyi neden değiştirdiğinizi ve nasıl test
   ettiğinizi kısaca yazın.

## Bilinmesi gerekenler

- Gizli bilgi, API anahtarı, token veya büyük ikili dosya eklemeyin.
- Launcher çekirdeği Tauri 2 + Rust, arayüzü TypeScript + Vite ile yazılmıştır.
- Değişiklikler bakımcı tarafından incelenir; her katkı GPL-3.0 lisansı
  kapsamında projeye katılır.
- İletişim dili Türkçe veya İngilizce olabilir.
