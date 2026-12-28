#![cfg_attr(windows, windows_subsystem = "windows")]

slint::include_modules!();

mod settings;
mod tr_table;
mod tree;
mod update;
mod util;

use settings::{Profile, Settings};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tree::Tree;
use util::*;
use vaultpack_core as vp;
use vaultpack_core::presets::{self, BrowserProfile, Program};
use vaultpack_core::{Archive, BackupOptions, CompressionLevel, ConflictPolicy, Control, Env, Event, Remap, RestoreOptions, Source, Summary, System, VaultError};

#[derive(PartialEq, Clone, Copy)]
enum Job {
    None,
    Backup,
    Restore,
}

struct ItemState {
    path: PathBuf,
    info: Option<vp::ItemInfo>,
}

struct State {
    items: Vec<ItemState>,
    browsers: Vec<BrowserProfile>,
    browser_sel: Vec<bool>,
    archive: Option<Arc<Archive>>,
    archive_path: Option<PathBuf>,
    tree: Option<Tree>,
    ctl: Option<Arc<Control>>,
    rx: Option<Receiver<Event>>,
    job: Job,
    // Item scans run off the UI thread and report their path and result here.
    scan_tx: Sender<(PathBuf, vp::ItemInfo)>,
    scan_rx: Receiver<(PathBuf, vp::ItemInfo)>,
    // Slow preset detection runs off the UI thread and reports back here.
    bg_tx: Sender<Bg>,
    bg_rx: Receiver<Bg>,
    programs: Option<Vec<Program>>,
    programs_loading: bool,
    // Persistent tree model, updated row by row instead of being replaced.
    tree_model: Rc<VecModel<TreeRow>>,
    selected_node: Option<usize>,
    last_t: Instant,
    last_done: u64,
    speed: f64,
    settings: Settings,
    sys: Arc<dyn System>,
    env: Env,
    elevated: bool,
    last_log: String,
    manual: Vec<presets::Program>,
    /// The newer release found by the last check, and what that check said.
    update_rel: Option<update::Release>,
    update_found: UpdateFound,
    update_cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
}

#[derive(Clone)]
enum UpdateFound {
    NotChecked,
    UpToDate,
    Available(String),
    CheckFailed(update::Text),
}

/// Results of background detection work.
enum Bg {
    Browsers(Vec<BrowserProfile>),
    Programs(Vec<Program>),
    Running(Vec<bool>),
    /// An update check finished; `true` when the user asked for it.
    UpdateChecked(bool, Result<Option<update::Release>, update::Text>),
    Update(update::Msg),
}

/// Picks the English or Arabic text for strings produced on the Rust side.
fn l(app: &VaultpackWindow, en: &str, ar: &str) -> String {
    if app.global::<Theme>().get_rtl() { ar.to_string() } else { en.to_string() }
}

/// Replaces a model's rows, touching only rows that changed when the length is the same.
/// Checking a box or searching then updates a few rows instead of rebuilding the list view.
fn sync_model<T: Clone + PartialEq + 'static>(m: &VecModel<T>, rows: Vec<T>) {
    if m.row_count() != rows.len() {
        m.set_vec(rows);
        return;
    }
    for (i, r) in rows.into_iter().enumerate() {
        if m.row_data(i).as_ref() != Some(&r) {
            m.set_row_data(i, r);
        }
    }
}

/// Arabic counts take one of four forms: one, two, three to ten, and the rest.
fn ar_count(n: u64, one: &str, two: &str, few: &str, many: &str) -> String {
    match n {
        1 => one.to_string(),
        2 => two.to_string(),
        3..=10 => format!("{} {}", fmt_count(n), few),
        _ => format!("{} {}", fmt_count(n), many),
    }
}

fn files_text(app: &VaultpackWindow, n: u64) -> String {
    l(app, &format!("{} {}", fmt_count(n), if n == 1 { "file" } else { "files" }), &ar_count(n, "ملف واحد", "ملفان", "ملفات", "ملف"))
}

/// Engine status words in the UI language.
fn status_text(app: &VaultpackWindow, t: &str) -> String {
    let ar = match t {
        "Scanning" => "جارٍ الفحص",
        "Verifying" => "جارٍ التحقق",
        "Installing programs" => "جارٍ تثبيت البرامج",
        "Exporting Wi-Fi profiles" => "جارٍ تصدير شبكات Wi-Fi",
        "Reading installed programs" => "جارٍ قراءة البرامج المثبتة",
        _ => return l(app, t, &vp::help::arabic(t)),
    };
    l(app, t, ar)
}

type Shared = Rc<RefCell<State>>;

fn level_of(i: i32) -> CompressionLevel {
    CompressionLevel::from_index(i)
}

fn refresh_items(app: &VaultpackWindow, st: &State) {
    // Each item's share of the total drives its segment in the storage bar.
    let total: u64 = st.items.iter().filter_map(|it| it.info.as_ref()).map(|i| i.size).sum();
    let rows: Vec<ItemRow> = st
        .items
        .iter()
        .map(|it| {
            let name = it.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| it.path.display().to_string());
            let (size, folder) = match &it.info {
                Some(i) => (fmt_size(i.size), i.is_dir),
                None => ("\u{2026}".to_string(), it.path.is_dir()),
            };
            let share = match (&it.info, total) {
                (Some(i), t) if t > 0 => i.size as f32 / t as f32,
                _ => 0.0,
            };
            ItemRow { name: name.into(), path: it.path.display().to_string().into(), size: size.into(), folder, share }
        })
        .collect();
    // Legend under the storage bar: the first three items, then the rest folded into one row.
    let mut legend: Vec<LegendRow> = rows.iter().take(3).enumerate().map(|(i, r)| LegendRow { name: r.name.clone(), size: r.size.clone(), tone: i as i32 }).collect();
    if st.items.len() > 3 {
        let rest = &st.items[3..];
        let bytes: u64 = rest.iter().filter_map(|i| i.info.as_ref()).map(|i| i.size).sum();
        let pending = rest.iter().any(|i| i.info.is_none());
        let n = rest.len();
        legend.push(LegendRow {
            name: l(app, &format!("{} more", n), &format!("{} أخرى", n)).into(),
            size: if pending { "\u{2026}".to_string() } else { fmt_size(bytes) }.into(),
            tone: 3,
        });
    }
    app.global::<App>().set_legend(ModelRc::new(VecModel::from(legend)));
    app.global::<App>().set_items(ModelRc::new(VecModel::from(rows)));
}

fn set_status(app: &VaultpackWindow, kind: i32, text: &str) {
    let a = app.global::<App>();
    a.set_status_kind(kind);
    a.set_status(text.into());
}

/// "D:" for a path on a lettered drive.
fn drive_of(p: &str) -> Option<String> {
    let b = p.trim().as_bytes();
    (b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic()).then(|| format!("{}:", (b[0] as char).to_ascii_uppercase()))
}

/// Facts under the Backup status: how locked files are read. The destination is only known
/// once the save dialog closes, so its free space is checked then (see `start_backup`).
fn status_lines(app: &VaultpackWindow, st: &State) -> Vec<StatusLine> {
    let mut out = Vec::new();
    if !st.items.is_empty() {
        let (text, kind) = if st.elevated {
            (l(app, "Locked files are read through shadow copy", "تُقرأ الملفات المقفلة عبر النسخ الظلي"), 0)
        } else {
            (l(app, "Locked files may be skipped without administrator rights", "قد تُتخطى الملفات المقفلة دون صلاحيات المسؤول"), 3)
        };
        out.push(StatusLine { text: text.into(), kind });
    }
    out
}

fn update_scan_status(app: &VaultpackWindow, st: &State) {
    let (mut files, mut bytes) = (0u64, 0u64);
    let mut pending = 0;
    for it in &st.items {
        match &it.info {
            Some(i) => {
                files += i.files;
                bytes += i.size;
            }
            None => pending += 1,
        }
    }
    let a = app.global::<App>();
    a.set_total_size(fmt_size(bytes).into());
    a.set_total_files(files_text(app, files).into());
    let n = st.items.len() as u64;
    a.set_items_count(l(app, &format!("{} {}", n, if n == 1 { "item" } else { "items" }), &ar_count(n, "عنصر واحد", "عنصران", "عناصر", "عنصر")).into());
    let unreadable: usize = st.items.iter().filter_map(|i| i.info.as_ref()).map(|i| i.unreadable.len()).sum();
    let wifi_admin = a.get_preset_wifi() && !st.elevated;
    a.set_need_admin(wifi_admin);
    a.set_admin_text(l(app, "Saved Wi-Fi keys can only be exported as administrator.", "لا يمكن تصدير مفاتيح Wi-Fi المحفوظة إلا بصلاحيات المسؤول.").into());
    if pending > 0 {
        set_status(app, 1, &l(app, "Scanning selection\u{2026}", "جارٍ فحص التحديد\u{2026}"));
    } else if wifi_admin {
        set_status(app, 1, &l(app, "Wi-Fi export needs administrator rights", "تصدير Wi-Fi يتطلب صلاحيات المسؤول"));
    } else if unreadable > 0 {
        set_status(app, 1, &l(app, &format!("{} items could not be read and will be skipped", fmt_count(unreadable as u64)), &format!("تعذرت قراءة {} عنصر وسيتم تخطيها", unreadable)));
    } else {
        set_status(app, 0, &l(app, "Ready", "جاهز"));
    }
    let mut lines = status_lines(app, st);
    if lines.is_empty() && pending == 0 && !wifi_admin && unreadable == 0 {
        lines.push(StatusLine { text: l(app, "Ready", "جاهز").into(), kind: 0 });
    }
    a.set_status_lines(ModelRc::new(VecModel::from(lines)));
}

/// Sizes one item off the UI thread. Nothing is excluded: every selected file is counted and
/// backed up.
fn spawn_scan(s: &State, p: PathBuf) {
    let tx = s.scan_tx.clone();
    std::thread::spawn(move || {
        let none = vp::backup::exclude_set(&[]).expect("an empty exclude list always builds");
        let info = vp::scan_item(&p, &none);
        let _ = tx.send((p, info));
    });
}

