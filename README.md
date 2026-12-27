<div align="center">

<img src="docs/assets/logo.png" width="72" height="72" alt="Vaultpack logo">

# Vaultpack

**Pack your files, browser profiles, Wi-Fi networks and program list into one archive.<br>Restore them to the right places after you reinstall Windows.**

[![Download](https://img.shields.io/github/v/release/Klobay/Vaultpack?label=download&color=ffc21a)](https://github.com/Klobay/Vaultpack/releases/latest)
![Windows 10/11 x64](https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-1f1f22)
![Rust](https://img.shields.io/badge/built%20with-Rust-1f1f22)
![License: MIT](https://img.shields.io/badge/license-MIT-1f1f22)

[Download](https://github.com/Klobay/Vaultpack/releases/latest) · [Website](https://vaultpack.netlify.app/) · [Build from source](#build-from-source)

<br>

<img src="docs/assets/app-backup.png" width="820" alt="Vaultpack Backup page with three selected folders, a storage bar and the Start backup button">

</div>

## Why Vaultpack

Reinstalling Windows means hunting down your documents, re-adding Wi-Fi passwords, signing back into browsers and remembering which programs you had. Vaultpack gathers all of that into a single `.vpk` file. On the fresh install you open that file, choose what to bring back, and Vaultpack puts every file where it belongs, even if your user name changed.

- **One file.** Everything lands in one `.vpk` archive you can keep on a USB drive or in the cloud.
- **Verified.** Each file is hashed when it is packed and checked again when it is restored.
- **Optional encryption.** Add a password and the contents and file names are encrypted. Leave it empty and nothing is.
- **Native and fast.** A single Rust executable with no runtime to install. Big backups stream in chunks and never load into memory.

## How it works

| 1. Pick | 2. Pack | 3. Restore |
|---|---|---|
| Drop files and folders on the window, then switch on browser profiles, Wi-Fi networks or installed programs. | Choose a compression level and an optional password. Vaultpack writes the archive and verifies it before it is renamed into place. | On the new PC, open the `.vpk`, tick what you want back, pick where it goes, and restore. Every file is hash-checked. |

<table>
  <tr>
    <td><img src="docs/assets/app-backup.png" alt="English Version, Dark Mode"></td>
    <td><img src="docs/assets/app-arabic.png" alt="Arabic Version, Light Mode"></td>
  </tr>
  <tr>
    <td align="center"><sub>English Version, Dark Mode</sub></td>
    <td align="center"><sub>Arabic Version, Light Mode</sub></td>
  </tr>
</table>

## Features

### Backup
- Drag and drop, or add files and folders with the native pickers
- Live total size, file count and a storage bar showing each item's share
- No output folder to set up: you pick where to save when you start, and the dialog opens in the folder you used last
- Checks before writing: warns when the chosen drive looks too small, and notes when the archive goes on the same drive as your files
- Locked files are read through Volume Shadow Copy when running as administrator
- Reusable profiles: save a selection and load it next time
- Written to a temporary file and renamed only after verification passes, so a failed backup never leaves a broken archive

### Extras
| Preset | What it saves | On restore |
|---|---|---|
| **Browser profiles** | Chrome, Edge, Brave, Vivaldi, Opera, Opera GX, Firefox and Zen: bookmarks, preferences, extensions and history. You choose which profiles. | Copied back into the original profile folders |
| **Wi-Fi networks** | Every saved network with its key, using `netsh wlan export` | Re-added with `netsh wlan add profile` |
| **Installed programs** | Registry uninstall entries matched against `winget` | Matched programs reinstall through `winget`; the rest go to a list you can export |

> [!NOTE]
> Chromium saved passwords and cookies only decrypt on the original Windows account. Wi-Fi keys are stored as plain text inside the archive, so set a password when you include them.

### Restore
- Recent archives: the ones you made or opened lately, one click to reopen
- Archive tree with tri-state checkboxes, sizes, search, select all, deselect all and invert
- Paths such as `%USERPROFILE%` and `%APPDATA%` resolve for the current user automatically
- Restore to the original paths or to another folder
- When a file already exists: keep both, overwrite, skip, or overwrite only if older
- Timestamps, attributes and empty folders are restored
- Protected locations are detected, with a one-click relaunch as administrator
- A summary of restored, skipped and failed files, with an exportable log

### Interface
- Frameless window with dark, light and system themes
- English and Arabic, with a fully mirrored right-to-left layout
- Progress screen with speed, time left, file count, pause and cancel; all work runs off the UI thread
- Updates itself: checks GitHub releases at start (can be turned off in Settings), downloads and verifies the new version, then restarts into it

## What's new in 1.4.0

- A brighter, more vivid yellow across the app, the logo and the icon
- New Backup layout: once you add something, the drop area shrinks to a slim strip and your selection gets the middle of the window with full paths. Browser profiles, Wi-Fi and installed programs are now three tiles
- "Save to" is gone. The save dialog remembers your last folder, and free space is checked on the drive you actually pick
- Recent archives on the Restore page
- Wide windows keep the content centred instead of stretching it
- Wi-Fi without administrator rights now asks whether to relaunch as administrator or back up without Wi-Fi, instead of doing nothing
- Relaunching as administrator keeps your selection, the open archive and the page you were on
- Profiles, the log and the program list now say so when they cannot be saved or loaded
- More of the Arabic interface is translated, including progress steps, with correct Arabic plurals for item and file counts

## Download

Get the latest release from the [Releases page](https://github.com/Klobay/Vaultpack/releases/latest):

| File | Use it when |
|---|---|
| `Vaultpack-Setup.exe` | You want a Start menu entry and `.vpk` files that open with a double-click |
| `Vaultpack-Portable.exe` | You want a single executable with nothing to install |

Requires Windows 10 or 11, 64-bit.

## The `.vpk` format

| Part | Details |
|---|---|
| Layout | Magic bytes and version, header, chunked data, manifest, footer index |
| Chunking | Files are streamed in 4 MiB chunks |
| Compression | zstd, with Fast, Default and Maximum levels |
| Integrity | BLAKE3 hash for every file |
| Encryption | Optional. Argon2id key derivation and XChaCha20-Poly1305 per chunk. The manifest is encrypted too, so file names stay hidden. |
| Manifest | Original path, type (file, folder, symlink, junction), size, timestamps, attributes, hash and chunk offsets |

## Build from source

**Requirements:** [Rust](https://rustup.rs) stable 1.95 or newer with the MSVC toolchain, and [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the *Desktop development with C++* workload. [NSIS](https://nsis.sourceforge.io) is only needed for the installer.

```powershell
git clone https://github.com/Klobay/Vaultpack.git
cd REPO
cargo build --release
```

The app is written to `target\release\vaultpack.exe`. The first build downloads and compiles dependencies, so it takes a few minutes.

To build the portable executable and the installer into `dist\`:

```powershell
powershell -ExecutionPolicy Bypass -File .\build.ps1
```

The script stops if NSIS is missing, because installed copies can only update from a release that includes `Vaultpack-Setup.exe`. To build only the portable executable, add `-PortableOnly`.

<details>
<summary><b>Troubleshooting</b></summary>

- **`link.exe not found`:** install Visual Studio Build Tools with *Desktop development with C++*, then open a new terminal.
- **Rust version errors:** run `rustup update stable`.
- **Renderer:** Vaultpack draws on the CPU by default, which opens faster and does not depend on the graphics driver. To try the GPU (Direct3D) renderer instead:
  ```powershell
  $env:VAULTPACK_RENDERER = "skia"; .\target\release\vaultpack.exe
  ```
- **Linker errors about long paths:** clone into a short folder such as `C:\src\vaultpack`, or set `$env:CARGO_TARGET_DIR = "C:\vpt"` before building.

</details>

### Tests

```powershell
cargo test -p vaultpack-core
```

The core tests cover encrypted and plain round trips, wrong passwords, corrupted archives, conflict policies, path tokens and drive remapping, protected locations, long and Unicode paths, symlinks, and mocked browser, Wi-Fi and program presets.

### Releasing an update

The app offers an update when the latest GitHub release is newer than its own version.

1. Raise `version` in the root `Cargo.toml` (for example `1.3.0` to `1.4.0`).
2. Run `build.ps1`. It writes `Vaultpack-Setup.exe`, `Vaultpack-Portable.exe` and `SHA256SUMS.txt` to `dist\`.
3. Create a GitHub release tagged `v` plus that version (`v1.4.0`) and attach all three files.

To try an update before publishing it, put the release in a separate public test repository and start the app with `$env:VAULTPACK_UPDATE_FEED = "https://api.github.com/repos/<owner>/<test-repo>/releases/latest"`.

Keep the file names: the app looks for them by name and refuses any download whose checksum is not in `SHA256SUMS.txt`. An installed copy runs the new installer silently (Windows asks for administrator permission once); a portable copy replaces its own exe. Both restart into the new version.

## Project layout

```
crates/
  vaultpack-core/   archive format, encryption, backup and restore pipelines, presets
  vaultpack-app/    Slint interface and app wiring
    ui/             theme, widgets, pages and window
docs/               project website (GitHub Pages)
installer/          NSIS script
build.ps1           release, portable and installer build
```

## Website

The project site lives in [`docs/`](docs/). To publish it, open **Settings → Pages** in this repository and choose *Deploy from a branch*, branch `main`, folder `/docs`. The site finds this repository's download and source links on its own.

## Known limitations

- Wi-Fi export and Volume Shadow Copy need administrator rights.
- Junctions and directory symlinks are told apart by their target, which is a heuristic.
- Chromium passwords and cookies cannot be decrypted on a different Windows account.

## License

[MIT](LICENSE)
