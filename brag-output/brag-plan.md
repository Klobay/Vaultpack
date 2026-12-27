# Vaultpack — brag plan

## Rubric
- **What it is:** a Windows app that packs your files, browser profiles, Wi-Fi networks and program list into one `.vpk` archive, then restores them to the right places after you reinstall Windows.
- **Who it's for / what it does for them:** anyone reinstalling Windows or moving to a new PC. No more hunting for documents, retyping Wi-Fi keys or remembering which programs you had.
- **What sets it apart:** one file; every file hashed and re-checked on restore; optional encryption that hides file names too; drive-letter remap and `%USERPROFILE%` paths resolve on the new install; native Rust, no runtime.
- **Most impressive claim:** "Vaultpack puts every file where it belongs, even if your user name or drive letters changed." Plus Wi-Fi keys and 47 programs reinstalling through winget.
- **Visual hook:** "Reinstalling Windows?" with your stuff (files, Wi-Fi, browsers, programs) scattering away, then snapping into one brass `.vpk`.
- **Real UI to show:** Backup page (selected items, size counter, storage bar, extras toggles, Start backup), progress view (Scan → Write archive → Verify), Restore page (tree checkboxes, drive remap D: → E:, Restore button), "Restore finished".
- **Tone:** `default`, leaning polished. The product is serious and well-made: graphite + one brass accent. Clean, confident, a little playful in the hook.
- **Share caption:** "Reinstalling Windows? Vaultpack packs your files, Wi-Fi networks, browser profiles and program list into one file, and puts it all back where it belongs."

## Angle
The pain is the reinstall; the payoff is "everything comes back." Scatter → one file → back in place.

## Visual identity (from `crates/vaultpack-app/ui/theme.slint`)
- Window bg `#141415`, card `#19191b` (gradient `#1c1c1f → #18181a`), raised `#232325`, border `#ededed14`.
- Text `#ededed`, sub `#a1a1a6`, muted `#85858b`, accent brass `#d9b24c` (fill `#e4c063 → #d2a940`), on-accent `#1a1405`, green `#4cc38a`.
- Font Nunito (Regular/SemiBold/Bold/ExtraBold from the repo). Mono: Consolas in the app; JetBrains Mono stands in (Consolas is not on this machine).
- Ease: `cubic-bezier(0.22, 1, 0.36, 1)` for controls, `cubic-bezier(0.32, 0.72, 0, 1)` for page travel.
- Icons: the app's own SVGs from `crates/vaultpack-app/assets/icons/`. Logo: `docs/assets/logo.png`.
- The app is Slint (native), so it can't render in a browser. Its UI is rebuilt in HTML from the `.slint` sources and the README screenshots: same layout, tokens, copy and icons.

## Data note
Paths and file names are the same demo data used in the README screenshots (`D:\VaultpackDemo\…`, `C:\Backups`). No real user data. Speed and time-left values on the progress screen are illustrative.

## Format
Landscape 1920×1080, 30 fps, 22.0 s = 660 frames. Music 120 BPM (beat 0.5 s, bar 2 s). Every cut on a beat.

## Storyboard
| # | Time | Scene | On screen | Readable text (hold) |
|---|---|---|---|---|
| 1 | 0.0–2.5 | Hook | Graphite bg. Chips (Photos, Documents, Wi-Fi networks, Browser profiles, 82 programs, each with its app icon) drift outward and fade, as if lost. Center: **"Reinstalling Windows?"** | 2 words, settled by 0.4 s → 2.1 s hold |
| 2 | 2.5–5.5 | Reveal | Hard cut on beat: chips reverse and snap into the brass Vaultpack logo tile; tile lands with a pulse. **Vaultpack** wordmark + "Pack it all into one file." | 6 words, settled 3.3 s → 2.2 s hold |
| 3 | 5.5–10.5 | Pick | App window (right, ×1.15) slides in. Selected items drop in one by one (Photos, Documents, Projects); size counter ticks to 80.7 MB / 157 files; storage bar fills; Installed programs toggle flips ("82 found, 47 reinstall through winget"), Wi-Fi toggles on; cursor presses **Start backup**. Left column: eyebrow "1 · Pick", **"Files, browsers, Wi-Fi and programs."** | 6 words, settled 6.2 s → 4.3 s hold |
| 4 | 10.5–14.0 | Pack | Progress view: "Backing up C:\Backups\Reinstall-2026-12.vpk". Steps Scan ✓, Write archive ●, then Verify ●. Big % counts 0 → 100, bar fills, current-file card cycles. Left: "2 · Pack", **"Every file hashed. Password optional."** | 5 words, settled 11.2 s → 2.8 s hold |
| 5 | 14.0–18.5 | Restore | Restore page: tree checkboxes tick (Documents, Photos), drive remap types **E:**, cursor presses **Restore 80.1 MB**, "Restore finished" dialog springs up. Left: "3 · Restore", **"Back where it belongs. Even on a new drive."** | 8 words, settled 14.7 s → 3.8 s hold |
| 6 | 18.5–22.0 | Outro | Logo + **Vaultpack**, "Free and open source · Windows 10 & 11", URL `vaultpack.netlify.app`. Music resolves on the bar at 20.0, rings out. | settled 19.1 s → 2.9 s hold |

Mid-transitions: scene 3→4, 4→5 dip the window content (old out 0.15 s, new in) rather than crossfade busy layouts. Left captions swap with a staggered out/in.

## Sound
Synthesized in one pass at 120 BPM in F major (F – Dm – B♭ – C loop): soft kick on beats, offbeat hats, sub bass, warm pad, brass-ish pluck motif. Effects in key and on the grid: airy whoosh into cuts at 2.5 / 5.5 / 10.5 / 14.0 / 18.5; soft tuned ticks for UI clicks and item drops (scale tones, low in the mix); a small chime (F major triad) at "Restore finished"; a low thump at the logo snap. Gentle bus compression and a limiter.
