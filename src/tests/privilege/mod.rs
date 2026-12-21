use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::any::Any;
use core::arch::{asm, naked_asm};

use arbitrary_int::prelude::*;

use crate::assembler::{Assembler, Opcode, SpecialOpcode, GPR};
use crate::cop0::{
    self, make_entry_hi, make_entry_lo, CauseException, Coherency, Context, Pagemask,
    RegisterIndex, Status, StatusKSU, XContext,
};
use crate::exception_handler::{
    clear_exception_return_override, expect_exception, set_exception_return_override,
    ExceptionContext,
};
use crate::tests::soft_asserts::{soft_assert_eq, soft_assert_eq2};
use crate::tests::{Level, Test};
use crate::uncached_memory::UncachedHeapMemory;

const KUSEG_EXEC_BASE: u32 = 0x0001_0000;
const PAGE_WORDS: usize = 4096 / 4;

#[unsafe(naked)]
extern "C" fn return_via_s0_stub() {
    naked_asm!(".set noat", ".set noreorder", "jr $16", "nop",);
}

fn load_u64_sequence(target: GPR, temp: GPR, value: u64) -> [u32; 6] {
    let hi = (value >> 32) as u32;
    let lo = value as u32;
    [
        Assembler::make_lui(target, (hi >> 16) as i16),
        Assembler::make_ori(target, target, hi as u16),
        Assembler::make_dsll32(target, target, u5::new(0)),
        Assembler::make_lui(temp, (lo >> 16) as i16),
        Assembler::make_ori(temp, temp, lo as u16),
        Assembler::make_or(target, target, temp),
    ]
}

fn load_u32_sequence(target: GPR, value: u32) -> [u32; 2] {
    [
        Assembler::make_lui(target, (value >> 16) as i16),
        Assembler::make_ori(target, target, value as u16),
    ]
}

fn map_kuseg_page(vaddr: u32, paddr: usize, coherency: Coherency) {
    unsafe {
        cop0::clear_tlb();
        cop0::set_context_64(0);
        cop0::set_xcontext_64(0);
        cop0::write_tlb(
            9,
            Pagemask::M4K,
            make_entry_lo(true, true, true, coherency, (paddr >> 12) as u32),
            make_entry_lo(true, true, true, coherency, (paddr >> 12) as u32),
            make_entry_hi(0, u27::extract_u64(vaddr as u64, 13), u2::new(0)),
        );
    }
}

fn setup_program(
    program: &[u32],
    coherency: Coherency,
) -> Result<(UncachedHeapMemory<u32>, u32), String> {
    if program.len() >= PAGE_WORDS {
        return Err("Program too large for mapped page".into());
    }
    let mut backing = UncachedHeapMemory::<u32>::new_with_align(PAGE_WORDS, 4096);
    for (index, instruction) in program.iter().enumerate() {
        backing.write(index, *instruction);
    }
    map_kuseg_page(KUSEG_EXEC_BASE, backing.start_physical(), coherency);
    unsafe {
        cop0::dcache_index_writeback_invalidate_range(
            KUSEG_EXEC_BASE as usize,
            program.len() * 4 + 32,
        );
        cop0::icache_index_invalidate_range(KUSEG_EXEC_BASE as usize, program.len() * 4 + 32);
        cop0::sync();
    }
    Ok((backing, KUSEG_EXEC_BASE))
}

pub(crate) fn run_mode_program(
    mode: StatusKSU,
    reverse_endian: bool,
    mode_64bit: bool,
    entry: u32,
    expected_exception: CauseException,
    skip_instructions: u64,
) -> Result<ExceptionContext, String> {
    run_mode_program_with_cop0(
        mode,
        reverse_endian,
        mode_64bit,
        entry,
        expected_exception,
        skip_instructions,
        false,
    )
}

pub(crate) fn run_mode_program_with_cop0(
    mode: StatusKSU,
    reverse_endian: bool,
    mode_64bit: bool,
    entry: u32,
    expected_exception: CauseException,
    skip_instructions: u64,
    cop0_usable: bool,
) -> Result<ExceptionContext, String> {
    let mut user_status = Status::DEFAULT
        .with_ksu(mode)
        .with_reverse_endian(reverse_endian)
        .with_exl(true)
        .with_erl(false);
    if mode_64bit {
        user_status = user_status.with_kx(true).with_sx(true).with_ux(true);
    }
    if cop0_usable {
        user_status = user_status.with_cop0usable(true);
    }
    let kernel_status = Status::DEFAULT.with_exl(true).raw_value();
    let kernel_return_address = return_via_s0_stub as *const () as u32 as i32 as i64 as u64;
    let result = expect_exception(expected_exception, skip_instructions, || {
        set_exception_return_override(kernel_return_address, kernel_status);
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                "or $15, $31, $0",
                "jal 2f",
                "nop",
                "1:",
                "or $31, $15, $0",
                "b 3f",
                "nop",
                "2:",
                "or $16, $31, $0",
                "mtc0 {status}, $12",
                "nop",
                "nop",
                "mtc0 {entry}, $14",
                "nop",
                "nop",
                "eret",
                "3:",
                status = in(reg) user_status.raw_value(),
                entry = in(reg) entry as u32,
                out("$15") _,
                out("$16") _,
            );
        }
        clear_exception_return_override();
        Ok(())
    });

    clear_exception_return_override();
    result
}

