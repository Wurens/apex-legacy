use crate::{paths, Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    path::Path,
};

pub const MAX_BINK: u64 = 2 * 1024 * 1024 * 1024;
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fingerprint {
    pub sha256: String,
    pub size: u64,
}

pub fn fingerprint(path: &Path) -> Result<Fingerprint> {
    hash_file(File::open(paths::clean(path)?)?)
}

fn hash_file(mut file: File) -> Result<Fingerprint> {
    let size = file.metadata()?.len();
    if !file.metadata()?.is_file() {
        return Err(Error::Invalid("file"));
    }
    let mut hash = Sha256::new();
    let mut buffer = [0; 128 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
    }
    Ok(Fingerprint {
        sha256: format!("{:x}", hash.finalize()),
        size,
    })
}

/// Structural validation of Bink 1 and the extended KB2i/j/k layout.
pub fn bink(path: &Path) -> Result<Fingerprint> {
    let path = paths::clean(path)?;
    let mut file = BufReader::new(File::open(&path)?);
    let size = file.get_ref().metadata()?.len();
    if !(52..=MAX_BINK).contains(&size) {
        return Err(Error::Invalid("size"));
    }
    let mut header = [0u8; 44];
    file.read_exact(&mut header)?;
    let u32_at =
        |offset: usize| u32::from_le_bytes(header[offset..offset + 4].try_into().unwrap()) as u64;
    let bink2 = matches!(&header[..4], b"KB2i" | b"KB2j" | b"KB2k");
    if !bink2 && (&header[..3] != b"BIK" || !b"bdfghik".contains(&header[3])) {
        return Err(Error::Invalid("format"));
    }
    let frames = u32_at(8);
    let audio = u32_at(40);
    if u32_at(4) + 8 != size
        || frames == 0
        || frames > 2_000_000
        || u32_at(12) == 0
        || u32_at(12) > size
        || !(1..=32767).contains(&u32_at(20))
        || !(1..=32767).contains(&u32_at(24))
        || u32_at(28) == 0
        || u32_at(32) == 0
        || audio > 256
    {
        return Err(Error::Invalid("format"));
    }
    // BIKk and KB2i/j/k add a word before the audio tables. The supported
    // KB2 layout also has a terminal file-size entry after the frame offsets.
    let extended = bink2 || header[3] == b'k';
    let index = 44 + audio * 12 + if extended { 4 } else { 0 };
    let end = index + (frames + u64::from(bink2)) * 4;
    if end > size {
        return Err(Error::Invalid("format"));
    }
    file.seek(SeekFrom::Start(index))?;
    let mut previous = 0;
    for i in 0..frames {
        let mut bytes = [0; 4];
        file.read_exact(&mut bytes)?;
        let offset = (u32::from_le_bytes(bytes) & !1) as u64;
        if offset < end
            || offset >= size
            || (i > 0 && offset <= previous)
            || (i > 0 && offset - previous > u32_at(12))
        {
            return Err(Error::Invalid("format"));
        }
        previous = offset;
    }
    if size - previous > u32_at(12) {
        return Err(Error::Invalid("format"));
    }
    if bink2 {
        let mut terminal = [0; 4];
        file.read_exact(&mut terminal)?;
        if u32::from_le_bytes(terminal) as u64 != size {
            return Err(Error::Invalid("format"));
        }
    }
    // Hash the same open file whose header and frame table were checked.
    let mut file = file.into_inner();
    file.rewind()?;
    hash_file(file)
}

pub fn verify(path: &Path, expected: &str) -> Result<Fingerprint> {
    let actual = bink(path)?;
    if actual.sha256 != expected {
        return Err(Error::Invalid("integrity"));
    }
    Ok(actual)
}
