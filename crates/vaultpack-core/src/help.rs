//! Plain-language explanations shown at the top of a backup or restore summary. Each says what
//! happened, why, and what the user can do about it. They are added once per cause with
//! `Summary::hint`, however many files the cause touched.

pub const WIFI_EXPORT_FAILED: &str = "Wi-Fi networks were not saved. Windows could not list them, which usually means this PC has no Wi-Fi adapter, the adapter is turned off, or the WLAN AutoConfig service is stopped. If this PC uses Wi-Fi, turn Wi-Fi on (or start \"WLAN AutoConfig\" in Services) and back up again. Everything else was saved.";

pub const WIFI_NONE: &str = "No saved Wi-Fi networks were found on this PC, so there was nothing to save for Wi-Fi. Everything else was saved.";

pub const WIFI_NEEDS_ADMIN: &str = "Wi-Fi networks were skipped because Vaultpack is not running as administrator, and Windows only lets administrators add Wi-Fi networks. Choose Restart as administrator, open the same archive and restore only the Wi-Fi items.";

pub const WIFI_IMPORT_FAILED: &str = "Windows refused to add some Wi-Fi networks. This usually means the Wi-Fi driver is not installed yet or the WLAN AutoConfig service is stopped. Install the Wi-Fi driver, check that Wi-Fi shows up in Settings, then restore the Wi-Fi items again. The reason Windows gave is on each line below.";

pub const WINGET_MISSING: &str = "Programs could not be reinstalled because winget (App Installer) is not available on this PC yet. This is normal right after a fresh Windows install. Open Microsoft Store, update App Installer, then restore the program items again. You can also use Export programs to keep the list.";

pub const WINGET_FAILED: &str = "Some programs did not install through winget. The reason winget gave is on each line below. Fix it (for example, close the program or connect to the internet) and restore those program items again, or install them by hand from the exported list.";

pub const WINGET_RESTART: &str = "Some programs installed but need Windows to restart before they are finished. Restart the PC when you are done restoring.";

pub const PROGRAMS_MANUAL: &str = "Some programs are not in the winget catalog, so Vaultpack cannot install them for you. Use Export programs to save the list, then install them from each publisher's website.";

pub const BROWSER_LOCKED: &str = "Some browser files were skipped because the browser was open and had them locked. Close the browser (or use Close browsers on the Backup page) and back up again to get everything.";

pub const FILES_LOCKED: &str = "Some files were skipped because another program had them open. Close that program and back up again, or restart Vaultpack as administrator so it can read locked files through a shadow copy.";

pub const FILES_LOCKED_VSS: &str = "Some files stayed locked even when read through a shadow copy. They are usually system or database files that are always in use; close the program that owns them, or restart Windows and back up again.";

pub const CHROMIUM_SECRETS: &str = "Note: bookmarks, history, extensions and settings for Chrome, Edge, Brave, Vivaldi and Opera were restored. If this is a new Windows install, their saved passwords and sign-ins will not open, because Windows locks them to the old installation's account. Sign in to the browser's sync to get them back.";

pub const FIREFOX_REGISTER_FAILED: &str = "Firefox profile files were restored, but Firefox's profile list (profiles.ini) could not be updated, so Firefox may still open an empty profile. In Firefox, open about:profiles, choose Create a New Profile, then Choose Folder and pick the restored folder shown below.";

pub const FIREFOX_RUNNING: &str = "Firefox was open during the restore and may overwrite its profile list when it closes. Close Firefox, then restore the Firefox items again.";

pub const PROTECTED: &str = "Some files belong in protected folders (such as Program Files or Windows) and were skipped because Vaultpack is not running as administrator. Choose Restart as administrator and restore again, or restore to another folder.";

pub const EXISTS: &str = "Some files were kept as they are because they already exist and the conflict setting is Skip (or the existing file is newer). Choose Overwrite to replace them.";

pub const ACCESS_DENIED: &str = "Windows denied access to some locations. Restart Vaultpack as administrator and try again, or choose a folder you own.";
