use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::any::Any;
use core::arch::asm;

use arbitrary_int::prelude::*;

use crate::assembler::{Assembler, GPR};
use crate::cop0::{make_entry_hi, make_entry_lo, Cause, CauseException, Coherency, Pagemask};
use crate::exception_handler::expect_exception;
use crate::tests::soft_asserts::soft_assert_eq;
use crate::tests::{Level, Test};
use crate::uncached_memory::UncachedHeapMemory;
use crate::{cop0, println, MemoryMap};

#[unsafe(naked)]
extern "C" fn tlb_miss_after_eret_thunk() -> ! {
    core::arch::naked_asm!(
        ".set noat",
        ".set noreorder",
        "mfc0 $8, $12",
        "ori $8, $8, 2",
        "mtc0 $8, $12",
        "nop",
        "dmtc0 $9, $14",
        "nop",
        "nop",
        "eret",
    );
}

pub fn setup_tlb_page(pagemask: Pagemask, valid: bool, dirty: bool) -> usize {
    unsafe {
        cop0::clear_tlb();
    }
    unsafe {
        cop0::set_context_64(0);
    }
    unsafe {
        cop0::set_xcontext_64(0);
    }

    let virtual_page_base = 0x012345678 & !0b1111111111111 & !(pagemask as usize);

    // Setup 16k mapping from 0x0DEA0000 to MemoryMap::HEAP_END
    unsafe {
        cop0::write_tlb(
            10,
            pagemask,
            make_entry_lo(
                true,
                valid,
                dirty,
                Coherency::Cached,
                (MemoryMap::HEAP_END >> 12) as u32,
            ),
            make_entry_lo(true, false, false, Coherency::Cached, 0),
            make_entry_hi(
                2,
                u27::extract_u64(virtual_page_base as u64, 13),
                u2::new(0),
            ),
        );

        // Change EntryHi to confirm it gets set for the exception handler
        cop0::set_entry_hi(make_entry_hi(1, u27::new(0), u2::new(0)));
    }

    virtual_page_base
}

pub fn test_miss_exception<F>(
    pagemask: Pagemask,
    offset: usize,
    valid: bool,
    dirty: bool,
    skip_instructions: u64,
    code: CauseException,
    check_entry_hi: bool,
    delay: bool,
    f: F,
) -> Result<(), String>
where
    F: FnOnce(usize) -> Result<(), String>,
{
    let virtual_page_base = setup_tlb_page(pagemask, valid, dirty);

    let exception_context = expect_exception(code, skip_instructions, || {
        let result = f(virtual_page_base + offset);
        if result.is_err() {
            println!("Error: {}", result.err().unwrap());
            return Err("Error during exception handling");
        }

        Ok(())
    })?;

    let expected_context = (((virtual_page_base + offset) >> 13) << 4) as u64;
    soft_assert_eq(
        exception_context.k0_exception_vector,
        0xFFFFFFFF_80000180,
        "Exception Vector for TLB exception",
    )?;
    // Testing for the exact ExceptPC is difficult as we can't easily find out the PC of the LW above. Test ballpark and sign-extension at least
    soft_assert_eq(
        exception_context.exceptpc & 0xFFFFFFFF_FF000000,
        0xFFFFFFFF_80000000,
        "ExceptPC during TLB exception",
    )?;
    soft_assert_eq(
        exception_context.badvaddr,
        (virtual_page_base + offset) as u64,
        "BadVAddr during TLB exception",
    )?;
    soft_assert_eq(
        exception_context.cause,
        Cause::DEFAULT.with_exception(code).with_branch_delay(delay),
        "Cause during TLB exception",
    )?;
    soft_assert_eq(
        exception_context.status,
        0x24000002,
        "Status during TLB exception",
    )?;
    soft_assert_eq(
        exception_context.context.raw_value(),
        expected_context,
        "Context during TLB exception",
    )?;
    soft_assert_eq(
        exception_context.xcontext.raw_value(),
        expected_context,
        "XContext during TLB exception",
    )?;
    if check_entry_hi {
        // The docs say that asid on exception is the asid of the TLB entry, but test don't confirm that. It seems to stay unchanged
        soft_assert_eq(
            exception_context.entry_hi,
            make_entry_hi(
                1,
                u27::extract_u64(virtual_page_base as u32 as u64, 13),
                u2::new(0),
            ),
            "EntryHi during TLB exception",
        )?;
    }

    Ok(())
}

