use axi4s_skid_buffer_rs_dut::Dut;

fn main() {
    let mut dut = Dut::new();

    dut.s_tready_i.drive(1);
    dut.rst_i.drive(1);
    tick(&mut dut);
    tick(&mut dut);
    dut.rst_i.drive(0);

    println!("after reset: input_ready={}", dut.m_tready_o.sample() != 0);

    // Stall the receiver while presenting two beats. The first beat moves
    // into the skid register, leaving the main buffer free for the second.
    dut.s_tready_i.drive(0);
    dut.m_tdata_i.drive(0x1111_2222_3333_4444);
    dut.m_tkeep_i.drive(0xff);
    dut.m_tlast_i.drive(0);
    dut.m_tvalid_i.drive(1);
    tick(&mut dut);
    print_state("accepted first beat while stalled", &dut);

    dut.m_tdata_i.drive(0xaaaa_bbbb_cccc_dddd);
    dut.m_tkeep_i.drive(0xff);
    dut.m_tlast_i.drive(1);
    tick(&mut dut);
    print_state("buffered second beat", &dut);

    // Release backpressure. The two beats appear in order on successive cycles.
    dut.m_tvalid_i.drive(0);
    dut.s_tready_i.drive(1);
    print_state("before consuming first beat", &dut);
    tick(&mut dut);
    print_state("before consuming second beat", &dut);
    tick(&mut dut);
    print_state("empty", &dut);
}

fn tick(dut: &mut Dut) {
    dut.clk_i.drive(1);
    dut.eval();
    dut.clk_i.drive(0);
    dut.eval();
}

fn print_state(label: &str, dut: &Dut) {
    let output = if dut.s_tvalid_o.sample() != 0 {
        format!(
            "data=0x{:016x}, keep=0x{:02x}, last={}",
            dut.s_tdata_o.sample(),
            dut.s_tkeep_o.sample(),
            dut.s_tlast_o.sample() != 0,
        )
    } else {
        "none".to_owned()
    };
    println!(
        "{label}: input_ready={}, output={output}",
        dut.m_tready_o.sample() != 0,
    );
}
