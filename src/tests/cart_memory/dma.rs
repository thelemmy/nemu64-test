use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::any::Any;
use core::cmp::{max, min};
use core::ptr::{read_volatile, write_volatile};

use crate::memory_map::MemoryMap;
use crate::pi::{Pi, PiStatusRead, PiStatusWrite};
use crate::tests::soft_asserts::{soft_assert_eq, soft_assert_eq2};
use crate::tests::{Level, Test};
use crate::uncached_memory::UncachedHeapMemory;

const DATA: [u64; 4] = [
    0x01234567_89ABCDEF,
    0x21436587_99BADCFE,
    0xA9887766_55443322,
    0x32445566_29384756,
];

const RDRAM_PAGE_SIZE: usize = 2048;

// This should really be an array of u8, but we need to use u16 to gurantee 2-byte alignment
const COUNTER16: [u16; 512] = {
    let mut result = [0u16; 512];
    let mut i = 0u16;
    while i < 512 {
        result[(i / 2) as usize] = (i & 255) * 256 + ((i & 255) + 1);
        i += 2;
    }
    result
};

pub struct CartAddressMasking {}

impl Test for CartAddressMasking {
    fn name(&self) -> &str {
        "cart_memory: cart address (masking)"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        for x in [0, 0xFFFFFFFF, 0xFEDCBA97] {
            Pi::set_cart_address(x);
            soft_assert_eq(
                Pi::cart_address(),
                x & 0xFFFF_FFFE,
                "Cart address not masked correctly",
            )?;
            Pi::set_dram_address(x);
            soft_assert_eq(
                Pi::dram_address(),
                x & 0xFF_FFFE,
                "Dram address not masked correctly",
            )?;
        }
        Ok(())
    }
}

pub struct PIDMA {}

impl Test for PIDMA {
    fn name(&self) -> &str {
        "cart_memory: DMA CART -> DMEM"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        // Clear Pi, in case there's an error or interrupt pending
        Pi::set_status(
            PiStatusWrite::DEFAULT
                .with_reset(true)
                .with_clear_interrupt(true),
        );
        soft_assert_eq(Pi::status(), PiStatusRead::DEFAULT, "Pi Status before dma")?;

        let cart_addr =
            MemoryMap::physical_cart_address(&DATA[0] as *const u64 as *const u32) as u32;
        let mut target = UncachedHeapMemory::<u32>::new_with_init_value(100, 0, 0);
        let dram_address = target.start_physical() as u32;
        Pi::set_cart_address(cart_addr);
        Pi::set_dram_address(dram_address);
        Pi::set_write_length(15);
        while Pi::status().dma_busy() {}
        soft_assert_eq(target.read(0), 0x01234567, "First word")?;
        soft_assert_eq(
            Pi::cart_address() - cart_addr,
            16,
            "cart address after dma (difference to written value)",
        )?;
        soft_assert_eq(
            Pi::dram_address() - dram_address,
            16,
            "dram address after dma (difference to written value)",
        )?;
        soft_assert_eq(
            Pi::status(),
            PiStatusRead::DEFAULT.with_interrupt(true),
            "Pi Status after dma",
        )?;
        Ok(())
    }
}

fn test_pidma_transfer(
    rdram_misalign: isize,
    mut page_offset: isize,
    cart_addr: u32,
    requested_size: isize,
    expected: &[u8],
    cart_transfer_size: isize,
    rdram_transfer_size: isize,
) -> Result<(), String> {
    // Clear Pi, in case there's an error or interrupt pending
    Pi::set_status(
        PiStatusWrite::DEFAULT
            .with_reset(true)
            .with_clear_interrupt(true),
    );
    soft_assert_eq(Pi::status(), PiStatusRead::DEFAULT, "PI Status before dma")?;

    let mut target = UncachedHeapMemory::<u8>::new_with_align(4096, RDRAM_PAGE_SIZE);
    for i in 0..4096 {
        target.write(i, 0xaa);
    }

    page_offset = max(page_offset, 16);
    let dram_addr = target.start_physical() as u32 + rdram_misalign as u32 + page_offset as u32;

    Pi::set_cart_address(cart_addr);
    Pi::set_dram_address(dram_addr);
    Pi::set_write_length(requested_size as u32 - 1);
    while Pi::status().dma_busy() {}

    let actual_size = expected.len() as isize;
    for i in -16..0 {
        soft_assert_eq2(
            target.read((i + rdram_misalign + page_offset) as usize),
            0xaa,
            || format!("Prefix byte at offset {}", i),
        )?;
    }
    for i in 0..actual_size {
        soft_assert_eq2(
            target.read((i + rdram_misalign + page_offset) as usize),
            expected[i as usize],
            || format!("Byte at offset {}", i),
        )?;
    }
    for i in actual_size..actual_size + 16 {
        soft_assert_eq2(
            target.read((i + rdram_misalign + page_offset) as usize),
            0xaa,
            || format!("Suffix byte at offset {}", i),
        )?;
    }

    soft_assert_eq2(
        (Pi::cart_address() - cart_addr) as isize,
        cart_transfer_size,
        || format!("cart address increment after DMA"),
    )?;
    soft_assert_eq2(
        (Pi::dram_address() - dram_addr) as isize,
        rdram_transfer_size,
        || format!("dram address increment after DMA"),
    )?;
    soft_assert_eq(
        Pi::status(),
        PiStatusRead::DEFAULT.with_interrupt(true),
        "PI Status after dma",
    )?;

    Ok(())
}

