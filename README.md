<p align="center"><img src="crates/app/assets/brand/arke.svg" width="96" alt="ArkeRu logo"></p>

<h1 align="center">ArkeRu</h1>

<p align="center"><b>A file explorer for Windows that never freezes — a community fork of Arke.</b><br>
GPU-rendered, written in Rust, one small exe, with Russian-first localization and extra file tools.</p>

<p align="center"><a href="https://arke.page"><b>arke.page</b></a> · <a href="https://arke.page/docs">Guides</a></p>

<p align="center">
  <a href="https://github.com/tichdog/ArkeRu/releases"><img src="https://img.shields.io/github/v/release/tichdog/ArkeRu?label=version&color=c2410c" alt="Latest ArkeRu release"></a>
  <a href="https://github.com/tichdog/ArkeRu/stargazers"><img src="https://img.shields.io/github/stars/tichdog/ArkeRu?style=flat&label=stars&color=c2410c" alt="GitHub stars"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-c2410c" alt="Windows 10 and 11">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-c2410c" alt="AGPL-3.0"></a>
  <img src="https://img.shields.io/badge/status-community%20fork-c2410c" alt="Community fork of Arke">
</p>

<p align="center"><b>English</b> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.fr.md">Français</a> · <a href="README.ko.md">한국어</a></p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/assets/hero-dark.webp">
  <img src=".github/assets/hero.webp" alt="ArkeRu showing a folder with the preview pane and its context menu">
</picture>