pub fn test_nomiss_exception<F>(
    pagemask: Pagemask,
    offset: usize,
    valid: bool,
    dirty: bool,
    f: F,
) -> Result<(), String>
where
    F: FnOnce(usize) -> Result<(), String>,
{
    let virtual_page_base = setup_tlb_page(pagemask, valid, dirty);

    f(virtual_page_base + offset)?;

    Ok(())
}

pub struct ReadMiss4k {}

impl Test for ReadMiss4k {
    fn name(&self) -> &str {
        "TLB: Read after 4k page, expect TLBL"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let f = |address: usize| {
            unsafe { asm!(".set noat", "lw $zero, 0({a})", a = in(reg) address) };
            Ok(())
        };
        test_nomiss_exception(Pagemask::M4K, 4092, true, true, f)?;
        test_miss_exception(
            Pagemask::M4K,
            4096,
            true,
            true,
            1,
            CauseException::TLBL,
            false,
            false,
            f,
        )?;
        Ok(())
    }
}

pub struct ReadMiss16k {}

impl Test for ReadMiss16k {
    fn name(&self) -> &str {
        "TLB: Read after 16k page, expect TLBL"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let f = |address: usize| {
            unsafe { asm!(".set noat", "lw $zero, 0({a})", a = in(reg) address) };
            Ok(())
        };
        test_nomiss_exception(Pagemask::M16K, 16380, true, true, f)?;
        test_miss_exception(
            Pagemask::M16K,
            16384,
            true,
            true,
            1,
            CauseException::TLBL,
            false,
            false,
            f,
        )?;
        Ok(())
    }
}

pub struct ReadMiss64k {}

impl Test for ReadMiss64k {
    fn name(&self) -> &str {
        "TLB: Read after 64k page, expect TLBL"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let f = |address: usize| {
            unsafe { asm!(".set noat", "lw $zero, 0({a})", a = in(reg) address) };
            Ok(())
        };
        test_nomiss_exception(Pagemask::M64K, 65532, true, true, f)?;
        test_miss_exception(
            Pagemask::M64K,
            65536,
            true,
            true,
            1,
            CauseException::TLBL,
            false,
            false,
            f,
        )?;
        Ok(())
    }
}

pub struct ReadMiss256k {}

impl Test for ReadMiss256k {
    fn name(&self) -> &str {
        "TLB: Read after 256k page, expect TLBL"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let f = |address: usize| {
            unsafe { asm!(".set noat", "lw $zero, 0({a})", a = in(reg) address) };
            Ok(())
        };
        test_nomiss_exception(Pagemask::M256K, 262140, true, true, f)?;
        test_miss_exception(
            Pagemask::M256K,
            262144,
            true,
            true,
            1,
            CauseException::TLBL,
            false,
            false,
            f,
        )?;
        Ok(())
    }
}

pub struct ReadMiss1M {}

impl Test for ReadMiss1M {
    fn name(&self) -> &str {
        "TLB: Read after 1M page, expect TLBL"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let f = |address: usize| {
            unsafe { asm!(".set noat", "lw $zero, 0({a})", a = in(reg) address) };
            Ok(())
        };
        test_nomiss_exception(Pagemask::M1M, 1048572, true, true, f)?;
        test_miss_exception(
            Pagemask::M1M,
            1048576,
            true,
            true,
            1,
            CauseException::TLBL,
            false,
            false,
            f,
        )?;
        Ok(())
    }
}

