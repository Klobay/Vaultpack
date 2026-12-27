use super::*;
use crate::presets::{self, Program};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::{mpsc, Arc, Mutex};

struct Mock {
    elevated: bool,
    calls: Mutex<Vec<String>>,
}

impl System for Mock {
    fn run(&self, program: &str, args: &[&str]) -> Result<String> {
        self.calls.lock().unwrap().push(format!("{} {}", program, args.join(" ")));
        if program == "netsh" && args.contains(&"export") {
            let folder = args.iter().find_map(|a| a.strip_prefix("folder=")).unwrap();
            fs::write(Path::new(folder).join("Wi-Fi-Home.xml"), "<WLANProfile><name>HomeNet</name><key>secret</key></WLANProfile>").unwrap();
        }
        if program == "reg" {
            return Ok("HKEY_LOCAL_MACHINE\\X\\A\r\n    DisplayName    REG_SZ    Git\r\n    DisplayVersion    REG_SZ    2.0\r\n    Publisher    REG_SZ    Git Dev\r\n\r\nHKEY_LOCAL_MACHINE\\X\\B\r\n    DisplayName    REG_SZ    Obscure Tool\r\n".into());
        }
        if program == "winget" && args.first() == Some(&"list") {
            return Ok("Name  Id       Version\n--------------------\nGit   Git.Git  2.0\n".into());
        }
        Ok(String::new())
    }
    fn is_elevated(&self) -> bool {
        self.elevated
    }
    fn process_running(&self, _: &str) -> bool {
        false
    }
    fn kill_process(&self, _: &str) -> bool {
        true
    }
}

fn mock(elevated: bool) -> Arc<Mock> {
    Arc::new(Mock { elevated, calls: Mutex::new(Vec::new()) })
}

fn opts(sources: Vec<Source>, dest: &Path, pw: Option<&str>, sys: Arc<dyn System>) -> BackupOptions {
    BackupOptions { sources, destination: dest.to_path_buf(), level: CompressionLevel::Fast, password: pw.map(|s| s.to_string()), excludes: vec!["*.tmp".into(), "node_modules".into()], use_vss: false, verify: true, env: Env::default(), system: sys }
}

fn ropts(root: &Path, sys: Arc<dyn System>) -> RestoreOptions {
    RestoreOptions { selected: None, policy: ConflictPolicy::Overwrite, remap: Remap { drives: Default::default(), root: Some(root.to_path_buf()) }, env: Env::default(), system: sys, scratch: root.join("scratch") }
}

fn tree(root: &Path) {
    fs::create_dir_all(root.join("sub/empty")).unwrap();
    fs::create_dir_all(root.join("node_modules")).unwrap();
    fs::write(root.join("a.txt"), "hello world".repeat(1000)).unwrap();
    fs::write(root.join("sub/b.bin"), vec![7u8; 9 * 1024 * 1024 + 13]).unwrap();
    fs::write(root.join("sub/ü ñ 日本.txt"), "unicode").unwrap();
    fs::write(root.join("skip.tmp"), "x").unwrap();
    fs::write(root.join("node_modules/x.js"), "x").unwrap();
}

