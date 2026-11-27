pub const EXPECTED_SIGNATURE: u32 = 100_000;
pub const SIGNATURE_ADDRESS: u32 = 0x1000;
pub const EXIT_ADDRESS: u32 = 0x2000;

pub fn instruction(address: u32) -> u32 {
    match address {
        0x00 => 0x0000_10b7,
        0x04 => 0x0001_8137,
        0x08 => 0x6a01_0113,
        0x0c => 0x0011_8193,
        0x10 => 0xfff1_0113,
        0x14 => 0xfe01_1ce3,
        0x18 => 0x0030_a023,
        0x1c => 0x0000_2237,
        0x20 => 0x0010_0293,
        0x24 => 0x0052_2023,
        _ => 0x0000_006f,
    }
}
