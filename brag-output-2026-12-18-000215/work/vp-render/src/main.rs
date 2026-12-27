// Renders the real Vaultpack UI frame by frame with a fake clock, so every Slint animation
// lands exactly on the video's 30 fps grid. Frames go to ffmpeg as raw RGB.
slint::include_modules!();
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::Rgb8Pixel;
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{LogicalPosition, ModelRc, Timer, TimerMode, VecModel};
use std::cell::Cell;
use std::io::Write;
use std::rc::Rc;
use std::time::Duration;

thread_local! { static CLOCK: Cell<Duration> = Cell::new(Duration::ZERO); }
fn now() -> Duration { CLOCK.with(|c| c.get()) }

struct Plat { win: Rc<MinimalSoftwareWindow> }
impl Platform for Plat {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> { Ok(self.win.clone()) }
    fn duration_since_start(&self) -> Duration { now() }
}

fn rules(pw: &str) -> i32 { let mut m = 0; if pw.chars().count() >= 8 { m |= 1 } if pw.chars().any(|c| c.is_uppercase()) && pw.chars().any(|c| c.is_lowercase()) { m |= 2 } if pw.chars().any(|c| c.is_numeric()) { m |= 4 } if pw.chars().any(|c| !c.is_alphanumeric() && !c.is_whitespace()) { m |= 8 } m }
fn at(s: f32, f: impl FnOnce() + 'static) { Timer::single_shot(Duration::from_secs_f32(s), f); }

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args[1].clone();
    let secs: f32 = args[2].parse().unwrap();
    let out = args[3].clone();
    let scale: f32 = std::env::var("SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(2.5);
    let (lw, lh) = (1300.0f32, 840.0f32);
    let (pw, ph) = ((lw * scale) as u32, (lh * scale) as u32);

    let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Plat { win: win.clone() })).unwrap();
    let app = VaultpackWindow::new().unwrap();
    win.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: scale });
    win.set_size(slint::PhysicalSize::new(pw, ph));
    app.show().unwrap();
    let a = app.global::<App>();
    a.on_password_rules(|p| rules(&p));
    a.set_version("1.3.0".into());

    let all_items = vec![
        ItemRow { name: "Photos".into(), path: "D:\\VaultpackDemo\\Photos".into(), size: "80.0 MB".into(), folder: true, share: 0.99 },
        ItemRow { name: "Documents".into(), path: "D:\\VaultpackDemo\\Documents".into(), size: "103.8 KB".into(), folder: true, share: 0.002 },
        ItemRow { name: "Projects".into(), path: "D:\\VaultpackDemo\\Projects".into(), size: "656.9 KB".into(), folder: true, share: 0.008 }];
    let all_legend = vec![
        LegendRow { name: "Photos".into(), size: "80.0 MB".into(), tone: 0 }, LegendRow { name: "Documents".into(), size: "103.8 KB".into(), tone: 1 }, LegendRow { name: "Projects".into(), size: "656.9 KB".into(), tone: 2 }];
    a.set_status_lines(ModelRc::new(VecModel::from(vec![StatusLine { text: "261.5 GB free on C:".into(), kind: 0 }, StatusLine { text: "Destination is on a different drive".into(), kind: 0 }])));
    a.set_out_dir("C:\\Backups".into());
    a.set_programs_info("82 found, 47 reinstall through winget".into());
    a.set_archive_open(true); a.set_archive_name("Reinstall-2026-12.vpk".into()); a.set_archive_size("80.7 MB".into());
    a.set_resolved_path("D:\\VaultpackDemo\\Documents".into());
    let tree = |s: [i32; 3]| {
        let any = s.iter().any(|v| *v == 1);
        let top = if s.iter().all(|v| *v == 1) { 1 } else if any { 2 } else { 0 };
        ModelRc::new(VecModel::from(vec![
            TreeRow { depth: 0, label: "D:".into(), size: "80.7 MB".into(), state: top, has_children: true, expanded: true, icon: 0 },
            TreeRow { depth: 1, label: "VaultpackDemo".into(), size: "80.7 MB".into(), state: top, has_children: true, expanded: true, icon: 0 },
            TreeRow { depth: 2, label: "Documents".into(), size: "103.8 KB".into(), state: s[0], has_children: true, expanded: false, icon: 0 },
            TreeRow { depth: 2, label: "Photos".into(), size: "80.0 MB".into(), state: s[1], has_children: true, expanded: false, icon: 0 },
            TreeRow { depth: 2, label: "Projects".into(), size: "656.9 KB".into(), state: s[2], has_children: true, expanded: false, icon: 0 }]))
    };

    let w = app.as_weak();
    let press = { let w = w.clone(); move |x: f32, y: f32, down: bool| { let app = w.unwrap(); let p = LogicalPosition::new(x, y);
        app.window().dispatch_event(WindowEvent::PointerMoved { position: p });
        app.window().dispatch_event(if down { WindowEvent::PointerPressed { position: p, button: PointerEventButton::Left } } else { WindowEvent::PointerReleased { position: p, button: PointerEventButton::Left } }); } };
    let click = { let p = press.clone(); move |t: f32, x: f32, y: f32| { let p1 = p.clone(); at(t, move || p1(x, y, true)); let p2 = p.clone(); at(t + 0.12, move || p2(x, y, false)); } };

    // Job driver on the fake clock: `len` seconds of progress, then the result.
    let run_job = { let w = w.clone(); move |backup: bool, len: f32| { let app = w.unwrap(); let a = app.global::<App>();
        a.set_job_title(if backup { "Backing up" } else { "Restoring" }.into()); a.set_job_is_backup(backup); a.set_job_phase(0);
        a.set_job_target(if backup { "C:\\Backups\\Reinstall-2026-12.vpk" } else { "C:\\Backups\\Reinstall-2026-12.vpk" }.into());
        a.set_overall(0.0); a.set_speed("38.4 MB/s".into()); a.set_eta("0:03".into()); a.set_files_done("0 / 157".into());
        a.set_current_file("D:\\VaultpackDemo\\Photos\\IMG_0412.jpg".into()); a.set_current_size("2.4 MB".into()); a.set_busy(true);
        let t = Rc::new(Timer::default()); let t2 = t.clone(); let w2 = w.clone(); let start = now();
        let names = ["Photos\\IMG_0412.jpg", "Photos\\IMG_0587.jpg", "Photos\\IMG_0733.jpg", "Photos\\IMG_0921.jpg", "Photos\\IMG_1048.jpg", "Documents\\Lease.pdf", "Projects\\site\\index.html"];
        t.start(TimerMode::Repeated, Duration::from_millis(100), move || { let app = w2.unwrap(); let a = app.global::<App>();
            let el = (now() - start).as_secs_f32(); let k = (el / len).min(1.0);
            a.set_overall(k); a.set_file_progress((k * 7.0) % 1.0);
            a.set_job_phase(if k < 0.05 { 0 } else if k < 1.0 { 1 } else { 2 });
            a.set_files_done(format!("{} / 157", (k * 157.0) as i32).into()); a.set_counters(format!("{:.1} MB of 80.7 MB", k * 80.7).into());
            a.set_eta(format!("0:0{}", ((1.0 - k) * len).ceil().max(0.0) as i32).into());
            let f = names[((k * names.len() as f32) as usize).min(names.len() - 1)];
            a.set_current_file(format!("D:\\VaultpackDemo\\{f}").into());
            a.set_job_status(format!("D:\\VaultpackDemo\\{f}").into());
            if k >= 1.0 && el > len + 0.45 {
                a.set_summary_title(if backup { "Backup finished" } else { "Restore finished" }.into());
                a.set_summary_text(if backup { "Archive: C:\\Backups\\Reinstall-2026-12.vpk\nRestored/archived: 157\nSkipped: 0\nFailed: 0\n" } else { "Restored/archived: 142\nSkipped: 0\nFailed: 0\n" }.into());
                a.set_summary_kind(0); a.set_busy(false); a.set_summary_open(true); t2.stop(); } });
        std::mem::forget(t); } };

    match mode.as_str() {
        "backup" => {
            a.set_items(ModelRc::new(VecModel::from(Vec::<ItemRow>::new()))); a.set_legend(ModelRc::new(VecModel::from(Vec::<LegendRow>::new())));
            a.set_total_size("0 B".into()); a.set_total_files("0 files".into()); a.set_items_count("0 items".into());
            a.set_preset_programs(false); a.set_password("Vault-2026!".into());
            let sizes = [("80.0 MB", "120 files"), ("80.1 MB", "142 files"), ("80.7 MB", "157 files")];
            for i in 0..3 { let w = w.clone(); let it = all_items.clone(); let lg = all_legend.clone(); let (sz, nf) = sizes[i];
                at(0.25 + 0.25 * i as f32, move || { let app = w.unwrap(); let a = app.global::<App>();
                    a.set_items(ModelRc::new(VecModel::from(it[..=i].to_vec()))); a.set_legend(ModelRc::new(VecModel::from(lg[..=i].to_vec())));
                    a.set_total_size(sz.into()); a.set_total_files(nf.into()); a.set_items_count(format!("{} item{}", i + 1, if i == 0 { "" } else { "s" }).into()); }); }
            a.set_browser_rows(ModelRc::new(VecModel::from(vec![
                BrowserRow { label: "Google Chrome (Default)".into(), size: "412 MB".into(), checked: true, running: false },
                BrowserRow { label: "Microsoft Edge (Default)".into(), size: "186 MB".into(), checked: true, running: false },
                BrowserRow { label: "Firefox (default-release)".into(), size: "238 MB".into(), checked: true, running: false }])));
            click(1.25, 874.0, 787.0);
            click(1.75, 874.0, 730.0);
            click(2.25, 874.0, 672.0);
            { let w = w.clone(); at(2.75, move || { w.unwrap().window().dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(1110.0, 772.0) }); }); }
            let p = press.clone(); at(3.0, move || p(1110.0, 772.0, true));
            let p = press.clone(); at(4.05, move || p(1110.0, 772.0, false));
            let rj = run_job.clone(); a.on_start_backup(move || rj(true, 1.8));
        }
        "restore" => {
            a.set_items(ModelRc::new(VecModel::from(all_items.clone()))); a.set_legend(ModelRc::new(VecModel::from(all_legend.clone())));
            a.set_total_size("80.7 MB".into()); a.set_total_files("157 files".into()); a.set_items_count("3 items".into());
            a.set_tree_rows(tree([0, 0, 0])); a.set_restore_size("0 B".into()); a.set_restore_empty(true);
            { let w = w.clone(); at(0.15, move || w.unwrap().global::<App>().set_page(1)); }
            { let w = w.clone(); let tr = tree.clone(); at(0.5, move || { let app = w.unwrap(); let a = app.global::<App>(); a.set_tree_rows(tr([1, 0, 0])); a.set_restore_size("103.8 KB".into()); a.set_restore_empty(false); a.set_resolved_path("D:\\VaultpackDemo\\Documents".into()); }); }
            { let w = w.clone(); let tr = tree.clone(); at(1.0, move || { let app = w.unwrap(); let a = app.global::<App>(); a.set_tree_rows(tr([1, 1, 0])); a.set_restore_size("80.1 MB".into()); }); }
            click(1.5, 194.0, 752.0);
            let rj = run_job.clone(); a.on_start_restore(move || rj(false, 1.0));
        }
        _ => {}
    }

    let fps = 30.0f32;
    let n = (secs * fps).round() as u32;
    let mut ff = std::process::Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &format!("{pw}x{ph}"), "-r", "30", "-i", "-", "-q:v", "2", &out])
        .stdin(std::process::Stdio::piped()).spawn().unwrap();
    let mut stdin = ff.stdin.take().unwrap();
    let mut buf = vec![Rgb8Pixel { r: 0, g: 0, b: 0 }; (pw * ph) as usize];
    for f in 0..n {
        CLOCK.with(|c| c.set(Duration::from_secs_f64(f as f64 / fps as f64)));
        slint::platform::update_timers_and_animations();
        win.draw_if_needed(|r| { r.render(&mut buf, pw as usize); });
        let bytes: &[u8] = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, buf.len() * 3) };
        stdin.write_all(bytes).unwrap();
    }
    drop(stdin);
    ff.wait().unwrap();
    eprintln!("{n} frames {pw}x{ph}");
}