pub struct PIDMASmallSize {}

impl Test for PIDMASmallSize {
    fn name(&self) -> &str {
        "cart_memory: DMA CART -> RDRAM (small sizes)"
    }

    fn level(&self) -> Level {
        Level::RarelyUsed
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        vec![
            Box::new(1u32),
            Box::new(2u32),
            Box::new(3u32),
            Box::new(4u32),
            Box::new(5u32),
            Box::new(7u32),
            Box::new(124u32),
            Box::new(125u32),
            Box::new(126u32),
            Box::new(127u32),
            Box::new(128u32),
            Box::new(129u32),
            Box::new(131u32),
            Box::new(133u32),
        ]
    }

    fn run(&self, value: &Box<dyn Any>) -> Result<(), String> {
        let requested_size = *value.downcast_ref::<u32>().unwrap() as isize;
        let actual_size = if requested_size >= 126 {
            (requested_size + 1) & !1
        } else {
            requested_size
        };
        let cart_addr =
            MemoryMap::physical_cart_address(&COUNTER16[0] as *const u16 as *const u32) as u32;
        let cart_transfer_size = (actual_size + 1) & !1;
        let rdram_transfer_size = (actual_size + 7) & !7;
        let expected: Vec<u8> = (0..actual_size).map(|x| (x & 255) as u8).collect();
        test_pidma_transfer(
            0,
            16,
            cart_addr,
            requested_size,
            &expected,
            cart_transfer_size,
            rdram_transfer_size,
        )?;
        Ok(())
    }
}

pub struct PIDMAMisaligned {}

impl Test for PIDMAMisaligned {
    fn name(&self) -> &str {
        "cart_memory: DMA CART -> RDRAM (misaligned)"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        vec![
            Box::new((6u32, 1u32)),
            Box::new((6u32, 2u32)),
            Box::new((6u32, 6u32)),
            Box::new((6u32, 7u32)),
            Box::new((6u32, 8u32)),
            Box::new((6u32, 16u32)),
            Box::new((6u32, 119u32)),
            Box::new((6u32, 120u32)),
            Box::new((6u32, 121u32)),
            Box::new((6u32, 122u32)),
            Box::new((6u32, 128u32)),
            Box::new((6u32, 284u32)),
        ]
    }

    fn run(&self, value: &Box<dyn Any>) -> Result<(), String> {
        let (rdram_misalign, size) = *value.downcast_ref::<(u32, u32)>().unwrap();
        let cart_addr =
            MemoryMap::physical_cart_address(&COUNTER16[0] as *const u16 as *const u32) as u32;
        let requested_size = size as isize;
        let actual_rom_size = if requested_size >= (126 - rdram_misalign as isize) {
            (requested_size + 1) & !1
        } else {
            requested_size
        };
        let actual_size = max(
            0,
            if actual_rom_size < 128 - rdram_misalign as isize {
                actual_rom_size - rdram_misalign as isize
            } else {
                actual_rom_size
            },
        );
        let cart_transfer_size = (actual_rom_size + 1) & !1;
        let rdram_transfer_size =
            ((actual_size + rdram_misalign as isize + 7) & !7) - rdram_misalign as isize;
        let expected: Vec<u8> = (0..actual_size)
            .map(|x| {
                if x >= 128 - 2 * rdram_misalign as isize && x < 128 - rdram_misalign as isize {
                    0xaa
                } else {
                    (x & 255) as u8
                }
            })
            .collect();
        test_pidma_transfer(
            rdram_misalign as isize,
            16,
            cart_addr,
            requested_size,
            &expected,
            cart_transfer_size,
            rdram_transfer_size,
        )?;
        Ok(())
    }
}