fn add_paths(app: &VaultpackWindow, st: &Shared, paths: Vec<PathBuf>) {
    {
        let mut s = st.borrow_mut();
        for p in paths {
            if s.items.iter().any(|i| i.path == p) {
                continue;
            }
            s.items.push(ItemState { path: p.clone(), info: None });
            spawn_scan(&s, p);
        }
    }
    let s = st.borrow();
    refresh_items(app, &s);
    update_scan_status(app, &s);
}

fn browser_rows(app: &VaultpackWindow, st: &State) {
    let rows: Vec<BrowserRow> = st
        .browsers
        .iter()
        .zip(st.browser_sel.iter())
        .map(|(b, &c)| BrowserRow { label: format!("{} \u{2014} {}", b.browser, b.name).into(), size: fmt_size(b.size).into(), checked: c, running: b.running })
        .collect();
    let a = app.global::<App>();
    a.set_browser_running(st.browsers.iter().zip(st.browser_sel.iter()).any(|(b, &c)| c && b.running));
    a.set_browser_rows(ModelRc::new(VecModel::from(rows)));
    let mut names: Vec<&str> = Vec::new();
    for b in &st.browsers {
        if !names.contains(&b.browser.as_str()) {
            names.push(&b.browser);
        }
    }
    let n = st.browsers.len();
    a.set_browsers_info(if n == 0 { l(app, "No supported browser profiles were found", "لم يتم العثور على ملفات متصفحات مدعومة") } else { l(app, &format!("{} {} found: {}", n, if n == 1 { "profile" } else { "profiles" }, names.join(", ")), &format!("{} ملفات تعريف: {}", n, names.join("، "))) }.into());
}

fn programs_info(app: &VaultpackWindow, list: &[Program]) {
    let winget = list.iter().filter(|p| p.winget_id.is_some()).count();
    app.global::<App>().set_programs_info(l(app, &format!("{} found, {} reinstall through winget", fmt_count(list.len() as u64), fmt_count(winget as u64)), &format!("{} برنامجًا، يمكن إعادة تثبيت {} عبر winget", list.len(), winget)).into());
}

fn remap_of(app: &VaultpackWindow) -> Remap {
    let a = app.global::<App>();
    let root = a.get_restore_root().to_string();
    // Drive letters are never remapped from the UI: files go back to their original paths or
    // under the chosen folder.
    Remap { drives: Default::default(), root: if root.trim().is_empty() { None } else { Some(PathBuf::from(root.trim())) } }
}

fn refresh_tree(app: &VaultpackWindow, st: &Shared) {
    let mut guard = st.borrow_mut();
    let s = &mut *guard;
    let archive = match &s.archive {
        Some(a) => a.clone(),
        None => return,
    };
    let Some(tree) = s.tree.as_mut() else { return };
    let rows = tree.rows();
    let slint_rows: Vec<TreeRow> = rows
        .iter()
        .map(|r| {
            let n = &tree.nodes[r.node];
            TreeRow { depth: r.depth, label: n.name.clone().into(), size: r.size.clone().into(), state: r.state, has_children: !n.children.is_empty(), expanded: n.expanded, icon: n.icon }
        })
        .collect();
    let (count, size) = tree.selected_stats(&archive);
    sync_model(&s.tree_model, slint_rows);
    let a = app.global::<App>();
    let any = tree.selected.iter().any(|&v| v);
    a.set_restore_empty(!any);
    a.set_restore_size(if count > 0 { fmt_size(size) } else { String::new() }.into());
}

/// Shows where the selected tree row will be written with the current remap.
fn resolve_selected(app: &VaultpackWindow, st: &State) {
    let a = app.global::<App>();
    let (Some(arc), Some(t), Some(n)) = (&st.archive, &st.tree, st.selected_node) else {
        a.set_resolved_path("".into());
        return;
    };
    let remap = remap_of(app);
    let node = &t.nodes[n];
    let idx = node.entry.or_else(|| t.order.get(node.start).copied());
    if let Some(e) = idx.and_then(|k| arc.manifest.entries.get(k)) {
        let text = if e.virtual_entry {
            e.path.clone()
        } else {
            vp::target_path(e, &st.env, &remap).display().to_string()
        };
        a.set_resolved_path(text.into());
    }
}

fn check_admin_needs(app: &VaultpackWindow, st: &State) {
    let a = app.global::<App>();
    let Some(archive) = &st.archive else {
        a.set_restore_need_admin(false);
        return;
    };
    if st.elevated {
        a.set_restore_need_admin(false);
        return;
    }
    let remap = remap_of(app);
    let wifi = archive.manifest.entries.iter().any(|e| e.group.as_deref().is_some_and(|g| g.starts_with("wifi/")));
    let protected = remap.root.is_none() && archive.manifest.entries.iter().any(|e| !e.virtual_entry && vp::paths::is_protected(&st.env, &vp::target_path(e, &st.env, &remap).to_string_lossy()));
    if wifi || protected {
        a.set_restore_need_admin(true);
        a.set_restore_admin_text(if wifi { l(app, "Wi-Fi profiles and protected locations need administrator rights.", "ملفات Wi-Fi والمواقع المحمية تتطلب صلاحيات المسؤول.") } else { l(app, "Some targets are in protected locations and need administrator rights.", "بعض الوجهات في مواقع محمية وتتطلب صلاحيات المسؤول.") }.into());
    } else {
        a.set_restore_need_admin(false);
    }
}

fn load_archive(app: &VaultpackWindow, st: &Shared, path: &Path, password: Option<&str>) {
    let a = app.global::<App>();
    a.set_page(1);
    match vp::is_encrypted(path) {
        Err(e) => {
            a.set_archive_open(false);
            a.set_needs_password(false);
            show_summary(app, &l(app, "Cannot open archive", "تعذر فتح الأرشيف"), &e.to_string(), false, 2);
            return;
        }
        Ok(enc) => {
            if enc && password.is_none() {
                st.borrow_mut().archive_path = Some(path.to_path_buf());
                a.set_needs_password(true);
                a.set_archive_open(false);
                a.set_archive_name(path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default().into());
                a.set_archive_password("".into());
                a.set_unlock_error("".into());
                return;
            }
        }
    }
    match vp::open(path, password) {
        Ok(arc) => {
            {
                let mut s = st.borrow_mut();
                s.tree = Some(Tree::build(&arc));
                s.archive = Some(Arc::new(arc));
                s.archive_path = Some(path.to_path_buf());
                s.selected_node = None;
                // A different archive: start from a fresh list.
                s.tree_model.set_vec(Vec::new());
            }
            a.set_needs_password(false);
            a.set_unlock_error("".into());
            a.set_archive_password("".into());
            a.set_archive_open(true);
            a.set_archive_name(path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default().into());
            a.set_search("".into());
            let total: u64 = st.borrow().archive.as_ref().map_or(0, |a| a.manifest.entries.iter().filter(|e| e.kind == vp::EntryKind::File).map(|e| e.size).sum());
            a.set_archive_size(fmt_size(total).into());
            a.set_resolved_path("".into());
            refresh_tree(app, st);
            check_admin_needs(app, &st.borrow());
            st.borrow_mut().settings.remember(path);
            save_settings(st);
            recent_rows(app, st);
        }
        Err(VaultError::WrongPassword) => {
            a.set_needs_password(true);
            a.set_archive_password("".into());
            a.set_unlock_error(l(app, "Wrong password. Try again.", "كلمة المرور غير صحيحة. حاول مرة أخرى.").into());
        }
        Err(e) => {
            a.set_needs_password(false);
            a.set_archive_open(false);
            show_summary(app, &l(app, "Cannot open archive", "تعذر فتح الأرشيف"), &e.to_string(), false, 2);
        }
    }
}

/// `kind`: 0 finished cleanly, 1 finished with warnings, 2 failed or cancelled. Only a clean
/// finish turns the progress bar into the checkmark.
fn show_summary(app: &VaultpackWindow, title: &str, text: &str, manual: bool, kind: i32) {
    let a = app.global::<App>();
    a.set_summary_kind(kind);
    a.set_busy(false);
    a.set_summary_title(title.into());
    a.set_summary_text(text.into());
    a.set_summary_has_manual(manual);
    a.set_summary_open(true);
}

/// Which password rules a candidate meets, as bits: 1 at least 8 characters, 2 both upper and
/// lower case letters, 4 a digit, 8 a symbol. Drives the advisory checklist on the Backup page.
fn password_rules(pw: &str) -> i32 {
    let mut m = 0;
    if pw.chars().count() >= 8 {
        m |= 1;
    }
    if pw.chars().any(|c| c.is_uppercase()) && pw.chars().any(|c| c.is_lowercase()) {
        m |= 2;
    }
    if pw.chars().any(|c| c.is_numeric()) {
        m |= 4;
    }
    if pw.chars().any(|c| !c.is_alphanumeric() && !c.is_whitespace()) {
        m |= 8;
    }
    m
}

fn start_job_ui(app: &VaultpackWindow, backup: bool, target: &str) {
    let a = app.global::<App>();
    a.set_job_title(if backup { l(app, "Backing up", "جارٍ النسخ") } else { l(app, "Restoring", "جارٍ الاستعادة") }.into());
    a.set_job_is_backup(backup);
    a.set_job_phase(0);
    a.set_job_target(target.into());
    a.set_current_size("".into());
    a.set_files_done("".into());
    a.set_job_status("".into());
    a.set_overall(0.0);
    a.set_file_progress(0.0);
    a.set_current_file("".into());
    a.set_speed("0 B/s".into());
    a.set_eta("--:--".into());
    a.set_counters("".into());
    a.set_paused(false);
    a.set_busy(true);
}

