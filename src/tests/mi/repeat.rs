use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::any::Any;
use core::arch::asm;

use crate::cop0;
use crate::tests::soft_asserts::{soft_assert_eq, soft_assert_eq2};
use crate::tests::{Level, Test};
use crate::uncached_memory::UncachedHeapMemory;
use crate::MemoryMap;

// TODO: Tests for SWL/SWR/SDL/SDR?

fn test_repeat(
    step: u32,
    func: fn(u32, u32, u64, i32, &mut UncachedHeapMemory<u64>) -> Result<(), String>,
) -> Result<(), String> {
    // align to cache line
    let mut buf = UncachedHeapMemory::<u64>::new_with_align(130, 256);
    let value = 0x1234_5678_9ABC_DEF1;
    let mi_regs = 0xA430_0000u32 as i32;
    for length in 1..=0x80 {
        let mut start = 0;
        while start <= 16 {
            // Fill with 0xFF to detect masking done by 8-and 16-bit writes
            for i in 0..buf.count() {
                buf.write(i, !0);
            }
            func(start, length, value, mi_regs, &mut buf)?;
            start += step;
        }
    }

    Ok(())
}

pub struct SB {}

impl Test for SB {
    fn name(&self) -> &str {
        "MI Repeat: SB"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        test_repeat(1, |start, length, value, mi_regs, buf| {
            unsafe {
                let ptr = buf.as_ptr().cast::<u8>().add(start as usize);
                asm!("
                    .set noat
                    .set noreorder
                    .balign 32
                    SW {len}, 0({mi})
                    SB {value}, 0({ptr})
                ", len = in(reg) 0x100 | (length - 1), mi = in(reg) mi_regs, ptr = in(reg) ptr, value = in(reg) value)
            }
            let unalignstart = start & 3;
            let value = (value as u32) << (24 - (unalignstart * 8));
            let end = start + length.saturating_sub(start & 7);
            let unalignend = length & 3;
            for i in 0..buf.count() as u32 * 2 {
                let n = unsafe { buf.as_ptr().cast::<u32>().add(i as usize).read_volatile() };
                let check = if start != end && i >= start / 4 && i < (end + 3) / 4 {
                    let mut check = value;
                    if unalignstart != 0 && i == start / 4 {
                        let shift = unalignstart * 8;
                        check = (check & (!0 >> shift)) | (!0 << (32 - shift));
                    }
                    if unalignend != 0 && i == end / 4 {
                        let shift = unalignend * 8;
                        check = (check & (!0 << (32 - shift))) | (!0 >> shift);
                    }
                    check
                } else {
                    !0
                };
                soft_assert_eq2(n, check, || {
                    format!(
                        "Repeat for {}..{} at offset {}",
                        start,
                        start + length,
                        i * 4
                    )
                })?;
            }
            Ok(())
        })
    }
}

pub struct SH {}

impl Test for SH {
    fn name(&self) -> &str {
        "MI Repeat: SH"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        test_repeat(2, |start, length, value, mi_regs, buf| {
            unsafe {
                let ptr = buf.as_ptr().cast::<u16>().add(start as usize / 2);
                assert!(start % 2 == 0, "Start must be even");
                asm!("
                    .set noat
                    .set noreorder
                    .balign 32
                    SW {len}, 0({mi})
                    SH {value}, 0({ptr})
                ", len = in(reg) 0x100 | (length - 1), mi = in(reg) mi_regs, ptr = in(reg) ptr, value = in(reg) value)
            }
            let unalignstart = start & 3;
            let value = (value as u32) << (16 - (unalignstart * 8));
            let end = start + length.saturating_sub(start & 7);
            let unalignend = length & 3;
            for i in 0..buf.count() as u32 * 2 {
                let n = unsafe { buf.as_ptr().cast::<u32>().add(i as usize).read_volatile() };
                let check = if start != end && i >= start / 4 && i < (end + 3) / 4 {
                    let mut check = value;
                    if unalignstart != 0 && i == start / 4 {
                        let shift = unalignstart * 8;
                        check = (check & (!0 >> shift)) | (!0 << (32 - shift));
                    }
                    if unalignend != 0 && i == end / 4 {
                        let shift = unalignend * 8;
                        check = (check & (!0 << (32 - shift))) | (!0 >> shift);
                    }
                    check
                } else {
                    !0
                };
                soft_assert_eq2(n, check, || {
                    format!(
                        "Repeat for {}..{} at offset {}",
                        start,
                        start + length,
                        i * 4
                    )
                })?;
            }
            Ok(())
        })
    }
}

pub struct SW {}

impl Test for SW {
    fn name(&self) -> &str {
        "MI Repeat: SW"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        test_repeat(4, |start, length, value, mi_regs, buf| {
            unsafe {
                let ptr = buf.as_ptr().cast::<u32>().add(start as usize / 4);
                asm!("
                    .set noat
                    .set noreorder
                    .balign 32
                    SW {len}, 0({mi})
                    SW {value}, 0({ptr})
                ", len = in(reg) 0x100 | (length - 1), mi = in(reg) mi_regs, ptr = in(reg) ptr, value = in(reg) value)
            }
            let value = value as u32;
            let end = start + length.saturating_sub(start & 7);
            let unalign = length & 3;
            for i in 0..buf.count() as u32 * 2 {
                let n = unsafe { buf.as_ptr().cast::<u32>().add(i as usize).read_volatile() };
                let check = if i >= start / 4 && i < (end + 3) / 4 {
                    let mut check = value;
                    if unalign != 0 && i == end / 4 {
                        let shift = unalign * 8;
                        check = (check & (!0 << (32 - shift))) | (!0 >> shift);
                    }
                    check
                } else {
                    !0
                };
                soft_assert_eq2(n, check, || {
                    format!(
                        "Repeat for {}..{} at offset {}",
                        start,
                        start + length,
                        i * 4
                    )
                })?;
            }
            Ok(())
        })
    }
}

pub struct SD {}

impl Test for SD {
    fn name(&self) -> &str {
        "MI Repeat: SD"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        test_repeat(8, |start, length, value, mi_regs, buf| {
            unsafe {
                let ptr = buf.as_ptr().add(start as usize / 8);
                asm!("
                    .set noat
                    .set noreorder
                    .balign 32
                    SW {len}, 0({mi})
                    SD {value}, 0({ptr})
                ", len = in(reg) 0x100 | (length - 1), mi = in(reg) mi_regs, ptr = in(reg) ptr, value = in(reg) value)
            }
            let unalign = length & 7;
            let end = start + length;
            for i in 0..buf.count() as u32 {
                let n = buf.read(i as usize);

                let check = if i >= start / 8 && i < (end + 7) / 8 {
                    let mut check = value;
                    if unalign != 0 && i == end / 8 {
                        let shift = unalign * 8;
                        check = (check & (!0 << (64 - shift))) | (!0 >> shift);
                    }
                    check
                } else {
                    !0
                };
                soft_assert_eq2(n, check, || {
                    format!(
                        "Repeat for {}..{} at offset {}",
                        start,
                        start + length,
                        i * 8
                    )
                })?;
            }
            Ok(())
        })
    }
}

pub struct Wrap2KiB {}

impl Test for Wrap2KiB {
    fn name(&self) -> &str {
        "MI Repeat: Wrap2KiB"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let mut buf = UncachedHeapMemory::<u64>::new_with_align(512, 2048);
        for i in 0..buf.count() {
            buf.write(i, !0);
        }
        let mi_regs = 0xA430_0000u32 as i32;
        let start = 255;
        unsafe {
            let ptr = buf.as_ptr().add(start);
            asm!("
                .set noat
                .set noreorder
                .balign 32
                SW {len}, 0({mi})
                SD $0, 0({ptr})
            ", len = in(reg) 0x100 | (128 - 1), mi = in(reg) mi_regs, ptr = in(reg) ptr)
        }
        for i in 0..buf.count() {
            let n = buf.read(i);
            let check = if (i >= start && i < 256) || (i < ((start + 16) & 0xFF)) {
                0
            } else {
                !0
            };
            soft_assert_eq2(n, check, || format!("Repeat at offset {}", i * 8))?;
        }

        Ok(())
    }
}

/// Repeat mode is armed by writing SetRepeat and its count to MI_MODE, clears automatically
/// after one RDRAM write, and can also be cleared by writing ClearRepeat. Even a repeat write
/// whose byte mask covers no bytes consumes the armed mode. RepeatCount is only updated when
/// SetRepeat is written; ClearRepeat clears Repeat without changing RepeatCount.
pub struct ModeRegisterAndAutoClear {}

impl Test for ModeRegisterAndAutoClear {
    fn name(&self) -> &str {
        "MI Repeat: mode register and auto-clear"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let mut buf = UncachedHeapMemory::<u64>::new_with_align(8, 64);
        for i in 0..buf.count() {
            buf.write(i, !0);
        }
        let ptr = buf.as_ptr();
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;

        let arm1: u32;
        let after1: u32;
        let arm2: u32;
        let both2: u32;
        let after2: u32;
        let noop_read: u32;
        let after_normal: u32;
        let rearm: u32;
        let clear_read: u32;
        let after_normal2: u32;
        let mask_arm: u32;
        let mask_after: u32;
        let after_byte: u32;
        unsafe {
            // Arm with count 7, read MI_MODE, and trigger the repeat in one cache line.
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "sw {mode}, 0({mi})",
                "lw $8, 0({mi})",
                "sw {val}, 0({ptr})",
                "lw $9, 0({mi})",
                mode = in(reg) 0x100 | 7,
                val = in(reg) 0x1122_3344u32,
                mi = in(reg) mi_mode,
                ptr = in(reg) ptr,
                out("$8") arm1,
                out("$9") after1,
            );
            // SetRepeat and ClearRepeat in the same write has no effect.
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "sw {mode7}, 0({mi})",
                "lw $8, 0({mi})",
                "sw {both}, 0({mi})",
                "lw $9, 0({mi})",
                "sw {val}, 8({ptr})",
                "lw $10, 0({mi})",
                mode7 = in(reg) 0x100 | 7,
                both = in(reg) 0x100 | 0x80 | 5,
                val = in(reg) 0x5566_7788u32,
                mi = in(reg) mi_mode,
                ptr = in(reg) ptr,
                out("$8") arm2,
                out("$9") both2,
                out("$10") after2,
            );
            // Writing RepeatCount without SetRepeat or ClearRepeat does not update it.
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "sw {noop}, 0({mi})",
                "lw $8, 0({mi})",
                "sw {val}, 16({ptr})",
                "lw $9, 0({mi})",
                noop = in(reg) 0x05,
                val = in(reg) 0xAABB_CCDDu32,
                mi = in(reg) mi_mode,
                ptr = in(reg) ptr,
                out("$8") noop_read,
                out("$9") after_normal,
            );
            // ClearRepeat clears Repeat but leaves RepeatCount unchanged.
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "sw {mode7}, 0({mi})",
                "lw $8, 0({mi})",
                "sw {clear}, 0({mi})",
                "lw $9, 0({mi})",
                "sw {val}, 32({ptr})",
                "lw $10, 0({mi})",
                mode7 = in(reg) 0x100 | 7,
                clear = in(reg) 0x80 | 5,
                val = in(reg) 0xD00D_FEEDu32,
                mi = in(reg) mi_mode,
                ptr = in(reg) ptr,
                out("$8") rearm,
                out("$9") clear_read,
                out("$10") after_normal2,
            );
            // A masked-out repeat still counts as the single RDRAM write that clears the mode.
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "sw {mode}, 0({mi})",
                "lw $8, 0({mi})",
                "sb {byte1}, 49({ptr})",
                "lw $9, 0({mi})",
                "sb {byte2}, 50({ptr})",
                "lw $10, 0({mi})",
                mode = in(reg) 0x100,
                byte1 = in(reg) 0xAAu32,
                byte2 = in(reg) 0x55u32,
                mi = in(reg) mi_mode,
                ptr = in(reg) ptr,
                out("$8") mask_arm,
                out("$9") mask_after,
                out("$10") after_byte,
            );
        }