fn roundtrip(pw: Option<&str>) {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("src");
    tree(&src);
    let dest = d.path().join("out.vpk");
    let (tx, _rx) = mpsc::channel();
    let ctl = Control::new();
    let sum = run_backup(&opts(vec![Source::Path { path: src.clone(), group: None }], &dest, pw, mock(false)), &ctl, &tx).unwrap();
    assert!(sum.failed.is_empty());
    assert_eq!(is_encrypted(&dest).unwrap(), pw.is_some());
    let arc = open(&dest, pw).unwrap();
    assert!(arc.manifest.entries.iter().all(|e| !e.path.ends_with(".tmp") && !e.path.contains("node_modules")));
    let restore_root = d.path().join("restored");
    let s = run_restore(&arc, &ropts(&restore_root, mock(false)), &ctl, &tx).unwrap();
    assert!(s.failed.is_empty(), "{:?}", s.failed);
    let (e, _) = arc.manifest.entries.iter().find(|e| e.path.ends_with("b.bin")).map(|e| (e.clone(), 0)).unwrap();
    let t = target_path(&e, &Env::default(), &Remap { drives: Default::default(), root: Some(restore_root.clone()) });
    assert_eq!(fs::read(&t).unwrap().len(), 9 * 1024 * 1024 + 13);
    assert_eq!(fs::read(&t).unwrap(), fs::read(src.join("sub/b.bin")).unwrap());
    let empty = arc.manifest.entries.iter().find(|e| e.path.ends_with("empty")).unwrap();
    assert!(target_path(empty, &Env::default(), &Remap { drives: Default::default(), root: Some(restore_root.clone()) }).is_dir());
    let uni = arc.manifest.entries.iter().find(|e| e.path.ends_with("日本.txt")).unwrap();
    assert_eq!(fs::read_to_string(target_path(uni, &Env::default(), &Remap { drives: Default::default(), root: Some(restore_root) })).unwrap(), "unicode");
}

#[test]
fn roundtrip_unencrypted() {
    roundtrip(None);
}

#[test]
fn roundtrip_encrypted() {
    roundtrip(Some("correct horse"));
}

#[test]
fn wrong_password_fails_cleanly() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("s");
    tree(&src);
    let dest = d.path().join("o.vpk");
    let (tx, _rx) = mpsc::channel();
    run_backup(&opts(vec![Source::Path { path: src, group: None }], &dest, Some("pw1"), mock(false)), &Control::new(), &tx).unwrap();
    assert!(matches!(open(&dest, Some("nope")), Err(VaultError::WrongPassword)));
    assert!(matches!(open(&dest, None), Err(VaultError::PasswordRequired)));
    let raw = fs::read(&dest).unwrap();
    assert!(!raw.windows(5).any(|w| w == b"b.bin"));
}

#[test]
fn corrupt_archive_rejected() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("bad.vpk");
    fs::write(&p, b"not an archive at all, just some bytes that are long enough to pass the length check").unwrap();
    assert!(matches!(open(&p, None), Err(VaultError::InvalidArchive)));
    fs::write(&p, b"x").unwrap();
    assert!(open(&p, None).is_err());
    let src = d.path().join("s");
    tree(&src);
    let dest = d.path().join("o.vpk");
    let (tx, _rx) = mpsc::channel();
    run_backup(&opts(vec![Source::Path { path: src, group: None }], &dest, None, mock(false)), &Control::new(), &tx).unwrap();
    let mut raw = fs::read(&dest).unwrap();
    raw[60] ^= 0xFF;
    raw[200] ^= 0xFF;
    fs::write(&dest, &raw).unwrap();
    let bad = verify_archive(&dest, None, &Control::new(), &tx).unwrap();
    assert!(!bad.is_empty());
    let trunc = &raw[..raw.len() - 5];
    fs::write(&dest, trunc).unwrap();
    assert!(open(&dest, None).is_err());
}

