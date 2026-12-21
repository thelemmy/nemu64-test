use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::any::Any;
use core::arch::asm;

use crate::tests::soft_asserts::soft_assert_eq;
use crate::tests::{Level, Test};

macro_rules! jump_delay_matrix_test {
    ($name:ident, $display:expr, $outer:literal, $inner:literal) => {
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
                let mut result: u32;
                unsafe {
                    asm!(concat!(
                        ".set noat\n",
                        ".set noreorder\n",
                        "\n",
                        "DADDIU $25, $31, 0\n",
                        "LUI $3, 0\n",
                        "JAL 0f\n",
                        "NOP\n",
                        "0: DADDIU $2, $31, 28\n",
                        "DADDIU $4, $31, 36\n",
                        $outer, "\n",
                        $inner, "\n",
                        "NOP\n",
                        "ORI $3, $3, 2\n",
                        "ORI $3, $3, 4\n",
                        "1: ORI $3, $3, 1\n",
                        "ORI $3, $3, 8\n",
                        "2: ORI $3, $3, 16\n",
                        "DADDIU $31, $25, 0\n",
                    ), out("$2") _, out("$3") result, out("$4") _, out("$5") _, out("$6") _, out("$25") _)
                }

                soft_assert_eq(
                    result,
                    17,
                    concat!(
                        $display,
                        ": inner jump should execute the outer target as its delay slot, then take over"
                    ),
                )?;

                Ok(())
            }
        }
    };
}

jump_delay_matrix_test!(
    JALWithinDelayOfJ,
    "JAL: Within delay slot of J, with distinguishable targets",
    "J 1f",
    "JAL 2f"
);
jump_delay_matrix_test!(
    JRWithinDelayOfJ,
    "JR: Within delay slot of J, with distinguishable targets",
    "J 1f",
    "JR $4"
);
jump_delay_matrix_test!(
    JALRWithinDelayOfJ,
    "JALR: Within delay slot of J, with distinguishable targets",
    "J 1f",
    "JALR $6, $4"
);

jump_delay_matrix_test!(
    JALWithinDelayOfJAL,
    "JAL: Within delay slot of JAL, with distinguishable targets",
    "JAL 1f",
    "JAL 2f"
);
jump_delay_matrix_test!(
    JRWithinDelayOfJAL,
    "JR: Within delay slot of JAL, with distinguishable targets",
    "JAL 1f",
    "JR $4"
);
jump_delay_matrix_test!(
    JALRWithinDelayOfJAL,
    "JALR: Within delay slot of JAL, with distinguishable targets",
    "JAL 1f",
    "JALR $6, $4"
);

jump_delay_matrix_test!(
    JALWithinDelayOfJR,
    "JAL: Within delay slot of JR, with distinguishable targets",
    "JR $2",
    "JAL 2f"
);
jump_delay_matrix_test!(
    JRWithinDelayOfJR,
    "JR: Within delay slot of JR, with distinguishable targets",
    "JR $2",
    "JR $4"
);
jump_delay_matrix_test!(
    JALRWithinDelayOfJR,
    "JALR: Within delay slot of JR, with distinguishable targets",
    "JR $2",
    "JALR $6, $4"
);

jump_delay_matrix_test!(
    JALWithinDelayOfJALRDistinguishable,
    "JAL: Within delay slot of JALR, with distinguishable targets",
    "JALR $5, $2",
    "JAL 2f"
);
jump_delay_matrix_test!(
    JRWithinDelayOfJALRDistinguishable,
    "JR: Within delay slot of JALR, with distinguishable targets",
    "JALR $5, $2",
    "JR $4"
);
jump_delay_matrix_test!(
    JALRWithinDelayOfJALRDistinguishable,
    "JALR: Within delay slot of JALR, with distinguishable targets",
    "JALR $5, $2",
    "JALR $6, $4"
);
