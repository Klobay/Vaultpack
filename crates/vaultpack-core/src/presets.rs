use crate::error::{Result, VaultError};
use crate::paths::Env;
use crate::sys::System;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserKind {
    Chromium,
    Firefox,
}

#[derive(Debug, Clone)]
pub struct BrowserProfile {
    pub browser: String,
    pub name: String,
    pub dir: PathBuf,
    pub size: u64,
    pub kind: BrowserKind,
    pub image: String,
    pub running: bool,
    pub shared: Vec<PathBuf>,
}

impl BrowserProfile {
    pub fn group(&self) -> String {
        format!("browsers/{}/{}", self.browser, self.name)
    }

    pub fn paths(&self) -> Vec<PathBuf> {
        match self.kind {
            BrowserKind::Firefox => vec![self.dir.clone()],
            BrowserKind::Chromium => {
                let mut v = Vec::new();
                for f in ["Bookmarks", "Preferences", "Secure Preferences", "History", "Login Data", "Login Data For Account", "Web Data", "Favicons", "Extension State", "Network\\Cookies", "Cookies", "Extensions", "Local Extension Settings", "Sync Extension Settings", "Managed Extension Settings", "Extension Rules", "Extension Scripts"] {
                    let p = self.dir.join(f.replace('\\', std::path::MAIN_SEPARATOR_STR));
                    if p.exists() {
                        v.push(p);
                    }
                }
                v.extend(self.shared.iter().filter(|p| p.exists()).cloned());
                v
            }
        }
    }
}

pub fn dir_size(p: &Path) -> u64 {
    WalkDir::new(p).into_iter().filter_map(|e| e.ok()).filter(|e| e.file_type().is_file()).filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()
}

fn chromium_profiles(browser: &str, image: &str, root: PathBuf, opera_style: bool, sys: &dyn System) -> Vec<BrowserProfile> {
    if !root.is_dir() {
        return Vec::new();
    }
    let running = sys.process_running(image);
    let shared = vec![root.join("Local State")];
    let mut out = Vec::new();
    if opera_style {
        out.push(BrowserProfile { browser: browser.into(), name: "Default".into(), dir: root.clone(), size: dir_size(&root), kind: BrowserKind::Chromium, image: image.into(), running, shared: Vec::new() });
        return out;
    }
    if let Ok(rd) = fs::read_dir(&root) {
        for e in rd.filter_map(|e| e.ok()) {
            let name = e.file_name().to_string_lossy().to_string();
            if e.path().is_dir() && (name == "Default" || name.starts_with("Profile ") || name == "Guest Profile") && e.path().join("Preferences").exists() {
                let paths_size = dir_size(&e.path());
                out.push(BrowserProfile { browser: browser.into(), name, dir: e.path(), size: paths_size, kind: BrowserKind::Chromium, image: image.into(), running, shared: shared.clone() });
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Firefox-family browsers: name, process image, and the folders under %APPDATA% that hold
/// `profiles.ini` and `Profiles`.
pub const GECKO: [(&str, &str, &[&str]); 4] = [
    ("Firefox", "firefox.exe", &["Mozilla", "Firefox"]),
    ("Zen", "zen.exe", &["zen"]),
    ("LibreWolf", "librewolf.exe", &["LibreWolf"]),
    ("Waterfox", "waterfox.exe", &["Waterfox"]),
];

/// The process image of a Firefox-family browser, or None for Chromium-family names.
pub fn gecko_image(browser: &str) -> Option<&'static str> {
    GECKO.iter().find(|(b, _, _)| *b == browser).map(|(_, i, _)| *i)
}

pub fn detect_browsers(env: &Env, sys: &dyn System) -> Vec<BrowserProfile> {
    let local = env.get("LOCALAPPDATA").map(PathBuf::from);
    let roaming = env.get("APPDATA").map(PathBuf::from);
    let mut out = Vec::new();
    if let Some(l) = &local {
        out.extend(chromium_profiles("Chrome", "chrome.exe", l.join("Google").join("Chrome").join("User Data"), false, sys));
        out.extend(chromium_profiles("Edge", "msedge.exe", l.join("Microsoft").join("Edge").join("User Data"), false, sys));
        out.extend(chromium_profiles("Brave", "brave.exe", l.join("BraveSoftware").join("Brave-Browser").join("User Data"), false, sys));
        out.extend(chromium_profiles("Vivaldi", "vivaldi.exe", l.join("Vivaldi").join("User Data"), false, sys));
    }
    if let Some(r) = &roaming {
        out.extend(chromium_profiles("Opera", "opera.exe", r.join("Opera Software").join("Opera Stable"), true, sys));
        out.extend(chromium_profiles("Opera GX", "opera.exe", r.join("Opera Software").join("Opera GX Stable"), true, sys));
        for (browser, image, parts) in GECKO {
            let mut base = r.clone();
            for p in parts {
                base = base.join(p);
            }
            let profiles = base.join("Profiles");
            if let Ok(rd) = fs::read_dir(&profiles) {
                let running = sys.process_running(image);
                for e in rd.filter_map(|e| e.ok()).filter(|e| e.path().is_dir()) {
                    let name = e.file_name().to_string_lossy().to_string();
                    out.push(BrowserProfile { browser: browser.into(), name, dir: e.path(), size: dir_size(&e.path()), kind: BrowserKind::Firefox, image: image.into(), running, shared: Vec::new() });
                }
            }
        }
    }
    out
}

type IniSection = (String, Vec<(String, String)>);

fn ini_parse(text: &str) -> Vec<IniSection> {
    let mut out: Vec<IniSection> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            out.push((t[1..t.len() - 1].to_string(), Vec::new()));
        } else if let (Some((k, v)), Some(sec)) = (t.split_once('='), out.last_mut()) {
            sec.1.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    out
}

fn ini_write(secs: &[IniSection]) -> String {
    let mut s = String::new();
    for (name, kv) in secs {
        s.push_str(&format!("[{}]\r\n", name));
        for (k, v) in kv {
            s.push_str(&format!("{}={}\r\n", k, v));
        }
        s.push_str("\r\n");
    }
    s
}

fn ini_get<'a>(kv: &'a [(String, String)], key: &str) -> Option<&'a str> {
    kv.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str())
}