#[test]
fn conflict_policies() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("s");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("f.txt"), "new").unwrap();
    let dest = d.path().join("o.vpk");
    let (tx, _rx) = mpsc::channel();
    let ctl = Control::new();
    run_backup(&opts(vec![Source::Path { path: src.clone(), group: None }], &dest, None, mock(false)), &ctl, &tx).unwrap();
    let arc = open(&dest, None).unwrap();
    let root = d.path().join("r");
    run_restore(&arc, &ropts(&root, mock(false)), &ctl, &tx).unwrap();
    let e = arc.manifest.entries.iter().find(|e| e.path.ends_with("f.txt")).unwrap();
    let t = target_path(e, &Env::default(), &Remap { drives: Default::default(), root: Some(root.clone()) });
    fs::write(&t, "local").unwrap();
    let mut o = ropts(&root, mock(false));
    o.policy = ConflictPolicy::Skip;
    let s = run_restore(&arc, &o, &ctl, &tx).unwrap();
    assert_eq!(fs::read_to_string(&t).unwrap(), "local");
    assert_eq!(s.skipped.len(), 1);
    o.policy = ConflictPolicy::KeepBoth;
    run_restore(&arc, &o, &ctl, &tx).unwrap();
    assert_eq!(fs::read_to_string(&t).unwrap(), "local");
    assert!(fs::read_dir(t.parent().unwrap()).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().contains("(restored)")));
    o.policy = ConflictPolicy::Overwrite;
    run_restore(&arc, &o, &ctl, &tx).unwrap();
    assert_eq!(fs::read_to_string(&t).unwrap(), "new");
    o.policy = ConflictPolicy::OverwriteIfOlder;
    fs::write(&t, "newer-local").unwrap();
    run_restore(&arc, &o, &ctl, &tx).unwrap();
    assert_eq!(fs::read_to_string(&t).unwrap(), "newer-local");
}

#[cfg(unix)]
#[test]
fn symlinks_roundtrip() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("s");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("t.txt"), "t").unwrap();
    std::os::unix::fs::symlink("t.txt", src.join("l")).unwrap();
    let dest = d.path().join("o.vpk");
    let (tx, _rx) = mpsc::channel();
    let ctl = Control::new();
    run_backup(&opts(vec![Source::Path { path: src, group: None }], &dest, None, mock(false)), &ctl, &tx).unwrap();
    let arc = open(&dest, None).unwrap();
    assert!(arc.manifest.entries.iter().any(|e| e.kind == EntryKind::Symlink));
    let root = d.path().join("r");
    let s = run_restore(&arc, &ropts(&root, mock(false)), &ctl, &tx).unwrap();
    assert!(s.failed.is_empty(), "{:?}", s.failed);
}

#[test]
fn tokenising_and_remap() {
    let env = Env::default().with("USERPROFILE", "C:\\Users\\Old").with("APPDATA", "C:\\Users\\Old\\AppData\\Roaming").with("LOCALAPPDATA", "C:\\Users\\Old\\AppData\\Local");
    let (t, d) = paths::tokenise(&env, "C:\\Users\\Old\\AppData\\Roaming\\x\\y.txt");
    assert_eq!(t, "%APPDATA%\\x\\y.txt");
    assert_eq!(d, Some('C'));
    let (t2, _) = paths::tokenise(&env, "D:\\Games\\g.exe");
    assert_eq!(t2, "D:\\Games\\g.exe");
    let new_env = Env::default().with("USERPROFILE", "C:\\Users\\New").with("APPDATA", "C:\\Users\\New\\AppData\\Roaming");
    assert_eq!(paths::resolve(&new_env, &t, d, &Remap::default()), std::path::PathBuf::from("C:\\Users\\New\\AppData\\Roaming\\x\\y.txt"));
    let mut remap = Remap::default();
    remap.drives.insert('D', 'E');
    assert_eq!(paths::resolve(&new_env, &t2, Some('D'), &remap), std::path::PathBuf::from("E:\\Games\\g.exe"));
    let remap_root = Remap { drives: Default::default(), root: Some("/r".into()) };
    assert!(paths::resolve(&new_env, &t2, Some('D'), &remap_root).ends_with("Games/g.exe") || paths::resolve(&new_env, &t2, Some('D'), &remap_root).to_string_lossy().contains("Games"));
}

#[test]
fn protected_locations() {
    let env = Env::default().with("ProgramFiles", "C:\\Program Files").with("SystemRoot", "C:\\Windows").with("USERPROFILE", "C:\\Users\\Me");
    assert!(paths::is_protected(&env, "C:\\Program Files\\App\\a.dll"));
    assert!(paths::is_protected(&env, "C:\\Windows\\System32\\x"));
    assert!(paths::is_protected(&env, "C:\\Users\\Other\\Documents\\x"));
    assert!(!paths::is_protected(&env, "C:\\Users\\Me\\Documents\\x"));
}