pub struct PIDMAMisalignedCrossPage {}

impl Test for PIDMAMisalignedCrossPage {
    fn name(&self) -> &str {
        "cart_memory: DMA CART -> RDRAM (misaligned, cross page)"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        vec![
            Box::new((6u32, 1u32)),
            Box::new((6u32, 2u32)),
            Box::new((6u32, 6u32)),
            Box::new((6u32, 7u32)),
            Box::new((6u32, 8u32)),
            Box::new((6u32, 16u32)),
            Box::new((6u32, 50u32)),
            Box::new((6u32, 51u32)),
            Box::new((6u32, 52u32)),
            Box::new((6u32, 53u32)),
            Box::new((6u32, 66u32)),
            Box::new((6u32, 284u32)),
        ]
    }

    fn run(&self, value: &Box<dyn Any>) -> Result<(), String> {
        let (rdram_misalign, size) = *value.downcast_ref::<(u32, u32)>().unwrap();
        let cart_addr =
            MemoryMap::physical_cart_address(&COUNTER16[0] as *const u16 as *const u32) as u32;
        let requested_size = size as isize;
        let actual_rom_size = if requested_size >= (64 - 2 - rdram_misalign as isize) {
            (requested_size + 1) & !1
        } else {
            requested_size
        };
        let actual_size = max(
            0,
            if actual_rom_size < 64 - rdram_misalign as isize {
                actual_rom_size - rdram_misalign as isize
            } else {
                actual_rom_size
            },
        );
        let cart_transfer_size = (actual_rom_size + 1) & !1;
        let rdram_transfer_size =
            ((actual_size + rdram_misalign as isize + 7) & !7) - rdram_misalign as isize;
        let expected: Vec<u8> = (0..actual_size)
            .map(|x| {
                if x >= 64 - 2 * rdram_misalign as isize && x < 64 - rdram_misalign as isize {
                    0xaa
                } else {
                    (x & 255) as u8
                }
            })
            .collect();
        test_pidma_transfer(
            rdram_misalign as isize,
            2048 - 64,
            cart_addr,
            requested_size,
            &expected,
            cart_transfer_size,
            rdram_transfer_size,
        )?;
        Ok(())
    }
}

/// Destinations so close to the end of an RDRAM page that the first block is truncated to
/// fewer bytes than the misalignment. On top of the usual first-block hole this opens a second
/// hole at the end of the next block and shifts everything after it down by the misalignment.
///
/// Reachable for misalignments 2, 4 and 6 (page distances 6, 4 and 2).
pub struct PIDMAMisalignedEndOfPage {}

impl Test for PIDMAMisalignedEndOfPage {
    fn name(&self) -> &str {
        "cart_memory: DMA CART -> RDRAM (misaligned, end of page)"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        vec![
            Box::new((2u32, 1u32)),
            Box::new((2u32, 2u32)),
            Box::new((2u32, 4u32)),
            Box::new((2u32, 6u32)),
            Box::new((2u32, 7u32)),
            Box::new((2u32, 8u32)),
            Box::new((2u32, 16u32)),
            Box::new((2u32, 131u32)),
            Box::new((2u32, 132u32)),
            Box::new((2u32, 133u32)),
            Box::new((2u32, 224u32)),
            Box::new((4u32, 1u32)),
            Box::new((4u32, 2u32)),
            Box::new((4u32, 3u32)),
            Box::new((4u32, 4u32)),
            Box::new((4u32, 6u32)),
            Box::new((4u32, 7u32)),
            Box::new((4u32, 8u32)),
            Box::new((4u32, 16u32)),
            Box::new((4u32, 127u32)),
            Box::new((4u32, 128u32)),
            Box::new((4u32, 129u32)),
            Box::new((4u32, 130u32)),
            Box::new((4u32, 133u32)),
            Box::new((4u32, 224u32)),
            Box::new((6u32, 1u32)),
            Box::new((6u32, 2u32)),
            Box::new((6u32, 4u32)),
            Box::new((6u32, 6u32)),
            Box::new((6u32, 7u32)),
            Box::new((6u32, 8u32)),
            Box::new((6u32, 16u32)),
            Box::new((6u32, 123u32)),
            Box::new((6u32, 124u32)),
            Box::new((6u32, 125u32)),
            Box::new((6u32, 126u32)),
            Box::new((6u32, 224u32)),
        ]
    }