type SegmentCase = (&'static str, StatusKSU, bool, u64, CauseException);

fn expected_ksu_bits(mode: StatusKSU) -> u32 {
    match mode {
        StatusKSU::Kernel => 0x00,
        StatusKSU::Supervisor => 0x08,
        StatusKSU::User => 0x10,
    }
}

fn is_kernel_mode(mode: StatusKSU) -> bool {
    match mode {
        StatusKSU::Kernel => true,
        StatusKSU::Supervisor => false,
        StatusKSU::User => false,
    }
}

fn run_segment_case(
    mode: StatusKSU,
    mode_64bit: bool,
    address: u64,
    expected: CauseException,
) -> Result<ExceptionContext, String> {
    let mut program = Vec::new();
    if mode_64bit {
        program.extend_from_slice(&load_u64_sequence(GPR::T0, GPR::T1, address));
    } else {
        program.extend_from_slice(&load_u32_sequence(GPR::T0, address as u32));
    }
    program.push(Assembler::make_lb(GPR::T1, 0, GPR::T0));
    program.push(Assembler::make_syscall() | (0x29f << 6));
    let (_backing, entry) = setup_program(&program, Coherency::Cached)?;
    run_mode_program(mode, false, mode_64bit, entry, expected, 1)
}

pub struct SegmentMapDataDriven;

impl Test for SegmentMapDataDriven {
    fn name(&self) -> &str {
        "Privilege: memory accesses"
    }

    fn level(&self) -> Level {
        Level::RarelyUsed
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let cases: [SegmentCase; 45] = [
            (
                "k32_kuseg_map",
                StatusKSU::Kernel,
                false,
                0x0000_0000_0000_1000,
                CauseException::TLBL,
            ),
            (
                "k32_kseg0_c",
                StatusKSU::Kernel,
                false,
                0xffff_ffff_8000_1000,
                CauseException::Sys,
            ),
            (
                "k32_kseg1_d",
                StatusKSU::Kernel,
                false,
                0xffff_ffff_a000_1000,
                CauseException::Sys,
            ),
            (
                "k32_ksseg_map",
                StatusKSU::Kernel,
                false,
                0xffff_ffff_c000_1000,
                CauseException::TLBL,
            ),
            (
                "k32_kseg3_map",
                StatusKSU::Kernel,
                false,
                0xffff_ffff_e000_1000,
                CauseException::TLBL,
            ),
            (
                "s32_suseg_map",
                StatusKSU::Supervisor,
                false,
                0x0000_0000_0000_1000,
                CauseException::TLBL,
            ),
            (
                "s32_low_unused",
                StatusKSU::Supervisor,
                false,
                0xffff_ffff_9000_1000,
                CauseException::AdEL,
            ),
            (
                "s32_sseg_map",
                StatusKSU::Supervisor,
                false,
                0xffff_ffff_c000_1000,
                CauseException::TLBL,
            ),
            (
                "s32_top_unused",
                StatusKSU::Supervisor,
                false,
                0xffff_ffff_e000_1000,
                CauseException::AdEL,
            ),
            (
                "u32_useg_map",
                StatusKSU::User,
                false,
                0x0000_0000_0000_1000,
                CauseException::TLBL,
            ),
            (
                "u32_unused",
                StatusKSU::User,
                false,
                0xffff_ffff_9000_1000,
                CauseException::AdEL,
            ),
            (
                "k64_xkuseg_map",
                StatusKSU::Kernel,
                true,
                0x0000_0000_0000_1000,
                CauseException::TLBL,
            ),
            (
                "k64_xkuseg_gap",
                StatusKSU::Kernel,
                true,
                0x0000_0100_0000_0000,
                CauseException::AdEL,
            ),
            (
                "k64_xksseg_map",
                StatusKSU::Kernel,
                true,
                0x4000_0000_0000_1000,
                CauseException::TLBL,
            ),
            (
                "k64_xksseg_gap",
                StatusKSU::Kernel,
                true,
                0x4000_0100_0000_0000,
                CauseException::AdEL,
            ),
            (
                "k64_xkphys0_c32",
                StatusKSU::Kernel,
                true,
                0x8000_0000_0000_1000,
                CauseException::Sys,
            ),
            (
                "k64_xkphys0_gap",
                StatusKSU::Kernel,
                true,
                0x8000_0001_0000_0000,
                CauseException::AdEL,
            ),
            (
                "k64_xkphys1_c32",
                StatusKSU::Kernel,
                true,
                0x8800_0000_0000_1000,
                CauseException::Sys,
            ),
            (
                "k64_xkphys1_gap",
                StatusKSU::Kernel,
                true,
                0x8800_0001_0000_0000,
                CauseException::AdEL,
            ),
            (
                "k64_xkphys2_d32",
                StatusKSU::Kernel,
                true,
                0x9000_0000_0000_1000,
                CauseException::Sys,
            ),
            (
                "k64_xkphys2_gap",
                StatusKSU::Kernel,
                true,
                0x9000_0001_0000_0000,
                CauseException::AdEL,
            ),
            (
                "k64_xkphys3_c32",
                StatusKSU::Kernel,
                true,
                0x9800_0000_0000_1000,
                CauseException::Sys,
            ),
            (
                "k64_xkphys3_gap",
                StatusKSU::Kernel,
                true,
                0x9800_0001_0000_0000,
                CauseException::AdEL,
            ),
            (
                "k64_xkphys4_c32",
                StatusKSU::Kernel,
                true,
                0xa000_0000_0000_1000,
                CauseException::Sys,
            ),
            (
                "k64_xkphys4_gap",
                StatusKSU::Kernel,
                true,
                0xa000_0001_0000_0000,
                CauseException::AdEL,
            ),
            (
                "k64_xkphys5_c32",
                StatusKSU::Kernel,
                true,
                0xa800_0000_0000_1000,
                CauseException::Sys,
            ),
            (
                "k64_xkphys5_gap",
                StatusKSU::Kernel,
                true,
                0xa800_0001_0000_0000,
                CauseException::AdEL,
            ),
            (
                "k64_xkphys6_c32",
                StatusKSU::Kernel,
                true,
                0xb000_0000_0000_1000,
                CauseException::Sys,
            ),
            (
                "k64_xkphys6_gap",
                StatusKSU::Kernel,
                true,
                0xb000_0001_0000_0000,
                CauseException::AdEL,
            ),
            (
                "k64_xkphys7_c32",
                StatusKSU::Kernel,
                true,
                0xb800_0000_0000_1000,
                CauseException::Sys,
            ),
            (
                "k64_xkphys7_gap",
                StatusKSU::Kernel,
                true,
                0xb800_0001_0000_0000,
                CauseException::AdEL,
            ),
            (
                "k64_xkseg_map",
                StatusKSU::Kernel,
                true,
                0xc000_0000_0000_1000,
                CauseException::TLBL,
            ),
            (
                "k64_xkseg_gap",
                StatusKSU::Kernel,
                true,
                0xc000_0100_0000_0000,
                CauseException::AdEL,
            ),
            (
                "k64_ckseg0_c",
                StatusKSU::Kernel,
                true,
                0xffff_ffff_8000_1000,
                CauseException::Sys,
            ),
            (
                "k64_ckseg1_d",
                StatusKSU::Kernel,
                true,
                0xffff_ffff_a000_1000,
                CauseException::Sys,
            ),
            (
                "k64_ckseg2_map",
                StatusKSU::Kernel,
                true,
                0xffff_ffff_c000_1000,
                CauseException::TLBL,
            ),
            (
                "k64_ckseg3_map",
                StatusKSU::Kernel,
                true,
                0xffff_ffff_e000_1000,
                CauseException::TLBL,
            ),
            (
                "s64_xsuseg_map",
                StatusKSU::Supervisor,
                true,
                0x0000_0000_0000_1000,
                CauseException::TLBL,
            ),
            (
                "s64_xsuseg_gap",
                StatusKSU::Supervisor,
                true,
                0x0000_0100_0000_0000,
                CauseException::AdEL,
            ),
            (
                "s64_xsseg_map",
                StatusKSU::Supervisor,
                true,
                0x4000_0000_0000_1000,
                CauseException::TLBL,
            ),
            (
                "s64_xsseg_gap",
                StatusKSU::Supervisor,
                true,
                0x4000_0100_0000_0000,
                CauseException::AdEL,
            ),
            (
                "s64_csseg_map",
                StatusKSU::Supervisor,
                true,
                0xffff_ffff_c000_1000,
                CauseException::TLBL,
            ),
            (
                "s64_top_unused",
                StatusKSU::Supervisor,
                true,
                0xffff_ffff_e000_1000,
                CauseException::AdEL,
            ),
            (
                "u64_xuseg_map",
                StatusKSU::User,
                true,
                0x0000_0000_0000_1000,
                CauseException::TLBL,
            ),
            (
                "u64_xuseg_gap",
                StatusKSU::User,
                true,
                0x0000_0100_0000_0000,
                CauseException::AdEL,
            ),
        ];
        for (name, mode, mode_64bit, address, expected) in cases {
            let context = run_segment_case(mode, mode_64bit, address, expected)
                .map_err(|e| format!("{}: {}", name, e))?;
            soft_assert_eq2(context.cause.exception(), Ok(expected), || {
                format!("{} cause", name)
            })?;
            soft_assert_eq2(context.status & 0x18, expected_ksu_bits(mode), || {
                format!("{} ksu", name)
            })?;
        }
        Ok(())
    }
}

const UPPER_BITS_TLB_INDEX: u32 = 11;
const UPPER_BITS_TARGET_LOW: u32 = 0x0000_2000;
const UPPER_BITS_PAGE_CONTENT: u32 = 0x2468_ACE0;

unsafe fn install_upper_bits_entry(upper: u32, low: u32, page_physical: usize) {
    unsafe {
        let vpn2 = ((((upper & 0xFF) as u64) << 32) | low as u64) >> 13;
        let region = ((upper >> 30) & 3) as u8;
        let pfn = (page_physical >> 12) as u32;
        let entry_lo = make_entry_lo(true, true, true, Coherency::Uncached, pfn);
        cop0::write_tlb(
            UPPER_BITS_TLB_INDEX,
            Pagemask::M4K,
            entry_lo,
            entry_lo,
            make_entry_hi(0, u27::new(vpn2 as u32), u2::new(region)),
        );
    }
}

/// Runs a two-instruction program (LW T1, 0(T0); SYSCALL) with T0 set to a full 64-bit address
/// before entering the requested 32-bit privilege mode with the given raw Status value.
fn run_mode_program_with_base_status(
    status: u32,
    entry: u32,
    target: u64,
    expected_exception: CauseException,
) -> Result<ExceptionContext, String> {
    let kernel_status = Status::DEFAULT.with_exl(true).raw_value();
    let kernel_return_address = return_via_s0_stub as *const () as u32 as i32 as i64 as u64;
    let result = expect_exception(expected_exception, 1, || {
        set_exception_return_override(kernel_return_address, kernel_status);
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                "or $15, $31, $0",
                "jal 2f",
                "nop",
                "1:",
                "or $31, $15, $0",
                "b 3f",
                "nop",
                "2:",
                "or $16, $31, $0",
                "or $8, {target}, $0",
                "mtc0 {status}, $12",
                "nop",
                "nop",
                "mtc0 {entry}, $14",
                "nop",
                "nop",
                "eret",
                "3:",
                target = in(reg) target,
                status = in(reg) status,
                entry = in(reg) entry as u32,
                out("$8") _,
                out("$9") _,
                out("$15") _,
                out("$16") _
            );
        }
        clear_exception_return_override();
        Ok(())
    });
    clear_exception_return_override();
    result
}