#[test]
fn long_path_prefix() {
    let long = format!("C:\\{}", "a\\".repeat(150));
    let p = paths::to_long(std::path::PathBuf::from(&long));
    if cfg!(windows) {
        assert!(p.to_string_lossy().starts_with("\\\\?\\"));
    }
}

#[test]
fn wifi_preset_roundtrip_mocked() {
    let d = tempfile::tempdir().unwrap();
    let sys = mock(true);
    let list = presets::export_wifi(sys.as_ref(), &d.path().join("w")).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "HomeNet");
    let src: Vec<Source> = list.iter().map(|w| Source::Virtual { name: format!("{}.xml", w.name), data: w.xml.clone(), group: format!("wifi/{}", w.name) }).collect();
    let dest = d.path().join("w.vpk");
    let (tx, _rx) = mpsc::channel();
    let ctl = Control::new();
    run_backup(&opts(src, &dest, Some("pw"), sys.clone()), &ctl, &tx).unwrap();
    let arc = open(&dest, Some("pw")).unwrap();
    let s = run_restore(&arc, &ropts(d.path(), sys.clone()), &ctl, &tx).unwrap();
    assert_eq!(s.done, 1);
    assert!(sys.calls.lock().unwrap().iter().any(|c| c.starts_with("netsh wlan add profile")));
    let denied = presets::export_wifi(mock(false).as_ref(), &d.path().join("w2"));
    assert!(denied.is_err());
}

#[test]
fn programs_preset_mocked() {
    let sys = mock(true);
    let list = presets::list_programs(sys.as_ref());
    assert_eq!(list.len(), 2);
    let git = list.iter().find(|p| p.name == "Git").unwrap();
    assert_eq!(git.winget_id.as_deref(), Some("Git.Git"));
    assert!(list.iter().find(|p| p.name == "Obscure Tool").unwrap().winget_id.is_none());
    let d = tempfile::tempdir().unwrap();
    let src: Vec<Source> = list.iter().map(|p| Source::Virtual { name: format!("{}.json", p.name), data: serde_json::to_vec(p).unwrap(), group: format!("programs/{}", p.name) }).collect();
    let dest = d.path().join("p.vpk");
    let (tx, _rx) = mpsc::channel();
    let ctl = Control::new();
    run_backup(&opts(src, &dest, None, sys.clone()), &ctl, &tx).unwrap();
    let arc = open(&dest, None).unwrap();
    let mut o = ropts(d.path(), sys.clone());
    o.selected = Some((0..arc.manifest.entries.len()).collect::<HashSet<_>>());
    let s = run_restore(&arc, &o, &ctl, &tx).unwrap();
    assert_eq!(s.manual_programs.len(), 1);
    assert!(sys.calls.lock().unwrap().iter().any(|c| c.contains("winget install --id Git.Git")));
    assert!(presets::programs_csv(&s.manual_programs).contains("Obscure Tool"));
    let _: Option<Program> = None;
}

#[test]
fn browser_detection_mocked() {
    let d = tempfile::tempdir().unwrap();
    let ud = d.path().join("Google/Chrome/User Data");
    fs::create_dir_all(ud.join("Default")).unwrap();
    fs::write(ud.join("Default/Preferences"), "{}").unwrap();
    fs::write(ud.join("Default/Bookmarks"), "{}").unwrap();
    fs::write(ud.join("Local State"), "{}").unwrap();
    let env = Env::default().with("LOCALAPPDATA", &d.path().to_string_lossy());
    let found = presets::detect_browsers(&env, mock(false).as_ref());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].browser, "Chrome");
    assert!(found[0].paths().len() >= 3);
}

