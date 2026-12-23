use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::any::Any;
use core::arch::asm;

use crate::cop0::{self, Status};
use crate::pi::{Pi, PiStatusWrite};
use crate::rsp::rsp::{RSP, SP_STATUS_DMA_BUSY};
use crate::rsp::spmem::SPMEM;
use crate::tests::soft_asserts::{soft_assert_eq, soft_assert_eq2};
use crate::tests::{Level, Test};
use crate::uncached_memory::UncachedHeapMemory;
use crate::MemoryMap;

fn test_repeat(
    step: u32,
    func: fn(u32, u32, u64, i32, &mut UncachedHeapMemory<u64>) -> Result<(), String>,
) -> Result<(), String> {
    // Align to cache line. The maximum repeat spans 16 start bytes plus 128 repeat
    // bytes; 20 u64 (160 bytes) leaves 16 bytes of guard data after that range.
    let mut buf = UncachedHeapMemory::<u64>::new_with_align(20, 256);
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

/// MI repeat only applies to RDRAM accesses; a write to SP DMEM goes through CBus, is
/// unaffected, and does not consume the armed repeat mode.
pub struct SpDmemWriteUnaffected {}

impl Test for SpDmemWriteUnaffected {
    fn name(&self) -> &str {
        "MI Repeat: SP DMEM write unaffected"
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
        let original_neighbor = unsafe { spmem.add(1).read_volatile() };
        unsafe { spmem.add(1).write_volatile(0xDEAD_BEEF) };
        let sp_readback: u32;
        let armed_after_sp_write: u32;
        let after_rdram_write: u32;
        let neighbor_after: u32;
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
                out("$9") armed_after_sp_write,
                out("$10") after_rdram_write,
            );
            neighbor_after = spmem.add(1).read_volatile();
            spmem.write_volatile(original);
            spmem.add(1).write_volatile(original_neighbor);
        }
        soft_assert_eq2(neighbor_after, 0xDEAD_BEEF, || {
            format!("SP DMEM adjacent word changed to {:08x}", neighbor_after)
        })?;
        soft_assert_eq(sp_readback, 0x1234_5678, "SP DMEM readback")?;
        soft_assert_eq(armed_after_sp_write & 0x80, 0x80, "MI_MODE still armed")?;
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

/// A write to RDRAM register space consumes an armed MI Repeat while retaining RepeatCount;
/// the following RDRAM write is not repeated.
///
/// The target is the read-only DeviceManufacturer register, and a 16-byte repeat stays within
/// the read-only/reserved registers of that 64-byte block, so any repeated register write cannot
/// alter live RDRAM configuration. The readback is checked only for stability; the test does not
/// assume writes to the register take a particular form.
pub struct RdramRegisterWrite {}

impl Test for RdramRegisterWrite {
    fn name(&self) -> &str {
        "MI Repeat: RDRAM register write"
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
        let words = buf.as_ptr().cast::<u32>();
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
        let reg = MemoryMap::addr32_to_usize(0xA3F0_0024) as *mut u32;
        let reg_before = unsafe { reg.read_volatile() };
        let after_reg: u32;
        let reg_after: u32;
        let after_sw: u32;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "sw {mode}, 0({mi})",
                "sw {reg_value}, 0({reg})",
                "lw $8, 0({mi})",
                "lw $9, 0({reg})",
                "sw {value}, 0({ptr})",
                "lw $10, 0({mi})",
                "sw {clear}, 0({mi})",
                mode = in(reg) 0x100 | 15u32,
                reg_value = in(reg) 0x1234_5678u32,
                value = in(reg) 0x1122_3344u32,
                clear = in(reg) 0x80u32,
                mi = in(reg) mi_mode,
                reg = in(reg) reg,
                ptr = in(reg) words,
                out("$8") after_reg,
                out("$9") reg_after,
                out("$10") after_sw,
            );
        }

        soft_assert_eq(after_reg & 0x80, 0, "RDRAM register write clears initMode")?;
        soft_assert_eq(
            after_reg & 0x7F,
            0x0F,
            "RDRAM register write retains RepeatCount",
        )?;
        soft_assert_eq(reg_after, reg_before, "RDRAM register readback unchanged")?;
        soft_assert_eq(after_sw & 0xFF, 0x0F, "Following SW does not repeat")?;
        for i in 0..8 {
            let actual = unsafe { words.add(i).read_volatile() };
            let expected = if i == 0 { 0x1122_3344 } else { !0 };
            soft_assert_eq2(actual, expected, || format!("word {}", i))?;
        }
        Ok(())
    }
}

/// Cached writebacks repeat from the last 8 bytes of the line for every repeat count, including
/// counts below 15 (the existing CachedWriteback test only covers count 31).
pub struct CachedWritebackCounts {}

impl Test for CachedWritebackCounts {
    fn name(&self) -> &str {
        "MI Repeat: cached writeback counts"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let mut buf = UncachedHeapMemory::<u64>::new_with_align(16, 64);
        let words = buf.as_ptr().cast::<u32>();
        let uncached = buf.as_ptr();
        let phys = MemoryMap::uncached_to_physical_mut(uncached);
        let cached = MemoryMap::physical_to_cached_mut::<u64>(phys) as usize;
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
        let pattern = 0xA1A2_A3A4_A5A6_A7A8u64;

        for repeat_count in 0..=15u32 {
            unsafe {
                cop0::cache::<1, 0>(cached);
                cop0::cache::<1, 16>(cached);
            }
            for i in 0..buf.count() {
                buf.write(i, !0);
            }
            unsafe {
                asm!(
                    ".set noat",
                    ".set noreorder",
                    "lw $8, 0({c})",
                    "sd {v1}, 0({c})",
                    "sd {v2}, 8({c})",
                    v1 = in(reg) 0x1122_3344_5566_7788u64,
                    v2 = in(reg) pattern,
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
                    "sw {clear}, 0({mi})",
                    mode = in(reg) 0x100 | repeat_count,
                    clear = in(reg) 0x80u32,
                    mi = in(reg) mi_mode,
                    c = in(reg) cached,
                    out("$8") after_wb,
                );
            }

            soft_assert_eq2(after_wb & 0xFF, repeat_count, || {
                format!("MI_MODE after writeback for count {}", repeat_count)
            })?;
            let mut expected = [0xFFFF_FFFFu32; 8];
            for byte_index in 0..=repeat_count as usize {
                let lane = byte_index & 7;
                let pattern_byte = ((pattern >> ((7 - lane) * 8)) & 0xFF) as u32;
                let word_index = byte_index / 4;
                let word_shift = (3 - (byte_index & 3)) * 8;
                expected[word_index] = (expected[word_index] & !(0xFFu32 << word_shift))
                    | (pattern_byte << word_shift);
            }
            for (i, expected) in expected.iter().enumerate() {
                let actual = unsafe { words.add(i).read_volatile() };
                soft_assert_eq2(actual, *expected, || {
                    format!(
                        "count {} word {} (expected {:08x}, got {:08x})",
                        repeat_count, i, expected, actual
                    )
                })?;
            }
        }
        unsafe {
            cop0::cache::<1, 0>(cached);
            cop0::cache::<1, 16>(cached);
        }
        Ok(())
    }
}

const UNALIGNED_REPEAT_WORD_COUNT: usize = 32;
const UNALIGNED_REPEAT_ROW_WORD_COUNT: usize = 512;
const UNALIGNED_REPEAT_VALUES: [u64; 4] = [
    0x1122_3344_5566_7788,
    0x0123_4567_89AB_CDEF,
    0xFEDC_BA98_7654_3210,
    0x00FF_00FF_FF00_FF00,
];
const UNALIGNED_REPEAT_WRAP_STARTS: [usize; 8] = [2040, 2041, 2042, 2043, 2044, 2045, 2046, 2047];
const UNALIGNED_REPEAT_WRAP_COUNTS: [u32; 13] = [0, 1, 7, 8, 9, 15, 16, 23, 31, 32, 63, 64, 127];

type RepeatStoreFn = unsafe fn(*mut u8, u64, *mut u32, u32, u32) -> u32;

struct UnalignedRepeatEffect {
    address: usize,
    pattern: u64,
    normal_high_word_transfer: Option<(usize, u32, u32, u64)>,
}

fn duplicate_word(word: u32) -> u64 {
    ((word as u64) << 32) | word as u64
}

fn unaligned_initial_word(index: usize) -> u32 {
    0x0102_0304u32.wrapping_add((index as u32).wrapping_mul(0x1010_1010))
}

fn simulate_mi_repeat_with<F: FnMut(usize)>(
    memory: &mut [u8],
    address: usize,
    pattern: u64,
    repeat_count: u32,
    mut track_byte: F,
) {
    let base = address & !7usize;
    let row_base = address & !0x7FFusize;
    let first_lane = (address & 7) as u32;
    let last_lane = repeat_count & 7;
    let transfer_count = (repeat_count >> 3) + 1;
    for transfer in 0..transfer_count {
        let target = row_base | ((base + (transfer as usize) * 8) & 0x7FF);
        let start_lane = if transfer == 0 { first_lane } else { 0 };
        let end_lane = if transfer == transfer_count - 1 {
            last_lane
        } else {
            7
        };
        if start_lane > end_lane {
            continue;
        }
        for lane in start_lane..=end_lane {
            let byte_index = target + lane as usize;
            let byte = ((pattern >> ((7 - lane) * 8)) & 0xFF) as u8;
            memory[byte_index] = byte;
            track_byte(byte_index);
        }
    }
}

fn simulate_mi_repeat(memory: &mut [u8], address: usize, pattern: u64, repeat_count: u32) {
    simulate_mi_repeat_with(memory, address, pattern, repeat_count, |_| {});
}

