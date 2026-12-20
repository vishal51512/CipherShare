//! Streaming, passphrase-protected age v1 packages.
use age::secrecy::SecretString;
use anyhow::{Context, Result, ensure};
use std::{
    fs::File,
    io::{self, Read, Write},
    path::Path,
};

fn crypt(
    mut input: impl Read,
    mut output: impl Write,
    password: String,
    decrypt: bool,
) -> Result<()> {
    ensure!(!password.is_empty(), "empty passphrase");
    let secret = SecretString::from(password);
    if decrypt {
        let d = age::Decryptor::new(input)?;
        ensure!(d.is_scrypt(), "expected passphrase package");
        let key = age::scrypt::Identity::new(secret);
        let mut stream = d.decrypt(std::iter::once(&key as &dyn age::Identity))?;
        io::copy(&mut stream, &mut output)?;
    } else {
        let mut stream = age::Encryptor::with_user_passphrase(secret).wrap_output(output)?;
        io::copy(&mut input, &mut stream)?;
        stream.finish()?;
    }
    Ok(())
}

/// Publish only after successful authentication and never replace an existing file.
pub fn package(source: &Path, target: &Path, password: String, decrypt: bool) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(target.parent().context("invalid output")?)?;
    crypt(File::open(source)?, &mut tmp, password, decrypt)?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(target)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authentication() -> Result<()> {
        let data = vec![37; 150000];
        let mut bytes = vec![];
        crypt(&data[..], &mut bytes, "sample".into(), false)?;
        let open = |b: &[u8], p: &str| {
            let mut out = vec![];
            crypt(b, &mut out, p.into(), true).map(|_| out)
        };
        assert_eq!(open(&bytes, "sample")?, data);
        assert!(open(&bytes, "wrong").is_err());
        assert!(open(&bytes[..bytes.len() - 1], "sample").is_err());
        *bytes.last_mut().unwrap() ^= 1;
        assert!(open(&bytes, "sample").is_err());
        Ok(())
    }
}
