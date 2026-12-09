//! Re-checking a downloaded package immediately before it is executed.
//!
//! The digest is verified once when the download finishes; the bytes can still be swapped between
//! that check and the moment Windows maps the executable. This module closes the gap it can
//! close: the file is hashed again from a handle that denies writes and deletes, and the handle is
//! held until the launch has happened, so nobody without an existing handle to the same file can
//! replace the bytes in between.

use std::fs::File;
use std::io::Read;
use std::os::windows::io::FromRawHandle;
use std::path::Path;

use sha2::{Digest, Sha256};
use windows::core::HSTRING;
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, OPEN_EXISTING,
};

/// An open, verified file. Dropping it releases the lock.
pub struct VerifiedFile {
    /// Held only for its handle: the file stays locked from verification until this is dropped.
    _file: File,
}

/// Opens `path` without allowing writes or deletes, hashes the bytes and checks the digest.
///
/// A missing expected digest is a failure, not a warning: this is the last check before the file
/// is executed.
pub fn open_and_verify_sha256(path: &Path, expected: Option<&str>) -> Result<VerifiedFile, String> {
    let Some(expected) = expected else {
        return Err(format!(
            "Update asset {} has no published SHA-256 digest; refusing to run it",
            path.display()
        ));
    };

    let wide = HSTRING::from(path.to_string_lossy().to_string());
    let handle = unsafe {
        CreateFileW(
            windows::core::PCWSTR(wide.as_ptr()),
            GENERIC_READ.0,
            FILE_SHARE_READ,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    }
    .map_err(|error| format!("Failed to open {:?} for verification: {error}", path))?;

    // The handle stays open for as long as `VerifiedFile` lives; the hash is read through it so
    // the verified bytes are exactly the locked bytes.
    let mut file = unsafe { File::from_raw_handle(handle.0 as _) };
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => hasher.update(&buffer[..read]),
            Err(error) => {
                return Err(format!("Failed to read {:?} for verification: {error}", path));
            }
        }
    }

    let mut digest = String::with_capacity(64);
    for byte in hasher.finalize() {
        use std::fmt::Write as _;
        let _ = write!(digest, "{byte:02x}");
    }
    if !expected.eq_ignore_ascii_case(&digest) {
        return Err(format!(
            "Update package changed before it could be applied: expected {expected}, read {digest}"
        ));
    }

    Ok(VerifiedFile { _file: file })
}

impl VerifiedFile {
    /// Keeps the lock while `action` runs; the lock is released when the value is dropped.
    pub fn hold<T>(&self, action: impl FnOnce() -> T) -> T {
        action()
    }
}