    fn run(&self, value: &Box<dyn Any>) -> Result<(), String> {
        let (rdram_misalign, size) = *value.downcast_ref::<(u32, u32)>().unwrap();
        let cart_addr =
            MemoryMap::physical_cart_address(&COUNTER16[0] as *const u16 as *const u32) as u32;
        let misalign = rdram_misalign as isize;
        let requested_size = size as isize;

        // Bytes from the destination to the end of its RDRAM page. A transfer is split into
        // blocks of at most 128 bytes, and a block may never cross a page, so this truncates
        // the first block to something far smaller than usual.
        let page_distance = 8 - misalign;

        let actual_rom_size = if requested_size >= page_distance {
            (requested_size + 1) & !1
        } else {
            requested_size
        };
        let mut actual_size = max(
            0,
            if actual_rom_size < page_distance {
                actual_rom_size - misalign
            } else {
                actual_rom_size
            },
        );

        // The first block reads page_distance bytes but writes only the first
        // page_distance - misalign of them, leaving the usual first-block hole at its end.
        // Where that hole would start before the destination, the whole first block is lost.
        let first_hole_start = max(0, page_distance - misalign);

        // Once the first block is this small, a second hole opens up at the end of the
        // following 128-byte block, and everything past it lands misalign bytes lower than
        // it otherwise would.
        let second_hole_start = page_distance + 128 - misalign;
        if actual_size > second_hole_start {
            actual_size += misalign;
        }

        let cart_transfer_size = (actual_rom_size + 1) & !1;
        let rdram_transfer_size = ((actual_size + misalign + 7) & !7) - misalign;
        let expected: Vec<u8> = (0..actual_size)
            .map(|x| {
                if (x >= first_hole_start && x < page_distance)
                    || (x >= second_hole_start && x < second_hole_start + misalign)
                {
                    0xaa
                } else if x >= second_hole_start {
                    ((x - misalign) & 255) as u8
                } else {
                    (x & 255) as u8
                }
            })
            .collect();
        test_pidma_transfer(
            misalign,
            2048 - 8,
            cart_addr,
            requested_size,
            &expected,
            cart_transfer_size,
            rdram_transfer_size,
        )?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// DMA RDRAM -> SRAM (PI_RD_LEN, PI domain 2 at 0x0800_0000)
//
// What we know about this direction (measured on hardware with a dedicated test ROM):
//
// * The PI always writes an even number of bytes to the device: a 1 byte transfer writes 2 bytes,
//   a 3 byte transfer writes 4. The extra byte is the real next byte of RDRAM.
// * The PI reads RDRAM in aligned 8 byte words into its internal 128 byte buffer. The number of
//   words read is ceil(block_len / 8), counted from the *length*, not from the misaligned address.
//   The block is then sent to the device starting at buffer index (rdram_address & 7).
//   When the block is misaligned, its last bytes can therefore come from words that were never
//   read: they contain whatever the internal buffer held before (left by the previous PI DMA,
//   including DMAs in the other direction). That is why the tests prime the buffer first.
// * As in the other direction, a transfer is split into blocks of at most 128 bytes, and a block
//   never crosses an RDRAM page (2048 bytes). Blocks following a page boundary are aligned, so
//   only the first block of a transfer ending at a page boundary is misaligned.
// * After the DMA, PI_CART_ADDR advanced by the (even) number of bytes written, PI_DRAM_ADDR is
//   where the last 8 byte word read ended.
// * Direct CPU reads/writes to a PI device set PI_CART_ADDR to (address + 4), so the registers
//   must be checked before the SRAM is inspected with the CPU, and two DMAs that rely on the
//   registers left by the first one cannot have CPU accesses in between.
//
// The expected values come from `model_rdram_to_sram` and have been verified on real hardware.
// ---------------------------------------------------------------------------------------------

const SRAM_PHYS: u32 = 0x0800_0000;
const SRAM_WINDOW: usize = 512;
const SRAM_TEST_OFFSET: usize = 16;
const SRAM_FILL: u8 = 0xAA;
const PRIME_BYTE: u8 = 0xCC;
const MAX_DMA_BLOCK: isize = 128;

/// 128 bytes of a value that is neither the SRAM fill value nor expected as real data in a
/// misaligned block. Read into RDRAM by a cart -> RDRAM DMA, it primes the PI internal buffer.
const PRIME16: [u16; 64] = [0xCCCC; 64];

/// Uncached KSEG1 pointer for a physical address. Going through i32 sign-extends on targets with
/// 64 bit pointers and is a no-op on targets with 32 bit pointers.
fn io_ptr(phys: u32) -> *mut u32 {
    (0xA000_0000u32 | phys) as i32 as isize as *mut u32
}

/// Wait until neither a DMA nor a direct CPU access to the PI bus is in progress. Unlike
/// `while Pi::status().dma_busy() {}`, this also waits for io_busy, which is set by CPU accesses.
fn pi_wait_idle() {
    loop {
        let status = Pi::status();
        if !status.dma_busy() && !status.io_busy() {
            break;
        }
    }
}

/// CPU writes to the PI bus are asynchronous: a write issued while the PI is busy is dropped, and
/// reads return the value being written. Wait for an idle PI before and after every access.
fn sram_write_word(index: usize, value: u32) {
    pi_wait_idle();
    unsafe { write_volatile(io_ptr(SRAM_PHYS + 4 * index as u32), value) }
    pi_wait_idle();
}

fn sram_fill(byte: u8, len: usize) {
    let word = u32::from_be_bytes([byte; 4]);
    for i in 0..len / 4 {
        sram_write_word(i, word);
    }
}

fn sram_read_window(len: usize) -> Vec<u8> {
    let mut result = Vec::with_capacity(len);
    for i in 0..len / 4 {
        pi_wait_idle();
        let word = unsafe { read_volatile(io_ptr(SRAM_PHYS + 4 * i as u32)) };
        result.extend_from_slice(&word.to_be_bytes());
    }
    result
}

/// The save type of the test ROM must be SRAM (256 Kbit). Note: this overwrites the first 8 bytes.
fn sram_check_present() -> Result<(), String> {
    sram_write_word(0, 0x1234_5678);
    sram_write_word(1, 0x9ABC_DEF0);
    let window = sram_read_window(8);
    if window != [0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0] {
        return Err(String::from(
            "SRAM not available (the ROM save type must be SRAM 256Kbit)",
        ));
    }
    Ok(())
}

/// Fill the PI internal buffer with PRIME_BYTE, using an aligned 128 byte cart -> RDRAM DMA.
fn prime_pi_buffer() {
    let mut scratch = UncachedHeapMemory::<u8>::new_with_align(128, RDRAM_PAGE_SIZE);
    let cart_addr =
        MemoryMap::physical_cart_address(&PRIME16[0] as *const u16 as *const u32) as u32;
    Pi::set_cart_address(cart_addr);
    Pi::set_dram_address(scratch.start_physical() as u32);
    Pi::set_write_length(127);
    while Pi::status().dma_busy() {}
}

struct SramModel {
    /// Bytes expected at SRAM_TEST_OFFSET. Byte k of the source holds (k & 255).
    bytes: Vec<u8>,
    /// Expected increment of PI_DRAM_ADDR after the DMA
    dram_increment: isize,
}

/// `start_in_page` is the position of the first source byte inside its 2048 byte RDRAM page.
fn model_rdram_to_sram(start_in_page: isize, requested_size: isize) -> SramModel {
    let page = RDRAM_PAGE_SIZE as isize;
    let mut bytes = Vec::new();
    let mut pos = 0isize;
    let mut dram_end = 0isize;
    while pos < requested_size {
        let in_page = start_in_page + pos;
        let to_page_end = page - (in_page % page);
        let len = min(requested_size - pos, min(MAX_DMA_BLOCK, to_page_end));
        let misalign = in_page & 7;
        let words = (len + 7) / 8;
        let sent = (len + 1) & !1;
        for j in 0..sent {
            let buffer_index = misalign + j;
            bytes.push(if buffer_index < 8 * words {
                ((pos + j) & 255) as u8
            } else {
                // Never read from RDRAM for this block: stale internal buffer content
                PRIME_BYTE
            });
        }
        dram_end = pos - misalign + 8 * words;
        pos += len;
    }
    SramModel {
        bytes,
        dram_increment: dram_end,
    }
}

/// Source buffer in RDRAM: byte k after `start` holds (k & 255), everything else holds 0x55.
fn make_dma_source(start: usize) -> UncachedHeapMemory<u8> {
    let mut source = UncachedHeapMemory::<u8>::new_with_align(4096, RDRAM_PAGE_SIZE);
    for i in 0..4096 {
        source.write(i, 0x55);
    }
    for k in 0..4096 - start {
        source.write(start + k, (k & 255) as u8);
    }
    source
}

fn hex_bytes(bytes: &[u8]) -> String {
    let mut result = String::new();
    for b in bytes {
        result.push_str(&format!("{:02x} ", b));
    }
    result
}

/// `window` starts at the SRAM base. It must hold SRAM_TEST_OFFSET prefix bytes, the expected
/// bytes and 16 suffix bytes. On mismatch the 16 bytes of the first differing row are shown.
fn check_sram_window(window: &[u8], expected: &[u8]) -> Result<(), String> {
    let mut want = vec![SRAM_FILL; SRAM_TEST_OFFSET];
    want.extend_from_slice(expected);
    want.extend_from_slice(&[SRAM_FILL; 16]);
    let got = &window[..want.len()];
    if let Some(first) = (0..want.len()).find(|&i| got[i] != want[i]) {
        let row = first & !15;
        let row_end = min(want.len(), row + 16);
        return Err(format!(
            "SRAM differs at {:#x} (transfer byte {}). Found: {:04x}: {} Expect: {:04x}: {}",
            first,
            first as isize - SRAM_TEST_OFFSET as isize,
            row,
            hex_bytes(&got[row..row_end]),
            row,
            hex_bytes(&want[row..row_end]),
        ));
    }
    Ok(())
}

fn test_pidma_to_sram(
    rdram_misalign: isize,
    mut page_offset: isize,
    requested_size: isize,
) -> Result<(), String> {
    page_offset = max(page_offset, 16);
    let start = (page_offset + rdram_misalign) as usize;
    let model = model_rdram_to_sram(start as isize % RDRAM_PAGE_SIZE as isize, requested_size);

    // Window: prefix + written bytes + suffix, rounded up to a whole word
    let window_len = (SRAM_TEST_OFFSET + model.bytes.len() + 16 + 3) & !3;
    sram_check_present()?;
    sram_fill(SRAM_FILL, window_len);

    // Clear Pi, in case there's an error or interrupt pending. The reset goes first because it
    // may touch the internal buffer, which we want to prime afterwards.
    Pi::set_status(
        PiStatusWrite::DEFAULT
            .with_reset(true)
            .with_clear_interrupt(true),
    );
    prime_pi_buffer();
    Pi::set_status(PiStatusWrite::DEFAULT.with_clear_interrupt(true));
    soft_assert_eq(Pi::status(), PiStatusRead::DEFAULT, "PI Status before dma")?;

    let mut source = make_dma_source(start);
    let dram_addr = source.start_physical() as u32 + start as u32;
    let cart_addr = SRAM_PHYS + SRAM_TEST_OFFSET as u32;

    Pi::set_cart_address(cart_addr);
    Pi::set_dram_address(dram_addr);
    Pi::set_read_length(requested_size as u32 - 1);
    while Pi::status().dma_busy() {}

    // Registers first: any CPU access to the SRAM would change PI_CART_ADDR
    soft_assert_eq2(
        (Pi::cart_address() - cart_addr) as isize,
        model.bytes.len() as isize,
        || format!("cart address increment after DMA"),
    )?;
    soft_assert_eq2(
        (Pi::dram_address() - dram_addr) as isize,
        model.dram_increment,
        || format!("dram address increment after DMA"),
    )?;
    soft_assert_eq(
        Pi::status(),
        PiStatusRead::DEFAULT.with_interrupt(true),
        "PI Status after dma",
    )?;

    check_sram_window(&sram_read_window(window_len), &model.bytes)
}

pub struct PIDMARdramToSramSmallSize {}

impl Test for PIDMARdramToSramSmallSize {
    fn name(&self) -> &str {
        "cart_memory: DMA RDRAM -> SRAM (small sizes)"
    }

    fn level(&self) -> Level {
        Level::RarelyUsed
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        vec![
            Box::new(1u32),
            Box::new(2u32),
            Box::new(3u32),
            Box::new(4u32),
            Box::new(5u32),
            Box::new(7u32),
            Box::new(8u32),
            Box::new(9u32),
            Box::new(15u32),
            Box::new(16u32),
            Box::new(17u32),
            Box::new(126u32),
            Box::new(127u32),
            Box::new(128u32),
            Box::new(129u32),
            Box::new(131u32),
            Box::new(133u32),
            Box::new(257u32),
        ]
    }

    fn run(&self, value: &Box<dyn Any>) -> Result<(), String> {
        let requested_size = *value.downcast_ref::<u32>().unwrap() as isize;
        test_pidma_to_sram(0, 16, requested_size)
    }
}

/// RDRAM address not aligned to 8 bytes, far from the end of the page, so the transfer is a single
/// block. Anything the block sends beyond the words that were read is stale buffer content.
pub struct PIDMARdramToSramMisaligned {}

impl Test for PIDMARdramToSramMisaligned {
    fn name(&self) -> &str {
        "cart_memory: DMA RDRAM -> SRAM (misaligned)"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        let mut result: Vec<Box<dyn Any>> = Vec::new();
        for misalign in [2u32, 4, 6] {
            for size in [1u32, 2, 3, 4, 5, 6, 7, 8, 9, 10, 16, 17, 64] {
                result.push(Box::new((misalign, size)));
            }
        }
        result
    }

    fn run(&self, value: &Box<dyn Any>) -> Result<(), String> {
        let (rdram_misalign, size) = *value.downcast_ref::<(u32, u32)>().unwrap();
        test_pidma_to_sram(rdram_misalign as isize, 16, size as isize)
    }
}

/// Destinations so close to the end of an RDRAM page that the first block is truncated to a few
/// bytes. The following blocks start on the page boundary and are aligned, so the rest of the
/// transfer is contiguous with no stale bytes.
pub struct PIDMARdramToSramMisalignedEndOfPage {}

impl Test for PIDMARdramToSramMisalignedEndOfPage {
    fn name(&self) -> &str {
        "cart_memory: DMA RDRAM -> SRAM (misaligned, end of page)"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        vec![
            Box::new((2u32, 1u32)),
            Box::new((2u32, 2u32)),
            Box::new((2u32, 6u32)),
            Box::new((2u32, 7u32)),
            Box::new((2u32, 8u32)),
            Box::new((2u32, 133u32)),
            Box::new((2u32, 224u32)),
            Box::new((4u32, 1u32)),
            Box::new((4u32, 4u32)),
            Box::new((4u32, 5u32)),
            Box::new((4u32, 129u32)),
            Box::new((4u32, 224u32)),
            Box::new((6u32, 1u32)),
            Box::new((6u32, 2u32)),
            Box::new((6u32, 3u32)),
            Box::new((6u32, 125u32)),
            Box::new((6u32, 224u32)),
        ]
    }

    fn run(&self, value: &Box<dyn Any>) -> Result<(), String> {
        let (rdram_misalign, size) = *value.downcast_ref::<(u32, u32)>().unwrap();
        test_pidma_to_sram(rdram_misalign as isize, 2048 - 8, size as isize)
    }
}

/// A second DMA that only writes the length register continues where the first one stopped
/// (PI_CART_ADDR and PI_DRAM_ADDR keep the values left by the first DMA). Sizes are multiples of
/// 8 so that both registers stay aligned.
pub struct PIDMARdramToSramContinuation {}

impl Test for PIDMARdramToSramContinuation {
    fn name(&self) -> &str {
        "cart_memory: DMA RDRAM -> SRAM (second DMA with length only)"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        vec![
            Box::new(8u32),
            Box::new(16u32),
            Box::new(24u32),
            Box::new(128u32),
        ]
    }

    fn run(&self, value: &Box<dyn Any>) -> Result<(), String> {
        const SECOND_SIZE: isize = 8;
        let first_size = *value.downcast_ref::<u32>().unwrap() as isize;

        sram_check_present()?;
        sram_fill(SRAM_FILL, SRAM_WINDOW);
        Pi::set_status(
            PiStatusWrite::DEFAULT
                .with_reset(true)
                .with_clear_interrupt(true),
        );
        soft_assert_eq(Pi::status(), PiStatusRead::DEFAULT, "PI Status before dma")?;

        let start = 16usize;
        let mut source = make_dma_source(start);
        let dram_addr = source.start_physical() as u32 + start as u32;
        let cart_addr = SRAM_PHYS + SRAM_TEST_OFFSET as u32;

        Pi::set_cart_address(cart_addr);
        Pi::set_dram_address(dram_addr);
        Pi::set_read_length(first_size as u32 - 1);
        while Pi::status().dma_busy() {}
        soft_assert_eq2(
            (Pi::cart_address() - cart_addr) as isize,
            first_size,
            || format!("cart address increment after first DMA"),
        )?;
        soft_assert_eq2(
            (Pi::dram_address() - dram_addr) as isize,
            first_size,
            || format!("dram address increment after first DMA"),
        )?;

        // Only the length register is written. No CPU access to the PI bus may happen here.
        Pi::set_read_length(SECOND_SIZE as u32 - 1);
        while Pi::status().dma_busy() {}
        soft_assert_eq2(
            (Pi::cart_address() - cart_addr) as isize,
            first_size + SECOND_SIZE,
            || format!("cart address increment after second DMA"),
        )?;
        soft_assert_eq2(
            (Pi::dram_address() - dram_addr) as isize,
            first_size + SECOND_SIZE,
            || format!("dram address increment after second DMA"),
        )?;
        soft_assert_eq(
            Pi::status(),
            PiStatusRead::DEFAULT.with_interrupt(true),
            "PI Status after dma",
        )?;

        let expected: Vec<u8> = (0..first_size + SECOND_SIZE)
            .map(|k| (k & 255) as u8)
            .collect();
        check_sram_window(&sram_read_window(SRAM_WINDOW), &expected)
    }
}

/// Aligned transfers of several 128 byte blocks: exact multiples of the block size, and
/// transfers that cross one or more RDRAM pages.
pub struct PIDMARdramToSramLarge {}

impl Test for PIDMARdramToSramLarge {
    fn name(&self) -> &str {
        "cart_memory: DMA RDRAM -> SRAM (several blocks, aligned)"
    }

    fn level(&self) -> Level {
        Level::RarelyUsed
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        vec![
            Box::new(256u32),
            Box::new(384u32),
            Box::new(512u32),
            Box::new(1024u32),
            // The source starts 16 bytes into its page: 2032 ends exactly on the page boundary
            Box::new(2032u32),
            Box::new(2033u32),
            Box::new(2048u32),
            Box::new(2064u32),
            Box::new(4000u32),
        ]
    }

    fn run(&self, value: &Box<dyn Any>) -> Result<(), String> {
        let requested_size = *value.downcast_ref::<u32>().unwrap() as isize;
        test_pidma_to_sram(0, 16, requested_size)
    }
}

/// Aligned RDRAM address close to the end of a page: the first block is truncated by the page
/// boundary and the next ones start on the next page.
pub struct PIDMARdramToSramAlignedEndOfPage {}

impl Test for PIDMARdramToSramAlignedEndOfPage {
    fn name(&self) -> &str {
        "cart_memory: DMA RDRAM -> SRAM (aligned, end of page)"
    }

    fn level(&self) -> Level {
        Level::RarelyUsed
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        // (distance from the source to the end of its page, size)
        vec![
            Box::new((8u32, 1u32)),
            Box::new((8u32, 8u32)),
            Box::new((8u32, 9u32)),
            Box::new((8u32, 24u32)),
            Box::new((16u32, 15u32)),
            Box::new((16u32, 16u32)),
            Box::new((16u32, 17u32)),
            Box::new((64u32, 63u32)),
            Box::new((64u32, 64u32)),
            Box::new((64u32, 65u32)),
            Box::new((64u32, 200u32)),
            Box::new((128u32, 128u32)),
            Box::new((128u32, 129u32)),
            Box::new((128u32, 300u32)),
            Box::new((136u32, 136u32)),
            Box::new((136u32, 137u32)),
            Box::new((136u32, 300u32)),
        ]
    }

    fn run(&self, value: &Box<dyn Any>) -> Result<(), String> {
        let (distance_to_page_end, size) = *value.downcast_ref::<(u32, u32)>().unwrap();
        test_pidma_to_sram(
            0,
            RDRAM_PAGE_SIZE as isize - distance_to_page_end as isize,
            size as isize,
        )
    }
}
