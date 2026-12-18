//! Build and sign the local app with `cargo app-package` without launching it.
//! Only generated files inside the app bundle are replaced.

#![forbid(unsafe_code)]

use std::io::{self, ErrorKind};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

const BUNDLE: &str = "dist/AltTab Studio.app";
const ID: &str = "com.local.alttabstudio";

fn run(cmd: &mut Command) -> io::Result<()> {
    let status = cmd.status()?;
    if !status.success() {
        return Err(io::Error::other(format!("{cmd:?} başarısız ({status})")));
    }
    Ok(())
}

fn directory(path: &Path) -> io::Result<()> {
    match fs::create_dir(path) {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            if fs::symlink_metadata(path)?.is_dir() {
                Ok(())
            } else {
                Err(io::Error::other(format!(
                    "Geçersiz dizin: {}",
                    path.display()
                )))
            }
        }
        result => result,
    }
}

/// A fresh inode avoids modifying the executable of a running copy. Copy only
/// the data fork, so Finder metadata on external volumes cannot break signing.
fn place(source: &Path, destination: &Path) -> io::Result<()> {
    let input = fs::File::open(source)?;
    let executable = input.metadata()?.permissions().mode() & 0o111 != 0;
    write_to(input, destination, executable)
}

fn write_to(mut input: impl io::Read, destination: &Path, executable: bool) -> io::Result<()> {
    let temp = destination.with_extension(format!("tmp-{}", std::process::id()));
    let mut output = fs::File::create_new(&temp)?;
    let result = (|| {
        io::copy(&mut input, &mut output)?;
        let mode = if executable { 0o755 } else { 0o644 };
        output.set_permissions(fs::Permissions::from_mode(mode))?;
        drop(output);
        fs::rename(&temp, destination)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

const TEMPLATE: &str = include_str!("../../assets/Info.plist");
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Both bundle version fields inherit the Cargo workspace version.
fn render_plist(template: &str) -> io::Result<String> {
    if template.matches("@VERSION@").count() != 2 {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "İki sürüm alanı gerekli",
        ));
    }
    Ok(template.replace("@VERSION@", VERSION))
}

fn main() -> io::Result<()> {
    let target = env::var_os("CARGO_TARGET_DIR")
        .map(std::path::absolute)
        .transpose()?
        .unwrap_or_else(|| PathBuf::from("target"));
    env::set_current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))?;
    let plist = render_plist(TEMPLATE)?;
    run(Command::new(env!("CARGO"))
        .args([
            "build",
            "--release",
            "--locked",
            "--package",
            "alttab-studio",
        ])
        .env("CARGO_TARGET_DIR", &target))?;

    let bundle = Path::new(BUNDLE);
    let contents = bundle.join("Contents");
    directory(Path::new("dist"))?;
    directory(bundle)?;
    directory(&contents)?;
    for name in ["MacOS", "Resources", "_CodeSignature"] {
        directory(&contents.join(name))?;
    }
    let info = contents.join("Info.plist");
    write_to(plist.as_bytes(), &info, false)?;
    run(Command::new("/usr/bin/plutil").arg("-lint").arg(&info))?;
    place(
        Path::new("assets/AltTab.icns"),
        &contents.join("Resources/AltTab.icns"),
    )?;
    place(
        &target.join("release/alttab-studio"),
        &contents.join("MacOS/AltTabStudio"),
    )?;

    // Never select a developer identity without an explicit local choice.
    let signature = env::var("ALT_TAB_SIGN_IDENTITY").unwrap_or_else(|_| "-".to_owned());
    run(Command::new("/usr/bin/codesign").args([
        "--force",
        "--sign",
        &signature,
        "--identifier",
        ID,
        "--timestamp=none",
        BUNDLE,
    ]))?;
    run(Command::new("/usr/bin/codesign").args([
        "--verify",
        "--strict",
        "--verbose=2",
        "-R",
        &format!("=identifier \"{ID}\""),
        BUNDLE,
    ]))?;
    println!("Paket hazır ve yerel imza doğrulandı. {BUNDLE}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn bundle_versions_follow_workspace() -> io::Result<()> {
        let plist = render_plist(TEMPLATE)?;
        for key in ["CFBundleVersion", "CFBundleShortVersionString"] {
            let Some((_, value)) = plist.split_once(&format!("<key>{key}</key>")) else {
                return Err(io::Error::other(format!("Eksik alan {key}")));
            };
            assert!(
                value
                    .trim_start()
                    .starts_with(&format!("<string>{VERSION}</string>"))
            );
        }
        assert!(render_plist(&plist).is_err());
        assert!(render_plist("@VERSION@").is_err());
        Ok(())
    }

    #[test]
    fn replacement_preserves_siblings_and_old_inode() -> io::Result<()> {
        let dir = env::temp_dir().join(format!("ats-package-test-{}", std::process::id()));
        fs::create_dir(&dir)?;
        let app = dir.join("App");
        let sibling = dir.join("Sibling");
        let source = dir.join("Source");
        fs::write(&app, b"old")?;
        fs::hard_link(&app, &sibling)?;
        fs::write(&source, b"new")?;
        place(&source, &app)?;
        assert_eq!(fs::read(&app)?, b"new");
        assert_eq!(fs::read(&sibling)?, b"old");
        let redirect = dir.join("Redirect");
        symlink(&dir, &redirect)?;
        assert!(directory(&redirect).is_err());
        fs::remove_dir_all(dir)
    }
}
