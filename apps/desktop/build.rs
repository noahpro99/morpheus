//! macOS: link libwebrtc with `-ObjC`. Its Objective-C categories (on
//! NSString and others) are only kept when the linker is told to load every
//! object holding Objective-C; without them the app aborts as it loads
//! ("+[NSString stringForStdString:]: unrecognized selector"). webrtc-sys
//! asks for this, but its linker arguments only reach its own targets, so
//! the app has to ask for it itself.
//!
//! Windows: the program's icon (the file's icon in Explorer, the taskbar's).
//! GPUI's own build script embeds its manifest (per-monitor DPI awareness,
//! common controls) only when it runs on Windows, so a build cross-compiled
//! from Linux gets the same manifest here.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // What the diagnostics (Settings > Help & Feedback) say about this build.
    // In a git worktree, .git is a file, so ../../.git/HEAD does not exist.
    // Ask git for the actual git path to HEAD, its symbolic ref, and packed-refs (#641).
    let git_path = |args: &[&str]| -> Option<String> {
        let out = std::process::Command::new("git").args(args).output().ok()?;
        if out.status.success() {
            let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if !path.is_empty() {
                return Some(path);
            }
        }
        None
    };

    if let Some(head) = git_path(&["rev-parse", "--git-path", "HEAD"]) {
        if std::path::Path::new(&head).exists() {
            println!("cargo:rerun-if-changed={head}");
        }
    } else if std::path::Path::new("../../.git/HEAD").exists() {
        println!("cargo:rerun-if-changed=../../.git/HEAD");
    }

    if let Some(r) = git_path(&["symbolic-ref", "-q", "HEAD"]) {
        if let Some(ref_path) = git_path(&["rev-parse", "--git-path", &r]) {
            if std::path::Path::new(&ref_path).exists() {
                println!("cargo:rerun-if-changed={ref_path}");
            }
        }
    }

    if let Some(packed) = git_path(&["rev-parse", "--git-path", "packed-refs"]) {
        if std::path::Path::new(&packed).exists() {
            println!("cargo:rerun-if-changed={packed}");
        }
    }

    println!("cargo:rerun-if-changed=../../Cargo.lock");
    let commit = std::process::Command::new("git")
        .args(["rev-parse", "--short=10", "HEAD"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .unwrap_or_else(|| "unknown".to_owned());
    println!("cargo:rustc-env=MORPHEUS_COMMIT={commit}");
    // Line by line, trimmed: a Windows checkout has CRLF line endings, which
    // made the old `name = "matrix-sdk"\n` match fail ("unknown" in CI builds).
    let lock = std::fs::read_to_string("../../Cargo.lock").unwrap_or_default();
    let mut lines = lock.lines().map(str::trim_end);
    let mut sdk = "unknown".to_owned();
    while let Some(line) = lines.next() {
        if line == "name = \"matrix-sdk\""
            && let Some(v) = lines.next().and_then(|l| l.strip_prefix("version = "))
        {
            sdk = v.trim_matches('"').to_owned();
            break;
        }
    }
    println!("cargo:rustc-env=MORPHEUS_MATRIX_SDK={sdk}");
    println!("cargo:rerun-if-changed=windows");
    println!("cargo:rerun-if-changed=icons/icon.ico");
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos" | "ios") => println!("cargo:rustc-link-arg=-ObjC"),
        Ok("windows") => {
            let rc = if cfg!(windows) {
                "windows/icon.rc"
            } else {
                "windows/icon-manifest.rc"
            };
            embed_resource::compile(rc, embed_resource::NONE)
                .manifest_required()
                .unwrap_or_else(|err| panic!("embedding the Windows resources failed: {err}"));
        }
        _ => {}
    }
}
