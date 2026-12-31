use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::any::Any;
use core::arch::asm;

use crate::tests::soft_asserts::soft_assert_eq;
use crate::tests::{Level, Test};

fn test_div(dividend: u64, divisor: u64) -> (u64, u64) {
    let quotient: u64;
    let remainder: u64;
    unsafe {
        asm!("
            .set noat
            .set noreorder

            MFLO {save_lo}
            MFHI {save_hi}
            DIV $0, $2, $3
            MFLO $2
            MFHI $3
            MTLO {save_lo}
            MTHI {save_hi}

        ", inout("$2") dividend => quotient, inout("$3") divisor => remainder, save_lo = out(reg) _, save_hi = out(reg) _)
    }
    (quotient, remainder)
}

fn test_divu(dividend: u64, divisor: u64) -> (u64, u64) {
    let quotient: u64;
    let remainder: u64;
    unsafe {
        asm!("
            .set noat
            .set noreorder

            MFLO {save_lo}
            MFHI {save_hi}
            DIVU $0, $2, $3
            MFLO $2
            MFHI $3
            MTLO {save_lo}
            MTHI {save_hi}

        ", inout("$2") dividend => quotient, inout("$3") divisor => remainder, save_lo = out(reg) _, save_hi = out(reg) _)
    }
    (quotient, remainder)
}

fn test_ddiv(dividend: u64, divisor: u64) -> (u64, u64) {
    let quotient: u64;
    let remainder: u64;
    unsafe {
        asm!("
            .set noat
            .set noreorder

            MFLO {save_lo}
            MFHI {save_hi}
            DDIV $0, $2, $3
            MFLO $2
            MFHI $3
            MTLO {save_lo}
            MTHI {save_hi}

        ", inout("$2") dividend => quotient, inout("$3") divisor => remainder, save_lo = out(reg) _, save_hi = out(reg) _)
    }
    (quotient, remainder)
}

fn test_ddivu(dividend: u64, divisor: u64) -> (u64, u64) {
    let quotient: u64;
    let remainder: u64;
    unsafe {
        asm!("
            .set noat
            .set noreorder

            MFLO {save_lo}
            MFHI {save_hi}
            DDIVU $0, $2, $3
            MFLO $2
            MFHI $3
            MTLO {save_lo}
            MTHI {save_hi}

        ", inout("$2") dividend => quotient, inout("$3") divisor => remainder, save_lo = out(reg) _, save_hi = out(reg) _)
    }
    (quotient, remainder)
}

pub struct DIV {}

impl Test for DIV {
    fn name(&self) -> &str {
        "DIV"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        vec![
            Box::new((
                0x00000000_01234567u64,
                0u64,
                0xFFFFFFFF_FFFFFFFFu64,
                0x00000000_01234567u64,
            )),
            Box::new((0u64, 0u64, 0xFFFFFFFF_FFFFFFFFu64, 0u64)),
            Box::new((
                0xFFFFFFFF_F1234567u64,
                0u64,
                0x00000000_00000001u64,
                0xFFFFFFFF_F1234567u64,
            )),
            Box::new((
                0xFFFFFFFF_80000000u64,
                0xFFFFFFFF_FFFFFFFFu64,
                0xFFFFFFFF_80000000u64,
                0u64,
            )),
        ]
    }

    fn run(&self, value: &Box<dyn Any>) -> Result<(), String> {
        match (*value).downcast_ref::<(u64, u64, u64, u64)>() {
            Some((dividend, divisor, expected_quotient, expected_remainder)) => {
                let (quotient, remainder) = test_div(*dividend, *divisor);
                soft_assert_eq(quotient, *expected_quotient, "Quotient")?;
                soft_assert_eq(remainder, *expected_remainder, "Remainder")?;
                Ok(())
            }
            _ => Err("Value is not valid".to_string()),
        }
    }
}

/// VR4300 revision 2.2 signed word division does not simply sign-extend the low
/// word of `rt`. The divider uses abs(s32(rs)) and conditionally negates the
/// full 64-bit divisor based on the sign of `rt`'s low word, then sign-extends
/// that to 67 bits. When bits 31 and 63 of `rt` disagree, the 67-bit divisor
/// becomes negative and produces an anomalous quotient.
///
/// See Accu64's instruction-semantics.md, "Signed word division on VR4300
/// revision 2.2". The expected values below follow that carry recurrence.
pub struct DIVVR4300R22Quirk {}

impl Test for DIVVR4300R22Quirk {
    fn name(&self) -> &str {
        "DIV: VR4300 r2.2 divisor sign quirk"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        vec![
            // Agreeing divisor sign bits: ordinary signed word division.
            Box::new((
                0x000000000000000Au64,
                0x0000000000000002u64,
                0x0000000000000005u64,
                0x0000000000000000u64,
            )),
            Box::new((
                0xFFFFFFFFFFFFFFF6u64,
                0x0000000000000002u64,
                0xFFFFFFFFFFFFFFFBu64,
                0x0000000000000000u64,
            )),
            Box::new((
                0x000000000000000Au64,
                0xFFFFFFFFFFFFFFFEu64,
                0xFFFFFFFFFFFFFFFBu64,
                0x0000000000000000u64,
            )),
            Box::new((
                0xFFFFFFFFFFFFFFF6u64,
                0xFFFFFFFFFFFFFFFEu64,
                0x0000000000000005u64,
                0x0000000000000000u64,
            )),
            Box::new((
                0x000000000000000Au64,
                0xFFFFFFFF80000002u64,
                0x0000000000000000u64,
                0x000000000000000Au64,
            )),
            Box::new((
                0xFFFFFFFFFFFFFFF6u64,
                0xFFFFFFFF80000002u64,
                0x0000000000000000u64,
                0xFFFFFFFFFFFFFFF6u64,
            )),
            // rt = 0x00000000C0000000: bit 31 set, bit 63 clear.
            Box::new((
                0x0000000000000007u64,
                0x00000000C0000000u64,
                0xFFFFFFFFAAAAAAABu64,
                0xFFFFFFFFC0000007u64,
            )),
            Box::new((
                0x000000000000000Au64,
                0x00000000C0000000u64,
                0xFFFFFFFFAAAAAAABu64,
                0xFFFFFFFFC000000Au64,
            )),
            Box::new((
                0x0000000000000064u64,
                0x00000000C0000000u64,
                0xFFFFFFFFAAAAAAABu64,
                0xFFFFFFFFC0000064u64,
            )),
            Box::new((
                0x0000000012345678u64,
                0x00000000C0000000u64,
                0xFFFFFFFFAAAAAAABu64,
                0xFFFFFFFFD2345678u64,
            )),
            Box::new((
                0x000000007FFFFFFFu64,
                0x00000000C0000000u64,
                0xFFFFFFFFAAAAAAABu64,
                0x000000003FFFFFFFu64,
            )),
            Box::new((
                0xFFFFFFFFFFFFFFFFu64,
                0x00000000C0000000u64,
                0x0000000055555555u64,
                0x000000003FFFFFFFu64,
            )),
            Box::new((
                0xFFFFFFFFFFFFFFF6u64,
                0x00000000C0000000u64,
                0x0000000055555555u64,
                0x000000003FFFFFF6u64,
            )),
            Box::new((
                0xFFFFFFFF80000000u64,
                0x00000000C0000000u64,
                0x0000000055555555u64,
                0xFFFFFFFFC0000000u64,
            )),
            // rt = 0x00000000FFFFFFFE: bit 31 set, bit 63 clear.
            Box::new((
                0x0000000000000000u64,
                0x00000000FFFFFFFEu64,
                0xFFFFFFFFAAAAAAABu64,
                0x0000000055555556u64,
            )),
            Box::new((
                0x0000000000000001u64,
                0x00000000FFFFFFFEu64,
                0xFFFFFFFFAAAAAAABu64,
                0x0000000055555557u64,
            )),
            Box::new((
                0x0000000000000002u64,
                0x00000000FFFFFFFEu64,
                0xFFFFFFFFAAAAAAABu64,
                0x0000000055555558u64,
            )),
            Box::new((
                0x0000000000000003u64,
                0x00000000FFFFFFFEu64,
                0xFFFFFFFFAAAAAAABu64,
                0x0000000055555559u64,
            )),
            Box::new((
                0x0000000000000007u64,
                0x00000000FFFFFFFEu64,
                0xFFFFFFFFAAAAAAABu64,
                0x000000005555555Du64,
            )),
            Box::new((
                0x000000000000000Au64,
                0x00000000FFFFFFFEu64,
                0xFFFFFFFFAAAAAAABu64,
                0x0000000055555560u64,
            )),
            Box::new((
                0x0000000000000064u64,
                0x00000000FFFFFFFEu64,
                0xFFFFFFFFAAAAAAABu64,
                0x00000000555555BAu64,
            )),
            Box::new((
                0x0000000012345678u64,
                0x00000000FFFFFFFEu64,
                0xFFFFFFFFAAAAAAABu64,
                0x000000006789ABCEu64,
            )),
            Box::new((
                0x000000007FFFFFFFu64,
                0x00000000FFFFFFFEu64,
                0xFFFFFFFFAAAAAAABu64,
                0xFFFFFFFFD5555555u64,
            )),
            Box::new((
                0xFFFFFFFFFFFFFFFFu64,
                0x00000000FFFFFFFEu64,
                0x0000000055555555u64,
                0xFFFFFFFFAAAAAAA9u64,
            )),
            Box::new((
                0xFFFFFFFFFFFFFFF6u64,
                0x00000000FFFFFFFEu64,
                0x0000000055555555u64,
                0xFFFFFFFFAAAAAAA0u64,
            )),
            Box::new((
                0xFFFFFFFF80000000u64,
                0x00000000FFFFFFFEu64,
                0x0000000055555555u64,
                0x000000002AAAAAAAu64,
            )),
            // Opposite disagreement: rt low word positive, high word negative
            // (rt = 0xFFFFFFFF00000002 or 0xFFFFFFFF00000003).
            Box::new((
                0x000000000000000Au64,
                0xFFFFFFFF00000002u64,
                0x0000000055555555u64,
                0x0000000055555560u64,
            )),
            Box::new((
                0xFFFFFFFFFFFFFFF6u64,
                0xFFFFFFFF00000002u64,
                0xFFFFFFFFAAAAAAABu64,
                0xFFFFFFFFAAAAAAA0u64,
            )),
            Box::new((
                0x0000000007FFFFFFu64,
                0xFFFFFFFF00000002u64,
                0x0000000055555555u64,
                0x000000005D555555u64,
            )),
            Box::new((
                0x000000000000000Au64,
                0xFFFFFFFF00000003u64,
                0x0000000055555555u64,
                0x000000000000000Bu64,
            )),
            Box::new((
                0x0000000000000000u64,
                0xFFFFFFFF00000002u64,
                0x0000000055555555u64,
                0x0000000055555556u64,
            )),
            // rt = 0x0000000080000002: bit 31 set, bit 63 clear.
            Box::new((
                0x0000000000000001u64,
                0x0000000080000002u64,
                0xFFFFFFFFAAAAAAABu64,
                0x000000002AAAAAABu64,
            )),
            // Upper dividend bits are ignored by word division.
            Box::new((
                0x0000000A0000000Au64,
                0x0000000000000002u64,
                0x0000000000000005u64,
                0x0000000000000000u64,
            )),
        ]
    }

    fn run(&self, value: &Box<dyn Any>) -> Result<(), String> {
        match (*value).downcast_ref::<(u64, u64, u64, u64)>() {
            Some((dividend, divisor, expected_quotient, expected_remainder)) => {
                let (quotient, remainder) = test_div(*dividend, *divisor);
                soft_assert_eq(quotient, *expected_quotient, "Quotient")?;
                soft_assert_eq(remainder, *expected_remainder, "Remainder")?;
                Ok(())
            }
            _ => Err("Value is not valid".to_string()),
        }
    }
}

pub struct DIVU {}

impl Test for DIVU {
    fn name(&self) -> &str {
        "DIVU"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        vec![
            Box::new((
                0x00000000_01234567u64,
                0u64,
                0xFFFFFFFF_FFFFFFFFu64,
                0x00000000_01234567u64,
            )),
            Box::new((0u64, 0u64, 0xFFFFFFFF_FFFFFFFFu64, 0u64)),
            Box::new((
                0xFFFFFFFF_F1234567u64,
                0u64,
                0xFFFFFFFF_FFFFFFFFu64,
                0xFFFFFFFF_F1234567u64,
            )),
        ]
    }

    fn run(&self, value: &Box<dyn Any>) -> Result<(), String> {
        match (*value).downcast_ref::<(u64, u64, u64, u64)>() {
            Some((dividend, divisor, expected_quotient, expected_remainder)) => {
                let (quotient, remainder) = test_divu(*dividend, *divisor);
                soft_assert_eq(quotient, *expected_quotient, "Quotient")?;
                soft_assert_eq(remainder, *expected_remainder, "Remainder")?;
                Ok(())
            }
            _ => Err("Value is not valid".to_string()),
        }
    }
}

pub struct DDIV {}

impl Test for DDIV {
    fn name(&self) -> &str {
        "DDIV"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        vec![
            Box::new((
                0x01234567_89ABCDEFu64,
                0u64,
                0xFFFFFFFF_FFFFFFFFu64,
                0x01234567_89ABCDEFu64,
            )),
            Box::new((0u64, 0u64, 0xFFFFFFFF_FFFFFFFFu64, 0u64)),
            Box::new((
                0xF1234567_89ABCDEFu64,
                0u64,
                0x00000000_00000001u64,
                0xF1234567_89ABCDEFu64,
            )),
            Box::new((
                0x80000000_00000000u64,
                0xFFFFFFFF_FFFFFFFFu64,
                0x80000000_00000000u64,
                0u64,
            )),
        ]
    }

    fn run(&self, value: &Box<dyn Any>) -> Result<(), String> {
        match (*value).downcast_ref::<(u64, u64, u64, u64)>() {
            Some((dividend, divisor, expected_quotient, expected_remainder)) => {
                let (quotient, remainder) = test_ddiv(*dividend, *divisor);
                soft_assert_eq(quotient, *expected_quotient, "Quotient")?;
                soft_assert_eq(remainder, *expected_remainder, "Remainder")?;
                Ok(())
            }
            _ => Err("Value is not valid".to_string()),
        }
    }
}

pub struct DDIVU {}

impl Test for DDIVU {
    fn name(&self) -> &str {
        "DDIVU"
    }

    fn level(&self) -> Level {
        Level::BasicFunctionality
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        vec![
            Box::new((
                0x01234567_89ABCDEFu64,
                0u64,
                0xFFFFFFFF_FFFFFFFFu64,
                0x01234567_89ABCDEFu64,
            )),
            Box::new((0u64, 0u64, 0xFFFFFFFF_FFFFFFFFu64, 0u64)),
            Box::new((
                0xF1234567_89ABCDEFu64,
                0u64,
                0xFFFFFFFF_FFFFFFFFu64,
                0xF1234567_89ABCDEFu64,
            )),
        ]
    }

    fn run(&self, value: &Box<dyn Any>) -> Result<(), String> {
        match (*value).downcast_ref::<(u64, u64, u64, u64)>() {
            Some((dividend, divisor, expected_quotient, expected_remainder)) => {
                let (quotient, remainder) = test_ddivu(*dividend, *divisor);
                soft_assert_eq(quotient, *expected_quotient, "Quotient")?;
                soft_assert_eq(remainder, *expected_remainder, "Remainder")?;
                Ok(())
            }
            _ => Err("Value is not valid".to_string()),
        }
    }
}