/// Scratch folder for netsh's Wi-Fi XML files. ProgramData is used rather than the user's temp
/// folder because netsh is given the path as `folder=`/`filename=` and the temp path holds the
/// user name, which can contain spaces or characters netsh mis-reads. Both callers run elevated.
fn wifi_scratch(env: &vp::Env) -> PathBuf {
    let base = env.get("PROGRAMDATA").map(|p| PathBuf::from(p).join("Vaultpack")).unwrap_or_else(std::env::temp_dir);
    base.join(format!("wifi-{}", std::process::id()))
}

/// A warning for the summary and its plain-language fix.
type Note = (String, vp::help::Hint);

/// Collects what to back up. Problems with the optional parts (such as no Wi-Fi on this PC) do
/// not stop the backup: they come back as (warning, explanation) pairs for the summary.
fn gather_sources(items: Vec<PathBuf>, browsers: Vec<BrowserProfile>, want_wifi: bool, programs: Option<Option<Vec<Program>>>, sys: &dyn System, env: &vp::Env, tx: &Sender<Event>) -> Result<(Vec<Source>, Vec<Note>), VaultError> {
    let mut notes: Vec<Note> = Vec::new();
    let mut sources: Vec<Source> = items.into_iter().map(|p| Source::Path { path: p, group: None }).collect();
    for b in browsers {
        let group = b.group();
        for p in b.paths() {
            sources.push(Source::Path { path: p, group: Some(group.clone()) });
        }
    }
    if want_wifi {
        let _ = tx.send(Event::Status("Exporting Wi-Fi profiles".into()));
        match presets::export_wifi(sys, &wifi_scratch(env)) {
            Ok(list) if list.is_empty() => notes.push(("Wi-Fi: no saved networks found".into(), vp::help::WIFI_NONE)),
            Ok(list) => {
                for w in list {
                    let safe: String = w.name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' }).collect();
                    sources.push(Source::Virtual { name: format!("{}.xml", safe), data: w.xml, group: format!("wifi/{}", safe) });
                }
            }
            Err(e) => notes.push((format!("Wi-Fi not saved: {}", e.to_string().trim_start_matches("System command failed: ")), vp::help::WIFI_EXPORT_FAILED)),
        }
    }
    if let Some(cached) = programs {
        // Reuse the list detected when the preset was switched on; read it now only if missing.
        let list = match cached {
            Some(l) => l,
            None => {
                let _ = tx.send(Event::Status("Reading installed programs".into()));
                presets::list_programs(sys)
            }
        };
        for p in list {
            let safe: String = p.name.chars().map(|c| if c == '/' || c == '\\' || c == ':' { '_' } else { c }).collect();
            sources.push(Source::Virtual { name: format!("{}.json", safe), data: serde_json::to_vec(&p)?, group: format!("programs/{}", safe) });
        }
    }
    Ok((sources, notes))
}

/// Answer to a question asked in a native message box.
fn ask(title: &str, text: &str, buttons: rfd::MessageButtons) -> rfd::MessageDialogResult {
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Warning).set_title(title).set_description(text).set_buttons(buttons).show()
}

/// Reports a small failure (a profile or log that could not be read or written).
fn report(app: &VaultpackWindow, title: &str, err: &str) {
    show_summary(app, title, err, false, 2);
}

/// Saves the settings held in the state.
fn save_settings(st: &Shared) {
    settings::save(&st.borrow().settings);
}

/// Returns false when no backup was started, so the caller can reset the hold button's hand-off.
fn start_backup(app: &VaultpackWindow, st: &Shared) -> bool {
    let a = app.global::<App>();
    let (want_browsers, mut want_wifi, want_programs) = (a.get_preset_browsers(), a.get_preset_wifi(), a.get_preset_programs());
    let password = a.get_password().to_string();
    let (items, browsers, sys, env, elevated, last_dir, programs, bytes) = {
        let s = st.borrow();
        let items: Vec<PathBuf> = s.items.iter().map(|i| i.path.clone()).collect();
        let browsers: Vec<BrowserProfile> = if want_browsers { s.browsers.iter().zip(s.browser_sel.iter()).filter(|(_, &c)| c).map(|(b, _)| b.clone()).collect() } else { Vec::new() };
        let programs = if want_programs { Some(s.programs.clone()) } else { None };
        // What the archive can grow to before compression: the scanned items and chosen profiles.
        let bytes: u64 = s.items.iter().filter_map(|i| i.info.as_ref()).map(|i| i.size).sum::<u64>() + browsers.iter().map(|b| b.size).sum::<u64>();
        (items, browsers, s.sys.clone(), s.env.clone(), s.elevated, s.settings.last_dir.clone(), programs, bytes)
    };
    if want_browsers && a.get_browsers_loading() {
        set_status(app, 1, &l(app, "Still looking for browser profiles\u{2026}", "ما زال البحث عن ملفات المتصفحات جاريًا\u{2026}"));
        return false;
    }
    if items.is_empty() && browsers.is_empty() && !want_wifi && !want_programs {
        set_status(app, 1, &l(app, "Add files, folders or a preset first", "أضف ملفات أو مجلدات أو إعدادًا مسبقًا أولًا"));
        return false;
    }
    if want_wifi && !elevated {
        // Wi-Fi keys only export as administrator: offer the relaunch, or go on without them.
        let (relaunch, without, cancel) = (l(app, "Relaunch as admin", "إعادة التشغيل كمسؤول"), l(app, "Back up without Wi-Fi", "النسخ بدون Wi-Fi"), l(app, "Cancel", "إلغاء"));
        let answer = ask("Vaultpack", &l(app, "Saved Wi-Fi keys can only be exported as administrator.", "لا يمكن تصدير مفاتيح Wi-Fi المحفوظة إلا بصلاحيات المسؤول."), rfd::MessageButtons::YesNoCancelCustom(relaunch.clone(), without.clone(), cancel));
        match answer {
            rfd::MessageDialogResult::Custom(c) if c == relaunch => {
                relaunch_admin(app, st);
                return false;
            }
            rfd::MessageDialogResult::Custom(c) if c == without => want_wifi = false,
            _ => return false,
        }
        if items.is_empty() && browsers.is_empty() && !want_programs {
            set_status(app, 1, &l(app, "Nothing else is selected to back up", "لا يوجد شيء آخر محدد للنسخ"));
            return false;
        }
    }
    let mut dialog = rfd::FileDialog::new().add_filter("Vaultpack archive", &["vpk"]).set_file_name(format!("Vaultpack-{}.vpk", date_stamp(vp::format::now_secs())));
    if !last_dir.is_empty() && Path::new(&last_dir).is_dir() {
        dialog = dialog.set_directory(&last_dir);
    }
    let Some(mut dest) = dialog.save_file() else { return false };
    if dest.extension().is_none() {
        dest.set_extension("vpk");
    }
    if let Some(dir) = dest.parent() {
        st.borrow_mut().settings.last_dir = dir.to_string_lossy().to_string();
        save_settings(st);
    }
    // Compression usually makes the archive smaller than its sources, so a tight drive is a
    // question, not a refusal.
    let drive = drive_of(&dest.to_string_lossy());
    if let Some(free) = dest.parent().and_then(vp::fsmeta::free_space) {
        if bytes > free {
            let d = drive.clone().unwrap_or_default();
            let text = l(
                app,
                &format!("Only {} is free on {}, and the selection is {}. The archive may still fit after compression.\n\nContinue anyway?", fmt_size(free), d, fmt_size(bytes)),
                &format!("المتاح \u{2066}{}\u{2069} فقط على \u{2066}{}\u{2069} وحجم التحديد \u{2066}{}\u{2069}. قد يتسع الأرشيف بعد الضغط.\n\nهل تريد المتابعة؟", fmt_size(free), d, fmt_size(bytes)),
            );
            if ask("Vaultpack", &text, rfd::MessageButtons::YesNo) != rfd::MessageDialogResult::Yes {
                return false;
            }
        }
    }
    let same_drive = drive.is_some() && items.iter().any(|i| drive_of(&i.to_string_lossy()) == drive);
    let level = level_of(a.get_level());
    let (tx, rx) = channel();
    let ctl = Control::new();
    {
        let mut s = st.borrow_mut();
        s.rx = Some(rx);
        s.ctl = Some(ctl.clone());
        s.job = Job::Backup;
        s.last_t = Instant::now();
        s.last_done = 0;
        s.speed = 0.0;
    }
    start_job_ui(app, true, &dest.display().to_string());
    if browsers.iter().any(|b| b.running) {
        a.set_job_status(l(app, "A selected browser is running, locked files may be skipped", "متصفح محدد قيد التشغيل، قد تُتخطى الملفات المقفلة").into());
    } else if same_drive {
        // A copy on the same disk is lost with that disk.
        a.set_job_status(l(app, "Saving to the same drive as your files. Keep a copy elsewhere too.", "الحفظ على نفس قرص ملفاتك. احتفظ بنسخة في مكان آخر أيضًا.").into());
    }
    let pw = if password.is_empty() { None } else { Some(password) };
    std::thread::spawn(move || {
        let result = (|| {
            let (sources, notes) = gather_sources(items, browsers, want_wifi, programs, sys.as_ref(), &env, &tx)?;
            if sources.is_empty() {
                // Only Wi-Fi was chosen and there was nothing to save: say why instead of writing an empty archive.
                // The hint's English text travels as the error; finish() shows it in the UI language.
                return Err(VaultError::System(notes.first().map_or("", |(_, h)| h.en).to_string()));
            }
            let opts = BackupOptions { sources, destination: dest, level, password: pw, excludes: Vec::new(), use_vss: elevated, verify: true, env, system: sys };
            let mut sum = vp::run_backup(&opts, &ctl, &tx)?;
            for (w, h) in notes {
                sum.warnings.push(w);
                sum.hint(h);
            }
            Ok(sum)
        })();
        let _ = match result {
            Ok(s) => tx.send(Event::Done(s)),
            Err(e) => tx.send(Event::Failed(e.to_string())),
        };
    });
    true
}