fn ini_set(kv: &mut Vec<(String, String)>, key: &str, value: &str) {
    match kv.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
        Some(e) => e.1 = value.to_string(),
        None => kv.push((key.to_string(), value.to_string())),
    }
}

/// Makes restored Firefox-family profiles usable. Firefox only opens profiles listed in
/// `profiles.ini` next to the `Profiles` folder, so a restored profile folder alone is ignored and
/// Firefox starts empty. This lists each folder (named as it is under `Profiles`), makes one of
/// them the default, and points every install-specific default (`[Install...]` sections and
/// `installs.ini`) at it so an already installed Firefox switches to it.
pub fn register_gecko_profiles(base: &Path, folders: &[String]) -> Result<()> {
    let Some(first) = folders.first() else { return Ok(()) };
    let ini = base.join("profiles.ini");
    // No file yet is fine; one that exists but cannot be read must not be written over, or the
    // profiles it lists would be lost.
    let mut secs = match fs::read_to_string(&ini) {
        Ok(t) => ini_parse(&t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e.into()),
    };
    let same = |a: &str, b: &str| a.replace('\\', "/").eq_ignore_ascii_case(&b.replace('\\', "/"));
    let rel = |f: &str| format!("Profiles/{}", f);
    if !secs.iter().any(|(n, _)| n == "General") {
        secs.insert(0, ("General".into(), vec![("StartWithLastProfile".into(), "1".into()), ("Version".into(), "2".into())]));
    }
    for f in folders {
        let r = rel(f);
        let listed = secs.iter().any(|(n, kv)| n.starts_with("Profile") && ini_get(kv, "Path").is_some_and(|p| same(p, &r)));
        if !listed {
            let mut i = 0;
            while secs.iter().any(|(n, _)| *n == format!("Profile{}", i)) {
                i += 1;
            }
            let name = f.split_once('.').map(|(_, n)| n).filter(|n| !n.is_empty()).unwrap_or(f);
            secs.push((format!("Profile{}", i), vec![("Name".into(), name.into()), ("IsRelative".into(), "1".into()), ("Path".into(), r)]));
        }
    }
    let default = folders.iter().find(|f| f.ends_with(".default-release")).or_else(|| folders.iter().find(|f| f.contains("default"))).unwrap_or(first);
    let dr = rel(default);
    for (n, kv) in secs.iter_mut() {
        if n.starts_with("Profile") {
            let is_default = ini_get(kv, "Path").is_some_and(|p| same(p, &dr));
            kv.retain(|(k, _)| !k.eq_ignore_ascii_case("Default"));
            if is_default {
                kv.push(("Default".into(), "1".into()));
            }
        } else if n.starts_with("Install") {
            ini_set(kv, "Default", &dr);
        }
    }
    fs::create_dir_all(base)?;
    fs::write(&ini, ini_write(&secs))?;
    let installs = base.join("installs.ini");
    if let Ok(t) = fs::read_to_string(&installs) {
        let mut inst = ini_parse(&t);
        for (_, kv) in inst.iter_mut() {
            ini_set(kv, "Default", &dr);
        }
        fs::write(&installs, ini_write(&inst))?;
    }
    Ok(())
}