fn run_mode_program_with_base(
    mode: StatusKSU,
    entry: u32,
    target: u64,
    expected_exception: CauseException,
) -> Result<ExceptionContext, String> {
    let status = Status::DEFAULT
        .with_ksu(mode)
        .with_reverse_endian(false)
        .with_kx(false)
        .with_sx(false)
        .with_ux(false)
        .with_exl(true)
        .with_erl(false);
    run_mode_program_with_base_status(status.raw_value(), entry, target, expected_exception)
}

const USER32_FAULT_ADDRESS_MASK: u64 = 0x3FFFFF00_FFFFFFFF;

fn expected_fault_fields(address: u64) -> (u64, u64, u64) {
    (
        make_entry_hi(
            0,
            u27::extract_u64(address, 13),
            u2::extract_u64(address, 62),
        ),
        Context::from_virtual_address(address).raw_value(),
        XContext::from_virtual_address(address).raw_value(),
    )
}

/// In 32-bit addressing, user mode translates the sign-extended low 32 bits of the address,
/// ignoring bits 63:32 even when they select a different TLB region. Supervisor and kernel
/// modes use the full 64-bit address for TLB matching, with bits 63:62 selecting the region
/// and bits 40:61 ignored by the entry comparison.
pub struct Privilege32UpperBitsTlbMatch {}