fn start_restore(app: &VaultpackWindow, st: &Shared) {
    let a = app.global::<App>();
    let (archive, selected, sys, env) = {
        let s = st.borrow();
        let Some(arc) = s.archive.clone() else { return };
        let Some(tree) = s.tree.as_ref() else { return };
        (arc, tree.selected_set(), s.sys.clone(), s.env.clone())
    };
    if selected.is_empty() {
        return;
    }
    let archive_name = a.get_archive_name().to_string();
    let opts = RestoreOptions { selected: Some(selected), policy: ConflictPolicy::from_index(a.get_policy()), remap: remap_of(app), scratch: wifi_scratch(&env), env, system: sys };
    let (tx, rx) = channel();
    let ctl = Control::new();
    {
        let mut s = st.borrow_mut();
        s.rx = Some(rx);
        s.ctl = Some(ctl.clone());
        s.job = Job::Restore;
        s.last_t = Instant::now();
        s.last_done = 0;
        s.speed = 0.0;
    }
    start_job_ui(app, false, &archive_name);
    std::thread::spawn(move || {
        let _ = match vp::run_restore(&archive, &opts, &ctl, &tx) {
            Ok(s) => tx.send(Event::Done(s)),
            Err(e) => tx.send(Event::Failed(e.to_string())),
        };
    });
}

#[cfg_attr(not(windows), allow(dead_code))]
fn handle_drop(a: &VaultpackWindow, st: &Shared, paths: Vec<PathBuf>) {
    let first_vpk = paths.iter().find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("vpk"))).cloned();
    if let Some(v) = first_vpk {
        load_archive(a, st, &v, None);
    } else if a.global::<App>().get_page() == 1 {
        if let Some(p) = paths.into_iter().find(|p| p.is_file()) {
            load_archive(a, st, &p, None);
        }
    } else {
        a.global::<App>().set_page(0);
        add_paths(a, st, paths);
    }
}

fn pump(app: &VaultpackWindow, st: &Shared) {
    #[cfg(windows)]
    {
        let dropped = winapi::take_dropped();
        if !dropped.is_empty() {
            handle_drop(app, st, dropped);
        }
    }
    let mut scans = Vec::new();
    let mut bgs = Vec::new();
    {
        let s = st.borrow();
        while let Ok(x) = s.scan_rx.try_recv() {
            scans.push(x);
        }
        while let Ok(x) = s.bg_rx.try_recv() {
            bgs.push(x);
        }
    }
    if !scans.is_empty() {
        let mut s = st.borrow_mut();
        let mut changed = false;
        for (p, info) in scans {
            if let Some(it) = s.items.iter_mut().find(|i| i.path == p) {
                it.info = Some(info);
                changed = true;
            }
        }
        if changed {
            refresh_items(app, &s);
            update_scan_status(app, &s);
        }
    }
    for bg in bgs {
        let mut s = st.borrow_mut();
        match bg {
            Bg::Browsers(found) => {
                s.browser_sel = vec![true; found.len()];
                s.browsers = found;
                app.global::<App>().set_browsers_loading(false);
                browser_rows(app, &s);
            }
            Bg::Programs(list) => {
                programs_info(app, &list);
                s.programs = Some(list);
                s.programs_loading = false;
            }
            Bg::Running(flags) => {
                for (b, r) in s.browsers.iter_mut().zip(flags) {
                    b.running = r;
                }
                browser_rows(app, &s);
            }
            Bg::UpdateChecked(manual, result) => {
                let a = app.global::<App>();
                match result {
                    Ok(Some(rel)) => {
                        s.update_found = UpdateFound::Available(rel.version.clone());
                        a.set_update_version(rel.version.clone().into());
                        a.set_update_state(3);
                        if !manual {
                            a.set_update_toast_kind(0);
                            a.set_update_toast_text(l(app, &format!("Vaultpack {} is available", rel.version), &format!("الإصدار {} من Vaultpack متاح", rel.version)).into());
                            a.set_update_toast(true);
                        }
                        s.update_rel = Some(rel);
                    }
                    Ok(None) => {
                        s.update_found = UpdateFound::UpToDate;
                        a.set_update_state(2);
                    }
                    Err(t) if manual => {
                        s.update_found = UpdateFound::CheckFailed(t);
                        a.set_update_state(6);
                    }
                    // A quiet check at start that could not reach the server says nothing.
                    Err(_) => a.set_update_state(0),
                }
                update_status(app, &s);
            }
            Bg::Update(m) => on_update_msg(app, &mut s, m),
        }
    }
    let mut events = Vec::new();
    {
        let s = st.borrow();
        if let Some(rx) = &s.rx {
            while let Ok(e) = rx.try_recv() {
                events.push(e);
            }
        }
    }
    if events.is_empty() {
        return;
    }
    let a = app.global::<App>();
    // Progress events arrive far faster than the screen refreshes; keep only the latest of each
    // kind per tick and update the UI once.
    let mut last_file: Option<(String, u64, u64)> = None;
    let mut last_bytes: Option<(u64, u64, u64, u64)> = None;
    let mut end: Option<Result<Summary, String>> = None;
    for ev in events {
        match ev {
            Event::Status(t) => {
                if t == "Verifying" {
                    a.set_job_phase(2);
                }
                a.set_job_status(status_text(app, &t).into());
            }
            Event::Scan { files, bytes } => {
                a.set_job_phase(1);
                a.set_job_status(format!("{}{} {}", files_text(app, files), l(app, ",", "،"), fmt_size(bytes)).into());
            }
            Event::Warning(w) => a.set_job_status(status_text(app, &w).into()),
            Event::File { name, index, total } => last_file = Some((name, index, total)),
            Event::Bytes { done, total, file_done, file_total } => {
                if a.get_job_phase() == 0 {
                    a.set_job_phase(1);
                }
                last_bytes = Some((done, total, file_done, file_total));
            }
            Event::Done(sum) => end = Some(Ok(sum)),
            Event::Failed(msg) => end = Some(Err(msg)),
        }
    }
    let of = l(app, "of", "من");
    if let Some((name, index, total)) = last_file {
        a.set_current_file(name.into());
        a.set_files_done(format!("{} {} {}", fmt_count(index), of, fmt_count(total)).into());
    }
    if let Some((done, total, file_done, file_total)) = last_bytes {
        let mut s = st.borrow_mut();
        let now = Instant::now();
        let dt = now.duration_since(s.last_t).as_secs_f64();
        if dt >= 0.4 {
            let inst = done.saturating_sub(s.last_done) as f64 / dt;
            s.speed = if s.speed == 0.0 { inst } else { s.speed * 0.7 + inst * 0.3 };
            s.last_t = now;
            s.last_done = done;
        }
        let eta = if s.speed > 1.0 { total.saturating_sub(done) as f64 / s.speed } else { f64::INFINITY };
        a.set_overall(if total == 0 { 0.0 } else { (done as f64 / total as f64) as f32 });
        a.set_file_progress(if file_total == 0 { 0.0 } else { (file_done as f64 / file_total as f64) as f32 });
        a.set_current_size(if file_total > 0 { fmt_size(file_total) } else { String::new() }.into());
        a.set_counters(format!("{} {} {}", fmt_size(done), of, fmt_size(total)).into());
        a.set_speed(format!("{}/s", fmt_size(s.speed as u64)).into());
        a.set_eta(fmt_eta(eta).into());
    }
    if let Some(r) = end {
        finish(app, st, r);
    }
}

fn finish(app: &VaultpackWindow, st: &Shared, result: Result<Summary, String>) {
    let job = {
        let mut s = st.borrow_mut();
        let j = s.job;
        s.job = Job::None;
        s.rx = None;
        s.ctl = None;
        j
    };
    match result {
        Ok(sum) => {
            let issues = !sum.skipped.is_empty() || !sum.failed.is_empty() || !sum.warnings.is_empty();
            let title = match (job, issues) {
                (Job::Backup, false) => l(app, "Backup finished", "اكتمل النسخ"),
                (Job::Backup, true) => l(app, "Backup finished with warnings", "اكتمل النسخ مع تحذيرات"),
                (_, false) => l(app, "Restore finished", "اكتملت الاستعادة"),
                (_, true) => l(app, "Restore finished with warnings", "اكتملت الاستعادة مع تحذيرات"),
            };
            let mut text = String::new();
            // In Arabic each line starts with a right-to-left mark, so a line that opens with a
            // Latin word (such as "Windows" or "Wi-Fi") still reads right to left.
            let ar = app.global::<Theme>().get_rtl();
            let rl = if ar { "\u{200F}" } else { "" };
            let tr = |s: &str| if ar { vp::help::arabic(s) } else { s.to_string() };
            if let Some(o) = &sum.output {
                text.push_str(&format!("{}{} {}\n", rl, l(app, "Archive:", "الأرشيف:"), o.display()));
            }
            text.push_str(&format!("{}{} {}\n", rl, l(app, "Done:", "تم:"), fmt_count(sum.done)));
            text.push_str(&format!("{}{} {}\n{}{} {}\n\n", rl, l(app, "Skipped:", "تم تخطيه:"), sum.skipped.len(), rl, l(app, "Failed:", "فشل:"), sum.failed.len()));
            // Tips only when something actually went wrong; a clean run shows none.
            if issues && !sum.help.is_empty() {
                text.push_str(&format!("{}{}\n", rl, l(app, "How to fix:", "طريقة الحل:")));
                // A bullet before the mark would turn the line back to left-to-right, so Arabic
                // lines go without one.
                for h in &sum.help {
                    text.push_str(&if ar { format!("{}{}\n", rl, h.ar) } else { format!("\u{2022} {}\n", h.en) });
                }
                text.push('\n');
            }
            let (skip, fail, warn) = if ar { ("تم تخطيه", "فشل", "تحذير") } else { ("SKIPPED ", "FAILED  ", "WARNING ") };
            for (p, r) in sum.skipped.iter().take(200) {
                text.push_str(&format!("{}{}  {}{}  ({})\n", rl, skip, p, if ar { "\u{200E}" } else { "" }, tr(r)));
            }
            for (p, r) in sum.failed.iter().take(200) {
                text.push_str(&format!("{}{}  {}{}  ({})\n", rl, fail, p, if ar { "\u{200E}" } else { "" }, tr(r)));
            }
            for w in &sum.warnings {
                text.push_str(&format!("{}{}  {}\n", rl, warn, tr(w)));
            }
            if !sum.manual_programs.is_empty() {
                text.push_str(&format!("\n{}{} ({}):\n{}\n", rl, l(app, "Install these yourself", "ثبّت هذه بنفسك"), sum.manual_programs.len(), presets::programs_text(&sum.manual_programs)));
            }
            let manual = !sum.manual_programs.is_empty();
            {
                let mut s = st.borrow_mut();
                s.last_log = sum.log();
                s.manual = sum.manual_programs.clone();
                if let (Job::Backup, Some(o)) = (job, &sum.output) {
                    s.settings.remember(o);
                }
            }
            save_settings(st);
            recent_rows(app, st);
            show_summary(app, &title, &text, manual, if issues { 1 } else { 0 });
        }
        Err(msg) => {
            let cancelled = msg == VaultError::Cancelled.to_string();
            let title = match (cancelled, job) {
                (true, Job::Backup) => l(app, "Backup cancelled", "أُلغي النسخ"),
                (true, _) => l(app, "Restore cancelled", "أُلغيت الاستعادة"),
                (false, Job::Backup) => l(app, "Backup failed", "فشل النسخ"),
                (false, _) => l(app, "Restore failed", "فشلت الاستعادة"),
            };
            let raw = msg.trim_start_matches("System command failed: ").to_string();
            let msg = match (cancelled, explain_failure(&raw)) {
                // The error was itself a tip: show it alone, in the UI language.
                (false, Some(h)) if raw == h.en => l(app, h.en, &format!("\u{200F}{}", h.ar)),
                (false, Some(h)) => format!("{}\n\n{}", l(app, h.en, &format!("\u{200F}{}", h.ar)), l(app, &raw, &vp::help::arabic(&raw))),
                _ => raw,
            };
            show_summary(app, &title, &msg, false, 2);
            st.borrow_mut().last_log = msg;
        }
    }
}