        soft_assert_eq(arm1 & 0xFF, 0x87, "MI_MODE armed with count 7")?;
        soft_assert_eq(after1 & 0xFF, 0x07, "MI_MODE after repeat")?;
        soft_assert_eq(arm2 & 0xFF, 0x87, "MI_MODE armed before set+clear")?;
        soft_assert_eq(
            both2 & 0xFF,
            0x87,
            "MI_MODE set+clear preserves armed state and count",
        )?;
        soft_assert_eq(after2 & 0xFF, 0x07, "MI_MODE after repeat 2")?;
        soft_assert_eq(
            noop_read & 0xFF,
            0x07,
            "MI_MODE count write without set/clear is ignored",
        )?;
        soft_assert_eq(after_normal & 0xFF, 0x07, "MI_MODE after normal store")?;
        soft_assert_eq(rearm & 0xFF, 0x87, "MI_MODE rearmed with count 7")?;
        soft_assert_eq(
            clear_read & 0xFF,
            0x07,
            "MI_MODE cleared, RepeatCount unchanged",
        )?;
        soft_assert_eq(after_normal2 & 0xFF, 0x07, "MI_MODE after normal store 2")?;
        soft_assert_eq(mask_arm & 0xFF, 0x80, "MI_MODE armed with count 0")?;
        soft_assert_eq(mask_after & 0xFF, 0x00, "MI_MODE after masked repeat")?;
        soft_assert_eq(after_byte & 0xFF, 0x00, "MI_MODE after normal byte")?;

