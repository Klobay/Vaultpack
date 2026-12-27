//! In-app updates from the project's GitHub Releases.
//!
//! A release is expected to carry `Vaultpack-Setup.exe`, `Vaultpack-Portable.exe` and
//! `SHA256SUMS.txt` (lines of `<sha256>  <file name>`, as `build.ps1` writes them). Every
//! download is checked against that list before it is used.
//!
//! - An installed copy (an `Uninstall.exe` sits next to it) downloads the installer and runs it
//!   silently with `/UPDATE`; the installer waits for this process to exit, replaces the files
//!   and opens the new version.
//! - A portable copy downloads the new exe next to itself, renames the running exe to
//!   `<name>.old` (Windows allows renaming a running exe), moves the new one into its place and
//!   starts it. The `.old` file is removed on the next start.

use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const API: &str = "https://api.github.com/repos/Klobay/Vaultpack/releases/latest";
pub const SETUP: &str = "Vaultpack-Setup.exe";
pub const PORTABLE: &str = "Vaultpack-Portable.exe";
pub const SUMS: &str = "SHA256SUMS.txt";

/// A message for the user in both app languages.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub en: String,
    pub ar: String,
}

fn t(en: impl Into<String>, ar: impl Into<String>) -> Text {
    Text { en: en.into(), ar: ar.into() }
}

#[derive(Debug, Clone)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Debug, Clone)]
pub struct Release {
    pub version: String,
    pub assets: Vec<Asset>,
}

impl Release {
    fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name.eq_ignore_ascii_case(name))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// Installed with the setup program into this folder.
    Installed(PathBuf),
    /// A single exe the user runs from anywhere: this path.
    Portable(PathBuf),
}

pub fn kind() -> Kind {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("vaultpack.exe"));
    match exe.parent() {
        Some(dir) if dir.join("Uninstall.exe").exists() => Kind::Installed(dir.to_path_buf()),
        _ => Kind::Portable(exe),
    }
}

/// Stages shown on the update screen, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Download = 0,
    Verify = 1,
    Install = 2,
    Restart = 3,
}

pub enum Msg {
    Stage(Stage),
    Progress { done: u64, total: u64 },
    /// Everything is in place; for a portable copy, the exe to start before quitting.
    Ready(Option<PathBuf>),
    Failed(Text),
    Cancelled,
}

/// "v1.2.0" or "1.2" as numbers; anything after '-' or '+' (pre-release, build) is ignored.
pub fn parse_version(s: &str) -> Option<Vec<u64>> {
    let core = s.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next()?;
    core.split('.').map(|p| p.parse::<u64>().ok()).collect()
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(mut a), Some(mut b)) => {
            let n = a.len().max(b.len());
            a.resize(n, 0);
            b.resize(n, 0);
            a > b
        }
        _ => false,
    }
}

/// The hash listed for `name` in a SHA256SUMS file (`<hash>  <name>` or `<hash> *<name>`).
pub fn sum_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let (hash, file) = (it.next()?, it.next()?);
        (file.trim_start_matches('*').eq_ignore_ascii_case(name) && hash.len() == 64).then(|| hash.to_ascii_lowercase())
    })
}

/// An HTTP client for `url`. A proxy set in the environment (HTTPS_PROXY and friends) is used,
/// except for loopback addresses.
fn agent(url: &str) -> ureq::Agent {
    let local = url.contains("://127.0.0.1") || url.contains("://localhost");
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(30)).user_agent(concat!("Vaultpack/", env!("CARGO_PKG_VERSION"))).try_proxy_from_env(!local).build()
}

fn net_error(e: ureq::Error) -> Text {
    match e {
        ureq::Error::Status(403, _) | ureq::Error::Status(429, _) => t("GitHub is limiting update checks right now. Try again in an hour.", "يحدّ GitHub من البحث عن التحديثات الآن. حاول بعد ساعة."),
        ureq::Error::Status(code, _) => t(format!("The update server answered with error {}. Try again later.", code), format!("ردّ خادم التحديثات بالخطأ {}. حاول لاحقًا.", code)),
        ureq::Error::Transport(_) => t("Can't reach the update server. Check your internet connection.", "تعذّر الوصول إلى خادم التحديثات. تحقق من اتصالك بالإنترنت."),
    }
}