/// Plain-language cause and fix for an error that stopped a whole backup or restore. The raw
/// message is still shown under it for support.
fn explain_failure(msg: &str) -> Option<vp::help::Hint> {
    use vp::help::Hint;
    // A tip that was sent as the error itself (for example: only Wi-Fi was chosen and there was none).
    if let Some(h) = vp::help::ALL.iter().find(|h| msg.contains(h.en)) {
        return Some(*h);
    }
    let m = msg.to_lowercase();
    Some(if m.contains("os error 112") || m.contains("os error 39") || m.contains("not enough space") {
        Hint { en: "Drive is full. Free some space or pick another drive.", ar: "القرص ممتلئ. وفّر مساحة أو اختر قرصًا آخر." }
    } else if m.contains("os error 5)") || m.contains("access is denied") || m.contains("permission denied") {
        Hint { en: "No access to that folder. Pick another one, or relaunch as admin.", ar: "لا يمكن الوصول إلى هذا المجلد. اختر مجلدًا آخر أو أعد التشغيل كمسؤول." }
    } else if m.contains("os error 3)") || m.contains("os error 2)") || m.contains("os error 21") {
        Hint { en: "Drive or folder not found. Reconnect it and try again.", ar: "القرص أو المجلد غير موجود. أعد توصيله وحاول مجددًا." }
    } else if m.contains("os error 32") || m.contains("os error 33") {
        Hint { en: "A file is in use. Close other programs and try again.", ar: "ملف قيد الاستخدام. أغلق البرامج الأخرى وحاول مجددًا." }
    } else if m.contains("wrong password") {
        Hint { en: "Wrong password (case matters), or the archive is damaged.", ar: "كلمة المرور خاطئة (تراعي حالة الأحرف) أو الأرشيف تالف." }
    } else if m.contains("not a valid vaultpack archive") || m.contains("integrity check failed") {
        Hint { en: "Archive is damaged. Copy it again and retry.", ar: "الأرشيف تالف. انسخه مجددًا وحاول." }
    } else {
        return None;
    })
}

/// Finds browser profiles off the UI thread: it walks every profile folder to size it.
fn detect_browsers_bg(app: &VaultpackWindow, st: &Shared) {
    let a = app.global::<App>();
    if a.get_browsers_loading() {
        return;
    }
    a.set_browsers_loading(true);
    a.set_browsers_info(l(app, "Looking for browser profiles\u{2026}", "جارٍ البحث عن ملفات المتصفحات\u{2026}").into());
    let s = st.borrow();
    let (env, sys, tx) = (s.env.clone(), s.sys.clone(), s.bg_tx.clone());
    std::thread::spawn(move || {
        let _ = tx.send(Bg::Browsers(presets::detect_browsers(&env, sys.as_ref())));
    });
}

/// Reads the installed-program list off the UI thread (registry and winget can take seconds).
fn detect_programs_bg(app: &VaultpackWindow, st: &Shared) {
    let mut s = st.borrow_mut();
    if s.programs_loading || s.programs.is_some() {
        if let Some(list) = &s.programs {
            programs_info(app, list);
        }
        return;
    }
    s.programs_loading = true;
    app.global::<App>().set_programs_info(l(app, "Looking for installed programs\u{2026}", "جارٍ البحث عن البرامج المثبتة\u{2026}").into());
    let (sys, tx) = (s.sys.clone(), s.bg_tx.clone());
    std::thread::spawn(move || {
        let _ = tx.send(Bg::Programs(presets::list_programs(sys.as_ref())));
    });
}

/// The Restore page's list of recent archives. Archives that were moved or deleted drop out.
fn recent_rows(app: &VaultpackWindow, st: &Shared) {
    let mut s = st.borrow_mut();
    let before = s.settings.recent.len();
    s.settings.recent.retain(|p| Path::new(p).is_file());
    if s.settings.recent.len() != before {
        settings::save(&s.settings);
    }
    let rows: Vec<RecentRow> = s
        .settings
        .recent
        .iter()
        .map(|p| {
            let path = Path::new(p);
            let meta = std::fs::metadata(path).ok();
            let when = meta.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(String::new(), |d| fmt_date(d.as_secs() as i64));
            RecentRow {
                name: path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default().into(),
                folder: path.parent().map(|d| d.display().to_string()).unwrap_or_default().into(),
                size: meta.map_or(String::new(), |m| fmt_size(m.len())).into(),
                when: when.into(),
            }
        })
        .collect();
    app.global::<App>().set_recent_rows(ModelRc::new(VecModel::from(rows)));
}

/// Starts Vaultpack again as administrator with the current selection, the open archive and
/// the page, then closes this window. Passwords are never written to disk, so they are asked again.
fn relaunch_admin(app: &VaultpackWindow, st: &Shared) {
    let prof = profile_from_ui(app, &st.borrow());
    if std::fs::write(settings::data_dir().join("session.json"), serde_json::to_vec(&prof).unwrap_or_default()).is_err() {
        return;
    }
    let mut args = vec!["--resume".to_string(), "--page".to_string(), app.global::<App>().get_page().to_string()];
    if let Some(p) = &st.borrow().archive_path {
        args.push("--archive".into());
        args.push(p.to_string_lossy().to_string());
    }
    if vp::relaunch_elevated(&args).is_ok() {
        let _ = slint::quit_event_loop();
    }
}

fn profile_from_ui(app: &VaultpackWindow, st: &State) -> Profile {
    let a = app.global::<App>();
    Profile { items: st.items.iter().map(|i| i.path.to_string_lossy().to_string()).collect(), excludes: String::new(), browsers: a.get_preset_browsers(), wifi: a.get_preset_wifi(), programs: a.get_preset_programs(), level: a.get_level() }
}

fn apply_profile(app: &VaultpackWindow, st: &Shared, p: Profile) {
    {
        let mut s = st.borrow_mut();
        s.items.clear();
    }
    let a = app.global::<App>();
    a.set_preset_browsers(p.browsers);
    a.set_preset_wifi(p.wifi);
    a.set_preset_programs(p.programs);
    a.set_level(p.level);
    add_paths(app, st, p.items.into_iter().map(PathBuf::from).collect());
    // Presets switched on by a profile need the same detection as switching them on by hand.
    if p.browsers {
        detect_browsers_bg(app, st);
    }
    if p.programs {
        detect_programs_bg(app, st);
    }
}

fn apply_settings(app: &VaultpackWindow, s: &Settings) {
    let a = app.global::<App>();
    let ar = s.language == 1;
    app.global::<Theme>().set_rtl(ar);
    tr_table::apply_tr(&app.global::<Tr>(), ar);
    a.set_default_level(s.level);
    a.set_theme_index(s.theme);
    a.set_language_index(s.language);
    a.set_default_policy(s.policy);
    a.set_update_auto(s.auto_update);
}

/// The Settings line under "Vaultpack <version>", in the current language.
fn update_status(app: &VaultpackWindow, st: &State) {
    let a = app.global::<App>();
    let text = match &st.update_found {
        UpdateFound::NotChecked => l(app, "Vaultpack keeps itself up to date", "يبقى Vaultpack محدّثًا تلقائيًا"),
        UpdateFound::UpToDate => l(app, "You have the latest version", "لديك أحدث إصدار"),
        UpdateFound::Available(v) => l(app, &format!("Version {} is ready to install", v), &format!("الإصدار {} جاهز للتثبيت", v)),
        UpdateFound::CheckFailed(t) => l(app, &t.en, &t.ar),
    };
    if a.get_update_state() != 1 {
        a.set_update_status(text.into());
    }
}