pub struct ReadMiss4M {}

impl Test for ReadMiss4M {
    fn name(&self) -> &str {
        "TLB: Read after 4M page, expect TLBL"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let f = |address: usize| {
            unsafe { asm!(".set noat", "lw $zero, 0({a})", a = in(reg) address) };
            Ok(())
        };
        // This will exceed RDRAM (unless there's an expansion pack), but that doesn't cause an error
        test_nomiss_exception(Pagemask::M4M, 4194300, true, true, f)?;
        test_miss_exception(
            Pagemask::M4M,
            4194304,
            true,
            true,
            1,
            CauseException::TLBL,
            false,
            false,
            f,
        )?;
        Ok(())
    }
}

pub struct ReadMiss16M {}

impl Test for ReadMiss16M {
    fn name(&self) -> &str {
        "TLB: Read after 16M page, expect TLBL"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let f = |address: usize| {
            unsafe { asm!(".set noat", "lw $zero, 0({a})", a = in(reg) address) };
            Ok(())
        };
        // This will exceed RDRAM, but that doesn't cause an error
        test_nomiss_exception(Pagemask::M16M, 16777212, true, true, f)?;
        test_miss_exception(
            Pagemask::M16M,
            16777216,
            true,
            true,
            1,
            CauseException::TLBL,
            false,
            false,
            f,
        )?;
        Ok(())
    }
}

pub struct StoreMiss4k {}

impl Test for StoreMiss4k {
    fn name(&self) -> &str {
        "TLB: Store after 4k page, expect TLBS"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let f = |address: usize| {
            unsafe { asm!(".set noat", "sw $zero, 0({a})", a = in(reg) address) };
            Ok(())
        };
        test_nomiss_exception(Pagemask::M4K, 4092, true, true, f)?;
        test_miss_exception(
            Pagemask::M4K,
            4096,
            true,
            true,
            1,
            CauseException::TLBS,
            false,
            false,
            f,
        )?;
        Ok(())
    }
}

pub struct StoreMissMisaligned4k {}

impl Test for StoreMissMisaligned4k {
    fn name(&self) -> &str {
        "TLB: Store misaligned after 4k page, expect TLBS"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let pagemask = Pagemask::M4K;
        let swl = |address: usize| {
            unsafe {
                asm!("swl $0, 0($2)", in("$2") address);
            };
            Ok(())
        };
        let swr = |address: usize| {
            unsafe {
                asm!("swr $0, 0($2)", in("$2") address);
            };
            Ok(())
        };
        test_miss_exception(
            pagemask,
            4096,
            true,
            true,
            1,
            CauseException::TLBS,
            false,
            false,
            swl,
        )?;
        test_miss_exception(
            pagemask,
            4096,
            true,
            true,
            1,
            CauseException::TLBS,
            false,
            false,
            swr,
        )?;
        test_miss_exception(
            pagemask,
            4097,
            true,
            true,
            1,
            CauseException::TLBS,
            false,
            false,
            swl,
        )?;
        test_miss_exception(
            pagemask,
            4097,
            true,
            true,
            1,
            CauseException::TLBS,
            false,
            false,
            swr,
        )?;
        test_miss_exception(
            pagemask,
            4098,
            true,
            true,
            1,
            CauseException::TLBS,
            false,
            false,
            swl,
        )?;
        test_miss_exception(
            pagemask,
            4098,
            true,
            true,
            1,
            CauseException::TLBS,
            false,
            false,
            swr,
        )?;
        test_miss_exception(
            pagemask,
            4099,
            true,
            true,
            1,
            CauseException::TLBS,
            false,
            false,
            swl,
        )?;
        test_miss_exception(
            pagemask,
            4099,
            true,
            true,
            1,
            CauseException::TLBS,
            false,
            false,
            swr,
        )?;
        Ok(())
    }
}

