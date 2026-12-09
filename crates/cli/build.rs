fn main() {
    // The console executable carries the same icon and version resources as the application; the
    // release workflow asserts the VERSIONINFO of both binaries before packaging.
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=../../assets/logo.ico");

    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("../../assets/logo.ico");
        res.set("ProductName", "Synector");
        res.set("FileDescription", "Synector CLI");
        res.set("CompanyName", "psyattack");
        res.set("LegalCopyright", "psyattack");
        res.set("OriginalFilename", "Synector-cli.exe");
        res.set("InternalName", "Synector-cli");
        res.set_manifest(r#"
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
        <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
</compatibility>
<application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
        <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
        <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
</application>
</assembly>
"#);
        res.compile().unwrap_or_else(|error| {
            panic!("failed to compile the Windows resource file (icon, VERSIONINFO, manifest): {error}")
        });
    }
}