/// Asks the release feed at `api` for the latest release and returns it if newer than `current`.
pub fn check_at(api: &str, current: &str) -> Result<Option<Release>, Text> {
    let resp = match agent(api).get(api).set("Accept", "application/vnd.github+json").call() {
        Ok(r) => r,
        // No release published yet.
        Err(ureq::Error::Status(404, _)) => return Ok(None),
        Err(e) => return Err(net_error(e)),
    };
    let body = resp.into_string().map_err(|_| t("The update information could not be read. Try again.", "تعذّرت قراءة معلومات التحديث. حاول مجددًا."))?;
    let v: serde_json::Value = serde_json::from_str(&body).map_err(|_| t("The update information could not be read. Try again.", "تعذّرت قراءة معلومات التحديث. حاول مجددًا."))?;
    let tag = v.get("tag_name").and_then(|x| x.as_str()).unwrap_or_default().to_string();
    if v.get("draft").and_then(|x| x.as_bool()).unwrap_or(false) || v.get("prerelease").and_then(|x| x.as_bool()).unwrap_or(false) || !is_newer(&tag, current) {
        return Ok(None);
    }
    let assets = v
        .get("assets")
        .and_then(|a| a.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| Some(Asset { name: x.get("name")?.as_str()?.to_string(), url: x.get("browser_download_url")?.as_str()?.to_string(), size: x.get("size").and_then(|s| s.as_u64()).unwrap_or(0) }))
                .collect()
        })
        .unwrap_or_default();
    Ok(Some(Release { version: tag.trim_start_matches(['v', 'V']).to_string(), assets }))
}

/// The release feed to ask. `VAULTPACK_UPDATE_FEED` points the app at another feed (for example
/// a test repository's `.../releases/latest`) to try an update without publishing it here.
pub fn feed() -> String {
    std::env::var("VAULTPACK_UPDATE_FEED").ok().filter(|v| v.starts_with("http")).unwrap_or_else(|| API.to_string())
}

pub fn check() -> Result<Option<Release>, Text> {
    check_at(&feed(), env!("CARGO_PKG_VERSION"))
}

enum Fail {
    Cancelled,
    Message(Text),
}

fn io_fail(e: std::io::Error) -> Fail {
    Fail::Message(match e.kind() {
        std::io::ErrorKind::PermissionDenied => t("Vaultpack can't write to its own folder. Move it to a folder you own, or run it as administrator, and try again.", "لا يستطيع Vaultpack الكتابة في مجلده. انقله إلى مجلد تملكه أو شغّله كمسؤول وحاول مجددًا."),
        _ if e.raw_os_error() == Some(112) => t("Not enough disk space for the update. Free some space and try again.", "لا توجد مساحة كافية للتحديث. وفّر مساحة وحاول مجددًا."),
        _ => t(format!("The update could not be saved: {}", e), format!("تعذّر حفظ التحديث: {}", e)),
    })
}

/// Streams `url` into `dest`, hashing as it goes. Reports progress at most every 50 ms.
fn download(url: &str, dest: &Path, size_hint: u64, cancel: &AtomicBool, progress: &mut dyn FnMut(u64, u64)) -> Result<String, Fail> {
    let resp = agent(url).get(url).call().map_err(|e| Fail::Message(net_error(e)))?;
    let total = resp.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(size_hint);
    let mut reader = resp.into_reader();
    let mut out = File::create(dest).map_err(io_fail)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let (mut done, mut last) = (0u64, Instant::now());
    progress(0, total);
    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(out);
            let _ = fs::remove_file(dest);
            return Err(Fail::Cancelled);
        }
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => {
                drop(out);
                let _ = fs::remove_file(dest);
                return Err(Fail::Message(t("The download stopped before it finished. Check your internet connection and try again.", "توقف التنزيل قبل اكتماله. تحقق من اتصالك بالإنترنت وحاول مجددًا.")));
            }
        };
        hasher.update(&buf[..n]);
        if let Err(e) = out.write_all(&buf[..n]) {
            drop(out);
            let _ = fs::remove_file(dest);
            return Err(io_fail(e));
        }
        done += n as u64;
        if last.elapsed() >= Duration::from_millis(50) {
            last = Instant::now();
            progress(done, total.max(done));
        }
    }
    out.sync_all().map_err(io_fail)?;
    progress(done, done);
    Ok(hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect())
}

