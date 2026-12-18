# vp-render

Renders the real Vaultpack UI frame by frame for the reel. It uses Slint's software renderer and
a fake clock, so every animation lands on the 30 fps grid.

Setup: copy `crates/vaultpack-app/ui` and `crates/vaultpack-app/assets` into `app/` next to this
file. In `app/ui/widgets.slint`, add `visible: self.transform-scale > 0.05;` under the icon
button ring's `transform-scale` line, because the software renderer doesn't apply
`transform-scale` to rectangles.

Then:

    cargo build
    SCALE=3 target/debug/vp-render backup 7.6 ../clip_b/f%04d.jpg
    SCALE=3 target/debug/vp-render restore 4.6 ../clip_r/f%04d.jpg