impl Test for Privilege32UpperBitsTlbMatch {
    fn name(&self) -> &str {
        "Privilege: 32-bit upper address bits and TLB matching"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let cases: [(&str, StatusKSU, u32, u32, bool); 22] = [
            // User mode canonicalizes the address to the sign-extended low 32 bits.
            (
                "user R3 / matching R3 entry",
                StatusKSU::User,
                0xFFFF_FFFF,
                0xFFFF_FFFF,
                false,
            ),
            (
                "user R3 / canonical entry",
                StatusKSU::User,
                0xFFFF_FFFF,
                0,
                true,
            ),
            (
                "user R1 / matching R1 entry",
                StatusKSU::User,
                0x4000_0000,
                0x4000_0000,
                false,
            ),
            (
                "user R1 / canonical entry",
                StatusKSU::User,
                0x4000_0000,
                0,
                true,
            ),
            (
                "user bit32 / matching entry",
                StatusKSU::User,
                0x0000_0001,
                0x0000_0001,
                false,
            ),
            (
                "user bit32 / canonical entry",
                StatusKSU::User,
                0x0000_0001,
                0,
                true,
            ),
            (
                "user bit40 / canonical entry",
                StatusKSU::User,
                0x0000_0100,
                0,
                true,
            ),
            (
                "user bit61 / canonical entry",
                StatusKSU::User,
                0x2000_0000,
                0,
                true,
            ),
            (
                "user 0x12345678 / matching entry",
                StatusKSU::User,
                0x1234_5678,
                0x1234_5678,
                false,
            ),
            (
                "user 0x12345678 / canonical entry",
                StatusKSU::User,
                0x1234_5678,
                0,
                true,
            ),
            // Supervisor mode uses the full 64-bit address for TLB matching.
            (
                "supervisor R3 / matching R3 entry",
                StatusKSU::Supervisor,
                0xFFFF_FFFF,
                0xFFFF_FFFF,
                true,
            ),
            (
                "supervisor R3 / canonical entry",
                StatusKSU::Supervisor,
                0xFFFF_FFFF,
                0,
                false,
            ),
            (
                "supervisor R1 / matching R1 entry",
                StatusKSU::Supervisor,
                0x4000_0000,
                0x4000_0000,
                true,
            ),
            (
                "supervisor R1 / canonical entry",
                StatusKSU::Supervisor,
                0x4000_0000,
                0,
                false,
            ),
            (
                "supervisor bit32 / matching entry",
                StatusKSU::Supervisor,
                0x0000_0001,
                0x0000_0001,
                true,
            ),
            (
                "supervisor bit32 / canonical entry",
                StatusKSU::Supervisor,
                0x0000_0001,
                0,
                false,
            ),
            (
                "supervisor bit40 / canonical entry",
                StatusKSU::Supervisor,
                0x0000_0100,
                0,
                true,
            ),
            (
                "supervisor bit61 / canonical entry",
                StatusKSU::Supervisor,
                0x2000_0000,
                0,
                true,
            ),
            // Kernel mode uses the full address; bits 40-61 do not participate in the match.
            (
                "kernel R3 / matching R3 entry",
                StatusKSU::Kernel,
                0xFFFF_FFFF,
                0xFFFF_FFFF,
                true,
            ),
            (
                "kernel R3 / canonical entry",
                StatusKSU::Kernel,
                0xFFFF_FFFF,
                0,
                false,
            ),
            (
                "kernel bit40 / canonical entry",
                StatusKSU::Kernel,
                0x0000_0100,
                0,
                true,
            ),
            (
                "kernel bit61 / canonical entry",
                StatusKSU::Kernel,
                0x2000_0000,
                0,
                true,
            ),
        ];

        for (name, mode, target_upper, entry_upper, expect_load) in cases {
            let mut page = UncachedHeapMemory::<u32>::new_with_align(PAGE_WORDS, 4096);
            page.write(0, UPPER_BITS_PAGE_CONTENT);
            let program = [
                Assembler::make_lw(GPR::T1, 0, GPR::T0),
                Assembler::make_syscall(),
            ];
            let (_backing, entry) = setup_program(&program, Coherency::Cached)?;
            unsafe {
                install_upper_bits_entry(entry_upper, UPPER_BITS_TARGET_LOW, page.start_physical());
            }

            let target = ((target_upper as u64) << 32) | UPPER_BITS_TARGET_LOW as u64;
            let expected_exception = if expect_load {
                CauseException::Sys
            } else {
                CauseException::TLBL
            };
            let result = run_mode_program_with_base(mode, entry, target, expected_exception);
            unsafe {
                cop0::clear_tlb();
            }
            let context = result.map_err(|e| {
                format!(
                    "{}: target upper {:08x}, entry upper {:08x}: {}",
                    name, target_upper, entry_upper, e
                )
            })?;

            let expected_exceptpc = if expect_load {
                entry as u64 + 4
            } else {
                entry as u64
            };
            soft_assert_eq2(context.exceptpc, expected_exceptpc, || {
                format!("{} exceptpc", name)
            })?;
            soft_assert_eq2(context.status & 0x18, expected_ksu_bits(mode), || {
                format!("{} ksu", name)
            })?;
            if expect_load {
                soft_assert_eq2(context.t1 as u32, UPPER_BITS_PAGE_CONTENT, || {
                    format!("{} loaded value", name)
                })?;
            } else if matches!(mode, StatusKSU::User) {
                // Hardware reports user 32-bit faults using bits 61:40 and 31:0 in BadVAddr;
                // Context/XContext/EntryHi use the sign-extended low 32 bits.
                let canonical_address = (target as u32 as i32) as i64 as u64;
                let (expected_entry_hi, expected_context, expected_xcontext) =
                    expected_fault_fields(canonical_address);
                soft_assert_eq2(context.badvaddr, target & USER32_FAULT_ADDRESS_MASK, || {
                    format!("{} badvaddr", name)
                })?;
                soft_assert_eq2(context.entry_hi, expected_entry_hi, || {
                    format!("{} entry_hi", name)
                })?;
                soft_assert_eq2(context.context.raw_value(), expected_context, || {
                    format!("{} context", name)
                })?;
                soft_assert_eq2(context.xcontext.raw_value(), expected_xcontext, || {
                    format!("{} xcontext", name)
                })?;
            }
        }

        // KSU=3 is a reserved encoding, but hardware treats it as user-like for 32-bit
        // translation while retaining the reserved KSU bits in Status.
        let reserved_status = Status::DEFAULT.with_exl(true).raw_value() | 0x18;
        let reserved_cases: [(&str, u32, u32, bool); 5] = [
            (
                "KSU=3 R3 / matching R3 entry",
                0xFFFF_FFFF,
                0xFFFF_FFFF,
                false,
            ),
            ("KSU=3 R3 / canonical entry", 0xFFFF_FFFF, 0, true),
            (
                "KSU=3 bit32 / matching entry",
                0x0000_0001,
                0x0000_0001,
                false,
            ),
            ("KSU=3 bit32 / canonical entry", 0x0000_0001, 0, true),
            ("KSU=3 bit40 / canonical entry", 0x0000_0100, 0, true),
        ];
        for (name, target_upper, entry_upper, expect_load) in reserved_cases {
            let mut page = UncachedHeapMemory::<u32>::new_with_align(PAGE_WORDS, 4096);
            page.write(0, UPPER_BITS_PAGE_CONTENT);
            let program = [
                Assembler::make_lw(GPR::T1, 0, GPR::T0),
                Assembler::make_syscall(),
            ];
            let (_backing, entry) = setup_program(&program, Coherency::Cached)?;
            unsafe {
                install_upper_bits_entry(entry_upper, UPPER_BITS_TARGET_LOW, page.start_physical());
            }

            let target = ((target_upper as u64) << 32) | UPPER_BITS_TARGET_LOW as u64;
            let expected_exception = if expect_load {
                CauseException::Sys
            } else {
                CauseException::TLBL
            };
            let result = run_mode_program_with_base_status(
                reserved_status,
                entry,
                target,
                expected_exception,
            );
            unsafe {
                cop0::clear_tlb();
            }
            let context = result.map_err(|e| {
                format!(
                    "{}: target upper {:08x}, entry upper {:08x}: {}",
                    name, target_upper, entry_upper, e
                )
            })?;

            let expected_exceptpc = if expect_load {
                entry as u64 + 4
            } else {
                entry as u64
            };
            soft_assert_eq2(context.exceptpc, expected_exceptpc, || {
                format!("{} exceptpc", name)
            })?;
            soft_assert_eq2(context.status & 0x18, 0x18, || format!("{} ksu", name))?;
            if expect_load {
                soft_assert_eq2(context.t1 as u32, UPPER_BITS_PAGE_CONTENT, || {
                    format!("{} loaded value", name)
                })?;
            }
        }
        Ok(())
    }
}