        let expected = [
            0x1122_3344,
            0x1122_3344,
            0x5566_7788,
            0x5566_7788,
            0xAABB_CCDD,
            0xFFFF_FFFF,
            0xFFFF_FFFF,
            0xFFFF_FFFF,
            0xD00D_FEED,
            0xFFFF_FFFF,
            0xFFFF_FFFF,
            0xFFFF_FFFF,
            0xFFFF_55FF,
            0xFFFF_FFFF,
            0xFFFF_FFFF,
            0xFFFF_FFFF,
        ];
        for (i, expected) in expected.into_iter().enumerate() {
            let actual = unsafe { buf.as_ptr().cast::<u32>().add(i).read_volatile() };
            soft_assert_eq2(actual, expected, || format!("word {}", i))?;
        }
        Ok(())
    }
}

/// MI repeat only applies to RDRAM accesses; a write to RSP memory goes through CBus, is
/// unaffected, and does not consume the armed repeat mode.
pub struct NonRdramWriteUnaffected {}

impl Test for NonRdramWriteUnaffected {
    fn name(&self) -> &str {
        "MI Repeat: non-RDRAM write unaffected"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let mut buf = UncachedHeapMemory::<u64>::new_with_align(4, 64);
        for i in 0..buf.count() {
            buf.write(i, !0);
        }
        let ptr = buf.as_ptr();
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
        let spmem = MemoryMap::uncached_spmem_address::<u32>(0x100) as *mut u32;

        let original = unsafe { spmem.read_volatile() };
        let sp_readback: u32;
        let armed_after_cbus_write: u32;
        let after_rdram_write: u32;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "sw {mode}, 0({mi})",
                "sw {spval}, 0({sp})",
                "lw $8, 0({sp})",
                "lw $9, 0({mi})",
                "sw {val}, 0({ptr})",
                "lw $10, 0({mi})",
                mode = in(reg) 0x100 | 7,
                spval = in(reg) 0x1234_5678u32,
                val = in(reg) 0xAABB_CCDDu32,
                mi = in(reg) mi_mode,
                sp = in(reg) spmem,
                ptr = in(reg) ptr,
                out("$8") sp_readback,
                out("$9") armed_after_cbus_write,
                out("$10") after_rdram_write,
            );
            spmem.write_volatile(original);
        }
        soft_assert_eq(sp_readback, 0x1234_5678, "SP DMEM readback")?;
        soft_assert_eq(armed_after_cbus_write & 0x80, 0x80, "MI_MODE still armed")?;
        soft_assert_eq(
            after_rdram_write & 0x80,
            0x00,
            "MI_MODE cleared after RDRAM write",
        )?;

        for (i, expected) in [0xAABB_CCDD, 0xAABB_CCDD, 0xFFFF_FFFF, 0xFFFF_FFFF]
            .into_iter()
            .enumerate()
        {
            let actual = unsafe { buf.as_ptr().cast::<u32>().add(i).read_volatile() };
            soft_assert_eq2(actual, expected, || format!("word {}", i))?;
        }
        Ok(())
    }
}

