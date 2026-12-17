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