/// The text a command-line tool printed, trimmed to its meaningful lines, for error messages.
fn tool_text(out: &str) -> String {
    out.lines().map(|l| l.rsplit('\r').next().unwrap_or(l).trim()).filter(|l| !l.is_empty() && l.chars().any(|c| c.is_alphanumeric())).collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Clone)]
pub struct WifiProfile {
    pub name: String,
    pub xml: Vec<u8>,
}

fn xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{}>", tag);
    let close = format!("</{}>", tag);
    let s = xml.find(&open)? + open.len();
    let e = xml[s..].find(&close)? + s;
    Some(xml[s..e].to_string())
}

pub fn export_wifi(sys: &dyn System, scratch: &Path) -> Result<Vec<WifiProfile>> {
    if !sys.is_elevated() {
        return Err(VaultError::System("Exporting Wi-Fi keys requires administrator rights".into()));
    }
    fs::create_dir_all(scratch)?;
    let folder = format!("folder={}", scratch.display());
    let (code, out) = sys.run_code("netsh", &["wlan", "export", "profile", "key=clear", &folder])?;
    if code != 0 {
        let _ = fs::remove_dir_all(scratch);
        return Err(VaultError::System(format!("Windows could not list Wi-Fi networks: {}", tool_text(&out))));
    }
    // The exported files hold the keys in clear text: remove them whether or not reading worked.
    let read = read_wifi_exports(scratch);
    let _ = fs::remove_dir_all(scratch);
    read
}

fn read_wifi_exports(scratch: &Path) -> Result<Vec<WifiProfile>> {
    let mut out = Vec::new();
    for e in fs::read_dir(scratch)?.filter_map(|e| e.ok()) {
        let p = e.path();
        if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("xml")) {
            let data = fs::read(&p)?;
            let text = crate::sys::decode_output(&data);
            let name = xml_tag(&text, "name").unwrap_or_else(|| p.file_stem().unwrap_or_default().to_string_lossy().to_string());
            out.push(WifiProfile { name, xml: data });
        }
    }
    Ok(out)
}