#[test]
fn cancel_leaves_no_partial() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("s");
    tree(&src);
    let dest = d.path().join("o.vpk");
    let (tx, _rx) = mpsc::channel();
    let ctl = Control::new();
    ctl.cancel();
    let r = run_backup(&opts(vec![Source::Path { path: src, group: None }], &dest, None, mock(false)), &ctl, &tx);
    assert!(matches!(r, Err(VaultError::Cancelled)));
    assert!(!dest.exists());
    assert!(!d.path().join("o.vpk.partial").exists());
}

#[test]
fn zen_and_firefox_detected() {
    let d = tempfile::tempdir().unwrap();
    fs::create_dir_all(d.path().join("zen/Profiles/abc.Default (release)")).unwrap();
    fs::write(d.path().join("zen/Profiles/abc.Default (release)/places.sqlite"), "x").unwrap();
    fs::create_dir_all(d.path().join("Mozilla/Firefox/Profiles/xyz.default")).unwrap();
    let env = Env::default().with("APPDATA", &d.path().to_string_lossy());
    let found = presets::detect_browsers(&env, mock(false).as_ref());
    assert!(found.iter().any(|b| b.browser == "Zen" && b.group().starts_with("browsers/Zen/")));
    assert!(found.iter().any(|b| b.browser == "Firefox"));
    assert!(found.iter().find(|b| b.browser == "Zen").unwrap().paths().len() == 1);
}

/// The token check must give the same answer as the `net session` probe it replaced.
#[cfg(windows)]
#[test]
fn elevation_matches_net_session() {
    use crate::sys::{RealSystem, System};
    let net = std::process::Command::new("net").arg("session").output().map(|o| o.status.success()).unwrap_or(false);
    assert_eq!(RealSystem.is_elevated(), net);
}

/// A PC whose netsh has no Wi-Fi to talk to and which has no winget installed.
struct Bare;

impl System for Bare {
    fn run(&self, program: &str, _: &[&str]) -> Result<String> {
        Err(VaultError::System(format!("{} failed", program)))
    }
    fn run_code(&self, program: &str, _: &[&str]) -> Result<(i32, String)> {
        match program {
            "netsh" => Ok((1, "The Wireless AutoConfig Service (wlansvc) is not running.\r\n".into())),
            _ => Err(std::io::Error::new(std::io::ErrorKind::NotFound, "program not found").into()),
        }
    }
    fn is_elevated(&self) -> bool {
        true
    }
    fn process_running(&self, _: &str) -> bool {
        false
    }
    fn kill_process(&self, _: &str) -> bool {
        false
    }
}

#[test]
fn wifi_export_without_wlan_explains() {
    let d = tempfile::tempdir().unwrap();
    let err = presets::export_wifi(&Bare, &d.path().join("w")).unwrap_err().to_string();
    assert!(err.contains("wlansvc"), "{}", err);
}

#[test]
fn wifi_restore_without_admin_explains() {
    let d = tempfile::tempdir().unwrap();
    let src = vec![Source::Virtual { name: "Home.xml".into(), data: b"<WLANProfile><name>Home</name></WLANProfile>".to_vec(), group: "wifi/Home".into() }];
    let dest = d.path().join("w.vpk");
    let (tx, _rx) = mpsc::channel();
    let ctl = Control::new();
    run_backup(&opts(src, &dest, None, mock(true)), &ctl, &tx).unwrap();
    let arc = open(&dest, None).unwrap();
    let s = run_restore(&arc, &ropts(d.path(), mock(false)), &ctl, &tx).unwrap();
    assert_eq!(s.skipped.len(), 1);
    assert!(s.help.iter().any(|h| *h == crate::help::WIFI_NEEDS_ADMIN));
}

