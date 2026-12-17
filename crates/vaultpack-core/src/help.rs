//! Short fix-it tips shown at the top of a backup or restore summary, in English and Arabic.
//! Each is added once per cause with `Summary::hint`, however many files the cause touched.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hint {
    pub en: &'static str,
    pub ar: &'static str,
}

impl Hint {
    pub fn text(&self, arabic: bool) -> &'static str {
        if arabic {
            self.ar
        } else {
            self.en
        }
    }
}

const fn h(en: &'static str, ar: &'static str) -> Hint {
    Hint { en, ar }
}

pub const WIFI_EXPORT_FAILED: Hint = h("Wi-Fi not saved: no Wi-Fi adapter, or Wi-Fi is off. Turn it on and back up again.", "لم تُحفظ شبكات Wi-Fi: لا يوجد محوّل Wi-Fi أو أنه مطفأ. شغّله وأعد النسخ.");
pub const WIFI_NONE: Hint = h("No saved Wi-Fi networks on this PC.", "لا توجد شبكات Wi-Fi محفوظة على هذا الجهاز.");
pub const WIFI_NEEDS_ADMIN: Hint = h("Wi-Fi skipped: needs administrator. Relaunch as admin and restore Wi-Fi again.", "تم تخطي Wi-Fi: يتطلب صلاحيات المسؤول. أعد التشغيل كمسؤول واستعد Wi-Fi مجددًا.");
pub const WIFI_IMPORT_FAILED: Hint = h("Wi-Fi not added: install the Wi-Fi driver, then restore Wi-Fi again.", "لم تُضف شبكات Wi-Fi: ثبّت تعريف Wi-Fi ثم استعدها مجددًا.");
pub const WINGET_MISSING: Hint = h("winget missing: update App Installer in Microsoft Store, then restore programs again.", "winget غير موجود: حدّث App Installer من Microsoft Store ثم استعد البرامج مجددًا.");
pub const WINGET_FAILED: Hint = h("Some programs didn't install. The reason is next to each one.", "لم تُثبَّت بعض البرامج. السبب مذكور بجانب كل برنامج.");
pub const WINGET_RESTART: Hint = h("Restart Windows to finish installing some programs.", "أعد تشغيل Windows لإكمال تثبيت بعض البرامج.");
pub const PROGRAMS_MANUAL: Hint = h("Some programs aren't in winget. Use Export programs and install them yourself.", "بعض البرامج غير متوفرة في winget. استخدم تصدير البرامج وثبّتها يدويًا.");
pub const BROWSER_LOCKED: Hint = h("Browser was open, so some files were skipped. Close it and back up again.", "كان المتصفح مفتوحًا فتم تخطي بعض الملفات. أغلقه وأعد النسخ.");
pub const FILES_LOCKED: Hint = h("Some files were in use. Close that program, or relaunch as admin.", "بعض الملفات كانت قيد الاستخدام. أغلق البرنامج أو أعد التشغيل كمسؤول.");
pub const FILES_LOCKED_VSS: Hint = h("Some files stayed locked. Restart Windows and back up again.", "بقيت بعض الملفات مقفلة. أعد تشغيل Windows وأعد النسخ.");
pub const CHROMIUM_SECRETS: Hint = h("New Windows? Browser passwords won't carry over. Sign in to browser sync.", "Windows جديد؟ كلمات مرور المتصفح لن تنتقل. سجّل الدخول إلى المزامنة في المتصفح.");
pub const FIREFOX_REGISTER_FAILED: Hint = h("Firefox may open empty. Add the restored profile in about:profiles.", "قد يفتح Firefox فارغًا. أضف الملف المستعاد من about:profiles.");
pub const FIREFOX_RUNNING: Hint = h("Firefox was open. Close it and restore Firefox again.", "كان Firefox مفتوحًا. أغلقه واستعده مجددًا.");
pub const PROTECTED: Hint = h("Protected folders skipped. Relaunch as admin and restore again.", "تم تخطي مجلدات محمية. أعد التشغيل كمسؤول واستعد مجددًا.");
pub const EXISTS: Hint = h("Existing files were kept. Choose Overwrite to replace them.", "تم الإبقاء على الملفات الموجودة. اختر استبدال لاستبدالها.");
pub const ACCESS_DENIED: Hint = h("Access denied. Relaunch as admin, or pick a folder you own.", "تم رفض الوصول. أعد التشغيل كمسؤول أو اختر مجلدًا تملكه.");

/// Every hint, for recognising one that travelled as plain text (such as a job error).
pub const ALL: [Hint; 17] = [WIFI_EXPORT_FAILED, WIFI_NONE, WIFI_NEEDS_ADMIN, WIFI_IMPORT_FAILED, WINGET_MISSING, WINGET_FAILED, WINGET_RESTART, PROGRAMS_MANUAL, BROWSER_LOCKED, FILES_LOCKED, FILES_LOCKED_VSS, CHROMIUM_SECRETS, FIREFOX_REGISTER_FAILED, FIREFOX_RUNNING, PROTECTED, EXISTS, ACCESS_DENIED];