fn simulate_mi_repeat_tracked(
    memory: &mut [u8],
    address: usize,
    pattern: u64,
    repeat_count: u32,
    touched_words: &mut [bool],
    dirty_words: &mut Vec<usize>,
) {
    simulate_mi_repeat_with(memory, address, pattern, repeat_count, |byte_index| {
        let word_index = byte_index >> 2;
        if !touched_words[word_index] {
            touched_words[word_index] = true;
            dirty_words.push(word_index);
        }
    });
}

fn verify_unaligned_repeat_cases(
    instruction: &str,
    store: RepeatStoreFn,
    patterns: fn(usize, u64) -> UnalignedRepeatEffect,
    word_count: usize,
    alignment: usize,
    starts: &[usize],
    counts: &[u32],
    values: &[u64],
) -> Result<(), String> {
    // The 2 KiB wrap row is mostly untouched by each case. Initialize it once, reset only
    // the previous case's touched words, and check those words plus their neighbors each
    // case, then verify the complete row once at the end. The smaller non-wrap buffers are
    // cheaper to rewrite and fully check every case.
    let sparse_row = word_count > UNALIGNED_REPEAT_WORD_COUNT;
    let buf = UncachedHeapMemory::<u32>::new_with_align(word_count, alignment);
    let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
    let mut expected_bytes = [0u8; UNALIGNED_REPEAT_ROW_WORD_COUNT * 4];
    let buf_ptr = buf.as_ptr();
    let mut dirty_words = Vec::new();
    let mut touched_words = [false; UNALIGNED_REPEAT_ROW_WORD_COUNT];

    for i in 0..word_count {
        let word = unaligned_initial_word(i);
        unsafe { buf_ptr.add(i).write_volatile(word) };
        expected_bytes[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }

    for &start in starts {
        for &repeat_count in counts {
            for &value in values {
                let effect = patterns(start, value);
                if sparse_row {
                    for &word_index in &dirty_words {
                        let word = unaligned_initial_word(word_index);
                        unsafe { buf_ptr.add(word_index).write_volatile(word) };
                        expected_bytes[word_index * 4..word_index * 4 + 4]
                            .copy_from_slice(&word.to_be_bytes());
                        touched_words[word_index] = false;
                    }
                    dirty_words.clear();

                    simulate_mi_repeat_tracked(
                        &mut expected_bytes[..word_count * 4],
                        effect.address,
                        effect.pattern,
                        repeat_count,
                        &mut touched_words[..word_count],
                        &mut dirty_words,
                    );
                } else {
                    for i in 0..word_count {
                        let word = unaligned_initial_word(i);
                        unsafe { buf_ptr.add(i).write_volatile(word) };
                        expected_bytes[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
                    }
                    simulate_mi_repeat(
                        &mut expected_bytes[..word_count * 4],
                        effect.address,
                        effect.pattern,
                        repeat_count,
                    );
                }
                if let Some((address, first_lane, last_lane, pattern)) =
                    effect.normal_high_word_transfer
                {
                    for lane in first_lane..=last_lane {
                        let byte_index = address + lane as usize;
                        let byte = ((pattern >> ((7 - lane) * 8)) & 0xFF) as u8;
                        expected_bytes[byte_index] = byte;
                        if sparse_row {
                            let word_index = byte_index >> 2;
                            if !touched_words[word_index] {
                                touched_words[word_index] = true;
                                dirty_words.push(word_index);
                            }
                        }
                    }
                }

                let ptr = unsafe { buf.as_ptr().cast::<u8>().add(start) };
                let after_mi = unsafe { store(ptr, value, mi_mode, 0x100 | repeat_count, 0x80) };
                soft_assert_eq2(after_mi & 0xFF, repeat_count, || {
                    format!(
                        "{} MI_MODE offset {} repeat_count {} value {:016x}",
                        instruction, start, repeat_count, value
                    )
                })?;

                if sparse_row {
                    for &word_index in &dirty_words {
                        let first = word_index.saturating_sub(1);
                        let last = core::cmp::min(word_index + 1, word_count - 1);
                        for i in first..=last {
                            let actual = unsafe { buf_ptr.add(i).read_volatile() };
                            let base = i * 4;
                            let expected = u32::from_be_bytes([
                                expected_bytes[base],
                                expected_bytes[base + 1],
                                expected_bytes[base + 2],
                                expected_bytes[base + 3],
                            ]);
                            if actual != expected {
                                return Err(format!(
                                    "{} offset {} repeat_count {} value {:016x} word {} (expected {:08x}, got {:08x})",
                                    instruction,
                                    start,
                                    repeat_count,
                                    value,
                                    i,
                                    expected,
                                    actual
                                ));
                            }
                        }
                    }
                } else {
                    for i in 0..word_count {
                        let actual = unsafe { buf_ptr.add(i).read_volatile() };
                        let base = i * 4;
                        let expected = u32::from_be_bytes([
                            expected_bytes[base],
                            expected_bytes[base + 1],
                            expected_bytes[base + 2],
                            expected_bytes[base + 3],
                        ]);
                        if actual != expected {
                            return Err(format!(
                                "{} offset {} repeat_count {} value {:016x} word {} (expected {:08x}, got {:08x})",
                                instruction,
                                start,
                                repeat_count,
                                value,
                                i,
                                expected,
                                actual
                            ));
                        }
                    }
                }
            }
        }
    }

    if sparse_row {
        for i in 0..word_count {
            let actual = unsafe { buf_ptr.add(i).read_volatile() };
            let base = i * 4;
            let expected = u32::from_be_bytes([
                expected_bytes[base],
                expected_bytes[base + 1],
                expected_bytes[base + 2],
                expected_bytes[base + 3],
            ]);
            if actual != expected {
                return Err(format!(
                    "{} final row word {} (expected {:08x}, got {:08x})",
                    instruction, i, expected, actual
                ));
            }
        }
    }
    Ok(())
}

fn verify_unaligned_repeat(
    instruction: &str,
    store: RepeatStoreFn,
    patterns: fn(usize, u64) -> UnalignedRepeatEffect,
) -> Result<(), String> {
    let starts = [0usize, 1, 2, 3, 4, 5, 6, 7];
    let counts: Vec<u32> = (0..=127).collect();
    verify_unaligned_repeat_cases(
        instruction,
        store,
        patterns,
        UNALIGNED_REPEAT_WORD_COUNT,
        2048,
        &starts,
        &counts,
        &UNALIGNED_REPEAT_VALUES,
    )?;
    verify_unaligned_repeat_cases(
        instruction,
        store,
        patterns,
        UNALIGNED_REPEAT_ROW_WORD_COUNT,
        2048,
        &UNALIGNED_REPEAT_WRAP_STARTS,
        &UNALIGNED_REPEAT_WRAP_COUNTS,
        &UNALIGNED_REPEAT_VALUES[..2],
    )
}

// SWL/SWR are single 32-bit bus writes to the aligned word. The low word of the
// shifted register becomes the duplicated MI repeat pattern; SWL starts at the
// unaligned address while SWR is placed in the aligned word.
fn swl_patterns(start: usize, value: u64) -> UnalignedRepeatEffect {
    let word = (value >> ((start & 3) * 8)) as u32;
    UnalignedRepeatEffect {
        address: start,
        pattern: duplicate_word(word),
        normal_high_word_transfer: None,
    }
}

fn swr_patterns(start: usize, value: u64) -> UnalignedRepeatEffect {
    let word = (value << ((3 - (start & 3)) * 8)) as u32;
    UnalignedRepeatEffect {
        address: start & !3usize,
        pattern: duplicate_word(word),
        normal_high_word_transfer: None,
    }
}

// The VR4300 splits unaligned 64-bit stores into bus word writes. MI Repeat applies
// to the first write and duplicates that shifted 32-bit word across both halves of
// the 64-bit DBus pattern. If the store then crosses into the high word, its normal
// high-word transfer runs after the repeat-enabled transfer has cleared Repeat.
fn sdl_patterns(start: usize, value: u64) -> UnalignedRepeatEffect {
    let byte_offset = start & 7;
    if byte_offset == 0 {
        return UnalignedRepeatEffect {
            address: start,
            pattern: value,
            normal_high_word_transfer: None,
        };
    }
    let bus_value = value >> (byte_offset * 8);
    let word = if byte_offset < 4 {
        (bus_value >> 32) as u32
    } else {
        bus_value as u32
    };
    let normal_high_word_transfer = if byte_offset < 4 {
        Some((start & !7usize, 4, 7, bus_value))
    } else {
        None
    };
    UnalignedRepeatEffect {
        address: start,
        pattern: duplicate_word(word),
        normal_high_word_transfer,
    }
}

fn sdr_patterns(start: usize, value: u64) -> UnalignedRepeatEffect {
    let byte_offset = start & 7;
    let aligned_address = start & !7usize;
    if byte_offset == 7 {
        return UnalignedRepeatEffect {
            address: aligned_address,
            pattern: value,
            normal_high_word_transfer: None,
        };
    }
    let bus_value = value << ((7 - byte_offset) * 8);
    let word = (bus_value >> 32) as u32;
    let normal_high_word_transfer = if byte_offset >= 4 {
        Some((aligned_address, 4, byte_offset as u32, bus_value))
    } else {
        None
    };
    UnalignedRepeatEffect {
        address: aligned_address,
        pattern: duplicate_word(word),
        normal_high_word_transfer,
    }
}

unsafe fn store_swl_repeat(ptr: *mut u8, value: u64, mi: *mut u32, mode: u32, clear: u32) -> u32 {
    let after: u32;
    unsafe {
        asm!(
        ".set noat",
        ".set noreorder",
        ".balign 32",
        "sw {mode}, 0({mi})",
        "swl {value}, 0({ptr})",
        "lw $8, 0({mi})",
        "sw {clear}, 0({mi})",
        mode = in(reg) mode,
        value = in(reg) value,
        mi = in(reg) mi,
        ptr = in(reg) ptr,
        clear = in(reg) clear,
        out("$8") after,
        );
    }
    after
}

unsafe fn store_swr_repeat(ptr: *mut u8, value: u64, mi: *mut u32, mode: u32, clear: u32) -> u32 {
    let after: u32;
    unsafe {
        asm!(
        ".set noat",
        ".set noreorder",
        ".balign 32",
        "sw {mode}, 0({mi})",
        "swr {value}, 0({ptr})",
        "lw $8, 0({mi})",
        "sw {clear}, 0({mi})",
        mode = in(reg) mode,
        value = in(reg) value,
        mi = in(reg) mi,
        ptr = in(reg) ptr,
        clear = in(reg) clear,
        out("$8") after,
        );
    }
    after
}

unsafe fn store_sdl_repeat(ptr: *mut u8, value: u64, mi: *mut u32, mode: u32, clear: u32) -> u32 {
    let after: u32;
    unsafe {
        asm!(
        ".set noat",
        ".set noreorder",
        ".balign 32",
        "sw {mode}, 0({mi})",
        "sdl {value}, 0({ptr})",
        "lw $8, 0({mi})",
        "sw {clear}, 0({mi})",
        mode = in(reg) mode,
        value = in(reg) value,
        mi = in(reg) mi,
        ptr = in(reg) ptr,
        clear = in(reg) clear,
        out("$8") after,
        );
    }
    after
}

unsafe fn store_sdr_repeat(ptr: *mut u8, value: u64, mi: *mut u32, mode: u32, clear: u32) -> u32 {
    let after: u32;
    unsafe {
        asm!(
        ".set noat",
        ".set noreorder",
        ".balign 32",
        "sw {mode}, 0({mi})",
        "sdr {value}, 0({ptr})",
        "lw $8, 0({mi})",
        "sw {clear}, 0({mi})",
        mode = in(reg) mode,
        value = in(reg) value,
        mi = in(reg) mi,
        ptr = in(reg) ptr,
        clear = in(reg) clear,
        out("$8") after,
        );
    }
    after
}

pub struct SwlRepeat {}

impl Test for SwlRepeat {
    fn name(&self) -> &str {
        "MI Repeat: SWL"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        verify_unaligned_repeat("SWL", store_swl_repeat, swl_patterns)
    }
}

pub struct SwrRepeat {}

impl Test for SwrRepeat {
    fn name(&self) -> &str {
        "MI Repeat: SWR"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        verify_unaligned_repeat("SWR", store_swr_repeat, swr_patterns)
    }
}

pub struct SdlRepeat {}

impl Test for SdlRepeat {
    fn name(&self) -> &str {
        "MI Repeat: SDL"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        verify_unaligned_repeat("SDL", store_sdl_repeat, sdl_patterns)
    }
}

pub struct SdrRepeat {}

impl Test for SdrRepeat {
    fn name(&self) -> &str {
        "MI Repeat: SDR"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        verify_unaligned_repeat("SDR", store_sdr_repeat, sdr_patterns)
    }
}

const CACHED_WRITEBACK_BUFFER_SIZE: usize = 12 * 1024;
const CACHED_WRITEBACK_ALIAS_OFFSET: usize = 8 * 1024;
const CACHED_WRITEBACK_ROW_BYTES: usize = 2048;
const CACHED_WRITEBACK_SENTINEL: u8 = 0x5A;
const CACHED_WRITEBACK_PATTERN: u64 = 0xA1A2_A3A4_A5A6_A7A8;

unsafe fn prepare_dirty_cached_line(cached: usize, line_offset: usize, pattern: u64) {
    let line = (cached + line_offset) as *mut u64;
    unsafe {
        line.add(0).write_volatile(0x1122_3344_5566_7788);
        line.add(1).write_volatile(pattern);
    }
}

unsafe fn trigger_writeback_load_miss(
    cached: usize,
    line_offset: usize,
    mi_mode: *mut u32,
    repeat_count: u32,
) -> u32 {
    let alias = cached + line_offset + CACHED_WRITEBACK_ALIAS_OFFSET;
    let after: u32;
    unsafe {
        asm!(
            ".set noat",
            ".set noreorder",
            ".balign 32",
            "sw {mode}, 0({mi})",
            "lw $8, 0({alias})",
            "lw $9, 0({mi})",
            "sw {clear}, 0({mi})",
            mode = in(reg) 0x100 | repeat_count,
            clear = in(reg) 0x80u32,
            mi = in(reg) mi_mode,
            alias = in(reg) alias,
            out("$8") _,
            out("$9") after,
        );
    }
    after
}

unsafe fn trigger_writeback_store_miss(
    cached: usize,
    line_offset: usize,
    mi_mode: *mut u32,
    repeat_count: u32,
) -> u32 {
    let alias = cached + line_offset + CACHED_WRITEBACK_ALIAS_OFFSET;
    let after: u32;
    unsafe {
        asm!(
            ".set noat",
            ".set noreorder",
            ".balign 32",
            "sw {mode}, 0({mi})",
            "sw {value}, 0({alias})",
            "lw $9, 0({mi})",
            "sw {clear}, 0({mi})",
            mode = in(reg) 0x100 | repeat_count,
            clear = in(reg) 0x80u32,
            value = in(reg) 0x1122_3344u32,
            mi = in(reg) mi_mode,
            alias = in(reg) alias,
            out("$9") after,
        );
    }
    after
}

unsafe fn trigger_writeback_cache_op<const OP: u8>(
    cached: usize,
    line_offset: usize,
    mi_mode: *mut u32,
    repeat_count: u32,
) -> u32 {
    let line = cached + line_offset;
    let after: u32;
    unsafe {
        asm!(
            ".set noat",
            ".set noreorder",
            ".balign 32",
            "sw {mode}, 0({mi})",
            "cache {OP}, 0({line})",
            "lw $9, 0({mi})",
            "sw {clear}, 0({mi})",
            mode = in(reg) 0x100 | repeat_count,
            clear = in(reg) 0x80u32,
            mi = in(reg) mi_mode,
            line = in(reg) line,
            OP = const OP,
            out("$9") after,
        );
    }
    after
}

fn verify_cached_writeback_row(
    buf: &mut UncachedHeapMemory<u8>,
    line_offset: usize,
    pattern: u64,
    repeat_count: u32,
    label: &str,
) -> Result<(), String> {
    let mut expected = [CACHED_WRITEBACK_SENTINEL; CACHED_WRITEBACK_ROW_BYTES];
    simulate_mi_repeat(&mut expected, line_offset, pattern, repeat_count);
    for (i, expected_byte) in expected.iter().enumerate() {
        let actual = buf.read(i);
        if actual != *expected_byte {
            return Err(format!(
                "{} byte {}: expected {:02x}, got {:02x}",
                label, i, expected_byte, actual
            ));
        }
    }
    Ok(())
}

fn verify_cached_writeback_cache_op<const OP: u8>(label: &str) -> Result<(), String> {
    let mut buf = UncachedHeapMemory::<u8>::new_with_align(
        CACHED_WRITEBACK_BUFFER_SIZE,
        CACHED_WRITEBACK_ALIAS_OFFSET,
    );
    for i in 0..buf.count() {
        buf.write(i, CACHED_WRITEBACK_SENTINEL);
    }
    let phys = MemoryMap::uncached_to_physical_mut(buf.as_ptr());
    let cached = MemoryMap::physical_to_cached_mut::<u8>(phys) as usize;
    let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
    let repeat_count = 31u32;

    unsafe {
        cop0::cache::<1, 0>(cached);
        prepare_dirty_cached_line(cached, 0, CACHED_WRITEBACK_PATTERN);
    }
    let after = unsafe { trigger_writeback_cache_op::<OP>(cached, 0, mi_mode, repeat_count) };
    soft_assert_eq2(after & 0xFF, repeat_count, || {
        format!("{}: MI_MODE after writeback", label)
    })?;
    verify_cached_writeback_row(&mut buf, 0, CACHED_WRITEBACK_PATTERN, repeat_count, label)?;
    unsafe {
        cop0::cache::<1, 0>(cached);
    }
    Ok(())
}

fn verify_cached_writeback_eviction(load_miss: bool, label: &str) -> Result<(), String> {
    let mut buf = UncachedHeapMemory::<u8>::new_with_align(
        CACHED_WRITEBACK_BUFFER_SIZE,
        CACHED_WRITEBACK_ALIAS_OFFSET,
    );
    for i in 0..buf.count() {
        buf.write(i, CACHED_WRITEBACK_SENTINEL);
    }
    let phys = MemoryMap::uncached_to_physical_mut(buf.as_ptr());
    let cached = MemoryMap::physical_to_cached_mut::<u8>(phys) as usize;
    let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
    let repeat_count = 31u32;

    unsafe {
        cop0::cache::<1, 0>(cached);
        prepare_dirty_cached_line(cached, 0, CACHED_WRITEBACK_PATTERN);
    }
    let after = unsafe {
        if load_miss {
            trigger_writeback_load_miss(cached, 0, mi_mode, repeat_count)
        } else {
            trigger_writeback_store_miss(cached, 0, mi_mode, repeat_count)
        }
    };
    soft_assert_eq2(after & 0xFF, repeat_count, || {
        format!("{}: MI_MODE after writeback", label)
    })?;
    verify_cached_writeback_row(&mut buf, 0, CACHED_WRITEBACK_PATTERN, repeat_count, label)?;
    unsafe {
        cop0::cache::<1, 0>(cached);
    }
    Ok(())
}

pub struct CachedWritebackEvictions {}

impl Test for CachedWritebackEvictions {
    fn name(&self) -> &str {
        "MI Repeat: cached writeback evictions"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        verify_cached_writeback_eviction(true, "load miss")?;
        verify_cached_writeback_eviction(false, "store miss")
    }
}

pub struct CachedWritebackInvalidateOps {}

impl Test for CachedWritebackInvalidateOps {
    fn name(&self) -> &str {
        "MI Repeat: cached writeback invalidate ops"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        verify_cached_writeback_cache_op::<1>("Index_Write_Back_Invalidate")?;
        verify_cached_writeback_cache_op::<21>("Hit_Write_Back_Invalidate")
    }
}

pub struct CachedWritebackHighCounts {}

impl Test for CachedWritebackHighCounts {
    fn name(&self) -> &str {
        "MI Repeat: cached writeback high counts"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let mut buf = UncachedHeapMemory::<u8>::new_with_align(
            CACHED_WRITEBACK_BUFFER_SIZE,
            CACHED_WRITEBACK_ALIAS_OFFSET,
        );
        for i in 0..buf.count() {
            buf.write(i, CACHED_WRITEBACK_SENTINEL);
        }
        let phys = MemoryMap::uncached_to_physical_mut(buf.as_ptr());
        let cached = MemoryMap::physical_to_cached_mut::<u8>(phys) as usize;
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
        let counts = [
            16u32, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 63, 64, 127,
        ];

        for repeat_count in counts {
            for i in 0..CACHED_WRITEBACK_ROW_BYTES {
                buf.write(i, CACHED_WRITEBACK_SENTINEL);
            }
            unsafe {
                cop0::cache::<1, 0>(cached);
                prepare_dirty_cached_line(cached, 0, CACHED_WRITEBACK_PATTERN);
            }
            let after =
                unsafe { trigger_writeback_cache_op::<21>(cached, 0, mi_mode, repeat_count) };
            soft_assert_eq2(after & 0xFF, repeat_count, || {
                format!("count {}: MI_MODE after writeback", repeat_count)
            })?;
            verify_cached_writeback_row(
                &mut buf,
                0,
                CACHED_WRITEBACK_PATTERN,
                repeat_count,
                &format!("count {}", repeat_count),
            )?;
        }
        unsafe {
            cop0::cache::<1, 0>(cached);
        }
        Ok(())
    }
}

pub struct CachedWritebackWrap {}

impl Test for CachedWritebackWrap {
    fn name(&self) -> &str {
        "MI Repeat: cached writeback 2 KiB wrap"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let mut buf = UncachedHeapMemory::<u8>::new_with_align(
            CACHED_WRITEBACK_BUFFER_SIZE,
            CACHED_WRITEBACK_ALIAS_OFFSET,
        );
        for i in 0..buf.count() {
            buf.write(i, CACHED_WRITEBACK_SENTINEL);
        }
        let phys = MemoryMap::uncached_to_physical_mut(buf.as_ptr());
        let cached = MemoryMap::physical_to_cached_mut::<u8>(phys) as usize;
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
        let line_offset = 2032usize;

        for repeat_count in [63u32, 127] {
            for i in 0..CACHED_WRITEBACK_ROW_BYTES {
                buf.write(i, CACHED_WRITEBACK_SENTINEL);
            }
            unsafe {
                cop0::cache::<1, 0>(cached + line_offset);
                prepare_dirty_cached_line(cached, line_offset, CACHED_WRITEBACK_PATTERN);
            }
            let after = unsafe {
                trigger_writeback_cache_op::<21>(cached, line_offset, mi_mode, repeat_count)
            };
            soft_assert_eq2(after & 0xFF, repeat_count, || {
                format!("count {}: MI_MODE after wrapped writeback", repeat_count)
            })?;
            verify_cached_writeback_row(
                &mut buf,
                line_offset,
                CACHED_WRITEBACK_PATTERN,
                repeat_count,
                &format!("wrapped count {}", repeat_count),
            )?;
        }
        unsafe {
            cop0::cache::<1, 0>(cached + line_offset);
        }
        Ok(())
    }
}

static CART_UNDER_TEST: [u64; 2] = [0x0123_4567_89AB_CDEF, 0x2143_6587_99BA_DCFE];

fn verify_non_rdram_write(label: &str, target: *mut u32, value: u32) -> Result<(), String> {
    let mut buf = UncachedHeapMemory::<u32>::new_with_align(8, 64);
    for i in 0..buf.count() {
        buf.write(i, !0);
    }
    let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
    let armed_after: u32;
    let after_sw: u32;
    unsafe {
        asm!(
            ".set noat",
            ".set noreorder",
            ".balign 32",
            "sw {clear}, 0({mi})",
            "sw {mode}, 0({mi})",
            "sw {value}, 0({target})",
            "lw $8, 0({mi})",
            "sw {store}, 0({ptr})",
            "lw $9, 0({mi})",
            "sw {clear}, 0({mi})",
            clear = in(reg) 0x80u32,
            mode = in(reg) 0x100 | 7u32,
            value = in(reg) value,
            store = in(reg) 0x1122_3344u32,
            target = in(reg) target as usize,
            mi = in(reg) mi_mode,
            ptr = in(reg) buf.as_ptr(),
            out("$8") armed_after,
            out("$9") after_sw,
        );
    }
    soft_assert_eq2(armed_after & 0xFF, 0x80 | 7, || {
        format!("{}: MI_MODE after non-RDRAM write", label)
    })?;
    soft_assert_eq2(after_sw & 0xFF, 7, || {
        format!("{}: MI_MODE after following SW", label)
    })?;
    for i in 0..8usize {
        let expected = if i < 2 { 0x1122_3344 } else { !0 };
        let actual = buf.read(i);
        if actual != expected {
            return Err(format!(
                "{}: word {} expected {:08x}, got {:08x}",
                label, i, expected, actual
            ));
        }
    }
    Ok(())
}

fn verify_non_rdram_write_restoring(
    label: &str,
    target: *mut u32,
    value: u32,
) -> Result<(), String> {
    let original = unsafe { target.read_volatile() };
    let result = verify_non_rdram_write(label, target, value);
    unsafe { target.write_volatile(original) };
    result
}

/// Writes to non-RDRAM memory or registers (other than SP DMEM/MI) while armed do not consume
/// the armed MI Repeat; the following RDRAM store still repeats.
pub struct NonRdramWritesUnaffected {}

impl Test for NonRdramWritesUnaffected {
    fn name(&self) -> &str {
        "MI Repeat: non-RDRAM writes unaffected"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        // Use registers whose writes are either harmless status writes or the current VI status
        // value, since some VI/PI/AI/SI configuration registers are write-only on real hardware.
        verify_non_rdram_write(
            "PI status",
            MemoryMap::addr32_to_usize(0xA460_0010) as *mut u32,
            0,
        )?;
        // VI_H_WIDTH is write-only on real hardware. Rewrite the value configured by the test
        // suite (320) so the display timing is unchanged without depending on readback.
        verify_non_rdram_write(
            "VI H width",
            MemoryMap::addr32_to_usize(0xA440_0008) as *mut u32,
            320,
        )?;
        verify_non_rdram_write(
            "AI status",
            MemoryMap::addr32_to_usize(0xA450_000C) as *mut u32,
            0,
        )?;
        verify_non_rdram_write(
            "SI status",
            MemoryMap::addr32_to_usize(0xA480_0018) as *mut u32,
            0,
        )?;
        verify_non_rdram_write_restoring(
            "PIF RAM",
            MemoryMap::uncached_pifram_address::<u32>(0) as *mut u32,
            0x1234_5678,
        )?;

        let cart_word =
            MemoryMap::uncached_cart_address(&CART_UNDER_TEST[0] as *const u64 as *const u32)
                as *mut u32;
        verify_non_rdram_write("cartridge", cart_word, 0x1234_5678)?;
        // A cartridge read flushes the pending cartridge write and clears IO busy.
        let _ = unsafe { (cart_word as *const u32).read_volatile() };
        let _ = unsafe { (cart_word as *const u32).read_volatile() };
        Ok(())
    }
}

type RegisterStoreFn = unsafe fn(usize, u64, *mut u32, *mut u32) -> (u32, u32);

unsafe fn reg_store_sb(target: usize, value: u64, mi_mode: *mut u32, buf: *mut u32) -> (u32, u32) {
    let after_reg: u32;
    let after_sw: u32;
    unsafe {
        asm!(
            ".set noat",
            ".set noreorder",
            ".balign 32",
            "sw {clear}, 0({mi})",
            "sw {mode}, 0({mi})",
            "sb {value}, 0({target})",
            "lw $8, 0({mi})",
            "sw {store}, 0({ptr})",
            "lw $9, 0({mi})",
            "sw {clear}, 0({mi})",
            clear = in(reg) 0x80u32,
            mode = in(reg) 0x100 | 15u32,
            value = in(reg) value,
            store = in(reg) 0x1122_3344u32,
            target = in(reg) target,
            mi = in(reg) mi_mode,
            ptr = in(reg) buf,
            out("$8") after_reg,
            out("$9") after_sw,
        );
    }
    (after_reg, after_sw)
}

unsafe fn reg_store_sh(target: usize, value: u64, mi_mode: *mut u32, buf: *mut u32) -> (u32, u32) {
    let after_reg: u32;
    let after_sw: u32;
    unsafe {
        asm!(
            ".set noat",
            ".set noreorder",
            ".balign 32",
            "sw {clear}, 0({mi})",
            "sw {mode}, 0({mi})",
            "sh {value}, 0({target})",
            "lw $8, 0({mi})",
            "sw {store}, 0({ptr})",
            "lw $9, 0({mi})",
            "sw {clear}, 0({mi})",
            clear = in(reg) 0x80u32,
            mode = in(reg) 0x100 | 15u32,
            value = in(reg) value,
            store = in(reg) 0x1122_3344u32,
            target = in(reg) target,
            mi = in(reg) mi_mode,
            ptr = in(reg) buf,
            out("$8") after_reg,
            out("$9") after_sw,
        );
    }
    (after_reg, after_sw)
}

unsafe fn reg_store_sd(target: usize, value: u64, mi_mode: *mut u32, buf: *mut u32) -> (u32, u32) {
    let after_reg: u32;
    let after_sw: u32;
    unsafe {
        asm!(
            ".set noat",
            ".set noreorder",
            ".balign 32",
            "sw {clear}, 0({mi})",
            "sw {mode}, 0({mi})",
            // 0x24 is only word-aligned; target the aligned reserved slot at 0x28 for SD.
            "sd {value}, 4({target})",
            "lw $8, 0({mi})",
            "sw {store}, 0({ptr})",
            "lw $9, 0({mi})",
            "sw {clear}, 0({mi})",
            clear = in(reg) 0x80u32,
            mode = in(reg) 0x100 | 15u32,
            value = in(reg) value,
            store = in(reg) 0x1122_3344u32,
            target = in(reg) target,
            mi = in(reg) mi_mode,
            ptr = in(reg) buf,
            out("$8") after_reg,
            out("$9") after_sw,
        );
    }
    (after_reg, after_sw)
}

unsafe fn reg_store_swl(target: usize, value: u64, mi_mode: *mut u32, buf: *mut u32) -> (u32, u32) {
    let after_reg: u32;
    let after_sw: u32;
    unsafe {
        asm!(
            ".set noat",
            ".set noreorder",
            ".balign 32",
            "sw {clear}, 0({mi})",
            "sw {mode}, 0({mi})",
            "swl {value}, 1({target})",
            "lw $8, 0({mi})",
            "sw {store}, 0({ptr})",
            "lw $9, 0({mi})",
            "sw {clear}, 0({mi})",
            clear = in(reg) 0x80u32,
            mode = in(reg) 0x100 | 15u32,
            value = in(reg) value,
            store = in(reg) 0x1122_3344u32,
            target = in(reg) target,
            mi = in(reg) mi_mode,
            ptr = in(reg) buf,
            out("$8") after_reg,
            out("$9") after_sw,
        );
    }
    (after_reg, after_sw)
}

unsafe fn reg_store_swr(target: usize, value: u64, mi_mode: *mut u32, buf: *mut u32) -> (u32, u32) {
    let after_reg: u32;
    let after_sw: u32;
    unsafe {
        asm!(
            ".set noat",
            ".set noreorder",
            ".balign 32",
            "sw {clear}, 0({mi})",
            "sw {mode}, 0({mi})",
            "swr {value}, 1({target})",
            "lw $8, 0({mi})",
            "sw {store}, 0({ptr})",
            "lw $9, 0({mi})",
            "sw {clear}, 0({mi})",
            clear = in(reg) 0x80u32,
            mode = in(reg) 0x100 | 15u32,
            value = in(reg) value,
            store = in(reg) 0x1122_3344u32,
            target = in(reg) target,
            mi = in(reg) mi_mode,
            ptr = in(reg) buf,
            out("$8") after_reg,
            out("$9") after_sw,
        );
    }
    (after_reg, after_sw)
}

/// RDRAM register writes other than SW also consume an armed MI Repeat and leave RepeatCount
/// intact. The target is the read-only DeviceManufacturer register; register readback must remain
/// stable.
pub struct RdramRegisterStoreWidths {}

impl Test for RdramRegisterStoreWidths {
    fn name(&self) -> &str {
        "MI Repeat: RDRAM register store widths"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let reg = MemoryMap::addr32_to_usize(0xA3F0_0024) as *mut u32;
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
        let reg_before = unsafe { reg.read_volatile() };
        let mut buf = UncachedHeapMemory::<u32>::new_with_align(8, 64);
        let cases: [(&str, RegisterStoreFn, u64); 5] = [
            ("SB", reg_store_sb, 0xAB),
            ("SH", reg_store_sh, 0xCDEF),
            ("SD", reg_store_sd, 0x0123_4567_89AB_CDEF),
            ("SWL", reg_store_swl, 0x89AB_CDEF),
            ("SWR", reg_store_swr, 0x89AB_CDEF),
        ];
        for (label, store, value) in cases {
            for i in 0..buf.count() {
                buf.write(i, !0);
            }
            let (after_reg, after_sw) =
                unsafe { store(reg as usize, value, mi_mode, buf.as_ptr()) };
            soft_assert_eq2(after_reg & 0xFF, 15, || {
                format!("{}: MI_MODE after RDRAM register write", label)
            })?;
            let reg_after = unsafe { reg.read_volatile() };
            soft_assert_eq2(reg_after, reg_before, || {
                format!("{}: RDRAM register readback", label)
            })?;
            soft_assert_eq2(after_sw & 0xFF, 15, || {
                format!("{}: MI_MODE after following SW", label)
            })?;
            for i in 0..8usize {
                let expected = if i == 0 { 0x1122_3344 } else { !0 };
                let actual = buf.read(i);
                if actual != expected {
                    return Err(format!(
                        "{}: word {} expected {:08x}, got {:08x}",
                        label, i, expected, actual
                    ));
                }
            }
        }
        Ok(())
    }
}

/// SC consumes an armed MI Repeat on success. LLbit is explicitly cleared via ERET before the
/// failed SC so the failure case is deterministic; its MI Repeat behavior is asserted from
/// hardware observation.
pub struct ScRepeat {}

impl Test for ScRepeat {
    fn name(&self) -> &str {
        "MI Repeat: SC success/failure"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        unsafe {
            cop0::set_status(Status::ADDRESSING_MODE_64_BIT);
        }
        let mut buf = UncachedHeapMemory::<u32>::new_with_align(8, 64);
        for i in 0..buf.count() {
            buf.write(i, !0);
        }
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
        let mut ll_sink: u64 = 0x1234_5678_9ABC_DEF0;
        let ll_ptr = &mut ll_sink as *mut u64 as usize;
        let success_value: u32 = 0x1122_3344;
        let fail_value: u32 = 0x5566_7788;
        let store_value: u32 = 0x1122_3344;
        let sc_status: u32;
        let mode_after_success: u32;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "ll $5, 0($3)",
                "sw {mode}, 0({mi})",
                "sc $4, 0({target})",
                "lw $8, 0({mi})",
                "sw {clear}, 0({mi})",
                mode = in(reg) 0x100 | 7u32,
                clear = in(reg) 0x80u32,
                mi = in(reg) mi_mode,
                target = in(reg) buf.as_ptr(),
                in("$3") ll_ptr,
                inout("$4") success_value => sc_status,
                out("$5") _,
                out("$6") _,
                out("$7") _,
                out("$8") mode_after_success,
            );
        }
        soft_assert_eq(sc_status, 1, "SC success status")?;
        soft_assert_eq2(mode_after_success & 0xFF, 7, || {
            "MI_MODE after successful SC".to_string()
        })?;
        for i in 0..8usize {
            let expected = if i < 2 { success_value } else { !0 };
            let actual = buf.read(i);
            if actual != expected {
                return Err(format!(
                    "SC word {} expected {:08x}, got {:08x}",
                    i, expected, actual
                ));
            }
        }

        // Clear LLbit via ERET while MI Repeat is disarmed, then arm MI Repeat and issue a
        // failing SC. The failed SC must neither write nor consume the armed repeat mode.
        for i in 0..buf.count() {
            buf.write(i, !0);
        }
        let fail_ll_value: u32;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                "sw {clear}, 0({mi})",
                "ll $5, 0($3)",
                "mfc0 $6, $12",
                "ori $6, $6, 0x2",
                "mtc0 $6, $12",
                "nop",
                "nop",
                "dla $7, 1f",
                "dmtc0 $7, $14",
                "nop",
                "nop",
                "nop",
                "eret",
                "1:",
                clear = in(reg) 0x80u32,
                mi = in(reg) mi_mode,
                in("$3") ll_ptr,
                out("$5") fail_ll_value,
                out("$6") _,
                out("$7") _,
            );
        }
        let fail_status: u32;
        let mode_after_failed_sc: u32;
        let mode_after_following_sw: u32;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "sw {mode}, 0({mi})",
                "sc $4, 0({ptr})",
                "lw $8, 0({mi})",
                "sw {store}, 0({ptr})",
                "lw $9, 0({mi})",
                "sw {clear}, 0({mi})",
                mode = in(reg) 0x100 | 7u32,
                clear = in(reg) 0x80u32,
                store = in(reg) store_value,
                mi = in(reg) mi_mode,
                ptr = in(reg) buf.as_ptr(),
                inout("$4") fail_value => fail_status,
                out("$8") mode_after_failed_sc,
                out("$9") mode_after_following_sw,
            );
        }
        let _ = fail_ll_value;
        soft_assert_eq(fail_status, 0, "SC failure status after ERET")?;
        soft_assert_eq2(mode_after_failed_sc & 0xFF, 0x80 | 7, || {
            format!(
                "MI_MODE after failed SC expected armed count 7, got {:08x}",
                mode_after_failed_sc
            )
        })?;
        soft_assert_eq2(mode_after_following_sw & 0xFF, 7, || {
            "MI_MODE after following SW".to_string()
        })?;
        for i in 0..8usize {
            let expected = if i < 2 { store_value } else { !0 };
            let actual = buf.read(i);
            if actual != expected {
                return Err(format!(
                    "SC failure buffer word {} expected {:08x}, got {:08x}",
                    i, expected, actual
                ));
            }
        }
        Ok(())
    }
}

