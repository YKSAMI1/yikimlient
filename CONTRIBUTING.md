# Katkı Rehberi / Contributing Guide

## Türkçe

YIKIMLient'a ilgi gösterdiğin için teşekkürler! Hata bildirimleri, öneriler ve
pull request'ler memnuniyetle kabul edilir. Katılmadan önce lütfen
[Davranış Kuralları](CODE_OF_CONDUCT.md) dosyasını okuyun.

### Hata bildirimi ve öneriler

- Hata için [Issues](https://github.com/YKsami1/yikimlient/issues) üzerinden
  hata şablonunu kullanın.
- Öneriler için fikir/öneri şablonunu kullanın veya Discord topluluğunda
  ([discord.gg/3zTCpMzeNq](https://discord.gg/3zTCpMzeNq)) yazın.
- Hata bildirirken launcher sürümünü, işletim sistemini ve mümkünse log
  parçasını ekleyin.
- Güvenlik açıkları için lütfen **herkese açık issue açmayın**;
  [SECURITY.md](SECURITY.md) dosyasındaki yolu izleyin.

### Kod katkısı

1. Depoyu forklayın ve değişiklikleriniz için yeni bir dal açın.
2. Değişikliği ilgili modülde küçük ve odaklı tutun; ilgisiz yeniden
   düzenlemelerden kaçının.
3. Göndermeden önce kontrolleri çalıştırın:
   - `npm run check` (arayüz tip/derleme kontrolü)
   - `cargo test --lib` (Rust çekirdek testleri; `src-tauri` altında)
4. Yeni özellikleri README'ye veya ilgili dokümana ekleyin.
5. Pull request açıklamasında neyi neden değiştirdiğinizi ve nasıl test
   ettiğinizi kısaca yazın.

### Bilinmesi gerekenler

- Gizli bilgi, API anahtarı, token veya büyük ikili dosya eklemeyin.
- Launcher çekirdeği Tauri 2 + Rust, arayüzü TypeScript + Vite ile yazılmıştır.
- Değişiklikler bakımcı tarafından incelenir; her katkı GPL-3.0 lisansı
  kapsamında projeye katılır.
- İletişim dili Türkçe veya İngilizce olabilir.

---

## English

Thanks for your interest in YIKIMLient! Bug reports, suggestions, and pull
requests are welcome. Before participating, please read the
[Code of Conduct](CODE_OF_CONDUCT.md).

### Bug reports and suggestions

- For bugs, use the bug report template via
  [Issues](https://github.com/YKsami1/yikimlient/issues).
- For suggestions, use the feature request template or write in the Discord
  community ([discord.gg/3zTCpMzeNq](https://discord.gg/3zTCpMzeNq)).
- When reporting a bug, include the launcher version, operating system, and if
  possible the relevant log excerpt.
- For security vulnerabilities, please **do not open a public issue**; follow
  the process described in [SECURITY.md](SECURITY.md).

### Code contributions

1. Fork the repository and create a new branch for your changes.
2. Keep changes small and focused in the relevant module; avoid unrelated
   refactoring.
3. Run the checks before submitting:
   - `npm run check` (frontend type/build check)
   - `cargo test --lib` (Rust core tests; under `src-tauri`)
4. Document new features in the README or the relevant doc.
5. In the pull request description, briefly explain what you changed, why, and
   how you tested it.

### Good to know

- Do not add secrets, API keys, tokens, or large binary files.
- The launcher core is written in Tauri 2 + Rust, and the UI in TypeScript +
  Vite.
- Changes are reviewed by the maintainer; every contribution is added to the
  project under the GPL-3.0 license.
- Communication can be in Turkish or English.
