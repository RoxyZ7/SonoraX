<div align="center">

<img src="./.github/readme-icon.svg" alt="" width="60" height="60">

<h1>SonoraX</h1>

<p align="center">
  <a href="https://sonorahq.org/changelog">Changelog</a>
  ·
  <a href="https://sonorahq.org/docs">Docs</a>
  ·
  <a href="https://sonorahq.org/docs/roadmap">Roadmap</a>
  ·
  <a href="https://sonorahq.org/faq">FAQ</a>
</p>

[![Build](https://img.shields.io/github/actions/workflow/status/RoxyZ7/SonoraX/release.yml?style=flat-square&label=build)](https://github.com/RoxyZ7/SonoraX/actions/workflows/release.yml)
[![License](https://img.shields.io/github/license/RoxyZ7/SonoraX?style=flat-square&label=license&cacheSeconds=3600)](./COPYING)

### A Thai-localized fork of Sonora

Stream from your favorite services and play local files — all in one **native** app.
SonoraX is an unofficial community fork with its own public source, Windows, Linux and macOS releases, and automatic updates from this repository.
</div>

<div align="center">
    <table>
      <tr>
        <td colspan="2">
          <img width="1660" height="1030" alt="Fullscreen lyrics of The Emptiness Machine" src="./.github/screenshots/now-playing.png" />
        </td>
      </tr>
      <tr>
        <td width="50%">
          <img width="1660" height="1030" alt="The Eternal Blue album with the queue open" src="./.github/screenshots/album.png" />
        </td>
        <td width="50%">
          <img width="1660" height="1030" alt="The Kinokoteikoku artist page with romanized lyrics" src="./.github/screenshots/artist.png" />
        </td>
      </tr>
      <tr>
        <td colspan="2">
          <img src="./.github/screenshots/constellation.png" alt="SonoraX Constellation lyrics with glowing stars and album-colored lighting" width="1556" />
        </td>
      </tr>
    </table>
</div>
<div align="center">
    <sub>
      Adaptive themes are optional. Everything is (or will be) customizable.
    </sub>
</div>

> [!IMPORTANT]
> **SonoraX is not a piracy tool.**
>
> SonoraX is not a platform for obtaining or sharing copyrighted material. We will not implement any functions that can be used to export decrypted streams, DRM licenses, content keys, or to convert protected streams into media files.
>
> SonoraX is not designed to circumvent subscriptions or other restrictions put in place by music streaming platforms. If the service demands that you have a valid subscription in order to play back their tracks, so will SonoraX.
>
> Features aimed at ripping, downloading, distributing, or gaining access to protected streaming content are out of scope for the project.

## Installation

SonoraX is based on [Sonora](https://github.com/sonorahq/sonora), an open-source music player. Please see the upstream project for its original contributors and documentation.

## Download

All SonoraX installers and builds are published on [SonoraX Releases](https://github.com/RoxyZ7/SonoraX/releases/latest). SonoraX checks for a newer release at startup and installs it automatically on supported self-updating installs. If an update is published while SonoraX is running, it shows an update notice.

### Windows

Download and run `SonoraX-Setup.exe` (or `SonoraX-Setup-arm64.exe` on Windows on ARM). Portable executables are also available for both architectures.

### macOS

Download the macOS disk image from [SonoraX Releases](https://github.com/RoxyZ7/SonoraX/releases/latest), open it and move SonoraX to Applications.

### Linux

Download the AppImage or Flatpak bundle for your architecture. Make an AppImage executable before running it:

```sh
chmod +x SonoraX-*.AppImage
./SonoraX-*.AppImage
```

### Nightly

Preview builds for Windows, Linux and macOS are published at [SonoraX Nightly](https://github.com/RoxyZ7/SonoraX/releases/tag/nightly-build). Nightly builds update from the nightly channel.
## Community

Feel free to join our [Discord](https://discord.gg/a8N8Tx23rV) server and [Matrix](https://matrix.to/#/#sonora:nolight.dev) space.
Discord is the primary one, but we do have a Matrix bridge.

## Translations

<!-- i18n:start -->

| Language | Translated | Coverage |
| --- | --- | --- |
| English (`en-US`) | 1543/1543 | 100% |
| Deutsch (`de`) | 1426/1543 | 92% |
| Español (`es`) | 1459/1543 | 95% |
| Català (`ca`) | 1459/1543 | 95% |
| Français (`fr`) | 1426/1543 | 92% |
| Italiano (`it`) | 1426/1543 | 92% |
| Bahasa Indonesia (`id`) | 1480/1543 | 96% |
| 日本語 (`ja`) | 1426/1543 | 92% |
| 한국어 (`ko`) | 1505/1543 | 98% |
| Русский (`ru`) | 1428/1543 | 93% |
| Українська (`uk`) | 1426/1543 | 92% |
| Polski (`pl`) | 1426/1543 | 92% |
| Čeština (`cs`) | 1501/1543 | 97% |
| Português (Brasil) (`pt-BR`) | 1426/1543 | 92% |
| Português (Portugal) (`pt-PT`) | 1426/1543 | 92% |
| 简体中文 (`zh-CN`) | 1426/1543 | 92% |
| Türkçe (`tr`) | 1426/1543 | 92% |
| Shqip (`sq`) | 1426/1543 | 92% |
| ภาษาไทย (`th`) | 1543/1543 | 100% |
| Tiếng Việt (`vi`) | 1426/1543 | 92% |
| فارسی (`fa`) | 1434/1543 | 93% |

<!-- i18n:end -->

## Star History

<a href="https://www.star-history.com/?repos=roxyz7%2Fsonorax&type=date&logscale=&legend=top-left">
 <picture>
   <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=roxyz7/sonorax&type=date&theme=dark&logscale&legend=top-left" />
   <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/chart?repos=roxyz7/sonorax&type=date&logscale&legend=top-left" />
   <img alt="Star History Chart" src="https://api.star-history.com/chart?repos=roxyz7/sonorax&type=date&logscale&legend=top-left" />
 </picture>
</a>

## Credits

SonoraX is built on Sonora and uses the help of some incredible open-source projects, including:

- [Zed](https://github.com/zed-industries/zed) — a wonderful editor (~~ab~~)used by all core team members. Conveniently provides `gpui` — their native Rust rendering stack.
- [yt-dlp](https://github.com/yt-dlp/yt-dlp) — certain YouTube ideas implemented in [ytmusic-rs](https://github.com/sonorahq/ytmusic-rs) :)

## Code signing policy

GitHub Actions builds the SonoraX Windows executables and installers without Authenticode
signatures. The macOS app uses an ad hoc signature when no Developer ID certificate is configured. Each GitHub release includes
`SHA256SUMS` so you can verify downloaded files.

What Sonora sends over the network, and to whom, is described in the
[privacy policy](docs/PRIVACY.md).

## License

Copyright (C) 2026 Sonora Contributors.

SonoraX is free software, released under the [GNU General Public License version
3 or later](COPYING).

SonoraX is an unofficial client and is not affiliated with, endorsed by, or
sponsored by Spotify AB.

The binary also embeds the [Inter](https://github.com/rsms/inter) typeface (SIL
Open Font License 1.1) and four interchangeable icon sets:
[Lucide](https://lucide.dev) (ISC), [Iconoir](https://iconoir.com) (MIT),
[Remix Icon](https://remixicon.com) 4.8.0 (Apache 2.0) and the
[Solar](https://www.figma.com/community/file/1166831539721848736) Linear set
(CC BY 4.0, by 480 Design). Each pack keeps its licence beside its files in
`assets/icons`. [`docs/THIRD-PARTY.md`](docs/THIRD-PARTY.md) lists every bundled dependency.
