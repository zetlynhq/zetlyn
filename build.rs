//! Zetlyn's apps at sign-in providers (Google), built in without being in the code: from
//! `oauth-clients.local.env` next to Cargo.toml (git ignores it), or from the build's environment
//! (the release: GitHub secrets). A provider's "secret" of a desktop app is not confidential (the
//! providers say so), but a public repository is still no place for it: GitHub's secret scanning
//! blocks it and reports it to the provider.
//!
//!     ZETLYN_GOOGLE_READONLY_CLIENT_ID=….apps.googleusercontent.com
//!     ZETLYN_GOOGLE_READONLY_CLIENT_SECRET=GOCSPX-…
//!     ZETLYN_GOOGLE_READWRITE_CLIENT_ID=….apps.googleusercontent.com
//!     ZETLYN_GOOGLE_READWRITE_CLIENT_SECRET=GOCSPX-…
//!
//! Two apps at Google (2026-12-24, founder): one that only reads, one that reads and writes
//! (drafts, appointments); without the second, "read and write" is not offered.
//!
//!     ZETLYN_MICROSOFT_CLIENT_ID=…   (Microsoft 365 and Outlook, MILESTONE M2 2.5: a public desktop
//!                                     app, no secret; read only)

#[path = "src/uipage.rs"]
mod uipage;

fn main() {
    // The page, assembled from ui/ (2026-12-30): one file for the program to carry.
    println!("cargo:rerun-if-changed=ui");
    let page = uipage::assemble(std::path::Path::new("ui")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("index.html"), page).unwrap();
    // Windows (2026-12-26): onnxruntime's prebuilt library always comes with DirectML, so Windows
    // would want DirectML.dll (not on every Windows) as Zetlyn starts. Zetlyn computes on the
    // processor only: these are loaded only if ever used, which they are not.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        for dll in ["DirectML.dll", "d3d12.dll", "dxgi.dll"] {
            println!("cargo:rustc-link-arg-bin=zetlyn=/DELAYLOAD:{dll}");
        }
        println!("cargo:rustc-link-arg-bin=zetlyn=delayimp.lib");
    }
    const FILE: &str = "oauth-clients.local.env";
    const KEYS: [&str; 5] = ["ZETLYN_GOOGLE_READONLY_CLIENT_ID", "ZETLYN_GOOGLE_READONLY_CLIENT_SECRET", "ZETLYN_GOOGLE_READWRITE_CLIENT_ID", "ZETLYN_GOOGLE_READWRITE_CLIENT_SECRET", "ZETLYN_MICROSOFT_CLIENT_ID"];
    println!("cargo:rerun-if-changed={FILE}");
    for k in KEYS {
        println!("cargo:rerun-if-env-changed={k}");
    }
    let Ok(text) = std::fs::read_to_string(FILE) else { return };
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim().trim_matches('"'));
        if KEYS.contains(&k) && !v.is_empty() {
            println!("cargo:rustc-env={k}={v}");
        }
    }
}
