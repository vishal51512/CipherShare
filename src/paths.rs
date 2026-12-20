//! Portable relative UTF-8 paths. Destination root must be user controlled.
use anyhow::{Result, bail, ensure};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};
pub const STAGE: &str = ".ciphershare";

pub fn validate(name: &str) -> Result<()> {
    ensure!(
        name.len() <= 4096 && name.split('/').count() <= 128,
        "path too deep or long"
    );
    for c in name.split('/') {
        ensure!(
            !c.is_empty()
                && c.len() <= 255
                && !c.ends_with(['.', ' '])
                && !c.eq_ignore_ascii_case(STAGE)
                && !c
                    .chars()
                    .any(|x| x.is_control() || "\\:*?\"<>|".contains(x)),
            "unsafe path component"
        );
        let base = c
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        ensure!(
            !matches!(
                base.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            ) && !["COM", "LPT"]
                .iter()
                .any(|p| base
                    .strip_prefix(p)
                    .is_some_and(|s| s.chars().count() == 1 && "0123456789¹²³".contains(s))),
            "reserved path"
        );
    }
    Ok(())
}

pub fn directory(path: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    match builder.create(path) {
        Ok(()) => (),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e.into()),
    }
    let meta = path.symlink_metadata()?;
    ensure!(meta.is_dir() && !meta.is_symlink(), "unsafe directory");
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(meta.file_attributes() & 0x400 == 0, "reparse point");
    }
    Ok(())
}

pub fn destination(root: &Path, name: &str, folder: bool) -> Result<PathBuf> {
    validate(name)?;
    let mut path = root.to_owned();
    let mut parts = name.split('/').peekable();
    while let Some(part) = parts.next() {
        path.push(part);
        if folder || parts.peek().is_some() {
            directory(&path)?;
        }
    }
    Ok(path)
}

pub fn regular(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() => Ok(true),
        Ok(_) => bail!("expected regular file"),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portable() {
        for bad in [
            "",
            "../a",
            "/a",
            "a/./x",
            "a//b",
            "C:/x",
            "a\\b",
            "a/.",
            "x:stream",
            "NUL.bin",
            "com1",
            "aux ",
            ".CipherShare/x",
            ".. ",
            "a\0b",
        ] {
            assert!(validate(bad).is_err(), "{bad:?}");
        }
        assert!(validate("a/旅行/.photo").is_ok());
    }
    #[cfg(unix)]
    #[test]
    fn no_link_escape() {
        let root = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink("/", root.path().join("link")).unwrap();
        assert!(destination(root.path(), "link/x", false).is_err());
    }
}
