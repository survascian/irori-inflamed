//! Build script: on Windows, embeds Irori's icon and version details in
//! `irori.exe`.

#![cfg_attr(
    windows,
    expect(clippy::expect_used, reason = "build.rs fails fast on icon embed")
)]

fn main() {
    #[cfg(windows)]
    windows::embed("irori-modded.exe", "Irori game launcher (Modded)");
}

#[cfg(windows)]
mod windows {
    pub fn embed(file_name: &str, description: &str) {
        println!("cargo:rerun-if-changed=../../packaging/irori-modded.ico");
        let mut resource = winresource::WindowsResource::new();
        // FileVersion and ProductVersion come from the package version.
        resource
            .set_icon("../../packaging/irori-modded.ico")
            .set("ProductName", "Irori Modded")
            .set("FileDescription", description)
            .set("CompanyName", "Irori developers")
            .set("LegalCopyright", "Irori developers. GPL-3.0-or-later.")
            .set("OriginalFilename", file_name)
            .set("InternalName", file_name);
        resource
            .compile()
            .expect("the Windows SDK's resource compiler embeds the icon");
    }
}