/// A dirty dcache writeback is an RDRAM write, so MI Repeat applies to it. The repeat pattern
/// is taken from the last 8 bytes of the cache line, and RepeatCount applies starting at the
/// cache line's physical address.
pub struct CachedWriteback {}

impl Test for CachedWriteback {
    fn name(&self) -> &str {
        "MI Repeat: cached writeback"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let mut buf = UncachedHeapMemory::<u64>::new_with_align(16, 64);
        for i in 0..buf.count() {
            buf.write(i, !0);
        }
        let words = buf.as_ptr().cast::<u32>();
        let uncached = buf.as_ptr();
        let phys = MemoryMap::uncached_to_physical_mut(uncached);
        let cached = MemoryMap::physical_to_cached_mut::<u64>(phys) as usize;
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;

        unsafe {
            cop0::cache::<1, 0>(cached);
            cop0::cache::<1, 16>(cached);
            asm!(
                ".set noat",
                ".set noreorder",
                "lw $8, 0({c})",
                "sd {v1}, 0({c})",
                "sd {v2}, 8({c})",
                v1 = in(reg) 0x1122_3344_5566_7788u64,
                v2 = in(reg) 0xA1A2_A3A4_A5A6_A7A8u64,
                c = in(reg) cached,
                out("$8") _,
            );
        }

        let after_wb: u32;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "sw {mode}, 0({mi})",
                "cache 25, 0 ({c})",
                "lw $8, 0({mi})",
                mode = in(reg) 0x100 | 31,
                mi = in(reg) mi_mode,
                c = in(reg) cached,
                out("$8") after_wb,
            );
        }

        // Consume any repeat that might still be armed before reading RDRAM back.
        let after_dummy: u32;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                "sw {zero}, 64({u})",
                "lw $8, 0({mi})",
                zero = in(reg) 0,
                u = in(reg) uncached,
                mi = in(reg) mi_mode,
                out("$8") after_dummy,
            );
        }

        let mut actual = [0u32; 8];
        for (i, value) in actual.iter_mut().enumerate() {
            *value = unsafe { words.add(i).read_volatile() };
        }
        unsafe {
            cop0::cache::<1, 0>(cached);
            cop0::cache::<1, 16>(cached);
        }

        soft_assert_eq(
            after_wb & 0xFF,
            0x1F,
            "MI_MODE cleared after cached writeback",
        )?;
        soft_assert_eq(after_dummy & 0xFF, 0x1F, "MI_MODE after cleanup write")?;
        let expected = [
            0xA1A2_A3A4,
            0xA5A6_A7A8,
            0xA1A2_A3A4,
            0xA5A6_A7A8,
            0xA1A2_A3A4,
            0xA5A6_A7A8,
            0xA1A2_A3A4,
            0xA5A6_A7A8,
        ];
        for (i, expected) in expected.into_iter().enumerate() {
            soft_assert_eq2(actual[i], expected, || format!("word {}", i))?;
        }
        Ok(())
    }
}