/// A failed SC to a cached address must not load the cache line, evict a conflicting dirty
/// line (whose writeback could consume MI Repeat), or consume an armed MI Repeat.
pub struct CachedFailedScRepeat {}

impl Test for CachedFailedScRepeat {
    fn name(&self) -> &str {
        "MI Repeat: cached failed SC does not evict or consume"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        unsafe {
            cop0::set_status(Status::ADDRESSING_MODE_64_BIT);
        }
        let mut buf = UncachedHeapMemory::<u8>::new_with_align(
            CACHED_WRITEBACK_BUFFER_SIZE,
            CACHED_WRITEBACK_ALIAS_OFFSET,
        );
        for i in 0..buf.count() {
            buf.write(i, CACHED_WRITEBACK_SENTINEL);
        }
        let phys = MemoryMap::uncached_to_physical_mut(buf.as_ptr());
        let cached = MemoryMap::physical_to_cached_mut::<u8>(phys) as usize;
        let alias = cached + CACHED_WRITEBACK_ALIAS_OFFSET;
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
        let repeat_count = 31u32;

        unsafe {
            cop0::cache::<1, 0>(cached);
            prepare_dirty_cached_line(cached, 0, CACHED_WRITEBACK_PATTERN);
        }

        // Clear LLBit via ERET so the following cached SC deterministically fails.
        let mut ll_sink: u64 = 0;
        let ll_ptr = &mut ll_sink as *mut u64 as usize;
        let ll_value: u64;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                "ll $5, 0($3)",
                "mfc0 $6, $12",
                "ori $6, $6, 0x2",
                "mtc0 $6, $12",
                "nop",
                "nop",
                "dla $7, 1f",
                "dmtc0 $7, $14",
                "nop",
                "nop",
                "nop",
                "eret",
                "1:",
                in("$3") ll_ptr,
                out("$5") ll_value,
                out("$6") _,
                out("$7") _,
            );
        }
        let _ = ll_value;

        let fail_status: u32;
        let mode_after_failed_sc: u32;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "sw {mode}, 0({mi})",
                "sc $4, 0({target})",
                "lw $9, 0({mi})",
                "sw {clear}, 0({mi})",
                mode = in(reg) 0x100 | repeat_count,
                clear = in(reg) 0x80u32,
                mi = in(reg) mi_mode,
                target = in(reg) alias,
                inout("$4") 0x5566_7788u32 => fail_status,
                out("$9") mode_after_failed_sc,
            );
        }

        soft_assert_eq(fail_status, 0, "cached SC failure status after ERET")?;
        soft_assert_eq2(mode_after_failed_sc & 0xFF, 0x80 | repeat_count, || {
            format!(
                "MI_MODE after cached failed SC expected armed count {}, got {:08x}",
                repeat_count, mode_after_failed_sc
            )
        })?;
        for i in 0..16usize {
            soft_assert_eq2(buf.read(i), CACHED_WRITEBACK_SENTINEL, || {
                format!("cached line was evicted: RDRAM byte {}", i)
            })?;
            soft_assert_eq2(
                buf.read(CACHED_WRITEBACK_ALIAS_OFFSET + i),
                CACHED_WRITEBACK_SENTINEL,
                || format!("failed cached SC wrote alias byte {}", i),
            )?;
        }

        unsafe {
            cop0::cache::<1, 0>(cached);
            cop0::cache::<1, 0>(alias);
        }
        Ok(())
    }
}