/// Looks for a new version off the UI thread. `manual` checks report every outcome; the one at
/// start only speaks up when there is something to install.
fn check_update(app: &VaultpackWindow, st: &Shared, manual: bool) {
    let a = app.global::<App>();
    if matches!(a.get_update_state(), 1 | 4) {
        return;
    }
    if manual {
        a.set_update_state(1);
        a.set_update_status(l(app, "Checking\u{2026}", "جارٍ البحث\u{2026}").into());
    }
    let tx = st.borrow().bg_tx.clone();
    std::thread::spawn(move || {
        if !manual {
            // Let the window settle first; the check is not urgent.
            std::thread::sleep(Duration::from_secs(3));
        }
        let _ = tx.send(Bg::UpdateChecked(manual, update::check()));
    });
}

fn start_update(app: &VaultpackWindow, st: &Shared) {
    let a = app.global::<App>();
    if a.get_busy() || a.get_update_state() == 4 {
        return;
    }
    let Some(rel) = st.borrow().update_rel.clone() else { return };
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let tx = {
        let mut s = st.borrow_mut();
        s.update_cancel = Some(cancel.clone());
        s.bg_tx.clone()
    };
    a.set_update_toast(false);
    a.set_update_error("".into());
    a.set_update_stage(0);
    a.set_update_progress(0.0);
    a.set_update_detail("".into());
    a.set_update_state(4);
    std::thread::spawn(move || {
        let kind = update::kind();
        update::run(&rel, &kind, &cancel, &|m| {
            let _ = tx.send(Bg::Update(m));
        });
    });
}

fn on_update_msg(app: &VaultpackWindow, s: &mut State, msg: update::Msg) {
    let a = app.global::<App>();
    match msg {
        update::Msg::Stage(stage) => {
            a.set_update_stage(stage as i32);
            if stage != update::Stage::Download {
                a.set_update_progress(1.0);
            }
        }
        update::Msg::Progress { done, total } => {
            a.set_update_progress(if total == 0 { 0.0 } else { (done as f64 / total as f64) as f32 });
            a.set_update_detail(format!("{} {} {}", fmt_size(done), l(app, "of", "من"), fmt_size(total)).into());
        }
        update::Msg::Ready(next) => {
            a.set_update_stage(update::Stage::Restart as i32);
            a.set_update_progress(1.0);
            // Leave the full bar on screen for a moment, then hand over to the new version.
            slint::Timer::single_shot(Duration::from_millis(900), move || {
                if let Some(exe) = next {
                    let _ = std::process::Command::new(exe).spawn();
                }
                let _ = slint::quit_event_loop();
            });
        }
        update::Msg::Failed(t) => {
            s.update_cancel = None;
            a.set_update_error(l(app, &t.en, &t.ar).into());
            a.set_update_state(5);
        }
        update::Msg::Cancelled => {
            s.update_cancel = None;
            a.set_update_state(3);
        }
    }
}

fn resize_dir(i: i32) -> slint::winit_030::winit::window::ResizeDirection {
    use slint::winit_030::winit::window::ResizeDirection as R;
    match i {
        0 => R::East,
        1 => R::West,
        2 => R::South,
        3 => R::SouthEast,
        _ => R::SouthWest,
    }
}

/// Re-applies the blurred backdrop so it matches the theme that is actually showing. Acrylic
/// (Windows 11 22H2 and later) blurs whatever is behind the window; older Windows 11 builds keep
/// Mica, which only tints with the wallpaper.
#[cfg(windows)]
fn apply_backdrop(app: &VaultpackWindow) {
    use slint::winit_030::WinitWindowAccessor;
    let mode = app.global::<App>().get_theme_index();
    let sys_dark = app.global::<Theme>().get_system_dark();
    let dark = mode == 1 || (mode == 0 && sys_dark);
    let rounded = hwnd_of(app).is_some_and(winapi::round_corners);
    app.global::<Theme>().set_dwm_round(rounded);
    // apply_mica also sets the dark title-bar attribute, which acrylic needs too.
    let ok = rounded && app.window().with_winit_window(|win| window_vibrancy::apply_mica(win, Some(dark)).is_ok()).unwrap_or(false);
    if ok {
        if let Some(h) = hwnd_of(app) {
            winapi::acrylic(h);
        }
    }
    app.global::<Theme>().set_glass(ok);
}

#[cfg(windows)]
mod winapi {
    use std::ffi::c_void;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::Mutex;

    #[link(name = "user32")]
    extern "system" {
        fn ChangeWindowMessageFilterEx(hwnd: isize, message: u32, action: u32, filter: *mut c_void) -> i32;
        fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
        fn CallWindowProcW(prev: isize, hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn DragAcceptFiles(hwnd: isize, accept: i32);
        fn DragQueryFileW(hdrop: isize, index: u32, buffer: *mut u16, len: u32) -> u32;
        fn DragFinish(hdrop: isize);
    }

    #[link(name = "ole32")]
    extern "system" {
        fn RevokeDragDrop(hwnd: isize) -> i32;
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attribute: u32, value: *const c_void, size: u32) -> i32;
    }

    const GWLP_WNDPROC: i32 = -4;
    const WM_DROPFILES: u32 = 0x0233;
    const WM_COPYDATA: u32 = 0x004A;
    const WM_COPYGLOBALDATA: u32 = 0x0049;
    const MSGFLT_ALLOW: u32 = 1;

    static ORIGINAL: AtomicIsize = AtomicIsize::new(0);
    static DROPPED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

    unsafe extern "system" fn proc(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize {
        if msg == WM_DROPFILES {
            let hdrop = wparam as isize;
            let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, std::ptr::null_mut(), 0);
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, std::ptr::null_mut(), 0) as usize;
                let mut buf = vec![0u16; len + 1];
                DragQueryFileW(hdrop, i, buf.as_mut_ptr(), (len + 1) as u32);
                if let Ok(mut q) = DROPPED.lock() {
                    q.push(PathBuf::from(String::from_utf16_lossy(&buf[..len])));
                }
            }
            DragFinish(hdrop);
            return 0;
        }
        CallWindowProcW(ORIGINAL.load(Ordering::SeqCst), hwnd, msg, wparam, lparam)
    }

    pub fn enable_elevated_drops(hwnd: isize) {
        unsafe {
            for m in [WM_DROPFILES, WM_COPYDATA, WM_COPYGLOBALDATA] {
                ChangeWindowMessageFilterEx(hwnd, m, MSGFLT_ALLOW, std::ptr::null_mut());
            }
            RevokeDragDrop(hwnd);
            if ORIGINAL.load(Ordering::SeqCst) == 0 {
                let prev = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc as *const () as usize as isize);
                ORIGINAL.store(prev, Ordering::SeqCst);
            }
            DragAcceptFiles(hwnd, 1);
        }
    }

    pub fn take_dropped() -> Vec<PathBuf> {
        DROPPED.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default()
    }

    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, pv: *mut c_void, win_ini: u32) -> i32;
        fn GetDpiForSystem() -> u32;
    }

    /// Top-left corner, in physical pixels, that centres a window of the given logical size
    /// in the primary monitor's work area (the screen minus the taskbar).
    pub fn centred_origin(width: f32, height: f32) -> Option<(i32, i32)> {
        let mut r = [0i32; 4];
        if unsafe { SystemParametersInfoW(0x0030, 0, r.as_mut_ptr() as *mut c_void, 0) } == 0 {
            return None;
        }
        let scale = unsafe { GetDpiForSystem() }.max(96) as f32 / 96.0;
        let (w, h) = ((width * scale) as i32, (height * scale) as i32);
        Some((r[0] + ((r[2] - r[0] - w) / 2).max(0), r[1] + ((r[3] - r[1] - h) / 2).max(0)))
    }

    /// Windows "Animation effects" switch (SPI_GETCLIENTAREAANIMATION).
    pub fn animations_enabled() -> bool {
        let mut on: i32 = 1;
        let ok = unsafe { SystemParametersInfoW(0x1042, 0, &mut on as *mut i32 as *mut c_void, 0) };
        ok == 0 || on != 0
    }

    /// Switches the system backdrop to acrylic (DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW).
    /// Fails, leaving Mica in place, on builds before 22H2.
    pub fn acrylic(hwnd: isize) -> bool {
        let kind: u32 = 3;
        unsafe { DwmSetWindowAttribute(hwnd, 38, &kind as *const u32 as *const c_void, 4) == 0 }
    }

    pub fn round_corners(hwnd: isize) -> bool {
        let pref: u32 = 2;
        unsafe { DwmSetWindowAttribute(hwnd, 33, &pref as *const u32 as *const c_void, 4) == 0 }
    }
}

fn animations_enabled() -> bool {
    #[cfg(windows)]
    {
        winapi::animations_enabled()
    }
    #[cfg(not(windows))]
    {
        true
    }
}

#[cfg(windows)]
fn hwnd_of(app: &VaultpackWindow) -> Option<isize> {
    use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use slint::winit_030::WinitWindowAccessor;
    app.window()
        .with_winit_window(|win| match win.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => Some(h.hwnd.get()),
            _ => None,
        })
        .flatten()
}