/// The marker that tells the next start which version it was updated from.
pub fn marker() -> PathBuf {
    crate::settings::data_dir().join("updated-from.txt")
}

/// Runs a whole update in the calling (background) thread and reports through `send`.
pub fn run(release: &Release, kind: &Kind, cancel: &AtomicBool, send: &dyn Fn(Msg)) {
    match run_inner(release, kind, cancel, send) {
        Ok(next) => send(Msg::Ready(next)),
        Err(Fail::Cancelled) => send(Msg::Cancelled),
        Err(Fail::Message(m)) => send(Msg::Failed(m)),
    }
}

fn run_inner(release: &Release, kind: &Kind, cancel: &AtomicBool, send: &dyn Fn(Msg)) -> Result<Option<PathBuf>, Fail> {
    send(Msg::Stage(Stage::Download));
    let wanted = if matches!(kind, Kind::Installed(_)) { SETUP } else { PORTABLE };
    let missing = |name: &str| Fail::Message(t(format!("This release is missing {}. Try again later.", name), format!("هذا الإصدار لا يحتوي على {}. حاول لاحقًا.", name)));
    let asset = release.asset(wanted).ok_or_else(|| missing(wanted))?;
    let sums_asset = release.asset(SUMS).ok_or_else(|| missing(SUMS))?;
    let sums = agent(&sums_asset.url).get(&sums_asset.url).call().map_err(|e| Fail::Message(net_error(e)))?.into_string().map_err(|_| missing(SUMS))?;
    let expected = sum_for(&sums, wanted).ok_or_else(|| missing(SUMS))?;

    let dest = match kind {
        Kind::Portable(exe) => exe.with_file_name(".vaultpack-update.tmp"),
        Kind::Installed(_) => std::env::temp_dir().join(format!("Vaultpack-Setup-{}.exe", release.version)),
    };
    let mut report = |done, total| send(Msg::Progress { done, total });
    let got = download(&asset.url, &dest, asset.size, cancel, &mut report)?;

    send(Msg::Stage(Stage::Verify));
    if got != expected {
        let _ = fs::remove_file(&dest);
        return Err(Fail::Message(t("The download was damaged (its checksum didn't match), so it was not installed. Try again.", "التنزيل تالف (لم يطابق المجموع الاختباري) فلم يُثبَّت. حاول مجددًا.")));
    }
    if cancel.load(Ordering::Relaxed) {
        let _ = fs::remove_file(&dest);
        return Err(Fail::Cancelled);
    }

    send(Msg::Stage(Stage::Install));
    let _ = fs::write(marker(), env!("CARGO_PKG_VERSION"));
    match kind {
        Kind::Portable(exe) => {
            let old = old_path(exe);
            let _ = fs::remove_file(&old);
            fs::rename(exe, &old).map_err(|e| {
                let _ = fs::remove_file(&dest);
                io_fail(e)
            })?;
            if let Err(e) = fs::rename(&dest, exe) {
                // Put the running version back so nothing is lost.
                let _ = fs::rename(&old, exe);
                let _ = fs::remove_file(&dest);
                return Err(io_fail(e));
            }
            Ok(Some(exe.clone()))
        }
        Kind::Installed(dir) => {
            // Refused or failed to start: do not leave the downloaded setup behind.
            launch_installer(&dest, dir).inspect_err(|_| {
                let _ = fs::remove_file(&dest);
            })?;
            Ok(None)
        }
    }
}

fn old_path(exe: &Path) -> PathBuf {
    let name = exe.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "vaultpack.exe".into());
    exe.with_file_name(format!("{}.old", name))
}