pub fn import_wifi(sys: &dyn System, name: &str, xml: &[u8], scratch: &Path) -> Result<()> {
    fs::create_dir_all(scratch)?;
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let file = scratch.join(format!("{}.xml", safe));
    fs::write(&file, xml)?;
    let arg = format!("filename={}", file.display());
    let r = sys.run_code("netsh", &["wlan", "add", "profile", &arg]);
    let _ = fs::remove_file(&file);
    match r? {
        (0, _) => Ok(()),
        (_, out) => Err(VaultError::System(format!("Windows refused it: {}", tool_text(&out)))),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Program {
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub winget_id: Option<String>,
}

const UNINSTALL_KEYS: [&str; 3] = [
    "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
    "HKLM\\SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
    "HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
];

pub fn parse_reg(text: &str) -> Vec<Program> {
    let mut out = Vec::new();
    let mut cur: Option<(String, String, String, bool)> = None;
    let flush = |cur: &mut Option<(String, String, String, bool)>, out: &mut Vec<Program>| {
        if let Some((n, v, p, sys)) = cur.take() {
            if !n.is_empty() && !sys {
                out.push(Program { name: n, version: v, publisher: p, winget_id: None });
            }
        }
    };
    for line in text.lines() {
        let t = line.trim_end();
        if t.starts_with("HKEY") {
            flush(&mut cur, &mut out);
            cur = Some((String::new(), String::new(), String::new(), false));
        } else if let Some((n, v, p, sc)) = cur.as_mut() {
            let tr = t.trim_start();
            let parts: Vec<&str> = tr.splitn(3, "    ").collect();
            if parts.len() == 3 {
                let val = parts[2].trim().to_string();
                match parts[0] {
                    "DisplayName" => *n = val,
                    "DisplayVersion" => *v = val,
                    "Publisher" => *p = val,
                    "SystemComponent" => *sc = val.ends_with('1'),
                    _ => {}
                }
            }
        }
    }
    flush(&mut cur, &mut out);
    out
}

/// Reads the Name and Id columns of `winget list`. winget translates its column headers into the
/// Windows display language, so the columns are found by position: the header is the line just
/// above the row of dashes, and its first two words start the Name and Id columns.
pub fn parse_winget_list(text: &str) -> Vec<(String, String)> {
    // winget draws a progress spinner with carriage returns; keep only what was left on screen.
    let lines: Vec<&str> = text.lines().map(|l| l.rsplit('\r').next().unwrap_or(l)).collect();
    let Some(sep) = lines.iter().position(|l| {
        let t = l.trim();
        t.len() >= 10 && t.chars().all(|c| c == '-')
    }) else {
        return Vec::new();
    };
    let Some(head) = lines[..sep].iter().rev().find(|l| !l.trim().is_empty()) else { return Vec::new() };
    let head: Vec<char> = head.chars().collect();
    let starts: Vec<usize> = (0..head.len()).filter(|&i| head[i] != ' ' && (i == 0 || head[i - 1] == ' ')).collect();
    if starts.len() < 3 {
        return Vec::new();
    }
    let (id_col, ver_col) = (starts[1], starts[2]);
    let mut out = Vec::new();
    for l in lines.iter().skip(sep + 1) {
        let chars: Vec<char> = l.chars().collect();
        if chars.len() <= id_col || l.trim().is_empty() {
            continue;
        }
        let name: String = chars[..id_col].iter().collect();
        let end = ver_col.min(chars.len());
        let id: String = chars[id_col..end].iter().collect();
        let (name, id) = (name.trim().to_string(), id.trim().to_string());
        // A cut-off Id ends in an ellipsis and would not install.
        if !name.is_empty() && !id.is_empty() && !id.contains(' ') && !id.ends_with('\u{2026}') {
            out.push((name, id));
        }
    }
    out
}

fn norm_name(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

pub fn list_programs(sys: &dyn System) -> Vec<Program> {
    let mut all: Vec<Program> = Vec::new();
    for key in UNINSTALL_KEYS {
        if let Ok(text) = sys.run("reg", &["query", key, "/s"]) {
            all.extend(parse_reg(&text));
        }
    }
    all.sort_by(|a, b| norm_name(&a.name).cmp(&norm_name(&b.name)).then(a.version.cmp(&b.version)));
    all.dedup_by(|a, b| norm_name(&a.name) == norm_name(&b.name) && a.version == b.version);
    let winget = sys.run("winget", &["list", "--accept-source-agreements", "--disable-interactivity"]).map(|t| parse_winget_list(&t)).unwrap_or_default();
    let tmp = std::env::temp_dir().join(format!("vaultpack-winget-{}.json", std::process::id()));
    let mut exported_ids: Vec<String> = Vec::new();
    if sys.run("winget", &["export", "-o", &tmp.to_string_lossy(), "--accept-source-agreements", "--disable-interactivity"]).is_ok() {
        if let Ok(data) = fs::read(&tmp) {
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&data) {
                if let Some(srcs) = v.get("Sources").and_then(|s| s.as_array()) {
                    for s in srcs {
                        if let Some(pk) = s.get("Packages").and_then(|p| p.as_array()) {
                            for p in pk {
                                if let Some(id) = p.get("PackageIdentifier").and_then(|i| i.as_str()) {
                                    exported_ids.push(id.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
        let _ = fs::remove_file(&tmp);
    }
    for p in all.iter_mut() {
        let n = norm_name(&p.name);
        let hit = winget.iter().find(|(wn, _)| norm_name(wn) == n).or_else(|| winget.iter().find(|(wn, _)| !n.is_empty() && (norm_name(wn).starts_with(&n) || n.starts_with(&norm_name(wn))) && norm_name(wn).len() > 3));
        if let Some((_, id)) = hit {
            if exported_ids.is_empty() || exported_ids.contains(id) {
                p.winget_id = Some(id.clone());
            }
        }
    }
    all
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallOutcome {
    Installed,
    AlreadyInstalled,
    NeedsRestart,
}

/// Installs a program through winget. A missing winget is an `Io` error of kind `NotFound`;
/// any other failure carries winget's reason in plain words.
pub fn install_program(sys: &dyn System, p: &Program) -> Result<InstallOutcome> {
    let Some(id) = &p.winget_id else { return Err(VaultError::System("not in the winget catalog".into())) };
    let (code, out) = sys.run_code("winget", &["install", "--id", id, "-e", "--accept-source-agreements", "--accept-package-agreements", "--disable-interactivity"])?;
    winget_outcome(code, &out)
}

/// Turns a winget exit code into an outcome or a reason the user can act on. The codes are
/// winget's documented APPINSTALLER_CLI_ERROR_* and installer return values.
pub fn winget_outcome(code: i32, out: &str) -> Result<InstallOutcome> {
    let c = code as u32;
    let why = match c {
        0 => return Ok(InstallOutcome::Installed),
        0x8A15_002B | 0x8A15_0061 | 0x8A15_010D | 0x8A15_010E => return Ok(InstallOutcome::AlreadyInstalled),
        0x8A15_0109 | 0x8A15_010B => return Ok(InstallOutcome::NeedsRestart),
        0x8A15_0005 | 0x8A15_010C => "the install was cancelled, for example because the Windows permission prompt was declined",
        0x8A15_0008 => "the installer could not be downloaded; check the internet connection",
        0x8A15_000B | 0x8A15_0015 => "winget's package sources are broken; run \"winget source reset --force\" as administrator",
        0x8A15_0010 => "no installer of this program fits this PC (another processor type or Windows version)",
        0x8A15_0011 => "the downloaded installer did not match its expected checksum, so winget refused to run it; try again later",
        0x8A15_0014 | 0x8A15_0017 => "winget no longer has a package with this ID; it may have been renamed or removed",
        0x8A15_0101 | 0x8A15_0111 => "the program is running; close it and try again",
        0x8A15_0102 => "another installation was already running; wait for it to finish and try again",
        0x8A15_0103 => "files the installer needs are in use; restart Windows and try again",
        0x8A15_0104 | 0x8A15_0110 => "something this program depends on could not be installed",
        0x8A15_0105 => "the disk is full",
        0x8A15_0106 => "the PC ran out of memory",
        0x8A15_0107 => "the installer needs an internet connection",
        0x8A15_010A => "Windows must restart before this program can be installed; restart and try again",
        0x8A15_010F => "installing it is blocked by your organization's policy",
        0x8A15_0113 => "this version of Windows is not supported by the program",
        _ => "",
    };
    let detail = tool_text(out);
    let msg = match (why.is_empty(), detail.is_empty()) {
        (false, _) => format!("{} (winget code 0x{:08X})", why, c),
        (true, false) => format!("winget said: {} (code 0x{:08X})", detail, c),
        (true, true) => format!("winget stopped with code 0x{:08X}", c),
    };
    Err(VaultError::System(msg))
}

pub fn programs_csv(list: &[Program]) -> String {
    let mut s = String::from("Name,Version,Publisher\n");
    for p in list {
        s.push_str(&format!("\"{}\",\"{}\",\"{}\"\n", p.name.replace('"', "\"\""), p.version.replace('"', "\"\""), p.publisher.replace('"', "\"\"")));
    }
    s
}

pub fn programs_text(list: &[Program]) -> String {
    list.iter().map(|p| format!("{} {} - {}", p.name, p.version, p.publisher)).collect::<Vec<_>>().join("\n")
}