/// SCD consumes an armed MI Repeat on success. LLbit is explicitly cleared via ERET before the
/// failed SCD so the failure case is deterministic; its MI Repeat behavior is asserted from
/// hardware observation.
pub struct ScdRepeat {}

impl Test for ScdRepeat {
    fn name(&self) -> &str {
        "MI Repeat: SCD success/failure"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        unsafe {
            cop0::set_status(Status::ADDRESSING_MODE_64_BIT);
        }
        let mut buf = UncachedHeapMemory::<u64>::new_with_align(4, 64);
        for i in 0..buf.count() {
            buf.write(i, !0);
        }
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
        let mut ll_sink: u64 = 0x1234_5678_9ABC_DEF0;
        let ll_ptr = &mut ll_sink as *mut u64 as usize;
        let success_value: u64 = 0x1122_3344_5566_7788;
        let fail_value: u64 = 0x5566_7788_99AA_BBCC;
        let store_value: u64 = 0x0102_0304_0506_0708;
        let sc_status: u64;
        let mode_after_success: u32;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "lld $5, 0($3)",
                "sw {mode}, 0({mi})",
                "scd $4, 0({target})",
                "lw $8, 0({mi})",
                "sw {clear}, 0({mi})",
                mode = in(reg) 0x100 | 7u32,
                clear = in(reg) 0x80u32,
                mi = in(reg) mi_mode,
                target = in(reg) buf.as_ptr(),
                in("$3") ll_ptr,
                inout("$4") success_value => sc_status,
                out("$5") _,
                out("$6") _,
                out("$7") _,
                out("$8") mode_after_success,
            );
        }
        soft_assert_eq(sc_status, 1, "SCD success status")?;
        soft_assert_eq2(mode_after_success & 0xFF, 7, || {
            "MI_MODE after successful SCD".to_string()
        })?;
        for i in 0..4usize {
            let expected = if i == 0 { success_value } else { !0 };
            let actual = buf.read(i);
            if actual != expected {
                return Err(format!(
                    "SCD word {} expected {:016x}, got {:016x}",
                    i, expected, actual
                ));
            }
        }

        // Clear LLbit via ERET while MI Repeat is disarmed, then arm MI Repeat and issue a
        // failing SCD. The failed SCD must neither write nor consume the armed repeat mode.
        for i in 0..buf.count() {
            buf.write(i, !0);
        }
        let fail_lld_value: u64;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                "sw {clear}, 0({mi})",
                "lld $5, 0($3)",
                "mfc0 $6, $12",
                "ori $6, $6, 0x2",
                "mtc0 $6, $12",
                "nop",
                "nop",
                "dla $7, 1f",
                "dmtc0 $7, $14",
                "nop",
                "nop",
                "nop",
                "eret",
                "1:",
                clear = in(reg) 0x80u32,
                mi = in(reg) mi_mode,
                in("$3") ll_ptr,
                out("$5") fail_lld_value,
                out("$6") _,
                out("$7") _,
            );
        }
        let fail_status: u64;
        let mode_after_failed_scd: u32;
        let mode_after_following_sd: u32;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "sw {mode}, 0({mi})",
                "scd $4, 0({ptr})",
                "lw $8, 0({mi})",
                "sd {store}, 0({ptr})",
                "lw $9, 0({mi})",
                "sw {clear}, 0({mi})",
                mode = in(reg) 0x100 | 7u32,
                clear = in(reg) 0x80u32,
                store = in(reg) store_value,
                mi = in(reg) mi_mode,
                ptr = in(reg) buf.as_ptr(),
                inout("$4") fail_value => fail_status,
                out("$8") mode_after_failed_scd,
                out("$9") mode_after_following_sd,
            );
        }
        let _ = fail_lld_value;
        soft_assert_eq(fail_status, 0, "SCD failure status after ERET")?;
        soft_assert_eq2(mode_after_failed_scd & 0xFF, 0x80 | 7, || {
            format!(
                "MI_MODE after failed SCD expected armed count 7, got {:08x}",
                mode_after_failed_scd
            )
        })?;
        soft_assert_eq2(mode_after_following_sd & 0xFF, 7, || {
            "MI_MODE after following SD".to_string()
        })?;
        for i in 0..4usize {
            let expected = if i == 0 { store_value } else { !0 };
            let actual = buf.read(i);
            if actual != expected {
                return Err(format!(
                    "SCD failure buffer word {} expected {:016x}, got {:016x}",
                    i, expected, actual
                ));
            }
        }
        Ok(())
    }
}

