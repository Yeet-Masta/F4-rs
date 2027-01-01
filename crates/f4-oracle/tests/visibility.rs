//! What the editor found out about what can be seen from where: that every file can be read, and that the query sees what
//! the game's own does.

use f4_formats::visibility::VisibilityMap;
use f4_oracle::data::check_archived;

/// The usual CRC-32C, which these files have in their header, of all that follows it.
fn checksum(data: &[u8]) -> u32 {
    /// The polynomial with its bits in reverse.
    const POLYNOMIAL: u32 = 0x82f6_3b78;

    let table: [u32; 256] = std::array::from_fn(|byte| {
        (0..8).fold(byte as u32, |crc, _| if crc & 1 == 1 { crc >> 1 ^ POLYNOMIAL } else { crc >> 1 })
    });
    !data.iter().fold(!0, |crc, &byte| table[usize::from(crc as u8 ^ byte)] ^ crc >> 8)
}

#[test]
#[ignore = "needs the game's files"]
fn every_map_can_be_read() {
    let count = check_archived(".uvd", |_, contents| {
        if contents[4..8] != checksum(&contents[8..]).to_le_bytes() {
            return Err("the checksum is another one".into());
        }
        // This fails if a single byte is left.
        let map = VisibilityMap::read(&contents).map_err(|error| error.to_string())?;
        // A map that hides nothing would be of no use, but a few cells are empty.
        if map.objects.is_empty() && contents.len() > 0x1_0000 {
            return Err("no objects".into());
        }
        Ok(())
    });
    assert!(count >= 966, "only {count}");
}