/// Hardware reports 32-bit user faults with differing address forms depending on the fault:
/// TLB/alignment faults for A(31)=0 keep only bits 61:40 and 31:0 in BadVAddr, while
/// Context/XContext/EntryHi use the sign-extended low 32 bits. Address errors with A(31)=1,
/// including non-sign-extended upper bits, report the original address.
pub struct Privilege32UserFaultFields {}

impl Test for Privilege32UserFaultFields {
    fn name(&self) -> &str {
        "Privilege: 32-bit user fault address fields"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let cases = [
            (
                "misaligned R3",
                0xFFFF_FFFF_0000_2001u64,
                CauseException::AdEL,
                0x3FFFFF00_00002001u64,
                0x0000_0000_0000_2001u64,
            ),
            (
                "misaligned 0x12345678",
                0x1234_5678_0000_2001u64,
                CauseException::AdEL,
                0x1234_5600_00002001u64,
                0x0000_0000_0000_2001u64,
            ),
            (
                "A(31)=1 address error",
                0x0000_0000_8000_2000u64,
                CauseException::AdEL,
                0x0000_0000_8000_2000u64,
                0x0000_0000_8000_2000u64,
            ),
        ];
        let program = [
            Assembler::make_lw(GPR::T1, 0, GPR::T0),
            Assembler::make_syscall(),
        ];
        for (name, target, expected_exception, expected_badvaddr, fields_address) in cases {
            let (_backing, entry) = setup_program(&program, Coherency::Cached)?;
            let result =
                run_mode_program_with_base(StatusKSU::User, entry, target, expected_exception);
            unsafe {
                cop0::clear_tlb();
            }
            let context = result.map_err(|e| format!("{}: {}", name, e))?;
            let (expected_entry_hi, expected_context, expected_xcontext) =
                expected_fault_fields(fields_address);
            soft_assert_eq2(context.exceptpc, entry as u64, || {
                format!("{} exceptpc", name)
            })?;
            soft_assert_eq2(context.status & 0x18, 0x10, || format!("{} ksu", name))?;
            soft_assert_eq2(context.badvaddr, expected_badvaddr, || {
                format!("{} badvaddr", name)
            })?;
            soft_assert_eq2(context.entry_hi, expected_entry_hi, || {
                format!("{} entry_hi", name)
            })?;
            soft_assert_eq2(context.context.raw_value(), expected_context, || {
                format!("{} context", name)
            })?;
            soft_assert_eq2(context.xcontext.raw_value(), expected_xcontext, || {
                format!("{} xcontext", name)
            })?;
        }
        Ok(())
    }
}

