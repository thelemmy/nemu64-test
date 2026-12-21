use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::any::Any;
use core::arch::{asm, naked_asm};

use crate::cop0::{CauseException, Status};
use crate::exception_handler::{
    clear_exception_return_override, expect_exception, set_exception_return_override,
};
use crate::tests::soft_asserts::soft_assert_eq;
use crate::tests::{Level, Test};

#[unsafe(naked)]
extern "C" fn resume_at_known_label_stub() {
    naked_asm!(".set noat", ".set noreorder", "jr $8", "nop");
}

macro_rules! delay_slot_exception_test {
    ($name:ident, $display:expr, $outer:literal, $inner:literal, $trap:literal, $exception:expr, $check_ra:expr) => {
        pub struct $name {}

        impl Test for $name {
            fn name(&self) -> &str {
                $display
            }

            fn level(&self) -> Level {
                Level::Weird
            }

            fn values(&self) -> Vec<Box<dyn Any>> {
                Vec::new()
            }

            fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
                let resume_stub_address = resume_at_known_label_stub as *const () as u32
                    as i32 as i64 as u64;
                let mut result: u32 = 0;
                let exception_result = expect_exception($exception, 0, || {
                    set_exception_return_override(
                        resume_stub_address,
                        Status::DEFAULT.with_exl(true).raw_value(),
                    );
                    unsafe {
                        asm!(concat!(
                            ".set noat\n",
                            ".set noreorder\n",
                            "DADDIU $25, $31, 0\n",
                            "DLA $18, 0f\n",
                            "DLA $19, 1f\n",
                            "DLA $8, 3f\n",
                            "LUI $3, 0x0000\n",
                            "0: ", $outer, "\n",
                            $inner, "\n",
                            "NOP\n",
                            "NOP\n",
                            "NOP\n",
                            "NOP\n",
                            "NOP\n",
                            "NOP\n",
                            "1: ", $trap, "\n",
                            "NOP\n",
                            "2: NOP\n",
                            "3: ORI $3, $3, 1\n",
                            "DADDIU $31, $25, 0\n",
                        ), out("$3") result, out("$8") _, out("$18") _, out("$19") _, out("$25") _)
                    }
                    Ok(())
                });
                clear_exception_return_override();
                let exception_context = exception_result?;

                let outer_address = exception_context.s2;
                let trap_address = exception_context.s3;
                soft_assert_eq(result, 1, "Exception handler should resume at the known label")?;
                soft_assert_eq(
                    trap_address.wrapping_sub(outer_address),
                    32,
                    "Test setup sanity check: trap should be far enough from the jumps",
                )?;
                soft_assert_eq(
                    exception_context.cause.branch_delay(),
                    true,
                    "Cause.BD should be set for a trap in a delay slot",
                )?;
                soft_assert_eq(
                    exception_context.exceptpc,
                    outer_address.wrapping_add(4),
                    "ExceptPC should be the inner jump address (A+4)",
                )?;
                if $check_ra {
                    soft_assert_eq(
                        exception_context.ra,
                        trap_address.wrapping_add(4),
                        "JAL in a delay slot should write outer target + 4 to RA",
                    )?;
                }

                Ok(())
            }
        }
    };
}

delay_slot_exception_test!(
    SyscallInInnerJumpDelaySlotOfJumpDelaySlot,
    "Syscall: In delay slot of inner jump in delay-slot cascade",
    "J 1f",
    "J 2f",
    "SYSCALL 0xF123F",
    CauseException::Sys,
    false
);

delay_slot_exception_test!(
    BreakInInnerJumpDelaySlotOfJumpDelaySlot,
    "Break: In delay slot of inner jump in delay-slot cascade",
    "J 1f",
    "J 2f",
    "BREAK 0x319",
    CauseException::Bp,
    false
);

delay_slot_exception_test!(
    SyscallInInnerJumpDelaySlotOfTakenBEQDelaySlot,
    "Syscall: In delay slot of inner jump in delay-slot cascade with taken BEQ",
    "BEQ $0, $0, 1f",
    "J 2f",
    "SYSCALL 0xF123F",
    CauseException::Sys,
    false
);

delay_slot_exception_test!(
    SyscallInInnerJALDelaySlotOfJDelaySlot,
    "Syscall: In delay slot of JAL in delay-slot cascade",
    "J 1f",
    "JAL 2f",
    "SYSCALL 0xF123F",
    CauseException::Sys,
    true
);