#[test]
fn programs_without_winget_go_manual() {
    let sys = mock(true);
    let list = presets::list_programs(sys.as_ref());
    let d = tempfile::tempdir().unwrap();
    let src: Vec<Source> = list.iter().map(|p| Source::Virtual { name: format!("{}.json", p.name), data: serde_json::to_vec(p).unwrap(), group: format!("programs/{}", p.name) }).collect();
    let dest = d.path().join("p.vpk");
    let (tx, _rx) = mpsc::channel();
    let ctl = Control::new();
    run_backup(&opts(src, &dest, None, sys), &ctl, &tx).unwrap();
    let arc = open(&dest, None).unwrap();
    let s = run_restore(&arc, &ropts(d.path(), Arc::new(Bare)), &ctl, &tx).unwrap();
    assert_eq!(s.manual_programs.len(), 2);
    assert!(s.help.iter().any(|h| *h == crate::help::WINGET_MISSING));
}

#[test]
fn winget_list_parses_any_language() {
    let german = "   - \r   \\ \rName                          ID                    Version   Verfügbar Quelle\r\n\
                  --------------------------------------------------------------------------------------\r\n\
                  Git                           Git.Git               2.45.1              winget\r\n\
                  Microsoft Visual Studio Code  Microsoft.VisualStudi… 1.90      1.91      winget\r\n\
                  7-Zip 24.06 (x64)             7zip.7zip             24.06               winget\r\n";
    let rows = presets::parse_winget_list(german);
    assert_eq!(rows, vec![("Git".to_string(), "Git.Git".to_string()), ("7-Zip 24.06 (x64)".to_string(), "7zip.7zip".to_string())]);
    let english = "Name  Id       Version\n--------------------\nGit   Git.Git  2.0\n";
    assert_eq!(presets::parse_winget_list(english), vec![("Git".to_string(), "Git.Git".to_string())]);
}

#[test]
fn winget_codes_explained() {
    use presets::InstallOutcome::*;
    assert_eq!(presets::winget_outcome(0, "").unwrap(), Installed);
    assert_eq!(presets::winget_outcome(0x8A15_002Bu32 as i32, "No available upgrade found.").unwrap(), AlreadyInstalled);
    assert_eq!(presets::winget_outcome(0x8A15_0109u32 as i32, "").unwrap(), NeedsRestart);
    let running = presets::winget_outcome(0x8A15_0101u32 as i32, "").unwrap_err().to_string();
    assert!(running.contains("close it") && running.contains("0x8A150101"), "{}", running);
    let unknown = presets::winget_outcome(7, "Installer failed with exit code: 1603\r\n").unwrap_err().to_string();
    assert!(unknown.contains("1603"), "{}", unknown);
}

#[test]
fn firefox_profile_registered_fresh() {
    let d = tempfile::tempdir().unwrap();
    let base = d.path().join("Mozilla/Firefox");
    fs::create_dir_all(base.join("Profiles/ab12.default-release")).unwrap();
    presets::register_gecko_profiles(&base, &["ab12.default-release".into()]).unwrap();
    let ini = fs::read_to_string(base.join("profiles.ini")).unwrap();
    assert!(ini.contains("[General]"));
    assert!(ini.contains("Path=Profiles/ab12.default-release"));
    assert!(ini.contains("Name=default-release"));
    assert!(ini.contains("Default=1"));
}