/// English reasons and warnings that appear on summary item lines, with their Arabic. `{}` marks
/// a part that is kept (a path, a number, tool output); it is itself translated if it matches.
/// More specific templates come first.
const LINES: &[(&str, &str)] = &[
    ("{} (winget code {})", "{} (رمز winget {})"),
    ("winget said: {} (code {})", "قال winget: {} (الرمز {})"),
    ("winget stopped with code {}", "توقف winget بالرمز {}"),
    ("Windows refused it: {}", "رفضه Windows: {}"),
    ("Windows could not list Wi-Fi networks: {}", "تعذّر على Windows عرض شبكات Wi-Fi: {}"),
    ("Wi-Fi not saved: {}", "لم تُحفظ Wi-Fi: {}"),
    ("Wi-Fi: no saved networks found", "Wi-Fi: لا توجد شبكات محفوظة"),
    ("Unreadable: {}", "تعذّرت القراءة: {}"),
    ("VSS unavailable: {}", "النسخ الظلي غير متاح: {}"),
    ("Integrity check failed: {}", "فشل فحص السلامة: {}"),
    ("I/O error: {}", "خطأ في القراءة أو الكتابة: {}"),
    ("Destination may not have enough free space ({} MiB free, up to {} MiB needed)", "قد لا تكفي المساحة في الوجهة ({} ميغابايت متاحة، وقد يلزم حتى {} ميغابايت)"),
    ("Destination is on the same drive ({}:) as the source - a drive failure would lose both", "الوجهة على نفس قرص المصدر ({}:) - تلف القرص يُفقد الاثنين"),
    ("{} was open during the restore", "كان {} مفتوحًا أثناء الاستعادة"),
    ("already exists", "موجود مسبقًا"),
    ("existing file is newer or same age", "الملف الموجود أحدث أو بنفس العمر"),
    ("requires administrator rights", "يتطلب صلاحيات المسؤول"),
    ("protected location - run as administrator", "موقع محمي - شغّل كمسؤول"),
    ("access denied - try running as administrator", "تم رفض الوصول - شغّل كمسؤول"),
    ("locked or access denied", "مقفل أو تم رفض الوصول"),
    ("locked even with shadow copy", "مقفل حتى مع النسخة الظلية"),
    ("verification mismatch", "لم يطابق التحقق"),
    ("winget is not installed", "winget غير مثبت"),
    ("not in the winget catalog", "غير موجود في كتالوج winget"),
    ("the install was cancelled, for example because the Windows permission prompt was declined", "أُلغي التثبيت، مثلًا لرفض طلب الإذن في Windows"),
    ("the installer could not be downloaded; check the internet connection", "تعذّر تنزيل المثبّت؛ تحقق من الاتصال بالإنترنت"),
    ("winget's package sources are broken; run \"winget source reset --force\" as administrator", "مصادر winget معطلة؛ شغّل \"winget source reset --force\" كمسؤول"),
    ("no installer of this program fits this PC (another processor type or Windows version)", "لا يوجد مثبّت يناسب هذا الجهاز (معالج أو إصدار Windows مختلف)"),
    ("the downloaded installer did not match its expected checksum, so winget refused to run it; try again later", "المثبّت الذي تم تنزيله لا يطابق المجموع الاختباري فرفض winget تشغيله؛ حاول لاحقًا"),
    ("winget no longer has a package with this ID; it may have been renamed or removed", "لم يعد في winget حزمة بهذا المعرّف؛ ربما أُعيدت تسميتها أو حُذفت"),
    ("the program is running; close it and try again", "البرنامج قيد التشغيل؛ أغلقه وحاول مجددًا"),
    ("another installation was already running; wait for it to finish and try again", "يوجد تثبيت آخر قيد التشغيل؛ انتظر انتهاءه وحاول مجددًا"),
    ("files the installer needs are in use; restart Windows and try again", "ملفات يحتاجها المثبّت قيد الاستخدام؛ أعد تشغيل Windows وحاول مجددًا"),
    ("something this program depends on could not be installed", "تعذّر تثبيت شيء يعتمد عليه هذا البرنامج"),
    ("the disk is full", "القرص ممتلئ"),
    ("the PC ran out of memory", "نفدت ذاكرة الجهاز"),
    ("the installer needs an internet connection", "المثبّت يحتاج اتصالًا بالإنترنت"),
    ("Windows must restart before this program can be installed; restart and try again", "يجب إعادة تشغيل Windows قبل تثبيت هذا البرنامج؛ أعد التشغيل وحاول مجددًا"),
    ("installing it is blocked by your organization's policy", "تثبيته محظور بسياسة مؤسستك"),
    ("this version of Windows is not supported by the program", "إصدار Windows هذا غير مدعوم من البرنامج"),
];

/// Splits `s` along a template's fixed parts and returns the `{}` captures, if it fits.
fn captures<'a>(template: &str, s: &'a str) -> Option<Vec<&'a str>> {
    let parts: Vec<&str> = template.split("{}").collect();
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if parts.len() == 1 {
        return (s == template).then(Vec::new);
    }
    if s.len() < first.len() + last.len() || !s.starts_with(first) || !s.ends_with(last) {
        return None;
    }
    let mut rest = &s[first.len()..s.len() - last.len()];
    let mut out = Vec::new();
    for mid in &parts[1..parts.len() - 1] {
        // The last occurrence, so a capture may itself contain the separator text.
        let at = rest.rfind(mid)?;
        out.push(&rest[..at]);
        rest = &rest[at + mid.len()..];
    }
    out.push(rest);
    Some(out)
}

/// The Arabic for a reason or warning built from `LINES`, or the text unchanged when it is
/// not one of them (paths, names and messages from Windows itself).
pub fn arabic(s: &str) -> String {
    for (en, ar) in LINES {
        if let Some(caps) = captures(en, s) {
            let mut out = String::new();
            let mut pieces = ar.split("{}");
            out.push_str(pieces.next().unwrap_or(""));
            for (cap, piece) in caps.iter().zip(pieces) {
                let t = arabic(cap);
                out.push_str(&t);
                // Kept English (a Windows message, a code) gets a left-to-right mark after it, so
                // its own trailing full stop or bracket stays with it in a right-to-left line.
                if t == *cap && cap.chars().any(|c| c.is_ascii_alphanumeric()) {
                    out.push('\u{200E}');
                }
                out.push_str(piece);
            }
            return out;
        }
    }
    s.to_string()
}
