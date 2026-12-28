//! The container: a signature and version, then checksummed blocks.
use super::{BackupError, MAX_JSON_BYTES, MAX_PHOTO_BYTES, Result, VERSION};

/// The first byte is not text and the last is a line feed, so transfers that treat the file
/// as text break the signature instead of the contents.
pub const SIGNATURE: [u8; 8] = *b"\x89SUDOKU\n";
pub const PREAMBLE_BYTES: usize = 12;
pub const HEAD_BYTES: usize = 9;
pub const CHECKSUM_BYTES: usize = 4;

/// A lowercase letter marks a record that was already damaged when it was backed up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Header,
    Puzzle,
    PuzzleAsSaved,
    Photo,
    Attempt,
    AttemptAsSaved,
    Unreadable,
    End,
}
const LETTERS: [(Kind, u8); 8] = [
    (Kind::Header, b'H'),
    (Kind::Puzzle, b'P'),
    (Kind::PuzzleAsSaved, b'p'),
    (Kind::Photo, b'I'),
    (Kind::Attempt, b'A'),
    (Kind::AttemptAsSaved, b'a'),
    (Kind::Unreadable, b'U'),
    (Kind::End, b'E'),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Head {
    pub kind: Kind,
    pub json: usize,
    pub data: usize,
}
impl Head {
    pub fn encode(self) -> [u8; HEAD_BYTES] {
        let letter = LETTERS.iter().find(|(kind, _)| *kind == self.kind);
        let mut bytes = [0; HEAD_BYTES];
        bytes[0] = letter.expect("every kind has a letter").1;
        bytes[1..5].copy_from_slice(&(self.json as u32).to_le_bytes());
        bytes[5..9].copy_from_slice(&(self.data as u32).to_le_bytes());
        bytes
    }
    pub fn decode(bytes: &[u8; HEAD_BYTES]) -> Result<Self> {
        let kind = LETTERS
            .iter()
            .find(|(_, letter)| *letter == bytes[0])
            .ok_or(BackupError::Damaged("unknown block"))?
            .0;
        let length = |at: usize| {
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize
        };
        let head = Self {
            kind,
            json: length(1),
            data: length(5),
        };
        if head.json > MAX_JSON_BYTES || head.data > MAX_PHOTO_BYTES {
            return Err(BackupError::Damaged("oversized block"));
        }
        if (head.kind == Kind::Photo) != (head.data > 0) {
            return Err(BackupError::Damaged("unexpected block data"));
        }
        Ok(head)
    }
    /// Everything after the head, including the checksum.
    pub fn rest(self) -> usize {
        self.json + self.data + CHECKSUM_BYTES
    }
}

pub fn preamble() -> [u8; PREAMBLE_BYTES] {
    let mut bytes = [0; PREAMBLE_BYTES];
    bytes[..8].copy_from_slice(&SIGNATURE);
    bytes[8..].copy_from_slice(&VERSION.to_le_bytes());
    bytes
}
pub fn check_preamble(bytes: &[u8]) -> Result<()> {
    let signature = &bytes[..bytes.len().min(SIGNATURE.len())];
    if signature.is_empty() || !SIGNATURE.starts_with(signature) {
        return Err(BackupError::NotABackup);
    }
    let version: [u8; 4] = bytes
        .get(SIGNATURE.len()..PREAMBLE_BYTES)
        .and_then(|version| version.try_into().ok())
        .ok_or(BackupError::Incomplete)?;
    match u32::from_le_bytes(version) {
        VERSION => Ok(()),
        0 => Err(BackupError::Damaged("version")),
        newer => Err(BackupError::NewerVersion(newer)),
    }
}

pub fn encode(kind: Kind, json: &[u8]) -> Result<Vec<u8>> {
    let (mut bytes, checksum) = around(kind, json, &[])?;
    bytes.extend(checksum);
    Ok(bytes)
}
/// What goes before and after `data`, so that hosts never copy a photo to save it.
pub fn around(kind: Kind, json: &[u8], data: &[u8]) -> Result<(Vec<u8>, [u8; CHECKSUM_BYTES])> {
    if json.len() > MAX_JSON_BYTES {
        return Err(BackupError::TooLarge("record"));
    }
    if data.len() > MAX_PHOTO_BYTES {
        return Err(BackupError::TooLarge("photo"));
    }
    let head = Head {
        kind,
        json: json.len(),
        data: data.len(),
    };
    let mut before = Vec::with_capacity(HEAD_BYTES + json.len() + CHECKSUM_BYTES);
    before.extend(head.encode());
    before.extend(json);
    let checksum = checksum(&[&before, data]);
    Ok((before, checksum.to_le_bytes()))
}

/// CRC-32 as in PNG and ZIP. It catches accidents, not tampering: contents are validated
/// as untrusted whether or not it matches.
pub fn checksum(parts: &[&[u8]]) -> u32 {
    let mut crc = !0;
    for byte in parts.iter().copied().flatten() {
        crc = TABLE[((crc ^ u32::from(*byte)) & 255) as usize] ^ (crc >> 8);
    }
    !crc
}
const TABLE: [u32; 256] = {
    let mut table = [0; 256];
    let mut index = 0;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = (value >> 1) ^ (0xEDB8_8320 & (value & 1).wrapping_neg());
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_matches_the_published_check_value() {
        assert_eq!(checksum(&[b"1234", b"56789"]), 0xCBF4_3926);
    }
}
