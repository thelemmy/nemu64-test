use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::any::Any;
use core::arch::asm;

use crate::tests::soft_asserts::{soft_assert_eq, soft_assert_neq};
use crate::tests::{Level, Test};

pub struct JWithinDelay {}

impl Test for JWithinDelay {
    fn name(&self) -> &str {
        "J: Within delay slot of another J"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        // A J in a delay slot takes over: the outer J's target executes as the inner J's delay
        // slot, then execution continues from the inner J's target. These targets are laid out
        // sequentially, so this only checks that all four ORIs still execute; see
        // JWithinDelayOfJ for distinguishable targets.
        let mut result: u32;
        unsafe {
            asm!("
                .set noat
                .set noreorder
                LUI $3, 0x0000
                J 1f
                J 2f
                J 4f
                J 8f
                NOP

1:              ORI $3, $3, 1
2:              ORI $3, $3, 2
4:              ORI $3, $3, 4
8:              ORI $3, $3, 8
            ", out("$3") result)
        }

        soft_assert_eq(
            result,
            0xF,
            "J within a delay slot should execute the outer target as its delay slot and continue from the inner target",
        )?;

        Ok(())
    }
}

pub struct JALWithinDelay {}

impl Test for JALWithinDelay {
    fn name(&self) -> &str {
        "JAL: Within delay slot of J"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        // A JAL in a delay slot still takes over, and its link side effect writes the outer
        // target + 4. The targets here are sequential, so result is the same as if the inner
        // JAL were ignored; see JALWithinDelayOfJ for distinguishable targets.
        let mut result: u32;
        let mut ra_was_set: u32;
        unsafe {
            asm!("
                .set noat
                .set noreorder
                DADDIU $25, $31, 0  // Stash RA in $25
                LUI $3, 0x0000      // Clear result

                JAL 0f              // Do a normal JAL to figure out the current PC
                NOP
0:              DADDIU $25, $31, 0  // Stash RA in $25

                J 1f
                JAL 2f
                JAL 4f
                JAL 8f
                NOP
                NOP
                NOP
                NOP
                NOP

1:              ORI $3, $3, 1
                NOP
                NOP
2:              ORI $3, $3, 2
                NOP
                NOP
4:              ORI $3, $3, 4
                NOP
                NOP
8:              ORI $3, $3, 8

                DSUB $4, $31, $25  // Calculate difference between RA and previous RA. If non-0, the JAL in delay set it

                DADDIU $31, $25, 0  // Restore original RA
            ", out("$3") result, out("$4") ra_was_set, out("$25") _)
        }

        soft_assert_eq(
            result,
            0xF,
            "JAL within a delay slot should execute the outer target as its delay slot and continue from the inner target",
        )?;
        soft_assert_eq(
            ra_was_set,
            44,
            "JAL in delay slot writes target address+4 of original jump into delay slot",
        )?;

        Ok(())
    }
}

pub struct JALDelayRAVisibility {}

impl Test for JALDelayRAVisibility {
    fn name(&self) -> &str {
        "JAL: Read RA within delay slot"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        // If the delay slot reads RA, will it see the new or the old value?
        // Answer: The new one
        let mut ra_delay: u32;
        let mut ra_after: u32;
        let mut ra_before: u32;
        unsafe {
            asm!("
                .set noat
                .set noreorder
                DADDIU $25, $31, 0  // Stash RA in $25

                JAL 0f
                ADDIU $2, $31, 0  // delay slot
0:              ADDIU $3, $31, 0  // target

                DADDIU $31, $25, 0  // Restore original RA
            ", out("$2") ra_delay, out("$3") ra_after, out("$25") ra_before)
        }

        soft_assert_neq(ra_after, ra_before, "JAL didn't update RA")?;
        soft_assert_eq(
            ra_delay,
            ra_after,
            "New RA value should be visible within delay slot",
        )?;

        Ok(())
    }
}

pub struct JALWithinDelayOfJALR {}

impl Test for JALWithinDelayOfJALR {
    fn name(&self) -> &str {
        "JAL: Within delay slot of JALR"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        // This one is tricky for recompilers: RA within delay has to set $31 to a value
        // that is not known at compile time
        let mut result: u32;
        let mut original_ra: u32;
        let mut ra_after_jalr: u32;
        let mut ra_after_jal: u32;
        unsafe {
            asm!("
                .set noat
                .set noreorder
                DADDIU $25, $31, 0  // Stash RA in $25
                LUI $3, 0x0000      // Clear result

                JAL 0f              // Do a normal JAL to figure out the current PC
                NOP
0:              DADDIU $25, $31, 0  // Stash RA in $25
                DADDIU $24, $25, 36

                JALR $4, $24
                JAL 2f
                NOP
                NOP
                NOP
                NOP
                NOP

1:              ORI $3, $3, 1
                NOP
                NOP
                NOP
2:              ORI $3, $3, 2
                NOP
                NOP
                NOP

                DADDIU $5, $31, 0

                DADDIU $31, $25, 0  // Restore original RA
            ", out("$3") result, out("$4") ra_after_jalr, out("$5") ra_after_jal, out("$24") _, out("$25") original_ra)
        }

        soft_assert_eq(
            result,
            0x3,
            "JAL within the delay slot of JALR should execute the outer target as its delay slot and jump to the inner target",
        )?;
        soft_assert_eq(
            ra_after_jalr - original_ra,
            16,
            "JALR writes address+4 into delay slot",
        )?;
        soft_assert_eq(
            ra_after_jal - original_ra,
            40,
            "JAL in delay slot writes target address+4 of original jump into delay slot",
        )?;

        Ok(())
    }
}

pub struct JWithinDelayOfNotTakenBranch {}

impl Test for JWithinDelayOfNotTakenBranch {
    fn name(&self) -> &str {
        "J: Within delay slot of not-taken branch"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        // The outer BEQ is not taken. The inner J is in its delay slot and should still
        // redirect execution after its own delay slot. If hardware instead ignores the
        // inner jump, result will be 14 rather than 16.
        let mut result: u32;
        unsafe {
            asm!("
                .set noat
                .set noreorder

                LUI $3, 0x0000
                LUI $4, 0x0001

                BEQ $4, $0, 2f
                J 1f
                NOP
                ORI $3, $3, 2
                ORI $3, $3, 4
2:              ORI $3, $3, 8
                J 3f
                NOP
1:              ORI $3, $3, 16
3:              NOP
            ", out("$3") result, out("$4") _)
        }

        soft_assert_eq(
            result,
            16,
            "J inside the delay slot of a not-taken branch should still jump",
        )?;

        Ok(())
    }
}

pub struct JALWithinDelayOfNotTakenBranch {}

impl Test for JALWithinDelayOfNotTakenBranch {
    fn name(&self) -> &str {
        "JAL: Within delay slot of not-taken branch"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        // Same setup as JWithinDelayOfNotTakenBranch, but using JAL. If the inner JAL
        // survives, it should write RA = the outer branch's fallthrough + 4, i.e. one
        // instruction after the inner JAL's delay slot. If hardware ignores the inner JAL,
        // result will be 14 rather than 16.
        let mut result: u32;
        let mut ra_delta: u32;
        unsafe {
            asm!("
                .set noat
                .set noreorder

                DADDIU $25, $31, 0

                JAL 0f
                NOP
0:              DADDIU $24, $31, 0
                LUI $3, 0x0000
                LUI $4, 0x0001

                BEQ $4, $0, 2f
                JAL 1f
                NOP
                ORI $3, $3, 2
                ORI $3, $3, 4
2:              ORI $3, $3, 8
                J 3f
                NOP
1:              DADDIU $5, $31, 0
                ORI $3, $3, 16
3:              DSUB $5, $5, $24
                DADDIU $31, $25, 0
            ", out("$3") result, out("$4") _, out("$5") ra_delta, out("$24") _, out("$25") _)
        }

        soft_assert_eq(
            result,
            16,
            "JAL inside the delay slot of a not-taken branch should still jump",
        )?;
        soft_assert_eq(
            ra_delta,
            24,
            "JAL inside the delay slot of a not-taken branch should write fallthrough+4 into RA",
        )?;

        Ok(())
    }
}

pub struct JWithinDelayOfTakenLikelyBranch {}

impl Test for JWithinDelayOfTakenLikelyBranch {
    fn name(&self) -> &str {
        "J: Within delay slot of taken branch-likely"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        // The outer BEQL is taken. The inner J is in its delay slot; the outer target
        // executes as the inner jump's delay slot, then the inner jump takes over.
        let mut result: u32;
        unsafe {
            asm!("
                .set noat
                .set noreorder

                LUI $3, 0x0000
                LUI $4, 0x0001

                BEQL $4, $4, 2f
                J 1f
                NOP
                ORI $3, $3, 2
2:              ORI $3, $3, 4
                J 3f
                NOP
1:              ORI $3, $3, 8
3:              NOP
            ", out("$3") result, out("$4") _)
        }

        soft_assert_eq(
            result,
            12,
            "J inside the delay slot of a taken branch-likely should take over after executing the outer target",
        )?;

        Ok(())
    }
}

pub struct JWithinDelayOfNotTakenLikelyBranch {}

impl Test for JWithinDelayOfNotTakenLikelyBranch {
    fn name(&self) -> &str {
        "J: Within delay slot of not-taken branch-likely"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        // The outer BEQL is not taken, so its delay slot—including the inner J—is annulled.
        let mut result: u32;
        unsafe {
            asm!("
                .set noat
                .set noreorder

                LUI $3, 0x0000
                LUI $4, 0x0001

                BEQL $4, $0, 2f
                J 1f
                NOP
                ORI $3, $3, 2
2:              ORI $3, $3, 4
                J 3f
                NOP
1:              ORI $3, $3, 8
3:              NOP
            ", out("$3") result, out("$4") _)
        }

        soft_assert_eq(
            result,
            6,
            "J inside the annulled delay slot of a not-taken branch-likely should not execute",
        )?;

        Ok(())
    }
}

pub struct JALWithinDelayOfTakenLikelyBranch {}

impl Test for JALWithinDelayOfTakenLikelyBranch {
    fn name(&self) -> &str {
        "JAL: Within delay slot of taken branch-likely"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        // The outer BEQL is taken. The JAL target takes over after executing the outer target,
        // and the link register is the outer target + 4.
        let mut result: u32;
        let mut ra_delta: u32;
        unsafe {
            asm!("
                .set noat
                .set noreorder

                DADDIU $25, $31, 0

                JAL 0f
                NOP
0:              DADDIU $24, $31, 0
                LUI $3, 0x0000
                LUI $4, 0x0001

                BEQL $4, $4, 2f
                JAL 1f
                NOP
                ORI $3, $3, 2
2:              DADDIU $5, $31, 0
                ORI $3, $3, 4
                J 3f
                NOP
1:              ORI $3, $3, 8
3:              DSUB $5, $5, $24
                DADDIU $31, $25, 0
            ", out("$3") result, out("$4") _, out("$5") ra_delta, out("$24") _, out("$25") _)
        }

        soft_assert_eq(
            result,
            8,
            "JAL inside the delay slot of a taken branch-likely should take over after executing the outer target",
        )?;
        soft_assert_eq(
            ra_delta,
            32,
            "JAL inside the delay slot of a taken branch-likely should write outer target + 4 into RA",
        )?;

        Ok(())
    }
}

pub struct JWithinDelayOfTakenBranch {}

impl Test for JWithinDelayOfTakenBranch {
    fn name(&self) -> &str {
        "J: Within delay slot of taken branch"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let mut result: u32;
        unsafe {
            asm!("
                .set noat
                .set noreorder

                LUI $3, 0x0000
                LUI $4, 0x0001

                BEQ $4, $4, 2f
                J 1f
                NOP
                ORI $3, $3, 2
2:              ORI $3, $3, 4
                J 3f
                NOP
1:              ORI $3, $3, 8
3:              NOP
            ", out("$3") result, out("$4") _)
        }

        soft_assert_eq(
            result,
            12,
            "J inside the delay slot of a taken branch should take over after executing the outer target",
        )?;

        Ok(())
    }
}

pub struct JALWithinDelayOfTakenBranch {}

impl Test for JALWithinDelayOfTakenBranch {
    fn name(&self) -> &str {
        "JAL: Within delay slot of taken branch"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let mut result: u32;
        let mut ra_delta: u32;
        unsafe {
            asm!("
                .set noat
                .set noreorder

                DADDIU $25, $31, 0

                JAL 0f
                NOP
0:              DADDIU $24, $31, 0
                LUI $3, 0x0000
                LUI $4, 0x0001

                BEQ $4, $4, 2f
                JAL 1f
                NOP
                ORI $3, $3, 2
2:              DADDIU $5, $31, 0
                ORI $3, $3, 4
                J 3f
                NOP
1:              ORI $3, $3, 8
3:              DSUB $5, $5, $24
                DADDIU $31, $25, 0
            ", out("$3") result, out("$4") _, out("$5") ra_delta, out("$24") _, out("$25") _)
        }

        soft_assert_eq(
            result,
            8,
            "JAL inside the delay slot of a taken branch should take over after executing the outer target",
        )?;
        soft_assert_eq(
            ra_delta,
            32,
            "JAL inside the delay slot of a taken branch should write outer target + 4 into RA",
        )?;

        Ok(())
    }
}

pub struct JWithinDelayOfJ {}

impl Test for JWithinDelayOfJ {
    fn name(&self) -> &str {
        "J: Within delay slot of J, with distinguishable targets"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let mut result: u32;
        unsafe {
            asm!("
                .set noat
                .set noreorder

                LUI $3, 0x0000

                J 1f
                J 2f
                NOP
                ORI $3, $3, 4
1:              ORI $3, $3, 1
                ORI $3, $3, 2
                J 3f
                NOP
2:              ORI $3, $3, 8
3:              NOP
            ", out("$3") result)
        }

        soft_assert_eq(
            result,
            9,
            "J inside the delay slot of J should execute the outer target as its delay slot and then take over",
        )?;

        Ok(())
    }
}

pub struct JWithinDelayOfJAL {}

impl Test for JWithinDelayOfJAL {
    fn name(&self) -> &str {
        "J: Within delay slot of JAL, with distinguishable targets"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        let mut result: u32;
        unsafe {
            asm!("
                .set noat
                .set noreorder

                DADDIU $25, $31, 0
                LUI $3, 0x0000

                JAL 1f
                J 2f
                NOP
                ORI $3, $3, 4
1:              ORI $3, $3, 1
                ORI $3, $3, 2
                J 3f
                NOP
2:              ORI $3, $3, 8
3:              DADDIU $31, $25, 0
            ", out("$3") result, out("$25") _)
        }

        soft_assert_eq(
            result,
            9,
            "J inside the delay slot of JAL should execute the outer target as its delay slot and then take over",
        )?;

        Ok(())
    }
}

pub struct JALWithinDelayOfNotTakenLikelyBranch {}

impl Test for JALWithinDelayOfNotTakenLikelyBranch {
    fn name(&self) -> &str {
        "JAL: Within delay slot of not-taken branch-likely"
    }

