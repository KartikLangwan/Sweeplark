//! The API key, kept out of settings.json (never exported, never shown back). On Windows it
//! is encrypted for the current Windows user (DPAPI), so a copied file is useless elsewhere.

use std::path::Path;

pub fn save(path: &Path, key: &str) -> crate::Result<()> {
    if key.trim().is_empty() {
        let _ = std::fs::remove_file(path);
        return Ok(());
    }
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::write(path, protect(key.trim().as_bytes())?)?;
    Ok(())
}

pub fn load(path: &Path) -> Option<String> {
    let data = std::fs::read(path).ok()?;
    String::from_utf8(unprotect(&data)?).ok().filter(|k| !k.is_empty())
}

#[cfg(windows)]
fn protect(data: &[u8]) -> crate::Result<Vec<u8>> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData};
    unsafe {
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB::default();
        CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            .map_err(|e| crate::Error::Other(format!("could not protect the key: {e}")))?;
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData.cast())));
        Ok(bytes)
    }
}

#[cfg(windows)]
fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData};
    unsafe {
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB::default();
        CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData.cast())));
        Some(bytes)
    }
}

#[cfg(not(windows))]
fn protect(data: &[u8]) -> crate::Result<Vec<u8>> {
    Ok(data.to_vec())
}

#[cfg(not(windows))]
fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    Some(data.to_vec())
}

#[cfg(test)]
mod tests {
    #[test]
    fn roundtrip_and_clear() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("k");
        super::save(&p, " sk-123 ").unwrap();
        assert_eq!(super::load(&p).as_deref(), Some("sk-123"));
        super::save(&p, "").unwrap();
        assert!(super::load(&p).is_none());
    }
}