pub struct EnterUserModeAndReturnKernel;

impl Test for EnterUserModeAndReturnKernel {
    fn name(&self) -> &str {
        "Privilege: kernel->user via ERET and trap return"
    }

    fn level(&self) -> Level {
        Level::RarelyUsed
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let (_backing, entry) = setup_program(
            &[Assembler::make_syscall() | (0x31f << 6)],
            Coherency::Cached,
        )?;
        let context =
            run_mode_program(StatusKSU::User, false, false, entry, CauseException::Sys, 1)?;
        soft_assert_eq(context.status & 0x18, 0x10, "KSU at user-mode exception")?;
        soft_assert_eq(context.status & 0x02, 0x02, "EXL at user-mode exception")?;
        soft_assert_eq(
            context.cause.exception(),
            Ok(CauseException::Sys),
            "Cause at user-mode exception",
        )?;
        Ok(())
    }
}

pub struct EnterSupervisorModeAndReturnKernel;

impl Test for EnterSupervisorModeAndReturnKernel {
    fn name(&self) -> &str {
        "Privilege: kernel->supervisor via ERET and trap return"
    }

    fn level(&self) -> Level {
        Level::RarelyUsed
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let (_backing, entry) = setup_program(
            &[Assembler::make_syscall() | (0x11f << 6)],
            Coherency::Cached,
        )?;
        let context = run_mode_program(
            StatusKSU::Supervisor,
            false,
            false,
            entry,
            CauseException::Sys,
            1,
        )?;
        soft_assert_eq(
            context.status & 0x18,
            0x08,
            "KSU at supervisor-mode exception",
        )?;
        soft_assert_eq(
            context.status & 0x02,
            0x02,
            "EXL at supervisor-mode exception",
        )?;
        soft_assert_eq(
            context.cause.exception(),
            Ok(CauseException::Sys),
            "Cause at supervisor-mode exception",
        )?;
        Ok(())
    }
}

pub struct UserModeCop0Unusable;

impl Test for UserModeCop0Unusable {
    fn name(&self) -> &str {
        "Privilege: COP0 unusable in user mode"
    }