> [!IMPORTANT]
> **ArkeRu is an unofficial community fork of [Arke](https://github.com/Koimsurai/Arke)**, maintained by [tichdog](https://github.com/tichdog). It is based on upstream Arke **0.15.2** and is a modified version of the original project.
>
> ArkeRu is not affiliated with or endorsed by Koimsurai. The Arke name and logo belong to the original author ([NOTICE](NOTICE), [TRADEMARK.md](TRADEMARK.md)). For official Arke downloads, documentation and support, use [Koimsurai/Arke](https://github.com/Koimsurai/Arke).

## About this fork

ArkeRu keeps the speed, architecture and upstream feature set of Arke, while adding functionality that is useful for everyday file work in Windows and improving the Russian interface. It is maintained as a long-lived fork of upstream Arke: upstream releases are merged regularly, and features that upstream now implements better are replaced by the upstream version instead of keeping a duplicate.

ArkeRu is aimed at Windows users who want:

- Russian localization and Russian plural forms as a first-class part of the UI;
- extra tools for checking, finding and organizing files without installing separate utilities;
- more control over the look of the file list and sidebar;
- a file manager that stays fast on slow drives, network shares and folders with tens of thousands of files.

## What is different from upstream Arke

| Area | What ArkeRu adds |
| --- | --- |
| **Search** | **Saved searches**: named queries stored in settings together with the folder they start in; run, rename or remove them from the Saved searches dialog. |
| **Duplicates** | **Find duplicates**: scans the current folder and its subfolders for files with the same name, size and content (SHA-256), with keep-one actions and hardlink awareness. |
| **Checksums** | **Checksums**: copy SHA-256, SHA-1 or MD5 for the selection, or verify a checksum file or a checksum list from the clipboard. |
| **Batch rename** | **Batch rename** with plain or regular-expression find and replace, formats and numbering, EXIF/ID3 dates, live preview and saved presets. |
| **Disk space** | **Disk space window**: a Filelight-style sunburst chart for a drive, with folders sorted by size and a folder table. |
| **Phones** | **Phone import**: copy photos and videos from a phone folder into `Pictures\Phone\year\month`, skipping files that are already imported. |
| **Tags** | A **Tags** column in Details view and tag names in the preview pane, on top of upstream's tags, bookmarks and `tag:` search. |
| **Integration API** | **Integration API 2.0**: folder and selection change events through `subscribe` / `unsubscribe` over `WM_COPYDATA`, in addition to upstream requests. |
| **Appearance** | Selectable file/folder icon sets (Arke, Windows 10, Windows 11, Linux), a Windows Explorer theme, custom window tint, smooth scrolling, small / medium / large favorite tiles, configurable date format and a command palette button in the title row. |
| **Grouping and shortcuts** | Date-sorted grouping by day (Today, Yesterday, ...), a configurable shortcut for the command palette and a quick workspace switcher. |
| **Remote connections** | Retries, timeouts, cached listings and resume for SFTP, WebDAV and FTP, richer network errors and Windows Explorer's handling of disconnected network drives. |
| **Localization** | Additional Russian translations and proper Russian plural forms across the interface. |

### Inherited from upstream 0.15.2

The current fork also includes the upstream 0.15.2 feature set: tags with colors and file metadata, workspaces, grouped favorites and the Shelf, custom commands in `Settings → Context menu`, separate tabs for each side of a split window, the redesigned welcome page, text size following Windows, font weight selection, system file icons, Git/Subversion/cloud status marks, hover details, archive work as administrator, SFTP servers with RSA keys, Slovak and Czech, and the upstream Integration API additions (`search`, `rename_text`). See [CHANGELOG.md](CHANGELOG.md) and [upstream releases](https://github.com/Koimsurai/Arke/releases) for details.

### Fork notes and compatibility

- **Settings migration:** older ArkeRu builds stored a separate `text_scale`; current builds use upstream's `text_size` and migrate the saved value automatically on load.
- **Custom commands:** the old fork's `%APPDATA%\Arke\commands.json` commands are retired in favour of upstream's custom commands in `Settings → Context menu`. Existing `commands.json` files are not read.
- **Upstream features win on overlap:** where upstream added the same or a better implementation (tags, workspaces, custom commands, text size), ArkeRu now uses upstream's implementation and keeps only its own additions on top.
- **Releases and signing:** fork builds are produced from this repository and are not covered by upstream's SignPath signing policy or Scoop package. Check [ArkeRu Releases](https://github.com/tichdog/ArkeRu/releases); if no build matches the latest `main`, build from source below.
- **Bug reports:** report fork-specific bugs in [tichdog/ArkeRu issues](https://github.com/tichdog/ArkeRu/issues). Report upstream-only bugs in [Koimsurai/Arke issues](https://github.com/Koimsurai/Arke/issues) after checking whether the problem also happens in upstream Arke.

## Download and build

### Download

Published builds for this fork are on [ArkeRu Releases](https://github.com/tichdog/ArkeRu/releases). Releases may lag behind the `main` branch; build from source if you want the newest fork changes.

The official upstream Arke installers and portable builds are available from [Koimsurai/Arke Releases](https://github.com/Koimsurai/Arke/releases). They do **not** contain ArkeRu's additional features.

### Build from source

You need Windows 10 (version 1809 or later) or Windows 11, the MSVC build tools and [rustup](https://rustup.rs/).

```bash
git clone https://github.com/tichdog/ArkeRu.git
cd ArkeRu
cargo build -p arke-app --release
target\release\arke.exe
```

On Windows you can also use the repository launch script, which builds the release exe, replaces a running copy and starts it with a visible window:

```powershell
powershell -ExecutionPolicy Bypass -File tools\run-arke.ps1 -Profile release
```

Run the test suite with:

```bash
cargo nextest run --workspace
```

See [CONTRIBUTING.md](CONTRIBUTING.md), [docs/architecture.md](docs/architecture.md) and [docs/features.md](docs/features.md) for the project conventions, architecture and the full feature list (the last section of `docs/features.md` lists the fork additions).

## Upstream features

ArkeRu inherits the upstream file explorer:

- **Responsive by design:** listing, sorting, thumbnails, search and file operations run off the UI thread, so an offline network share or a folder with 100,000 files doesn't stop you from scrolling, typing or switching tabs.
- **Fast file operations:** copies run several files at once, a folder goes to the Recycle Bin in one step, and jobs can be paused, undone and redone.
- **Instant local search:** a file name index of local drives that is current as soon as you open it, with filters for type, size and date and content search ([search syntax](docs/search.md)).
- **Many folders at once:** tabs in a vertical sidebar, workspaces, and two panes that browse in sync or compare their contents.
- **Views:** Details, List, Icons, Columns and Photos; each folder remembers its view, sorting, grouping and columns.
- **Places:** network shares, OneDrive status, phones, SFTP, WebDAV, FTP (experimental), and zip, 7z, tar and RAR archives.
- **Integration with Windows:** optionally opens folders instead of File Explorer, and scripts and launchers can talk to it ([integration API](docs/integration.md)).
- **Keyboard and screen readers:** every command can be reached from the keyboard, shortcuts can be changed ([keyboard guide](docs/keyboard.md)), and the interface works with Windows screen readers.

[All features](docs/features.md) · [Questions and known limitations](docs/faq.md) · [All documentation](docs/README.md) · [Changelog](CHANGELOG.md) · [Upstream benchmarks](docs/benchmarks.md)

## FAQ

<details>
<summary><b>Is ArkeRu the same as Arke?</b></summary>

No. ArkeRu is a modified community fork based on Arke. It follows upstream releases and adds features listed above, but it is not the official Arke project and is not supported by Koimsurai.
</details>

<details>
<summary><b>Will my settings from older fork builds be kept?</b></summary>

Yes. Settings stored in `%APPDATA%\Arke\settings.json` are read with upstream's migrations, plus the fork's `text_scale` to `text_size` migration. The old `commands.json` custom-command file is no longer used; use `Settings → Context menu` instead.
</details>

<details>
<summary><b>Does AGPL affect me if I just use it, at home or at work?</b></summary>

No. The AGPL only adds obligations when you distribute a modified version (or offer it over a network); using it, including inside a company, carries none. If you publish a modified build, follow [NOTICE](NOTICE), [TRADEMARK.md](TRADEMARK.md) and [LICENSE](LICENSE).
</details>

<details>
<summary><b>Why does SmartScreen or my antivirus warn about the exe?</b></summary>

Fork builds are not code-signed, so SmartScreen may ask for confirmation the first time you run a new build. Build from source yourself or use a release from this repository's [Releases](https://github.com/tichdog/ArkeRu/releases).
</details>

<details>
<summary><b>Does it collect telemetry?</b></summary>

No. ArkeRu inherits upstream's privacy approach: it does not collect or send data about you or your files. It accesses the network only for update checks, downloads and the network locations you open yourself ([details](docs/system-changes.md#network-access)).
</details>

## Feedback

For fork bugs and feature requests, open an issue in [tichdog/ArkeRu](https://github.com/tichdog/ArkeRu/issues). If ArkeRu won't start, the log is `%LOCALAPPDATA%\Arke\arke.log`.

For bugs that are present in upstream Arke as well, report them to [Koimsurai/Arke](https://github.com/Koimsurai/Arke/issues). Please mention that you are using ArkeRu and which fork version you are on.

## Privacy

ArkeRu does not collect or send any data about you or your files. It goes online only to check for updates (when enabled), to download an update, and to reach the network locations you open yourself ([network access details](docs/system-changes.md#network-access)).

## Acknowledgements

ArkeRu would not exist without **Arke**, created and maintained by [Koimsurai](https://github.com/Koimsurai). Thanks to Koimsurai and all upstream contributors.

Arke is built on [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui), the UI framework of the Zed editor. The search syntax follows [Everything](https://www.voidtools.com/), the look owes a lot to the [Files](https://files.community/) app, and the tab sidebar is a nod to the Arc browser. Thanks to the [LINUX DO](https://linux.do) community.

## License

[AGPL-3.0](LICENSE). Third-party notices are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), and the dependencies' license texts are in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).

ArkeRu is a modified version of Arke. The original copyright notice is kept; modifications for this fork are maintained by [tichdog](https://github.com/tichdog). ArkeRu has been modified from upstream Arke since 2026-11-08; this README describes the fork as of 2026-12-25.

See [NOTICE](NOTICE) and [TRADEMARK.md](TRADEMARK.md) for the attribution, origin and name/logo terms.

Copyright © 2026 Koimsurai (original Arke; [NOTICE](NOTICE)).