pub struct Swc1Repeat {}

impl Test for Swc1Repeat {
    fn name(&self) -> &str {
        "MI Repeat: SWC1"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let mut buf = UncachedHeapMemory::<u32>::new_with_align(8, 64);
        for i in 0..buf.count() {
            buf.write(i, !0);
        }
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
        let value = 0x89AB_CDEFu32;
        let mode_after: u32;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "mtc1 {value}, $f0",
                "nop",
                "sw {mode}, 0({mi})",
                "swc1 $f0, 0({ptr})",
                "lw $8, 0({mi})",
                "sw {clear}, 0({mi})",
                value = in(reg) value,
                mode = in(reg) 0x100 | 15u32,
                clear = in(reg) 0x80u32,
                mi = in(reg) mi_mode,
                ptr = in(reg) buf.as_ptr(),
                out("$8") mode_after,
            );
        }
        soft_assert_eq2(mode_after & 0xFF, 15, || "MI_MODE after SWC1".to_string())?;
        for i in 0..8usize {
            let expected = if i < 4 { value } else { !0 };
            let actual = buf.read(i);
            if actual != expected {
                return Err(format!(
                    "SWC1 word {} expected {:08x}, got {:08x}",
                    i, expected, actual
                ));
            }
        }
        Ok(())
    }
}

