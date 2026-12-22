# Privacy Policy

YIKIMLient is a free, open-source Minecraft launcher licensed under GPL-3.0.
This policy describes what data the launcher handles and where it goes.

## Summary

- We do **not** run analytics, tracking, advertising or telemetry.
- We do **not** collect or sell personal data.
- YIKIMLient has no backend account system of its own; there is no YIKIMLient
  user database.

## Data stored on your device

The launcher stores the following locally on your computer (in the app data
folder of your operating system):

- Launcher settings, theme and interface preferences.
- Game profiles (instances), mod pack selections and downloaded game/mod files.
- Microsoft/Minecraft account session tokens, stored encrypted on your device.
- Cached cosmetic previews and optional local skin/cape files.

You can remove this data at any time by deleting the YIKIMLient app data
folder or uninstalling the app.

## Network requests

YIKIMLient only contacts third-party services when needed for a feature you
use:

- **GitHub** (`github.com`, `api.github.com`, `objects.githubusercontent.com`)
  — release downloads, automatic updates (`latest.json`) and the online mod
  pool. Like any HTTP request, GitHub receives your IP address and a user
  agent.
- **Mojang / Microsoft** (`*.minecraft.net`, `*.mojang.com`, `login.live.com`,
  `*.xboxlive.com`) — Microsoft account login, Minecraft profile, game files
  and version metadata.
- **Modrinth** (`api.modrinth.com`, `cdn.modrinth.com`) — mod and mod pack
  search/download when you use that feature.
- **Discord** (`discord.com`) — only when you choose to link your Discord
  account for verification/cosmetics; handled by the bot/community services
  you interact with.
- **Minecraft servers** you connect to — standard game traffic.
- **Project website** (`yksami1.github.io/yikimlient/`, hosted by GitHub
  Pages) — static site, no cookies or analytics scripts.

These requests necessarily include your IP address and standard HTTP headers.
No additional identifying information is attached by YIKIMLient.

## Discord verification

If you voluntarily verify on the project's Discord server, the bot stores your
Discord user ID, linked Minecraft account name/UUID and the status of the
YIKM role so cosmetics can be enabled. Removing the role or unlinking stops
access; stored cosmetic designs remain in your account data and are not shown
without permission.

## Children's privacy

YIKIMLient does not knowingly collect personal information from anyone.

## Changes

Any change to this policy will be committed to this repository; the history is
public.

## Contact

For privacy questions or data removal requests, open an issue at
https://github.com/YKSAMI1/yikimlient/issues or contact the maintainer
(YKSAMI1) through GitHub.
