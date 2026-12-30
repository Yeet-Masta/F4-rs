//! The game's checksum: CRC-32 with the usual polynomial, but without inverting the result.
//!
//! It names files in archives, animation events and much else, so its values are part of the
//! game's data.

/// Continues the checksum `initial` with `bytes`. The game starts most checksums with 0.
///
/// The game has variants that lower or raise the case of letters, stop at a zero byte, or replace
/// each letter by one of a table. Here the iterator does that:
///
/// ```
/// use f4_core::crc::crc32;
///
/// assert_eq!(crc32(0, "Meshes".bytes().map(|letter| letter.to_ascii_lowercase())), crc32(0, *b"meshes"));
/// ```
///
/// Numbers are checksummed as their bytes, lowest first: `crc32(0, id.to_le_bytes())`.
pub fn crc32(initial: u32, bytes: impl IntoIterator<Item = u8>) -> u32 {
    bytes.into_iter().fold(initial, |crc, byte| TABLE[usize::from(crc as u8 ^ byte)] ^ (crc >> 8))
}

/// The checksum of each single byte.
const TABLE: [u32; 256] = {
    /// The polynomial with its bits in reverse, because bytes are taken lowest bit first.
    const POLYNOMIAL: u32 = 0xedb8_8320;

    let mut table = [0; 256];
    let mut byte = 0;
    while byte < 256 {
        let mut crc = byte as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 == 1 { crc >> 1 ^ POLYNOMIAL } else { crc >> 1 };
            bit += 1;
        }
        table[byte] = crc;
        byte += 1;
    }
    table
};

#[cfg(test)]
mod tests {
    use super::crc32;

    #[test]
    fn differs_from_the_standard_checksum_only_in_the_inversions() {
        const STANDARD: u32 = 0xcbf4_3926;
        assert_eq!(crc32(!0, *b"123456789"), !STANDARD);
    }

    #[test]
    fn continues_a_checksum() {
        assert_eq!(crc32(crc32(7, *b"meshes"), *b"\\actors"), crc32(7, *b"meshes\\actors"));
    }
}
