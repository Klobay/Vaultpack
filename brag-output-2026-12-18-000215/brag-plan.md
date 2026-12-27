# Vaultpack v1.3.0: brag plan (vertical reel / TikTok)

## Rubric
- **What it is:** a Windows app that packs your files, browser profiles, Wi-Fi networks and program list into one `.vpk` archive, then restores them after you reinstall Windows.
- **Who it's for:** anyone reinstalling Windows or moving to a new PC.
- **What sets it apart:** one file; Wi-Fi keys and 82 programs (47 reinstall through winget) come along; every restored file is checked against its hash; optional password; hold-to-start so a backup never starts by accident. New in 1.3.0: it updates itself from inside the app.
- **Most impressive claim:** your whole setup goes into one file and comes back, checked file by file.
- **Visual hook:** "Reinstalling Windows?" with your stuff drifting away, then snapping into the brass Vaultpack tile.
- **Real UI to show:** the app itself, drawn by its own Slint UI code, frame by frame (see Method). Backup page: items drop in, extras switch on, browser list opens, password reads Strong, hold Start backup, the button flies into the progress bar, the bar folds into the glossy check. Restore page: the tab pill glides, folders tick, Restore 80.1 MB, the same finish.
- **Tone:** `default`, leaning polished. Graphite plus one brass accent.
- **Share caption:** "Reinstalling Windows? Vaultpack packs your files, browsers, Wi-Fi and programs into one file and puts them back. v1.3.0 is out."
- **End card (user request):** "v1.3.0 is out".

## Method
The UI isn't rebuilt by hand. A small renderer (`vp-render`, scratch crate, not in the repo) compiles the app's real `ui/*.slint` with Slint's software renderer and a fake clock, sends scripted pointer events, and writes every frame at 30 fps and 3x scale (3900×2520). So every animation in the video is the app's own: toggle squash, hold fill, button-to-bar flight, bar-to-badge morph, tab pill glide. The software renderer ignores `transform-scale` on rectangles, so the render copy hides the icon buttons' focus ring with `visible` when it is scaled away. That's the only patch, and it doesn't change the look. The browser composition places these frames in a phone frame with a moving camera, captions, cursor and sound.

## Data note
Demo data only: `D:\VaultpackDemo\…` folders, `C:\Backups\Reinstall-2026-12.vpk`, browser profile names and sizes, 82/47 program counts (the same demo values as the README screenshots). The password field shows dots for a demo value. Speed and times are illustrative.

## Format
Vertical 1080×1920, 30 fps, 21.0 s = 630 frames. 120 BPM (beat 0.5 s). Cuts at 2.5, 4.5, 12.0 and 16.5, all on beats. Readable text stays in y 250–1536 and out of the right 140 px of the lower half.

## Storyboard
| # | Time | Scene | On screen | Readable text |
|---|---|---|---|---|
| 1 | 0.0–2.5 | Hook | Chips (Photos, Documents, Wi-Fi networks, Browser profiles, 82 programs, Projects) drift outward and fade. Center: **Reinstalling / Windows?** | settled 0.5 s, 2.0 s hold |
| 2 | 2.5–4.5 | Reveal | Chips are pulled into the brass logo tile, which lands with a pulse. **Vaultpack** / "Pack it all into one file." | settled 3.3 s, 1.0 s hold |
| 3 | 4.5–7.0 | Pick | Phone-width panel with the real app. The whole window is shown, then items drop in (4.75 / 5.0 / 5.25). The camera pushes into the extras card: Installed programs, Wi-Fi and Browser profiles switch on, on the beat (5.75 / 6.25 / 6.75), and the browser list opens. Caption: "1 · Pick" / **Files, browsers, Wi-Fi and programs.** | 5 words, 1.8 s hold |
| 4 | 7.0–12.0 | Pack | Camera on Start backup: hover reads "Hold to start", press at 7.5, "Keep holding…" fills brass, fires at 8.4. The button flies into the progress bar, which counts to 100%, then the bar folds into the glossy check: **Backup finished**. Caption: "2 · Pack" / **Hold to start. Every file hashed.** | 6 words, 4.3 s hold |
| 5 | 12.0–16.5 | Restore | Tab pill glides to Restore. Documents and Photos tick (12.5 / 13.0), Restore 80.1 MB clicked at 13.5, progress, then **Restore finished** with the same check. Caption: "3 · Restore" / **Back where it belongs. Every file checked.** | 7 words, 3.8 s hold |
| 6 | 16.5–21.0 | Outro | Logo tile, **Vaultpack**, brass pill **v1.3.0 is out**, "Now updates itself · Free for Windows 10 & 11", `vaultpack.netlify.app`. | settled 17.6 s, 3.4 s hold |

Mid-transitions: the panel stays and its content dips through the panel background at 12.0. The caption swaps old-out, then new-in.

## Sound
Synthesized in one pass at 120 BPM in F major (F, Dm, B♭, C): soft kick on beats, offbeat hats, sub bass, warm pad, brass-ish pluck motif. Effects are in key, on the grid and low in the mix: an airy whoosh into each cut, a low thump when the logo lands, soft tuned ticks for items and clicks, a rising tone under the 0.9 s hold, a whoosh when the bar flies, bells at Backup finished and Restore finished, and the resolve on the outro.
