fn main() {
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/vaultpack.slint", config).expect("Slint UI compilation failed");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/vaultpack.ico");
        res.set("ProductName", "Vaultpack");
        res.set("FileDescription", "Vaultpack");
        // Per-monitor DPI awareness from the first instruction, so Windows never bitmap-stretches
        // the window on scaled displays (the blurry, low-resolution look).
        res.set_manifest(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2, PerMonitor</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#);
        if let Err(e) = res.compile() {
            println!("cargo:warning=icon embedding skipped: {}", e);
        }
    }
}