#[test]
fn firefox_profile_replaces_new_install_default() {
    let d = tempfile::tempdir().unwrap();
    let base = d.path();
    fs::create_dir_all(base.join("Profiles/old1.default-release")).unwrap();
    fs::write(base.join("profiles.ini"), "[Install308046B0AF4A39CB]\r\nDefault=Profiles/new9.default-release\r\nLocked=1\r\n\r\n[Profile0]\r\nName=default-release\r\nIsRelative=1\r\nPath=Profiles/new9.default-release\r\nDefault=1\r\n\r\n[General]\r\nStartWithLastProfile=1\r\nVersion=2\r\n").unwrap();
    fs::write(base.join("installs.ini"), "[308046B0AF4A39CB]\r\nDefault=Profiles/new9.default-release\r\nLocked=1\r\n").unwrap();
    presets::register_gecko_profiles(base, &["old1.default-release".into()]).unwrap();
    let ini = fs::read_to_string(base.join("profiles.ini")).unwrap();
    assert!(ini.contains("[Install308046B0AF4A39CB]\r\nDefault=Profiles/old1.default-release\r\nLocked=1"), "{}", ini);
    assert!(ini.contains("[Profile0]\r\nName=default-release\r\nIsRelative=1\r\nPath=Profiles/new9.default-release\r\n\r\n"), "{}", ini);
    assert!(ini.contains("[Profile1]\r\nName=default-release\r\nIsRelative=1\r\nPath=Profiles/old1.default-release\r\nDefault=1"), "{}", ini);
    assert!(fs::read_to_string(base.join("installs.ini")).unwrap().contains("Default=Profiles/old1.default-release"));
    // Registering again does not add a duplicate entry.
    presets::register_gecko_profiles(base, &["old1.default-release".into()]).unwrap();
    assert_eq!(fs::read_to_string(base.join("profiles.ini")).unwrap().matches("Path=Profiles/old1.default-release").count(), 1);
}

/// Backs up a Firefox profile under one user's %APPDATA% and restores it into another's: the
/// profile must land under the new Profiles folder and be listed in the new profiles.ini.
/// Windows-only because restore targets are Windows paths.
#[cfg(windows)]
#[test]
fn firefox_restore_registers_profile() {
    let old = tempfile::tempdir().unwrap();
    let new = tempfile::tempdir().unwrap();
    let prof = old.path().join("Mozilla\\Firefox\\Profiles\\ab12.default-release");
    fs::create_dir_all(&prof).unwrap();
    fs::write(prof.join("places.sqlite"), "bookmarks").unwrap();
    let old_env = Env::default().with("APPDATA", &old.path().to_string_lossy());
    let src = vec![Source::Path { path: prof.clone(), group: Some("browsers/Firefox/ab12.default-release".into()) }];
    let dest = old.path().join("f.vpk");
    let (tx, _rx) = mpsc::channel();
    let ctl = Control::new();
    let mut o = opts(src, &dest, None, mock(true));
    o.env = old_env;
    run_backup(&o, &ctl, &tx).unwrap();
    let arc = open(&dest, None).unwrap();
    let mut r = ropts(new.path(), mock(true));
    r.remap.root = None;
    r.env = Env::default().with("APPDATA", &new.path().to_string_lossy());
    let s = run_restore(&arc, &r, &ctl, &tx).unwrap();
    assert!(s.failed.is_empty(), "{:?}", s.failed);
    let base = new.path().join("Mozilla\\Firefox");
    assert!(base.join("Profiles\\ab12.default-release\\places.sqlite").exists());
    assert!(fs::read_to_string(base.join("profiles.ini")).unwrap().contains("Path=Profiles/ab12.default-release"));
}

#[test]
fn item_lines_translate_to_arabic() {
    use crate::help::arabic;
    assert_eq!(arabic("already exists"), "موجود مسبقًا");
    assert_eq!(arabic("the program is running; close it and try again (winget code 0x8A150101)"), "البرنامج قيد التشغيل؛ أغلقه وحاول مجددًا (رمز winget 0x8A150101\u{200E})");
    assert_eq!(arabic("Destination may not have enough free space (120 MiB free, up to 4096 MiB needed)"), "قد لا تكفي المساحة في الوجهة (120\u{200E} ميغابايت متاحة، وقد يلزم حتى 4096\u{200E} ميغابايت)");
    assert_eq!(arabic("Windows refused it: The Wireless AutoConfig Service (wlansvc) is not running."), "رفضه Windows: The Wireless AutoConfig Service (wlansvc) is not running.\u{200E}");
    assert_eq!(arabic("firefox.exe was open during the restore"), "كان firefox.exe\u{200E} مفتوحًا أثناء الاستعادة");
    // Text that is not one of ours (a path, a message from Windows) is left alone.
    assert_eq!(arabic("C:\\Users\\me\\a.txt"), "C:\\Users\\me\\a.txt");
    // Every English template the core writes must stay in step with the table.
    for (code, _) in [(0x8A15_0101u32, ()), (0x8A15_0008, ()), (0x8A15_0010, ()), (0x8A15_0014, ()), (0x8A15_0105, ()), (0x8A15_010F, ())] {
        let msg = presets::winget_outcome(code as i32, "").unwrap_err().to_string().trim_start_matches("System command failed: ").to_string();
        assert!(arabic(&msg).contains("رمز winget"), "{}", msg);
        assert!(!arabic(&msg).starts_with("the "), "{}", msg);
    }
}

