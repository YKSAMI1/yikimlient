# Contributing Guide

> Türkçe: [CONTRIBUTING.md](CONTRIBUTING.md)

Thanks for your interest in YIKIMLient! Bug reports, suggestions, and pull
requests are welcome. Before participating, please read the
[Code of Conduct](CODE_OF_CONDUCT.en.md).

## Bug reports and suggestions

- For bugs, use the bug report template via
  [Issues](https://github.com/YKsami1/yikimlient/issues).
- For suggestions, use the feature request template or write in the Discord
  community ([discord.gg/3zTCpMzeNq](https://discord.gg/3zTCpMzeNq)).
- When reporting a bug, include the launcher version, operating system, and if
  possible the relevant log excerpt.
- For security vulnerabilities, please **do not open a public issue**; follow
  the process described in [SECURITY.en.md](SECURITY.en.md).

## Code contributions

1. Fork the repository and create a new branch for your changes.
2. Keep changes small and focused in the relevant module; avoid unrelated
   refactoring.
3. Run the checks before submitting:
   - `npm run check` (frontend type/build check)
   - `cargo test --lib` (Rust core tests; under `src-tauri`)
4. Document new features in the README or the relevant doc.
5. In the pull request description, briefly explain what you changed, why, and
   how you tested it.

## Good to know

- Do not add secrets, API keys, tokens, or large binary files.
- The launcher core is written in Tauri 2 + Rust, and the UI in TypeScript +
  Vite.
- Changes are reviewed by the maintainer; every contribution is added to the
  project under the GPL-3.0 license.
- Communication can be in Turkish or English.