pub struct Sdc1Repeat {}

impl Test for Sdc1Repeat {
    fn name(&self) -> &str {
        "MI Repeat: SDC1"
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
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
        let value = 0x1122_3344_5566_7788u64;
        let mode_after: u32;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "dmtc1 {value}, $f0",
                "nop",
                "sw {mode}, 0({mi})",
                "sdc1 $f0, 0({ptr})",
                "lw $8, 0({mi})",
                "sw {clear}, 0({mi})",
                value = in(reg) value,
                mode = in(reg) 0x100 | 15u32,
                clear = in(reg) 0x80u32,
                mi = in(reg) mi_mode,
                ptr = in(reg) buf.as_ptr(),
                out("$8") mode_after,
            );
        }
        soft_assert_eq2(mode_after & 0xFF, 15, || "MI_MODE after SDC1".to_string())?;
        for i in 0..4usize {
            let expected = if i < 2 { value } else { !0 };
            let actual = buf.read(i);
            if actual != expected {
                return Err(format!(
                    "SDC1 word {} expected {:016x}, got {:016x}",
                    i, expected, actual
                ));
            }
        }
        Ok(())
    }
}

fn verify_single_sw_repeat_buffer(
    buf: &mut UncachedHeapMemory<u32>,
    label: &str,
) -> Result<(), String> {
    for i in 0..buf.count() {
        let expected = if i < 2 { 0x1122_3344 } else { !0 };
        let actual = buf.read(i);
        if actual != expected {
            return Err(format!(
                "{}: word {} expected {:08x}, got {:08x}",
                label, i, expected, actual
            ));
        }
    }
    Ok(())
}

