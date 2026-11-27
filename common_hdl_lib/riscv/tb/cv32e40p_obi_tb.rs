use cv32e40p_obi_rs_dut::Dut;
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
    ports.instr_gnt_i.drive(1);
    ports.data_gnt_i.drive(1);
    model.eval();

    for _ in 0..RESET_CYCLES {
        ports.clk_i.drive(1);
        model.eval();
        ports.clk_i.drive(0);
        model.eval();
    }
    ports.rst_ni.drive(1);
    model.eval();

    let mut instr_response = None;
    let mut data_response = None;
    let mut signature = None;

    for cycle in 1..=MAX_CYCLES {
        match instr_response {
            Some(data) => {
                ports.instr_rvalid_i.drive(1);
                ports.instr_rdata_i.drive(data);
            }
            None => ports.instr_rvalid_i.drive(0),
        }
        match data_response {
            Some(data) => {
                ports.data_rvalid_i.drive(1);
                ports.data_rdata_i.drive(data);
            }
            None => ports.data_rvalid_i.drive(0),
        }
        model.eval();

        let next_instr_response = (ports.instr_req_o.sample() != 0)
            .then(|| cv32e40p_program::instruction(ports.instr_addr_o.sample()));
        let data_request = (ports.data_req_o.sample() != 0).then(|| {
            (
                ports.data_we_o.sample() != 0,
                ports.data_addr_o.sample(),
                ports.data_wdata_o.sample(),
            )
        });

        ports.clk_i.drive(1);
        model.eval();

        if let Some((write, address, data)) = data_request {
            if write && address == cv32e40p_program::SIGNATURE_ADDRESS {
                signature = Some(data);
            }
            if write && address == cv32e40p_program::EXIT_ADDRESS {
                if signature != Some(cv32e40p_program::EXPECTED_SIGNATURE) {
                    return Err(format!("unexpected signature {signature:?}").into());
                }
                println!("passed CV32E40P testbench-memory benchmark in {cycle} cycles");
                return Ok(());
            }
        }

        instr_response = next_instr_response;
        data_response = data_request.map(|_| 0);
        ports.clk_i.drive(0);
        model.eval();
    }

    Err(format!("CV32E40P did not finish within {MAX_CYCLES} cycles").into())
}