/// This verifies that code that lies within the TLB mapped area can be executed
pub struct ExecuteTLBMapped4k {}

impl Test for ExecuteTLBMapped4k {
    fn name(&self) -> &str {
        "TLB: Execute code mapped in 4k page"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        test_nomiss_exception(Pagemask::M4K, 4096, true, true, |address| {
            unsafe {
                // Write a small function into the tlb mapped area, at the end. It sets V0 and returns to A0
                ((address - 12) as *mut u32).write_volatile(Assembler::make_addiu(
                    GPR::V0,
                    GPR::R0,
                    0xFACEu16 as i16,
                ));
                ((address - 8) as *mut u32).write_volatile(Assembler::make_jr(GPR::A0));
                ((address - 4) as *mut u32).write_volatile(Assembler::make_nop());

                // Invalidate the code so that it can be executed
                cop0::cache::<1, 0>((address - 32) as usize);
                cop0::cache::<1, 0>((address - 16) as usize);
                cop0::cache::<0, 0>((address - 32) as usize);

                let mut result: u32;
                asm!("
                    JALR $4, $3
                ", in("$3") (address - 12), out("$2") result, out("$4") _);

                soft_assert_eq(
                    result,
                    0xFFFF_FACE,
                    "Return value of function in TLB mapped space",
                )?;
            }

            Ok(())
        })?;
        Ok(())
    }
}

/// A 32-bit kernel PC may have bits in 63:32 that do not sign-extend bit 31. If a TLB entry matches
/// that full address, hardware fetches and executes from it.
pub struct ExecuteTLBMappedNonCanonical32 {}

impl Test for ExecuteTLBMappedNonCanonical32 {
    fn name(&self) -> &str {
        "TLB: Execute code at a 32-bit noncanonical address"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let mut code = UncachedHeapMemory::<u32>::new_with_align(1024, 4096);
        code.write(0, Assembler::make_addiu(GPR::V0, GPR::R0, 0x123));
        code.write(1, Assembler::make_jr(GPR::A0));
        code.write(2, Assembler::make_nop());

        let target: u64 = 0x0000_0001_0000_1000;
        unsafe {
            cop0::clear_tlb();
            cop0::set_context_64(0);
            cop0::set_xcontext_64(0);
            let pfn = (code.start_physical() >> 12) as u32;
            cop0::write_tlb(
                11,
                Pagemask::M4K,
                make_entry_lo(true, true, true, Coherency::Cached, pfn),
                make_entry_lo(true, true, true, Coherency::Cached, pfn),
                make_entry_hi(0, u27::extract_u64(target, 13), u2::new(0)),
            );
            cop0::dcache_index_writeback_invalidate_range(target as usize, 32);
            cop0::icache_index_invalidate_range(target as usize, 32);
            cop0::sync();
        }

        let result: u64;
        unsafe {
            asm!(
                ".set noat",
                ".set noreorder",
                "jalr $4, $2",
                "nop",
                inout("$2") target => result,
                out("$4") _
            );
        }
        unsafe {
            cop0::clear_tlb();
        }

        soft_assert_eq(
            result,
            0x123,
            "Return value of function at noncanonical 32-bit address",
        )?;
        Ok(())
    }
}

/// This verifies that the exception when trying to execute code from a tlb area that doesn't exist is accurate
pub struct ExecuteTLBMappedMiss {}

impl Test for ExecuteTLBMappedMiss {
    fn name(&self) -> &str {
        "TLB: Execute code that is not currently tlb mapped"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let virtual_page_base = setup_tlb_page(Pagemask::M4K, true, true);

        let fault_address = virtual_page_base + 4096;
        let v = fault_address as u32;
        let imm_hi = ((v.wrapping_add(0x8000)) >> 16) as i16;
        let imm_lo = v as u16 as i16;
        let expected_link = fault_address.wrapping_sub(20) as u64;
        let exception_context = expect_exception(CauseException::TLBL, -4i64 as u64, || {
            // We'll execute directly into fault_address, which will immediately cause a TLB miss exception
            // The exception will then go backwards a few instructions (-4), at which point we have valid
            // code that causes a proper return
            unsafe {
                // Build $3 = fault_address, then JALR to it so the branch-target fetch misses the TLB
                ((fault_address - 36) as *mut u32)
                    .write_volatile(Assembler::make_lui(GPR::V1, imm_hi));
                ((fault_address - 32) as *mut u32).write_volatile(Assembler::make_addiu(
                    GPR::V1,
                    GPR::V1,
                    imm_lo,
                ));
                ((fault_address - 28) as *mut u32)
                    .write_volatile(Assembler::make_jalr(GPR::A2, GPR::V1));
                ((fault_address - 24) as *mut u32).write_volatile(Assembler::make_nop());
                ((fault_address - 20) as *mut u32).write_volatile(Assembler::make_addiu(
                    GPR::V0,
                    GPR::V0,
                    1,
                ));
                // The exception should resume us here
                ((fault_address - 16) as *mut u32).write_volatile(Assembler::make_addiu(
                    GPR::V0,
                    GPR::V0,
                    2,
                ));
                ((fault_address - 12) as *mut u32).write_volatile(Assembler::make_addiu(
                    GPR::V0,
                    GPR::V0,
                    4,
                ));
                ((fault_address - 8) as *mut u32).write_volatile(Assembler::make_jr(GPR::A0));
                ((fault_address - 4) as *mut u32).write_volatile(Assembler::make_nop());

                // Invalidate the code so that it can be executed (16-byte lines: -48, -32, -16 cover -36..-4)
                cop0::cache::<1, 0>((fault_address - 48) as usize);
                cop0::cache::<1, 0>((fault_address - 32) as usize);
                cop0::cache::<1, 0>((fault_address - 16) as usize);
                cop0::cache::<0, 0>((fault_address - 48) as usize);
                cop0::cache::<0, 0>((fault_address - 32) as usize);
                cop0::cache::<0, 0>((fault_address - 16) as usize);

                // Call into the next page. The exception handler will then resume by applying a negative offset so that we exit out gracefully
                let mut result: u32;
                let mut link_register: u64;
                asm!("
                    LI $2, 0
                    LI $6, 0
                    JALR $4, $3
                    NOP
                ", out("$2") result, inout("$3") (fault_address - 36) => _, out("$4") _, out("$6") link_register);
                if result != 6 {
                    return Err("Didn't return correct value. Most likely, ExceptPC during TLB exception was wrong");
                }
                if link_register != expected_link {
                    return Err("JALR must write the link register even when the branch target fetch misses the TLB");
                }
            }

            Ok(())
        })?;
        let expected_context = ((fault_address >> 13) << 4) as u64;
        soft_assert_eq(
            exception_context.k0_exception_vector,
            0xFFFFFFFF_80000180,
            "Exception Vector for TLB exception",
        )?;
        soft_assert_eq(
            exception_context.exceptpc,
            fault_address as u64,
            "ExceptPC during TLB exception",
        )?;
        soft_assert_eq(
            exception_context.badvaddr,
            fault_address as u64,
            "BadVAddr during TLB exception",
        )?;
        soft_assert_eq(
            exception_context.cause,
            Cause::DEFAULT.with_exception(CauseException::TLBL),
            "Cause during TLB exception",
        )?;
        soft_assert_eq(
            exception_context.status,
            0x24000002,
            "Status during TLB exception",
        )?;
        soft_assert_eq(
            exception_context.context.raw_value(),
            expected_context,
            "Context during TLB exception",
        )?;
        soft_assert_eq(
            exception_context.xcontext.raw_value(),
            expected_context,
            "XContext during TLB exception",
        )?;
        Ok(())
    }
}

/// This verifies that the exception when trying to execute code from a tlb area that doesn't exist is accurate
pub struct ExecuteTLBMappedMissInDelay {}

impl Test for ExecuteTLBMappedMissInDelay {
    fn name(&self) -> &str {
        "TLB: Execute mapped branch with has a non-mapped delay slot"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let virtual_page_base = setup_tlb_page(Pagemask::M4K, true, true);

        let fault_address = virtual_page_base + 4096;
        let exception_context = expect_exception(CauseException::TLBL, -4i64 as u64, || {
            // We'll execute the last instruction in the tlb block, which is a JALR. It has a delay slot
            // in unmapped space, which should fire an exception. Once we get that, we'll go back a few instructions
            // and return
            unsafe {
                // The exception should resume us at -20 (ADDIU $2,$2,2)
                ((fault_address - 24) as *mut u32).write_volatile(Assembler::make_addiu(
                    GPR::V0,
                    GPR::V0,
                    1,
                ));
                ((fault_address - 20) as *mut u32).write_volatile(Assembler::make_addiu(
                    GPR::V0,
                    GPR::V0,
                    2,
                ));
                ((fault_address - 16) as *mut u32).write_volatile(Assembler::make_addiu(
                    GPR::V0,
                    GPR::V0,
                    4,
                ));
                ((fault_address - 12) as *mut u32).write_volatile(Assembler::make_jr(GPR::A0));
                ((fault_address - 8) as *mut u32).write_volatile(Assembler::make_nop());
                // JALR $6, $3, with a delay slot in unmapped space
                ((fault_address - 4) as *mut u32)
                    .write_volatile(Assembler::make_jalr(GPR::A2, GPR::V1));

                // Invalidate the code so that it can be executed
                cop0::cache::<1, 0>((fault_address - 32) as usize);
                cop0::cache::<1, 0>((fault_address - 16) as usize);
                cop0::cache::<0, 0>((fault_address - 32) as usize);

                // Call into the next page. The exception handler will then resume by applying a negative offset so that we exit out gracefully
                let mut result: u32;
                let mut fault_jalr_ra: usize;
                asm!("
                    LI $2, 0
                    LI $6, 0
                    JALR $4, $3
                ", out("$2") result, in("$3") (fault_address - 4), out("$4") _, out("$6") fault_jalr_ra);

                if result != 6 {
                    return Err("Didn't return correct value. Most likely, ExceptPC during TLB exception was wrong");
                };
                if fault_jalr_ra != fault_address + 4 {
                    return Err("Even-though the delay instruction isn't tlb mapped, JALR should still set RA");
                };
            }

            Ok(())
        })?;
        let expected_context = ((fault_address >> 13) << 4) as u64;
        soft_assert_eq(
            exception_context.k0_exception_vector,
            0xFFFFFFFF_80000180,
            "Exception Vector for TLB exception",
        )?;
        soft_assert_eq(
            exception_context.exceptpc,
            (fault_address - 4) as u64,
            "ExceptPC during TLB exception",
        )?;
        soft_assert_eq(
            exception_context.badvaddr,
            fault_address as u64,
            "BadVAddr during TLB exception",
        )?;
        soft_assert_eq(
            exception_context.cause.raw_value(),
            0x80000008,
            "Cause during TLB exception",
        )?;
        soft_assert_eq(
            exception_context.status,
            0x24000002,
            "Status during TLB exception",
        )?;
        soft_assert_eq(
            exception_context.context.raw_value(),
            expected_context,
            "Context during TLB exception",
        )?;
        soft_assert_eq(
            exception_context.xcontext.raw_value(),
            expected_context,
            "XContext during TLB exception",
        )?;
        Ok(())
    }
}

pub struct TlbMissFetchAfterEret {}

impl Test for TlbMissFetchAfterEret {
    fn name(&self) -> &str {
        "TLB: TLBL on first fetch after ERET (ExceptPC is EPC)"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let virtual_page_base = setup_tlb_page(Pagemask::M4K, true, true);
        let fault_address = virtual_page_base + 4096;
        let exception_context = expect_exception(CauseException::TLBL, -4i64 as u64, || {
            unsafe {
                ((fault_address - 20) as *mut u32).write_volatile(Assembler::make_addiu(
                    GPR::V0,
                    GPR::V0,
                    1,
                ));
                ((fault_address - 16) as *mut u32).write_volatile(Assembler::make_addiu(
                    GPR::V0,
                    GPR::V0,
                    2,
                ));
                ((fault_address - 12) as *mut u32).write_volatile(Assembler::make_addiu(
                    GPR::V0,
                    GPR::V0,
                    4,
                ));
                ((fault_address - 8) as *mut u32).write_volatile(Assembler::make_jr(GPR::A0));
                ((fault_address - 4) as *mut u32).write_volatile(Assembler::make_nop());

                cop0::cache::<1, 0>((fault_address - 32) as usize);
                cop0::cache::<1, 0>((fault_address - 16) as usize);
                cop0::cache::<0, 0>((fault_address - 32) as usize);
                cop0::sync();

                let mut result: u32;
                asm!(
                    ".set noreorder",
                    "addiu $2, $0, 0",
                    "jalr $4, $3",
                    "nop",
                    in("$3") tlb_miss_after_eret_thunk as *const () as usize,
                    in("$9") fault_address,
                    out("$4") _,
                    out("$8") _,
                    lateout("$2") result,
                );

                if result != 6 {
                    return Err("Didn't return correct value. Most likely, ExceptPC during TLB exception was wrong");
                };
            }

            Ok(())
        })?;
        let expected_context = ((fault_address >> 13) << 4) as u64;
        soft_assert_eq(
            exception_context.k0_exception_vector,
            0xFFFFFFFF_80000180,
            "Exception Vector for TLB exception",
        )?;
        soft_assert_eq(
            exception_context.exceptpc,
            fault_address as u64,
            "ExceptPC during TLB exception",
        )?;
        soft_assert_eq(
            exception_context.badvaddr,
            fault_address as u64,
            "BadVAddr during TLB exception",
        )?;
        soft_assert_eq(
            exception_context.cause,
            Cause::DEFAULT.with_exception(CauseException::TLBL),
            "Cause during TLB exception",
        )?;
        soft_assert_eq(
            exception_context.status,
            0x24000002,
            "Status during TLB exception",
        )?;
        soft_assert_eq(
            exception_context.context.raw_value(),
            expected_context,
            "Context during TLB exception",
        )?;
        soft_assert_eq(
            exception_context.xcontext.raw_value(),
            expected_context,
            "XContext during TLB exception",
        )?;
        Ok(())
    }
}

pub struct ReadNonValid4k {}

impl Test for ReadNonValid4k {
    fn name(&self) -> &str {
        "TLB: Read inside 4k page which isn't valid, expect TLBL"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let f = |address: usize| {
            unsafe { asm!(".set noat", "lw $zero, 0({a})", a = in(reg) address) };
            Ok(())
        };
        test_miss_exception(
            Pagemask::M4K,
            4092,
            false,
            true,
            1,
            CauseException::TLBL,
            true,
            false,
            f,
        )?;
        Ok(())
    }
}

pub struct ReadNonValid4kInDelay {}

impl Test for ReadNonValid4kInDelay {
    fn name(&self) -> &str {
        "TLB: Read inside 4k page which isn't valid from a delay slot, expect TLBL"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        test_miss_exception(
            Pagemask::M4K,
            4092,
            false,
            true,
            3,
            CauseException::TLBL,
            true,
            true,
            |address| {
                let mut result: u32;
                let mut unchanged: u32 = 0x12345678;
                unsafe {
                    asm!("
                    .set noreorder
                    LI $2, 0
                    BEQ $0, $0, 4
                    LWC1 $4, 0($3)
                    ADDIU $2, $2, 1  // BEQ target (but doesn't matter due to exception)
                    ADDIU $2, $2, 2  // Target after exception handler due to skip_instructions
                ", out("$2") result, in("$3") address, inout("$4") unchanged);
                }

                soft_assert_eq(result, 2, "Exception handler didn't return at the right location. Most likely the ExceptPC was wrong")?;
                soft_assert_eq(
                    unchanged,
                    0x12345678,
                    "LWC1 shouldn't overwrite target register as it should tlb fault",
                )?;

                Ok(())
            },
        )?;
        Ok(())
    }
}

pub struct StoreNonValid4k {}

impl Test for StoreNonValid4k {
    fn name(&self) -> &str {
        "TLB: Store inside 4k page which isn't valid, expect TLBS"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let f = |address: usize| {
            unsafe { asm!(".set noat", "sw $zero, 0({a})", a = in(reg) address) };
            Ok(())
        };
        test_miss_exception(
            Pagemask::M4K,
            4092,
            false,
            true,
            1,
            CauseException::TLBS,
            true,
            false,
            f,
        )?;
        Ok(())
    }
}

pub struct StoreNonDirty4k {}

impl Test for StoreNonDirty4k {
    fn name(&self) -> &str {
        "TLB: Store inside 4k page which isn't dirty, expect Mod"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let f = |address: usize| {
            unsafe { asm!(".set noat", "sw $zero, 0({a})", a = in(reg) address) };
            Ok(())
        };
        test_miss_exception(
            Pagemask::M4K,
            4092,
            true,
            false,
            1,
            CauseException::Mod,
            true,
            false,
            f,
        )?;
        Ok(())
    }
}

pub struct StoreNonDirtyAndNonValid4k {}

impl Test for StoreNonDirtyAndNonValid4k {
    fn name(&self) -> &str {
        "TLB: Store inside 4k page which isn't dirty and not valid. TLBS wins over Mod"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let f = |address: usize| {
            unsafe { asm!(".set noat", "sw $zero, 0({a})", a = in(reg) address) };
            Ok(())
        };
        test_miss_exception(
            Pagemask::M4K,
            4092,
            false,
            false,
            1,
            CauseException::TLBS,
            true,
            false,
            f,
        )?;
        Ok(())
    }
}

pub struct LWTLBMissTest32 {}

impl Test for LWTLBMissTest32 {
    fn name(&self) -> &str {
        "LW tlb miss test (32 bit)"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        // Load from 0x00000000_00201234 causes TLBL, as upper bits are 0
        unsafe {
            cop0::set_context_64(0);
        }
        unsafe {
            cop0::set_xcontext_64(0);
        }
        let exception_context = expect_exception(CauseException::TLBL, 1, || {
            unsafe {
                asm!("
                    .set noat
                    LUI $2, 0x0020
                    ORI $2, $2, 0x1234
                    LW $0, 0($2)
                ", out("$2") _)
            }

            Ok(())
        })?;

        soft_assert_eq(
            exception_context.k0_exception_vector,
            0xFFFFFFFF_80000000,
            "Exception Vector",
        )?;
        soft_assert_eq(
            exception_context.exceptpc & 0xFFFFFFFF_FF000000,
            0xFFFFFFFF_80000000,
            "ExceptPC",
        )?;
        soft_assert_eq(
            unsafe { *(exception_context.exceptpc as *const u32) },
            0x8C400000,
            "ExceptPC points to wrong instruction",
        )?;
        soft_assert_eq(exception_context.badvaddr, 0x00000000_00201234, "BadVAddr")?;
        soft_assert_eq(exception_context.cause.raw_value(), 0x8, "Cause")?;
        soft_assert_eq(exception_context.status, 0x24000002, "Status")?;
        soft_assert_eq(exception_context.context.raw_value(), 0x1000, "Context")?;
        soft_assert_eq(exception_context.xcontext.raw_value(), 0x1000, "XContext")?;

        Ok(())
    }
}