/// An uncached load from RDRAM while armed does not consume the armed MI Repeat.
pub struct UncachedLoadUnaffected {}

impl Test for UncachedLoadUnaffected {
    fn name(&self) -> &str {
        "MI Repeat: uncached load unaffected"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let mut buf = UncachedHeapMemory::<u32>::new_with_align(8, 64);
        for i in 0..buf.count() {
            buf.write(i, !0);
        }
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
        let source = unsafe { buf.as_ptr().add(4) } as usize;
        let armed_after: u32;
        let after_sw: u32;
        let _loaded: u32;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "sw {clear}, 0({mi})",
                "sw {mode}, 0({mi})",
                "lw $8, 0({source})",
                "lw $9, 0({mi})",
                "sw {store}, 0({ptr})",
                "lw $10, 0({mi})",
                clear = in(reg) 0x80u32,
                mode = in(reg) 0x100 | 7u32,
                store = in(reg) 0x1122_3344u32,
                source = in(reg) source,
                mi = in(reg) mi_mode,
                ptr = in(reg) buf.as_ptr(),
                out("$8") _loaded,
                out("$9") armed_after,
                out("$10") after_sw,
            );
        }
        soft_assert_eq2(armed_after & 0xFF, 0x80 | 7, || {
            "MI_MODE after uncached load".to_string()
        })?;
        soft_assert_eq2(after_sw & 0xFF, 7, || {
            "MI_MODE after following SW".to_string()
        })?;
        verify_single_sw_repeat_buffer(&mut buf, "uncached load")
    }
}

/// Diagnostic for fetching a new instruction cache line while MI Repeat is armed.
///
/// This currently encodes Nemu's assumption that an icache fill does not consume the armed repeat.
/// Hardware evidence has been inconsistent with that assumption (the test failed or hung on real
/// hardware), so this is an unresolved known gap and is disabled by default.
#[allow(dead_code)]
pub struct IcacheFillWhileArmed {}

impl Test for IcacheFillWhileArmed {
    fn name(&self) -> &str {
        "MI Repeat: icache fill while armed (unresolved)"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let mut buf = UncachedHeapMemory::<u32>::new_with_align(8, 64);
        for i in 0..buf.count() {
            buf.write(i, !0);
        }
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
        let after_sw: u32;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "sw {clear}, 0({mi})",
                "sw {mode}, 0({mi})",
                "b 1f",
                "nop",
                ".balign 32",
                "1:",
                "sw {store}, 0({ptr})",
                "lw $8, 0({mi})",
                "sw {clear}, 0({mi})",
                clear = in(reg) 0x80u32,
                mode = in(reg) 0x100 | 7u32,
                store = in(reg) 0x1122_3344u32,
                mi = in(reg) mi_mode,
                ptr = in(reg) buf.as_ptr(),
                out("$8") after_sw,
            );
        }
        soft_assert_eq2(after_sw & 0xFF, 7, || {
            "MI_MODE after icache fill and repeat SW".to_string()
        })?;
        verify_single_sw_repeat_buffer(&mut buf, "icache fill")
    }
}

/// A data cache fill caused by a cached load miss while armed does not consume the armed MI Repeat.
pub struct DcacheFillUnaffected {}

impl Test for DcacheFillUnaffected {
    fn name(&self) -> &str {
        "MI Repeat: dcache fill unaffected"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let mut buf = UncachedHeapMemory::<u32>::new_with_align(8, 64);
        for i in 0..buf.count() {
            buf.write(i, !0);
        }
        let mut source = UncachedHeapMemory::<u64>::new_with_align(8, 64);
        for i in 0..source.count() {
            source.write(i, 0x1111_2222_3333_4444);
        }
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
        let source_phys = MemoryMap::uncached_to_physical_mut(source.as_ptr());
        let cached_source = MemoryMap::physical_to_cached_mut::<u64>(source_phys) as usize;
        unsafe {
            cop0::cache::<1, 0>(cached_source);
        }
        let armed_after: u32;
        let after_sw: u32;
        let _loaded: u32;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "sw {clear}, 0({mi})",
                "sw {mode}, 0({mi})",
                "lw $8, 0({source})",
                "lw $9, 0({mi})",
                "sw {store}, 0({ptr})",
                "lw $10, 0({mi})",
                clear = in(reg) 0x80u32,
                mode = in(reg) 0x100 | 7u32,
                store = in(reg) 0x1122_3344u32,
                source = in(reg) cached_source,
                mi = in(reg) mi_mode,
                ptr = in(reg) buf.as_ptr(),
                out("$8") _loaded,
                out("$9") armed_after,
                out("$10") after_sw,
            );
        }
        soft_assert_eq2(armed_after & 0xFF, 0x80 | 7, || {
            "MI_MODE after dcache fill".to_string()
        })?;
        soft_assert_eq2(after_sw & 0xFF, 7, || {
            "MI_MODE after following SW".to_string()
        })?;
        verify_single_sw_repeat_buffer(&mut buf, "dcache fill")?;
        unsafe {
            cop0::cache::<1, 0>(cached_source);
        }
        Ok(())
    }
}

#[allow(dead_code)]
static PI_DMA_UNDER_TEST: [u32; 64] = [0x0123_4567; 64];

/// Starts a PI DMA write into RDRAM while armed, then immediately clears MI Repeat.
///
/// This is NOT an armed-mode survival test: reading PI status or RDRAM while an armed DMA is in
/// flight has wedged the console, so the mode is cleared immediately after starting the DMA. It
/// only checks that the DMA completes and writes expected data with MI Repeat cleared. Whether an
/// armed DMA leaves MI Repeat armed is an unresolved hardware gap; this test is disabled by default.
#[allow(dead_code)]
pub struct PiDmaRepeatCleared {}

impl Test for PiDmaRepeatCleared {
    fn name(&self) -> &str {
        "MI Repeat: PI DMA with repeat cleared"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        Pi::set_status(
            PiStatusWrite::DEFAULT
                .with_reset(true)
                .with_clear_interrupt(true),
        );
        let mut dma_buf = UncachedHeapMemory::<u8>::new_with_align(32, 64);
        for i in 0..dma_buf.count() {
            dma_buf.write(i, 0xA5);
        }
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
        let pi_wr_len = MemoryMap::addr32_to_usize(0xA460_000C) as *mut u32;
        let cart_addr =
            MemoryMap::physical_cart_address(&PI_DMA_UNDER_TEST[0] as *const u32) as u32;
        Pi::set_cart_address(cart_addr);
        Pi::set_dram_address(dma_buf.start_physical() as u32);

        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "sw {mode}, 0({mi})",
                "sw {length}, 0({pi_wr_len})",
                "sw {clear}, 0({mi})",
                mode = in(reg) 0x100 | 7u32,
                clear = in(reg) 0x80u32,
                length = in(reg) 15u32,
                mi = in(reg) mi_mode,
                pi_wr_len = in(reg) pi_wr_len,
            );
        }
        let mut spins = 0u32;
        while Pi::status().dma_busy() && spins < 100_000 {
            spins += 1;
        }
        soft_assert_eq2(Pi::status().dma_busy(), false, || {
            format!("PI DMA still busy after {} spins", spins)
        })?;
        let words = dma_buf.as_ptr() as *const u32;
        for i in 0..4usize {
            let actual = unsafe { words.add(i).read_volatile() };
            soft_assert_eq2(actual, 0x0123_4567, || format!("PI DMA word {}", i))?;
        }
        let mode_after = unsafe { mi_mode.read_volatile() };
        soft_assert_eq2(mode_after & 0x80, 0, || {
            format!("MI_MODE still armed after clear: {:08x}", mode_after)
        })?;
        Pi::set_status(PiStatusWrite::DEFAULT.with_clear_interrupt(true));
        Ok(())
    }
}

/// Starts an SP DMA write to RDRAM while armed, then immediately clears MI Repeat.
///
/// This is NOT an armed-mode survival test: MI Repeat is cleared immediately to avoid accessing
/// the bus while an armed DMA is in flight. It only checks that the SP DMA completes and writes
/// expected data with MI Repeat cleared. Whether an armed DMA leaves MI Repeat armed is an
/// unresolved hardware gap; this test is disabled by default.
#[allow(dead_code)]
pub struct SpDmaRepeatCleared {}