fn main() -> Result<(), slint::PlatformError> {
    use slint::winit_030::{winit, EventResult, WinitWindowAccessor};
    // The CPU (skia-software) renderer opens the window about half a second sooner than the
    // Direct3D one, uses roughly 120 MB less memory and does not depend on the graphics driver,
    // which is where black or flickering windows came from. It still draws well over 100 frames
    // a second maximised at 1080p. VAULTPACK_RENDERER=skia switches back to the GPU.
    let renderer = std::env::var("VAULTPACK_RENDERER").unwrap_or_else(|_| "skia-software".into());
    let _ = slint::BackendSelector::new().backend_name("winit".into()).renderer_name(renderer).select();
    let app = VaultpackWindow::new()?;
    let sys: Arc<dyn System> = Arc::new(vp::RealSystem);
    let env = Env::from_system();
    let elevated = sys.is_elevated();
    let settings = settings::load();
    let (scan_tx, scan_rx) = channel();
    let (bg_tx, bg_rx) = channel();
    let tree_model: Rc<VecModel<TreeRow>> = Rc::new(VecModel::default());
    let st: Shared = Rc::new(RefCell::new(State {
        items: Vec::new(),
        browsers: Vec::new(),
        browser_sel: Vec::new(),
        archive: None,
        archive_path: None,
        tree: None,
        ctl: None,
        rx: None,
        job: Job::None,
        scan_tx,
        scan_rx,
        bg_tx,
        bg_rx,
        programs: None,
        programs_loading: false,
        tree_model: tree_model.clone(),
        selected_node: None,
        last_t: Instant::now(),
        last_done: 0,
        speed: 0.0,
        settings: settings.clone(),
        sys: sys.clone(),
        env: env.clone(),
        elevated,
        last_log: String::new(),
        manual: Vec::new(),
        update_rel: None,
        update_found: UpdateFound::NotChecked,
        update_cancel: None,
    }));
    apply_settings(&app, &settings);
    app.global::<App>().set_elevated(elevated);
    app.global::<Theme>().set_motion(if animations_enabled() { 1.0 } else { 0.0 });
    {
        let a = app.global::<App>();
        a.set_level(settings.level);
        a.set_policy(settings.policy);
        a.set_tree_rows(ModelRc::from(tree_model.clone()));
    }
    update_scan_status(&app, &st.borrow());

    let w = app.as_weak();
    app.global::<App>().on_minimize({
        let w = w.clone();
        move || {
            if let Some(a) = w.upgrade() {
                a.window().set_minimized(true);
            }
        }
    });
    app.global::<App>().on_toggle_maximize({
        let w = w.clone();
        move || {
            if let Some(a) = w.upgrade() {
                let m = !a.window().is_maximized();
                a.window().set_maximized(m);
                a.global::<App>().set_maximized(m);
            }
        }
    });
    app.global::<App>().on_close_window(|| {
        let _ = slint::quit_event_loop();
    });
    app.global::<App>().on_drag_window({
        let w = w.clone();
        move || {
            if let Some(a) = w.upgrade() {
                a.window().with_winit_window(|win| {
                    let _ = win.drag_window();
                });
            }
        }
    });
    app.global::<App>().on_resize_window({
        let w = w.clone();
        move |d| {
            if let Some(a) = w.upgrade() {
                a.window().with_winit_window(|win| {
                    let _ = win.drag_resize_window(resize_dir(d));
                });
            }
        }
    });

    app.global::<App>().on_add_files({
        let (w, st) = (w.clone(), st.clone());
        move || {
            if let (Some(a), Some(files)) = (w.upgrade(), rfd::FileDialog::new().pick_files()) {
                add_paths(&a, &st, files);
            }
        }
    });
    app.global::<App>().on_add_folder({
        let (w, st) = (w.clone(), st.clone());
        move || {
            if let (Some(a), Some(dirs)) = (w.upgrade(), rfd::FileDialog::new().pick_folders()) {
                add_paths(&a, &st, dirs);
            }
        }
    });
    app.global::<App>().on_remove_item({
        let (w, st) = (w.clone(), st.clone());
        move |i| {
            if let Some(a) = w.upgrade() {
                {
                    let mut s = st.borrow_mut();
                    if (i as usize) < s.items.len() {
                        s.items.remove(i as usize);
                    }
                }
                let s = st.borrow();
                refresh_items(&a, &s);
                update_scan_status(&a, &s);
            }
        }
    });
    app.global::<App>().on_password_rules(|pw| password_rules(&pw));
    app.global::<App>().on_start_backup({
        let (w, st) = (w.clone(), st.clone());
        move || {
            if let Some(a) = w.upgrade() {
                if !start_backup(&a, &st) {
                    a.global::<App>().set_launch_armed(false);
                }
            }
        }
    });
    app.global::<App>().on_save_profile({
        let (w, st) = (w.clone(), st.clone());
        move || {
            if let Some(a) = w.upgrade() {
                if let Some(p) = rfd::FileDialog::new().add_filter("Vaultpack profile", &["vpkprofile"]).set_file_name("profile.vpkprofile").save_file() {
                    let prof = profile_from_ui(&a, &st.borrow());
                    let written = serde_json::to_vec_pretty(&prof).map_err(|e| e.to_string()).and_then(|b| std::fs::write(&p, b).map_err(|e| e.to_string()));
                    if let Err(e) = written {
                        report(&a, &l(&a, "Profile not saved", "لم يُحفظ الإعداد"), &e);
                    }
                }
            }
        }
    });
    app.global::<App>().on_load_profile({
        let (w, st) = (w.clone(), st.clone());
        move || {
            if let Some(a) = w.upgrade() {
                if let Some(p) = rfd::FileDialog::new().add_filter("Vaultpack profile", &["vpkprofile"]).pick_file() {
                    match std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice::<Profile>(&b).map_err(|_| l(&a, "This file is not a Vaultpack profile.", "هذا الملف ليس إعداد Vaultpack."))) {
                        Ok(prof) => apply_profile(&a, &st, prof),
                        Err(e) => report(&a, &l(&a, "Profile not loaded", "لم يُحمَّل الإعداد"), &e),
                    }
                }
            }
        }
    });
    app.global::<App>().on_preset_changed({
        let (w, st) = (w.clone(), st.clone());
        move |kind, on| {
            let Some(a) = w.upgrade() else { return };
            match kind {
                0 if on => detect_browsers_bg(&a, &st),
                2 if on => detect_programs_bg(&a, &st),
                _ => {}
            }
            update_scan_status(&a, &st.borrow());
        }
    });
    app.global::<App>().on_browser_toggled({
        let (w, st) = (w.clone(), st.clone());
        move |i, v| {
            if let Some(a) = w.upgrade() {
                let mut s = st.borrow_mut();
                if let Some(x) = s.browser_sel.get_mut(i as usize) {
                    *x = v;
                }
                browser_rows(&a, &s);
            }
        }
    });
    app.global::<App>().on_close_browsers({
        let st = st.clone();
        move || {
            // taskkill / tasklist are child processes; keep them off the UI thread.
            let s = st.borrow();
            let sys = s.sys.clone();
            let tx = s.bg_tx.clone();
            let mut images: Vec<String> = s.browsers.iter().filter(|b| b.running).map(|b| b.image.clone()).collect();
            images.sort();
            images.dedup();
            let all: Vec<String> = s.browsers.iter().map(|b| b.image.clone()).collect();
            std::thread::spawn(move || {
                for i in images {
                    sys.kill_process(&i);
                }
                let _ = tx.send(Bg::Running(all.iter().map(|i| sys.process_running(i)).collect()));
            });
        }
    });
    app.global::<App>().on_relaunch_admin({
        let (w, st) = (w.clone(), st.clone());
        move || {
            if let Some(a) = w.upgrade() {
                relaunch_admin(&a, &st);
            }
        }
    });
    app.global::<App>().on_open_archive({
        let (w, st) = (w.clone(), st.clone());
        move || {
            if let Some(a) = w.upgrade() {
                if let Some(p) = rfd::FileDialog::new().add_filter("Vaultpack archive", &["vpk"]).pick_file() {
                    load_archive(&a, &st, &p, None);
                }
            }
        }
    });
    app.global::<App>().on_close_archive({
        let (w, st) = (w.clone(), st.clone());
        move || {
            if let Some(a) = w.upgrade() {
                {
                    let mut s = st.borrow_mut();
                    s.archive = None;
                    s.tree = None;
                    s.archive_path = None;
                    s.selected_node = None;
                    s.tree_model.set_vec(Vec::new());
                }
                let g = a.global::<App>();
                g.set_archive_open(false);
                g.set_needs_password(false);
                g.set_archive_size("".into());
                g.set_archive_password("".into());
                g.set_unlock_error("".into());
                g.set_search("".into());
                g.set_restore_size("".into());
                g.set_resolved_path("".into());
                g.set_restore_need_admin(false);
            }
        }
    });
    app.global::<App>().on_unlock({
        let (w, st) = (w.clone(), st.clone());
        move || {
            if let Some(a) = w.upgrade() {
                let path = st.borrow().archive_path.clone();
                let pw = a.global::<App>().get_archive_password().to_string();
                if let Some(p) = path {
                    load_archive(&a, &st, &p, Some(&pw));
                }
            }
        }
    });
    app.global::<App>().on_search_changed({
        let (w, st) = (w.clone(), st.clone());
        move |q| {
            if let Some(a) = w.upgrade() {
                let changed = st.borrow_mut().tree.as_mut().is_some_and(|t| t.set_query(q.as_str()));
                if changed {
                    refresh_tree(&a, &st);
                }
            }
        }
    });
    app.global::<App>().on_tree_check({
        let (w, st) = (w.clone(), st.clone());
        move |i| {
            if let Some(a) = w.upgrade() {
                {
                    let mut s = st.borrow_mut();
                    if let Some(t) = s.tree.as_mut() {
                        if let Some(&n) = t.visible.get(i as usize) {
                            t.toggle_check(n);
                        }
                    }
                }
                refresh_tree(&a, &st);
            }
        }
    });
    app.global::<App>().on_tree_expand({
        let (w, st) = (w.clone(), st.clone());
        move |i| {
            if let Some(a) = w.upgrade() {
                {
                    let mut s = st.borrow_mut();
                    if let Some(t) = s.tree.as_mut() {
                        if let Some(&n) = t.visible.get(i as usize) {
                            t.toggle_expand(n);
                        }
                    }
                }
                refresh_tree(&a, &st);
            }
        }
    });
    app.global::<App>().on_tree_select({
        let (w, st) = (w.clone(), st.clone());
        move |i| {
            let Some(a) = w.upgrade() else { return };
            {
                let mut s = st.borrow_mut();
                let node = s.tree.as_ref().and_then(|t| t.visible.get(i as usize).copied());
                s.selected_node = node;
            }
            resolve_selected(&a, &st.borrow());
        }
    });
    app.global::<App>().on_remap_changed({
        let (w, st) = (w.clone(), st.clone());
        move || {
            if let Some(a) = w.upgrade() {
                let s = st.borrow();
                check_admin_needs(&a, &s);
                resolve_selected(&a, &s);
            }
        }
    });
    app.global::<App>().on_tree_bulk({
        let (w, st) = (w.clone(), st.clone());
        move |k| {
            if let Some(a) = w.upgrade() {
                if let Some(t) = st.borrow_mut().tree.as_mut() {
                    t.bulk(k);
                }
                refresh_tree(&a, &st);
            }
        }
    });
    app.global::<App>().on_start_restore({
        let (w, st) = (w.clone(), st.clone());
        move || {
            if let Some(a) = w.upgrade() {
                start_restore(&a, &st);
            }
        }
    });
    app.global::<App>().on_browse_root({
        let w = w.clone();
        move || {
            if let (Some(a), Some(p)) = (w.upgrade(), rfd::FileDialog::new().pick_folder()) {
                a.global::<App>().set_restore_root(p.to_string_lossy().to_string().into());
                a.global::<App>().set_restore_mode(1);
                a.global::<App>().invoke_remap_changed();
            }
        }
    });
    app.global::<App>().on_settings_changed({
        let (w, st) = (w.clone(), st.clone());
        move || {
            if let Some(a) = w.upgrade() {
                let g = a.global::<App>();
                let new = {
                    let old = &st.borrow().settings;
                    Settings { last_dir: old.last_dir.clone(), recent: old.recent.clone(), level: g.get_default_level(), theme: g.get_theme_index(), language: g.get_language_index(), policy: g.get_default_policy(), auto_update: g.get_update_auto() }
                };
                let lang_changed = st.borrow().settings.language != new.language;
                tr_table::apply_tr(&a.global::<Tr>(), new.language == 1);
                a.global::<Theme>().set_rtl(new.language == 1);
                settings::save(&new);
                st.borrow_mut().settings = new;
                if lang_changed {
                    // Strings built in Rust follow the language too.
                    let s = st.borrow();
                    update_status(&a, &s);
                    refresh_items(&a, &s);
                    update_scan_status(&a, &s);
                    if !s.browsers.is_empty() {
                        browser_rows(&a, &s);
                    }
                    if let Some(list) = &s.programs {
                        programs_info(&a, list);
                    }
                    check_admin_needs(&a, &s);
                    drop(s);
                    recent_rows(&a, &st);
                }
                #[cfg(windows)]
                apply_backdrop(&a);
            }
        }
    });
    app.global::<App>().on_pause_toggle({
        let (w, st) = (w.clone(), st.clone());
        move || {
            if let Some(a) = w.upgrade() {
                if let Some(c) = &st.borrow().ctl {
                    let p = !c.is_paused();
                    c.set_paused(p);
                    a.global::<App>().set_paused(p);
                }
            }
        }
    });
    app.global::<App>().on_cancel_job({
        let st = st.clone();
        move || {
            if let Some(c) = &st.borrow().ctl {
                c.set_paused(false);
                c.cancel();
            }
        }
    });
    app.global::<App>().on_close_summary({
        let w = w.clone();
        move || {
            if let Some(a) = w.upgrade() {
                a.global::<App>().set_summary_open(false);
            }
        }
    });
    app.global::<App>().on_export_log({
        let (w, st) = (w.clone(), st.clone());
        move || {
            let Some(a) = w.upgrade() else { return };
            if let Some(p) = rfd::FileDialog::new().set_file_name("vaultpack-log.txt").save_file() {
                let text = {
                    let s = st.borrow();
                    if s.last_log.is_empty() { "No operations have been run yet.\n".to_string() } else { s.last_log.clone() }
                };
                if let Err(e) = std::fs::write(p, text) {
                    report(&a, &l(&a, "Log not saved", "لم يُحفظ السجل"), &e.to_string());
                }
            }
        }
    });
    app.global::<App>().on_export_programs({
        let (w, st) = (w.clone(), st.clone());
        move || {
            let Some(a) = w.upgrade() else { return };
            if let Some(p) = rfd::FileDialog::new().add_filter("CSV", &["csv"]).add_filter("Text", &["txt"]).set_file_name("programs-to-reinstall.csv").save_file() {
                let csv = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv"));
                let text = {
                    let s = st.borrow();
                    if csv { presets::programs_csv(&s.manual) } else { presets::programs_text(&s.manual) }
                };
                // The summary is showing; a failed export replaces it with the reason.
                if let Err(e) = std::fs::write(p, text) {
                    report(&a, &l(&a, "List not saved", "لم تُحفظ القائمة"), &e.to_string());
                }
            }
        }
    });
    app.global::<App>().on_open_recent({
        let (w, st) = (w.clone(), st.clone());
        move |i| {
            let Some(a) = w.upgrade() else { return };
            let path = st.borrow().settings.recent.get(i as usize).cloned();
            if let Some(p) = path {
                load_archive(&a, &st, Path::new(&p), None);
                // An archive that was moved since drops out of the list.
                recent_rows(&a, &st);
            }
        }
    });
    app.global::<App>().on_forget_recent({
        let (w, st) = (w.clone(), st.clone());
        move |i| {
            let Some(a) = w.upgrade() else { return };
            {
                let mut s = st.borrow_mut();
                if (i as usize) < s.settings.recent.len() {
                    s.settings.recent.remove(i as usize);
                }
            }
            save_settings(&st);
            recent_rows(&a, &st);
        }
    });

    // Updates: the version shown, a note if this start follows an update, then a quiet check.
    app.global::<App>().set_version(env!("CARGO_PKG_VERSION").into());
    update_status(&app, &st.borrow());
    if update::after_start().is_some() {
        let a = app.global::<App>();
        let v = env!("CARGO_PKG_VERSION");
        a.set_update_toast_kind(1);
        a.set_update_toast_text(l(&app, &format!("Updated to version {}", v), &format!("تم التحديث إلى الإصدار {}", v)).into());
        a.set_update_toast(true);
        let w = w.clone();
        slint::Timer::single_shot(Duration::from_secs(6), move || {
            if let Some(a) = w.upgrade() {
                if a.global::<App>().get_update_toast_kind() == 1 {
                    a.global::<App>().set_update_toast(false);
                }
            }
        });
    }
    if settings.auto_update {
        check_update(&app, &st, false);
    }
    app.global::<App>().on_check_update({
        let (w, st) = (w.clone(), st.clone());
        move || {
            if let Some(a) = w.upgrade() {
                check_update(&a, &st, true);
            }
        }
    });
    app.global::<App>().on_start_update({
        let (w, st) = (w.clone(), st.clone());
        move || {
            if let Some(a) = w.upgrade() {
                start_update(&a, &st);
            }
        }
    });
    app.global::<App>().on_cancel_update({
        let st = st.clone();
        move || {
            if let Some(c) = &st.borrow().update_cancel {
                c.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
    });
    app.global::<App>().on_dismiss_update({
        let w = w.clone();
        move || {
            if let Some(a) = w.upgrade() {
                a.global::<App>().set_update_state(3);
            }
        }
    });

    let timer = slint::Timer::default();
    {
        let (w, st) = (w.clone(), st.clone());
        timer.start(slint::TimerMode::Repeated, Duration::from_millis(60), move || {
            if let Some(a) = w.upgrade() {
                pump(&a, &st);
            }
        });
    }

    app.window().on_winit_window_event({
        let (w, st) = (w.clone(), st.clone());
        move |_, ev| {
            if let Some(a) = w.upgrade() {
                match ev {
                    winit::event::WindowEvent::HoveredFile(_) => a.global::<App>().set_dragging(true),
                    winit::event::WindowEvent::HoveredFileCancelled => a.global::<App>().set_dragging(false),
                    winit::event::WindowEvent::ThemeChanged(t) => {
                        a.global::<Theme>().set_system_dark(*t == winit::window::Theme::Dark);
                        #[cfg(windows)]
                        apply_backdrop(&a);
                    }
                    winit::event::WindowEvent::DroppedFile(p) => {
                        a.global::<App>().set_dragging(false);
                        let is_vpk = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("vpk"));
                        if is_vpk || (a.global::<App>().get_page() == 1 && !p.is_dir()) {
                            load_archive(&a, &st, p, None);
                        } else {
                            a.global::<App>().set_page(0);
                            add_paths(&a, &st, vec![p.clone()]);
                        }
                    }
                    _ => {}
                }
            }
            EventResult::Propagate
        }
    });

    recent_rows(&app, &st);
    // `vaultpack <archive>` opens an archive. After a relaunch as administrator:
    // `--resume [--page N] [--archive <path>]` brings back the selection, archive and page.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--resume") {
        if let Some(p) = std::fs::read(settings::data_dir().join("session.json")).ok().and_then(|b| serde_json::from_slice::<Profile>(&b).ok()) {
            apply_profile(&app, &st, p);
        }
        let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1));
        if let Some(arc) = value("--archive") {
            load_archive(&app, &st, Path::new(arc), None);
        }
        if let Some(page) = value("--page").and_then(|p| p.parse::<i32>().ok()) {
            app.global::<App>().set_page(page.clamp(0, 2));
        }
    } else if let Some(first) = args.first().filter(|f| Path::new(f.as_str()).exists()) {
        load_archive(&app, &st, Path::new(first), None);
    }

    // Open centred instead of at the cascading spot Windows picks, which moves on every launch.
    #[cfg(windows)]
    {
        if let Some((x, y)) = winapi::centred_origin(1280.0, 820.0) {
            app.window().set_position(slint::PhysicalPosition::new(x, y));
        }
    }
    app.show()?;
    // Follow Windows' own light/dark setting when Theme = System.
    let sys_dark = app.window().with_winit_window(|win| win.theme().is_none_or(|t| t == winit::window::Theme::Dark)).unwrap_or(true);
    app.global::<Theme>().set_system_dark(sys_dark);
    #[cfg(windows)]
    {
        apply_backdrop(&app);
        if elevated {
            if let Some(h) = hwnd_of(&app) {
                winapi::enable_elevated_drops(h);
            }
        }
    }
    app.run()
}