/// Starts the downloaded installer with administrator rights, silently, pointed at the current
/// install folder. Windows asks the user for permission; saying no is reported as a failure.
#[cfg(windows)]
fn launch_installer(setup: &Path, dir: &Path) -> Result<(), Fail> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    // NSIS takes /D= last and unquoted, even with spaces.
    let params = format!("/S /UPDATE /D={}", dir.display());
    let (verb, file, args) = (wide("runas".as_ref()), wide(setup.as_os_str()), wide(params.as_ref()));
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), args.as_ptr(), std::ptr::null(), SW_SHOWNORMAL) };
    if (r as isize) <= 32 {
        let _ = fs::remove_file(marker());
        return Err(Fail::Message(t("The update needs administrator permission. Click Update again and choose Yes.", "يحتاج التحديث إلى صلاحيات المسؤول. اضغط تحديث مجددًا واختر نعم.")));
    }
    Ok(())
}

#[cfg(not(windows))]
fn launch_installer(_: &Path, _: &Path) -> Result<(), Fail> {
    Err(Fail::Message(t("Updating an installed copy only works on Windows.", "تحديث النسخة المثبتة يعمل على Windows فقط.")))
}

/// Run at start: removes what an update left behind and returns the version this copy was just
/// updated from, if it was.
pub fn after_start() -> Option<String> {
    if let Kind::Portable(exe) = kind() {
        // A download that was interrupted when the app closed.
        let _ = fs::remove_file(exe.with_file_name(".vaultpack-update.tmp"));
        let old = old_path(&exe);
        // The previous version may still be closing; keep trying for a few seconds.
        std::thread::spawn(move || {
            for _ in 0..40 {
                if !old.exists() || fs::remove_file(&old).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        });
    }
    let from = fs::read_to_string(marker()).ok()?;
    let _ = fs::remove_file(marker());
    let from = from.trim().to_string();
    is_newer(env!("CARGO_PKG_VERSION"), &from).then_some(from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    #[test]
    fn versions_compare() {
        assert!(is_newer("v1.2.0", "1.0.0"));
        assert!(is_newer("1.10.0", "1.9.9"));
        assert!(is_newer("v2", "1.99.99"));
        assert!(!is_newer("v1.2.0", "1.2.0"));
        assert!(!is_newer("1.2", "1.2.0"));
        assert!(!is_newer("v1.1.9", "1.2.0"));
        assert!(!is_newer("nightly", "1.0.0"));
        assert!(is_newer("v1.3.0-beta", "1.2.0"));
    }

    #[test]
    fn sums_parse() {
        let s = "37488ea6d175219e535de29f6385218be743642a349193c3a42e102e89d11fe4  Vaultpack-Portable.exe\r\nEE8587027FBF398968B8F74B9B5F026544BE4D34EB3D72B5F1C4B08B65BCD309 *Vaultpack-Setup.exe\r\n";
        assert_eq!(sum_for(s, PORTABLE).unwrap(), "37488ea6d175219e535de29f6385218be743642a349193c3a42e102e89d11fe4");
        assert_eq!(sum_for(s, SETUP).unwrap(), "ee8587027fbf398968b8f74b9b5f026544be4d34eb3d72b5f1c4b08b65bcd309");
        assert!(sum_for(s, "other.exe").is_none());
    }

    /// A tiny HTTP server answering each request path from a table.
    fn serve(routes: Vec<(&'static str, u16, Vec<u8>)>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut first = String::new();
                r.read_line(&mut first).unwrap();
                loop {
                    let mut h = String::new();
                    if r.read_line(&mut h).unwrap() <= 2 {
                        break;
                    }
                }
                let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
                let (code, body) = routes.iter().find(|(p, _, _)| *p == path).map(|(_, c, b)| (*c, b.clone())).unwrap_or((404, b"nope".to_vec()));
                let mut s = s;
                let _ = write!(s, "HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", code, body.len());
                let _ = s.write_all(&body);
            }
        });
        addr
    }

    fn sha(b: &[u8]) -> String {
        Sha256::digest(b).iter().map(|x| format!("{:02x}", x)).collect()
    }

    fn release(base: &str, tag: &str) -> String {
        format!(r#"{{"tag_name":"{tag}","draft":false,"prerelease":false,"assets":[{{"name":"Vaultpack-Portable.exe","size":12,"browser_download_url":"{base}/p.exe"}},{{"name":"SHA256SUMS.txt","size":1,"browser_download_url":"{base}/sums"}}]}}"#)
    }

    #[test]
    fn check_finds_newer_and_ignores_same() {
        let base = serve(vec![]);
        let api = serve(vec![("/latest", 200, release(&base, "v9.0.0").into_bytes()), ("/same", 200, release(&base, "v1.0.0").into_bytes())]);
        let r = check_at(&format!("{}/latest", api), "1.0.0").unwrap().unwrap();
        assert_eq!(r.version, "9.0.0");
        assert_eq!(r.assets.len(), 2);
        assert!(check_at(&format!("{}/same", api), "1.0.0").unwrap().is_none());
        assert!(check_at(&format!("{}/missing", api), "1.0.0").unwrap().is_none());
        let limited = serve(vec![("/latest", 403, b"rate".to_vec())]);
        assert!(check_at(&format!("{}/latest", limited), "1.0.0").unwrap_err().en.contains("limiting"));
    }

    #[test]
    fn portable_update_swaps_exe_and_rejects_bad_download() {
        let new_exe = b"new version!".to_vec();
        let good_sums = format!("{}  Vaultpack-Portable.exe\r\n", sha(&new_exe));
        let bad_sums = format!("{}  Vaultpack-Portable.exe\r\n", sha(b"something else"));
        let good = serve(vec![("/p.exe", 200, new_exe.clone()), ("/sums", 200, good_sums.into_bytes())]);
        let bad = serve(vec![("/p.exe", 200, new_exe.clone()), ("/sums", 200, bad_sums.into_bytes())]);
        let mk = |base: &str| Release { version: "9.0.0".into(), assets: vec![Asset { name: PORTABLE.into(), url: format!("{}/p.exe", base), size: 12 }, Asset { name: SUMS.into(), url: format!("{}/sums", base), size: 1 }] };

        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("vaultpack.exe");
        fs::write(&exe, b"old version").unwrap();
        let cancel = AtomicBool::new(false);
        let msgs = std::sync::Mutex::new(Vec::new());
        let send = |m: Msg| msgs.lock().unwrap().push(m);

        run(&mk(&bad), &Kind::Portable(exe.clone()), &cancel, &send);
        assert!(matches!(msgs.lock().unwrap().last(), Some(Msg::Failed(t)) if t.en.contains("checksum")));
        assert_eq!(fs::read(&exe).unwrap(), b"old version");
        assert!(!exe.with_file_name(".vaultpack-update.tmp").exists());

        run(&mk(&good), &Kind::Portable(exe.clone()), &cancel, &send);
        assert!(matches!(msgs.lock().unwrap().last(), Some(Msg::Ready(Some(p))) if *p == exe));
        assert_eq!(fs::read(&exe).unwrap(), new_exe);
        assert_eq!(fs::read(old_path(&exe)).unwrap(), b"old version");
        let _ = fs::remove_file(marker());
    }
}

#[cfg(test)]
mod live {
    /// Hits the real release feed; run by hand with `cargo test -- --ignored live`.
    #[test]
    #[ignore]
    fn live_check() {
        let r = super::check_at(super::API, "1.0.0");
        println!("{:?}", r.as_ref().map(|o| o.as_ref().map(|x| (x.version.clone(), x.assets.iter().map(|a| a.name.clone()).collect::<Vec<_>>()))));
        assert!(r.unwrap().is_some());
    }

    /// Downloads the real portable build into a scratch "install" and checks the swap.
    #[test]
    #[ignore]
    fn live_portable_update() {
        let rel = super::check_at(super::API, "1.0.0").unwrap().unwrap();
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("vaultpack.exe");
        std::fs::write(&exe, b"old").unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let last = std::sync::Mutex::new(String::new());
        super::run(&rel, &super::Kind::Portable(exe.clone()), &cancel, &|m| {
            *last.lock().unwrap() = match m {
                super::Msg::Progress { done, total } => format!("progress {}/{}", done, total),
                super::Msg::Stage(s) => format!("stage {:?}", s),
                super::Msg::Ready(p) => format!("ready {:?}", p),
                super::Msg::Failed(t) => format!("failed {}", t.en),
                _ => "other".into(),
            };
            println!("{}", last.lock().unwrap());
        });
        assert!(last.lock().unwrap().starts_with("ready"));
        assert!(std::fs::metadata(&exe).unwrap().len() > 1_000_000);
        let _ = std::fs::remove_file(super::marker());
    }
}