    fn level(&self) -> Level {
        Level::RarelyUsed
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let (_backing, entry) = setup_program(
            &[Assembler::make_mfc0(GPR::T0, RegisterIndex::Status)],
            Coherency::Cached,
        )?;
        let context = run_mode_program(
            StatusKSU::User,
            false,
            false,
            entry,
            CauseException::CopUnusable,
            1,
        )?;
        soft_assert_eq(
            context.status & 0x18,
            0x10,
            "KSU on CopUnusable from user mode",
        )?;
        soft_assert_eq(
            context.cause.exception(),
            Ok(CauseException::CopUnusable),
            "Cause on CopUnusable from user mode",
        )?;
        soft_assert_eq(
            context.cause.coprocessor_error(),
            u2::new(0),
            "CE on CopUnusable from user mode",
        )?;
        Ok(())
    }
}

pub struct SupervisorModeCop0Unusable;

impl Test for SupervisorModeCop0Unusable {
    fn name(&self) -> &str {
        "Privilege: COP0 unusable in supervisor mode"
    }

    fn level(&self) -> Level {
        Level::RarelyUsed
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let (_backing, entry) = setup_program(
            &[Assembler::make_mfc0(GPR::T0, RegisterIndex::Status)],
            Coherency::Cached,
        )?;
        let context = run_mode_program(
            StatusKSU::Supervisor,
            false,
            false,
            entry,
            CauseException::CopUnusable,
            1,
        )?;
        soft_assert_eq(
            context.status & 0x18,
            0x08,
            "KSU on CopUnusable from supervisor mode",
        )?;
        soft_assert_eq(
            context.cause.exception(),
            Ok(CauseException::CopUnusable),
            "Cause on CopUnusable from supervisor mode",
        )?;
        soft_assert_eq(
            context.cause.coprocessor_error(),
            u2::new(0),
            "CE on CopUnusable from supervisor mode",
        )?;
        Ok(())
    }
}

