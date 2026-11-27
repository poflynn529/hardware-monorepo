use cv32e40p_rtl_memory_rs_dut::Dut;
use std::error::Error;

mod cv32e40p_program;

const RESET_CYCLES: usize = 10;
const MAX_CYCLES: usize = 600_000;

fn main() -> Result<(), Box<dyn Error>> {
    let Dut {
        mut model,
        mut ports,
    } = Dut::new();
    ports.clk_i.drive(0);
    ports.rst_ni.drive(0);
    model.eval();

    for _ in 0..RESET_CYCLES {
        ports.clk_i.drive(1);
        model.eval();
        ports.clk_i.drive(0);
        model.eval();
    }
    ports.rst_ni.drive(1);
    model.eval();

    for cycle in 1..=MAX_CYCLES {
        ports.clk_i.drive(1);
        model.eval();
        if ports.done_o.sample() != 0 {
            let signature = ports.signature_o.sample();
            if signature != cv32e40p_program::EXPECTED_SIGNATURE {
                return Err(format!("expected signature 100000, received {signature}").into());
            }
            println!("passed CV32E40P RTL-memory benchmark in {cycle} cycles");
            return Ok(());
        }
        ports.clk_i.drive(0);
        model.eval();
    }

    Err(format!("CV32E40P did not finish within {MAX_CYCLES} cycles").into())
}
