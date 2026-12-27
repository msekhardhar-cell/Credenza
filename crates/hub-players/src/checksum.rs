//! Checksums, as others write them.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use aws_lc_rs::digest::{Algorithm, Context, SHA1_FOR_LEGACY_USE_ONLY, SHA256};

/// The SHA-1 checksum of the file at `path`. Lists of BIOS files have no better one.
pub(crate) fn sha1(path: &Path) -> io::Result<String> {
    of(path, &SHA1_FOR_LEGACY_USE_ONLY)
}

/// The SHA-256 checksum of the file at `path`.
pub fn sha256(path: &Path) -> io::Result<String> {
    of(path, &SHA256)
}

fn of(path: &Path, algorithm: &'static Algorithm) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut checksum = Context::new(algorithm);
    let mut buffer = vec![0; 128 << 10];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => return Ok(hexadecimal(checksum.finish().as_ref())),
            Ok(read) => checksum.update(&buffer[..read]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

/// `bytes` in hexadecimal digits.
pub fn hexadecimal(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