type PrivilegeCase = (&'static str, u32, bool, bool);

fn make_hilo_instruction(opcode: SpecialOpcode) -> u32 {
    Assembler::make_special(
        opcode,
        u5::new(0),
        GPR::R0.raw_value(),
        GPR::T0.raw_value(),
        GPR::T1.raw_value(),
    )
}

fn make_main_immediate_instruction(opcode: Opcode, rt: GPR, rs: GPR, imm: i16) -> u32 {
    (imm as u16 as u32)
        | ((rt.raw_value().value() as u32) << 16)
        | ((rs.raw_value().value() as u32) << 21)
        | ((opcode as u32) << 26)
}

fn run_privilege_case(
    mode: StatusKSU,
    mode_64bit: bool,
    instruction: u32,
    raises_ri_in_32_non_kernel: bool,
    memory_based: bool,
) -> Result<ExceptionContext, String> {
    let mut program = Vec::new();
    if memory_based {
        if mode_64bit {
            program.extend_from_slice(&load_u64_sequence(GPR::T0, GPR::T2, 0x0000_0000_0001_0800));
            program.extend_from_slice(&load_u64_sequence(GPR::T1, GPR::T3, 0x0123_4567_89ab_cdef));
        } else {
            program.extend_from_slice(&load_u32_sequence(GPR::T0, 0x0001_0800));
            program.extend_from_slice(&load_u32_sequence(GPR::T1, 0x89ab_cdef));
        }
    } else {
        if mode_64bit {
            program.extend_from_slice(&load_u64_sequence(GPR::T0, GPR::T2, 0x0123_4567_89ab_cdef));
            program.extend_from_slice(&load_u64_sequence(GPR::T1, GPR::T3, 0x0000_0000_0000_0123));
        } else {
            program.extend_from_slice(&load_u32_sequence(GPR::T0, 0x89ab_cdef));
            program.extend_from_slice(&load_u32_sequence(GPR::T1, 0x0000_0123));
        }
    }
    program.push(instruction);
    program.push(Assembler::make_syscall() | (0x3af << 6));
    let expected = if !mode_64bit && !is_kernel_mode(mode) && raises_ri_in_32_non_kernel {
        CauseException::RI
    } else {
        CauseException::Sys
    };
    let (_backing, entry) = setup_program(&program, Coherency::Cached)?;
    run_mode_program(mode, false, mode_64bit, entry, expected, 1)
}

pub struct WidePrivilegeReservedInstructions;

impl Test for WidePrivilegeReservedInstructions {
    fn name(&self) -> &str {
        "Privilege: 64-bit instructions reserved in non-kernel mode"
    }

    fn level(&self) -> Level {
        Level::RarelyUsed
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let modes = [
            ("kernel", StatusKSU::Kernel),
            ("supervisor", StatusKSU::Supervisor),
            ("user", StatusKSU::User),
        ];
        let widths = [("32", false), ("64", true)];
        let instructions: [PrivilegeCase; 28] = [
            (
                "dadd",
                Assembler::make_special(
                    SpecialOpcode::DADD,
                    u5::new(0),
                    GPR::T2.raw_value(),
                    GPR::T0.raw_value(),
                    GPR::T1.raw_value(),
                ),
                true,
                false,
            ),
            (
                "daddi",
                make_main_immediate_instruction(Opcode::DADDI, GPR::T2, GPR::T0, 0x1234),
                true,
                false,
            ),
            (
                "daddiu",
                make_main_immediate_instruction(Opcode::DADDIU, GPR::T2, GPR::T0, 0x1234),
                true,
                false,
            ),
            (
                "daddu",
                Assembler::make_special(
                    SpecialOpcode::DADDU,
                    u5::new(0),
                    GPR::T2.raw_value(),
                    GPR::T0.raw_value(),
                    GPR::T1.raw_value(),
                ),
                true,
                false,
            ),
            (
                "ddiv",
                make_hilo_instruction(SpecialOpcode::DDIV),
                true,
                false,
            ),
            (
                "ddivu",
                make_hilo_instruction(SpecialOpcode::DDIVU),
                true,
                false,
            ),
            (
                "div",
                make_hilo_instruction(SpecialOpcode::DIV),
                false,
                false,
            ),
            (
                "divu",
                make_hilo_instruction(SpecialOpcode::DIVU),
                false,
                false,
            ),
            (
                "dmult",
                make_hilo_instruction(SpecialOpcode::DMULT),
                true,
                false,
            ),
            (
                "dmultu",
                make_hilo_instruction(SpecialOpcode::DMULTU),
                true,
                false,
            ),
            (
                "dsll",
                Assembler::make_special(
                    SpecialOpcode::DSLL,
                    u5::new(5),
                    GPR::T2.raw_value(),
                    GPR::R0.raw_value(),
                    GPR::T1.raw_value(),
                ),
                true,
                false,
            ),
            (
                "dsllv",
                Assembler::make_special(
                    SpecialOpcode::DSLLV,
                    u5::new(0),
                    GPR::T2.raw_value(),
                    GPR::T0.raw_value(),
                    GPR::T1.raw_value(),
                ),
                true,
                false,
            ),
            (
                "dsra",
                Assembler::make_special(
                    SpecialOpcode::DSRA,
                    u5::new(5),
                    GPR::T2.raw_value(),
                    GPR::R0.raw_value(),
                    GPR::T1.raw_value(),
                ),
                true,
                false,
            ),
            (
                "dsrav",
                Assembler::make_special(
                    SpecialOpcode::DSRAV,
                    u5::new(0),
                    GPR::T2.raw_value(),
                    GPR::T0.raw_value(),
                    GPR::T1.raw_value(),
                ),
                true,
                false,
            ),
            (
                "dsrl",
                Assembler::make_special(
                    SpecialOpcode::DSRL,
                    u5::new(5),
                    GPR::T2.raw_value(),
                    GPR::R0.raw_value(),
                    GPR::T1.raw_value(),
                ),
                true,
                false,
            ),
            (
                "dsrlv",
                Assembler::make_special(
                    SpecialOpcode::DSRLV,
                    u5::new(0),
                    GPR::T2.raw_value(),
                    GPR::T0.raw_value(),
                    GPR::T1.raw_value(),
                ),
                true,
                false,
            ),
            (
                "dsub",
                Assembler::make_special(
                    SpecialOpcode::DSUB,
                    u5::new(0),
                    GPR::T2.raw_value(),
                    GPR::T0.raw_value(),
                    GPR::T1.raw_value(),
                ),
                true,
                false,
            ),
            (
                "dsubu",
                Assembler::make_special(
                    SpecialOpcode::DSUBU,
                    u5::new(0),
                    GPR::T2.raw_value(),
                    GPR::T0.raw_value(),
                    GPR::T1.raw_value(),
                ),
                true,
                false,
            ),
            (
                "ld",
                make_main_immediate_instruction(Opcode::LD, GPR::T1, GPR::T0, 0),
                true,
                true,
            ),
            (
                "ldl",
                make_main_immediate_instruction(Opcode::LDL, GPR::T1, GPR::T0, 0),
                true,
                true,
            ),
            (
                "ldr",
                make_main_immediate_instruction(Opcode::LDR, GPR::T1, GPR::T0, 0),
                true,
                true,
            ),
            (
                "lld",
                make_main_immediate_instruction(Opcode::LLD, GPR::T1, GPR::T0, 0),
                true,
                true,
            ),
            (
                "scd",
                make_main_immediate_instruction(Opcode::SCD, GPR::T1, GPR::T0, 0),
                true,
                true,
            ),
            ("sd", Assembler::make_sd(GPR::T1, 0, GPR::T0), true, true),
            ("sdl", Assembler::make_sdl(GPR::T1, 0, GPR::T0), true, true),
            ("sdr", Assembler::make_sdr(GPR::T1, 0, GPR::T0), true, true),
            (
                "mult",
                make_hilo_instruction(SpecialOpcode::MULT),
                false,
                false,
            ),
            (
                "multu",
                make_hilo_instruction(SpecialOpcode::MULTU),
                false,
                false,
            ),
        ];

        for (instruction_name, instruction, raises_ri_in_32_non_kernel, memory_based) in
            instructions
        {
            for (mode_name, mode) in modes {
                for (width_name, mode_64bit) in widths {
                    let case_name = format!("{}_{}_{}", instruction_name, mode_name, width_name);
                    let expected =
                        if !mode_64bit && !is_kernel_mode(mode) && raises_ri_in_32_non_kernel {
                            CauseException::RI
                        } else {
                            CauseException::Sys
                        };
                    let context = run_privilege_case(
                        mode,
                        mode_64bit,
                        instruction,
                        raises_ri_in_32_non_kernel,
                        memory_based,
                    )
                    .map_err(|e| format!("{}: {}", case_name, e))?;
                    soft_assert_eq2(context.cause.exception(), Ok(expected), || {
                        format!("{} cause", case_name)
                    })?;
                    soft_assert_eq2(context.status & 0x18, expected_ksu_bits(mode), || {
                        format!("{} ksu", case_name)
                    })?;
                }
            }
        }
        Ok(())
    }
}