impl Test for SpDmaRepeatCleared {
    fn name(&self) -> &str {
        "MI Repeat: SP DMA with repeat cleared"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let mut dma_buf = UncachedHeapMemory::<u32>::new_with_align(8, 64);
        for i in 0..dma_buf.count() {
            dma_buf.write(i, !0);
        }
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
        let sp_write_length = MemoryMap::addr32_to_usize(0xA404_000C) as *mut u32;
        let source = [0x0123_4567u32, 0x89AB_CDEF, 0xCAFE_BABE, 0xDEAD_BEEF];
        let original: [u32; 4] = core::array::from_fn(|i| SPMEM::read(i * 4));
        for (i, value) in source.iter().enumerate() {
            SPMEM::write(i * 4, *value);
        }
        RSP::set_sp_address(0);
        RSP::set_dram_address(dma_buf.start_physical() as u32);

        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "sw {mode}, 0({mi})",
                "sw {length}, 0({sp_write_length})",
                "sw {clear}, 0({mi})",
                mode = in(reg) 0x100 | 7u32,
                clear = in(reg) 0x80u32,
                length = in(reg) 15u32,
                mi = in(reg) mi_mode,
                sp_write_length = in(reg) sp_write_length,
            );
        }
        let mut spins = 0u32;
        while (RSP::status() & SP_STATUS_DMA_BUSY) != 0 && spins < 100_000 {
            spins += 1;
        }
        soft_assert_eq2(RSP::status() & SP_STATUS_DMA_BUSY, 0, || {
            format!("SP DMA still busy after {} spins", spins)
        })?;
        for (i, expected) in source.iter().enumerate() {
            soft_assert_eq2(dma_buf.read(i), *expected, || format!("SP DMA word {}", i))?;
        }
        let mode_after = unsafe { mi_mode.read_volatile() };
        soft_assert_eq2(mode_after & 0x80, 0, || {
            format!("MI_MODE still armed after clear: {:08x}", mode_after)
        })?;
        for (i, value) in original.iter().enumerate() {
            SPMEM::write(i * 4, *value);
        }
        Ok(())
    }
}

unsafe fn store_sb_repeat(
    ptr: *mut u8,
    value: u64,
    mi_mode: *mut u32,
    mode: u32,
    clear: u32,
) -> u32 {
    let after: u32;
    unsafe {
        asm!(
            ".set noat",
            ".set noreorder",
            ".balign 32",
            "sw {mode}, 0({mi})",
            "sb {value}, 0({ptr})",
            "lw $8, 0({mi})",
            "sw {clear}, 0({mi})",
            mode = in(reg) mode,
            value = in(reg) value,
            clear = in(reg) clear,
            mi = in(reg) mi_mode,
            ptr = in(reg) ptr,
            out("$8") after,
        );
    }
    after
}

unsafe fn store_sh_repeat(
    ptr: *mut u8,
    value: u64,
    mi_mode: *mut u32,
    mode: u32,
    clear: u32,
) -> u32 {
    let after: u32;
    unsafe {
        asm!(
            ".set noat",
            ".set noreorder",
            ".balign 32",
            "sw {mode}, 0({mi})",
            "sh {value}, 0({ptr})",
            "lw $8, 0({mi})",
            "sw {clear}, 0({mi})",
            mode = in(reg) mode,
            value = in(reg) value,
            clear = in(reg) clear,
            mi = in(reg) mi_mode,
            ptr = in(reg) ptr,
            out("$8") after,
        );
    }
    after
}

unsafe fn store_sw_repeat(
    ptr: *mut u8,
    value: u64,
    mi_mode: *mut u32,
    mode: u32,
    clear: u32,
) -> u32 {
    let after: u32;
    unsafe {
        asm!(
            ".set noat",
            ".set noreorder",
            ".balign 32",
            "sw {mode}, 0({mi})",
            "sw {value}, 0({ptr})",
            "lw $8, 0({mi})",
            "sw {clear}, 0({mi})",
            mode = in(reg) mode,
            value = in(reg) value,
            clear = in(reg) clear,
            mi = in(reg) mi_mode,
            ptr = in(reg) ptr,
            out("$8") after,
        );
    }
    after
}

unsafe fn store_sd_repeat(
    ptr: *mut u8,
    value: u64,
    mi_mode: *mut u32,
    mode: u32,
    clear: u32,
) -> u32 {
    let after: u32;
    unsafe {
        asm!(
            ".set noat",
            ".set noreorder",
            ".balign 32",
            "sw {mode}, 0({mi})",
            "sd {value}, 0({ptr})",
            "lw $8, 0({mi})",
            "sw {clear}, 0({mi})",
            mode = in(reg) mode,
            value = in(reg) value,
            clear = in(reg) clear,
            mi = in(reg) mi_mode,
            ptr = in(reg) ptr,
            out("$8") after,
        );
    }
    after
}

fn sb_patterns(start: usize, value: u64) -> UnalignedRepeatEffect {
    let pattern32 = (value as u32) << (24 - ((start & 3) << 3));
    UnalignedRepeatEffect {
        address: start,
        pattern: duplicate_word(pattern32),
        normal_high_word_transfer: None,
    }
}

fn sh_patterns(start: usize, value: u64) -> UnalignedRepeatEffect {
    let pattern32 = (value as u32) << (16 - ((start & 3) << 3));
    UnalignedRepeatEffect {
        address: start,
        pattern: duplicate_word(pattern32),
        normal_high_word_transfer: None,
    }
}

fn sw_patterns(start: usize, value: u64) -> UnalignedRepeatEffect {
    UnalignedRepeatEffect {
        address: start,
        pattern: duplicate_word(value as u32),
        normal_high_word_transfer: None,
    }
}

fn sd_patterns(start: usize, value: u64) -> UnalignedRepeatEffect {
    UnalignedRepeatEffect {
        address: start,
        pattern: value,
        normal_high_word_transfer: None,
    }
}

pub struct Wrap2KiBSb {}

impl Test for Wrap2KiBSb {
    fn name(&self) -> &str {
        "MI Repeat: 2 KiB wrap SB"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let starts = [2040usize, 2041, 2042, 2043, 2044, 2045, 2046, 2047];
        verify_unaligned_repeat_cases(
            "SB",
            store_sb_repeat,
            sb_patterns,
            UNALIGNED_REPEAT_ROW_WORD_COUNT,
            2048,
            &starts,
            &UNALIGNED_REPEAT_WRAP_COUNTS,
            &UNALIGNED_REPEAT_VALUES[..2],
        )
    }
}

pub struct Wrap2KiBSh {}

impl Test for Wrap2KiBSh {
    fn name(&self) -> &str {
        "MI Repeat: 2 KiB wrap SH"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let starts = [2040usize, 2042, 2044, 2046];
        verify_unaligned_repeat_cases(
            "SH",
            store_sh_repeat,
            sh_patterns,
            UNALIGNED_REPEAT_ROW_WORD_COUNT,
            2048,
            &starts,
            &UNALIGNED_REPEAT_WRAP_COUNTS,
            &UNALIGNED_REPEAT_VALUES[..2],
        )
    }
}

pub struct Wrap2KiBSw {}

impl Test for Wrap2KiBSw {
    fn name(&self) -> &str {
        "MI Repeat: 2 KiB wrap SW"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let starts = [2040usize, 2044];
        verify_unaligned_repeat_cases(
            "SW",
            store_sw_repeat,
            sw_patterns,
            UNALIGNED_REPEAT_ROW_WORD_COUNT,
            2048,
            &starts,
            &UNALIGNED_REPEAT_WRAP_COUNTS,
            &UNALIGNED_REPEAT_VALUES[..2],
        )
    }
}

pub struct Wrap2KiBSdCounts {}

impl Test for Wrap2KiBSdCounts {
    fn name(&self) -> &str {
        "MI Repeat: 2 KiB wrap SD counts"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let starts = [2032usize, 2040];
        let counts: Vec<u32> = (0..=127).collect();
        verify_unaligned_repeat_cases(
            "SD",
            store_sd_repeat,
            sd_patterns,
            UNALIGNED_REPEAT_ROW_WORD_COUNT,
            2048,
            &starts,
            &counts,
            &UNALIGNED_REPEAT_VALUES[..1],
        )
    }
}

/// Writing SetRepeat and ClearRepeat together while the MI Repeat mode is disarmed has no effect:
/// the mode remains disarmed, RepeatCount is unchanged, and the following store is not repeated.
pub struct SetClearRepeatDisarmed {}

impl Test for SetClearRepeatDisarmed {
    fn name(&self) -> &str {
        "MI Repeat: Set+Clear while disarmed"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let mut buf = UncachedHeapMemory::<u32>::new_with_align(8, 64);
        for i in 0..buf.count() {
            buf.write(i, !0);
        }
        let mi_mode = MemoryMap::addr32_to_usize(0xA430_0000) as *mut u32;
        let initial: u32;
        let after_both: u32;
        let after_sw: u32;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                ".balign 32",
                "sw {clear}, 0({mi})",
                "sw {arm}, 0({mi})",
                "sw {clear}, 0({mi})",
                "lw $8, 0({mi})",
                "sw {both}, 0({mi})",
                "lw $9, 0({mi})",
                "sw {value}, 0({ptr})",
                "lw $10, 0({mi})",
                "sw {clear}, 0({mi})",
                clear = in(reg) 0x80u32,
                arm = in(reg) 0x100 | 0x0B,
                both = in(reg) 0x100 | 0x80 | 0x05,
                value = in(reg) 0x1122_3344u32,
                mi = in(reg) mi_mode,
                ptr = in(reg) buf.as_ptr(),
                out("$8") initial,
                out("$9") after_both,
                out("$10") after_sw,
            );
        }
        soft_assert_eq2(initial & 0xFF, 0x0B, || {
            "MI_MODE after ClearRepeat".to_string()
        })?;
        soft_assert_eq2(after_both & 0xFF, 0x0B, || {
            "MI_MODE after Set+Clear while disarmed".to_string()
        })?;
        soft_assert_eq2(after_sw & 0xFF, 0x0B, || {
            "MI_MODE after following SW".to_string()
        })?;
        for i in 0..buf.count() {
            let expected = if i == 0 { 0x1122_3344 } else { !0 };
            let actual = buf.read(i);
            if actual != expected {
                return Err(format!(
                    "word {} expected {:08x}, got {:08x}",
                    i, expected, actual
                ));
            }
        }
        Ok(())
    }
}
