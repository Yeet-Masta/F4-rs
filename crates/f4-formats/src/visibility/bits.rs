/// Numbers of any width up to 32 bits, one after another. The lowest bit of a byte comes first.
#[derive(Clone, Debug)]
pub(super) struct Bits<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> Bits<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    /// How many bytes `count` numbers of `width` bits take: the game keeps them in numbers of 32 bits.
    pub(super) fn size(width: u32, count: usize) -> usize {
        (width as usize * count).div_ceil(32) * 4
    }

    /// The next number. Behind the end of the data, all bits are 0.
    pub(super) fn next(&mut self, width: u32) -> u32 {
        let first = self.position / 8;
        let mut window = [0; 8];
        for (byte, &stored) in window.iter_mut().zip(self.data.iter().skip(first)) {
            *byte = stored;
        }
        let bits = u64::from_le_bytes(window) >> (self.position % 8);
        self.position += width as usize;
        (bits & ((1 << width) - 1)) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::Bits;

    #[test]
    fn numbers_cross_bytes() {
        let mut bits = Bits::new(&[0b1011_0110, 0xff, 0, 0x80, 0xef, 0xbe, 0xad, 0xde]);
        assert_eq!([3, 2, 5].map(|width| bits.next(width)), [0b110, 0b10, 0b11101]);
        assert_eq!(bits.next(0), 0);
        assert_eq!(bits.next(22), 0x20_003f);
        assert_eq!(bits.next(32), 0xdead_beef);
        assert_eq!(bits.next(7), 0);
    }

    #[test]
    fn sizes_are_rounded_to_32_bits() {
        assert_eq!([(1, 32), (1, 33), (7, 0), (32, 3)].map(|(width, count)| Bits::size(width, count)), [4, 8, 0, 12]);
    }
}
