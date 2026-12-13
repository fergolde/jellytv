# JellyTV

> **Fork of [Native Jelly](https://github.com/sostk/native-jelly)** — the fast, unofficial Jellyfin
> client for LG webOS TVs. JellyTV keeps its engine and adds per-library top-level navigation,
> folder browsing for metadata-less libraries, and its own brand and app identity, so it installs
> side by side with the official app. Upstream work (player, interface, architecture) belongs to
> Native Jelly and, before it, to [PlxNative](https://github.com/GLinnik21/plx-native); see
> [credits](docs/credits.md).

![JellyTV logo](assets/logo.jpg)

A fast, unofficial **Jellyfin client for LG webOS TVs**, with its own tile and name. Its interface
is drawn natively on the TV's GPU, not in a web page, and video goes straight to the TV's own
hardware decoder.

## Features

- Sign in to your Jellyfin server; several users on one TV, each with their own picture
- Home, Continue Watching, Search, and **one pill per library** in the top strip
- Libraries without downloaded metadata (documentaries, home videos, concerts…) list and play:
  folder drill-down with unwatched counts, titles on every tile
- Plays files directly when the TV can decode them; your server converts the rest
- Audio the TV cannot decode (TrueHD, FLAC, LPCM) converted to Dolby Digital on the TV
- DTS and Dolby TrueHD sent unchanged to an AV receiver or soundbar —
  [lossless audio](docs/lossless-audio.md)
- Dolby Vision, HDR10, audio and subtitle track choice, styled subtitles, scrub previews, Up Next
- Search your server's subtitle providers from **Audio & Subtitles** on a title or **Subtitles**
  during playback. Search starts in your Jellyfin subtitle language, or English if you haven't set
  one. Change the language for an individual search. Choose **Use subtitle** when the app finds
  the downloaded track and can select it. If Jellyfin adds several tracks together, open the
  track list to see which ones you can use. For direct playback, pick a text subtitle such as SRT.
  Your account needs subtitle management permission and your server needs an enabled provider.
- On a movie’s details page, choose **+ Add to playlist** to pick a custom playlist or create one.
- Open **Playlists** in the main navigation to browse custom video playlists by cover. Select a
  playlist to see its titles in order, then highlight a poster for the year, runtime, rating,
  genres and synopsis supplied by Jellyfin. Press OK to open the individual title.
- Create and edit playlists on the TV. Hold OK on a movie or episode and choose **Add to
  playlist**. Inside a playlist, hold OK on a poster to remove that entry. Open **Edit
  playlist** to rename the playlist or reorder its entries.
- Type, Sort and Filter stay visible as you scroll through a library grid. Click a control
  with the pointer, or press Left from the first column to reach Filter. Down returns to the grid.
- **Red button**: focused item's detail in the library, Stats for nerds while playing
- English, Spanish, Belarusian and Russian

## Install

No root is needed. JellyTV uses its own app id (`com.sostk.nativejelly.jellytv`), so it installs
**beside** Native Jelly rather than over it. Install the `JellyTV` `.ipk` with Developer Mode and
[dev-manager-desktop](https://github.com/webosbrew/dev-manager-desktop), or sideload it with the
[Homebrew Channel](https://github.com/webosbrew/webos-homebrew-channel) file installer. Step by step,
including how to check the download: [docs/install-and-verify.md](docs/install-and-verify.md)
(written for the upstream package; the flow is the same, only the file name differs).

Upstream releases, catalogue listing and support links live in the
[original project](https://github.com/sostk/native-jelly) — **Native Jelly**, not this fork, is the
one in the official Homebrew Channel catalogue (open it, find **Native Jelly** and install;
updates come through the same entry):
[Website](https://sostk.github.io/native-jelly/) ·
[Latest release](https://github.com/sostk/native-jelly/releases/latest) ·
[Troubleshooting](docs/troubleshooting.md) · [Support on Ko-fi](https://ko-fi.com/swastikpoudel)

## Will it work on my TV?

JellyTV starts on **webOS 4.0 and newer** (same baseline as upstream). Video playback is verified
on an LG C1 (2021, webOS 6); on other models it is only known to start. If you try it on another
TV, please [tell us what happened](https://github.com/fergolde/jellytv/issues), whether it
worked or not. Current upstream limits are listed in each
[release note](https://github.com/sostk/native-jelly/releases/latest).

## Documentation

| | |
|---|---|
| [Install and verify](docs/install-and-verify.md) | Installing, updating, checking the download, Developer Mode |
| [Troubleshooting](docs/troubleshooting.md) | Common problems, and what to include in a report |
| [Lossless audio](docs/lossless-audio.md) | DTS and TrueHD to a receiver, and HBR on rooted TVs |
| [Privacy](PRIVACY.md) | What the app sends, and to whom (crash reports and analytics are opt-in) |
| [Building](docs/building.md) | Development environment, build and tests |
| [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) | How to contribute, and how to report a vulnerability |
| [Release notes](docs/release-notes/) | What changed in each version (upstream) |
| [Credits](docs/credits.md) | PlxNative, third-party components, licence and trademarks |

## Support

JellyTV is free and open source. If it is useful to you, you can support the upstream project
[on Ko-fi](https://ko-fi.com/swastikpoudel).

## Credits and licence

JellyTV is a fork of [Native Jelly](https://github.com/sostk/native-jelly) by sostk, itself built
on [PlxNative](https://github.com/GLinnik21/plx-native) by Gleb Linnik. It is licensed under
[GPL-3.0-or-later](LICENSE); third-party notices are in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md), and the full credits in
[docs/credits.md](docs/credits.md).

JellyTV is not affiliated with, endorsed by, or sponsored by Jellyfin, LG Electronics, the
PlxNative project, or the Native Jelly project.