    fn level(&self) -> Level {
        Level::Weird
    }

    fn values(&self) -> Vec<Box<dyn Any>> {
        Vec::new()
    }

    fn run(&self, _value: &Box<dyn Any>) -> Result<(), String> {
        // The outer BEQL is not taken, so its delay slot is annulled. The JAL must not
        // execute, take over the PC, or update RA.
        let mut result: u32;
        let mut ra_delta: u32;
        unsafe {
            asm!("
                .set noat
                .set noreorder

                DADDIU $25, $31, 0

                JAL 0f
                NOP
0:              DADDIU $24, $31, 0
                LUI $3, 0x0000
                LUI $4, 0x0001

                BEQL $4, $0, 2f
                JAL 1f
                NOP
                ORI $3, $3, 2
2:              DADDIU $5, $31, 0
                ORI $3, $3, 4
                J 3f
                NOP
1:              ORI $3, $3, 8
3:              DSUB $5, $5, $24
                DADDIU $31, $25, 0
            ", out("$3") result, out("$4") _, out("$5") ra_delta, out("$24") _, out("$25") _)
        }

        soft_assert_eq(
            result,
            6,
            "JAL inside the annulled delay slot of a not-taken branch-likely should not execute",
        )?;
        soft_assert_eq(
            ra_delta,
            0,
            "JAL inside the annulled delay slot of a not-taken branch-likely should not modify RA",
        )?;

        Ok(())
    }
}