/// A clean run must carry no tips and no warnings, whatever presets it included.
#[test]
fn clean_runs_have_no_tips() {
    let d = tempfile::tempdir().unwrap();
    let ud = d.path().join("src/Default");
    fs::create_dir_all(&ud).unwrap();
    fs::write(ud.join("Bookmarks"), "{}").unwrap();
    let sys = mock(true);
    let mut src = vec![Source::Path { path: ud.clone(), group: Some("browsers/Chrome/Default".into()) }];
    src.push(Source::Virtual { name: "Git.json".into(), data: serde_json::to_vec(&Program { name: "Git".into(), version: "2".into(), publisher: String::new(), winget_id: Some("Git.Git".into()) }).unwrap(), group: "programs/Git".into() });
    let dest = d.path().join("c.vpk");
    let (tx, _rx) = mpsc::channel();
    let ctl = Control::new();
    let b = run_backup(&opts(src, &dest, None, sys.clone()), &ctl, &tx).unwrap();
    assert!(b.help.is_empty() && b.skipped.is_empty() && b.failed.is_empty(), "{:?}", b.help);
    let arc = open(&dest, None).unwrap();
    let s = run_restore(&arc, &ropts(&d.path().join("out"), sys), &ctl, &tx).unwrap();
    assert!(s.help.is_empty(), "{:?}", s.help);
    assert!(s.warnings.is_empty() && s.skipped.is_empty() && s.failed.is_empty());
}

/// A `System` that only implements `run`, and whose tools are all missing.
struct OnlyRun;

impl System for OnlyRun {
    fn run(&self, _: &str, _: &[&str]) -> Result<String> {
        Err(std::io::Error::new(std::io::ErrorKind::NotFound, "program not found").into())
    }
    fn is_elevated(&self) -> bool {
        true
    }
    fn process_running(&self, _: &str) -> bool {
        false
    }
    fn kill_process(&self, _: &str) -> bool {
        false
    }
}

/// The default `run_code` keeps a tool that cannot start as `NotFound`, as its doc says, so a
/// missing winget sends programs to manual install instead of counting as failed installs.
#[test]
fn default_run_code_keeps_missing_tool() {
    match OnlyRun.run_code("winget", &[]) {
        Err(VaultError::Io(e)) => assert_eq!(e.kind(), std::io::ErrorKind::NotFound),
        other => panic!("expected NotFound, got {:?}", other.map(|(c, _)| c)),
    }
}

/// A profiles.ini that exists but cannot be read is left alone, not replaced by one that lists
/// only the restored profiles.
#[test]
fn unreadable_profiles_ini_is_not_overwritten() {
    let d = tempfile::tempdir().unwrap();
    // Not valid UTF-8: reading fails, but the file could still be written over.
    let original = b"[Profile0]\nName=Work \xff\nPath=Profiles/old.work\n".to_vec();
    fs::write(d.path().join("profiles.ini"), &original).unwrap();
    assert!(presets::register_gecko_profiles(d.path(), &["abc.default-release".into()]).is_err());
    assert_eq!(fs::read(d.path().join("profiles.ini")).unwrap(), original);
}
