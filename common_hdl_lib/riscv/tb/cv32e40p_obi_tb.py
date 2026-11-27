import cocotb
from cocotb.handle import Immediate
from cocotb.triggers import Timer

RESET_CYCLES = 10
MAX_CYCLES = 600_000
EXPECTED_SIGNATURE = 100_000
SIGNATURE_ADDRESS = 0x1000
EXIT_ADDRESS = 0x2000

PROGRAM = {
    0x00: 0x000010B7,
    0x04: 0x00018137,
    0x08: 0x6A010113,
    0x0C: 0x00118193,
    0x10: 0xFFF10113,
    0x14: 0xFE011CE3,
    0x18: 0x0030A023,
    0x1C: 0x00002237,
    0x20: 0x00100293,
    0x24: 0x00522023,
}


async def half_cycle(dut, level: int) -> None:
    dut.clk_i.set(Immediate(level))
    await Timer(1, unit="ns")


@cocotb.test()
async def test_cv32e40p_obi_memory(dut) -> None:
    dut.rst_ni.set(Immediate(0))
    dut.instr_gnt_i.set(Immediate(1))
    dut.data_gnt_i.set(Immediate(1))
    dut.instr_rvalid_i.set(Immediate(0))
    dut.data_rvalid_i.set(Immediate(0))
    await half_cycle(dut, 0)
    for _ in range(RESET_CYCLES):
        await half_cycle(dut, 1)
        await half_cycle(dut, 0)

    dut.rst_ni.set(Immediate(1))
    instr_response = None
    data_response = None
    signature = None

    for cycle in range(1, MAX_CYCLES + 1):
        dut.instr_rvalid_i.set(Immediate(instr_response is not None))
        if instr_response is not None:
            dut.instr_rdata_i.set(Immediate(instr_response))
        dut.data_rvalid_i.set(Immediate(data_response is not None))
        if data_response is not None:
            dut.data_rdata_i.set(Immediate(data_response))
        await Timer(1, unit="step")

        next_instr_response = None
        if int(dut.instr_req_o.value):
            next_instr_response = PROGRAM.get(int(dut.instr_addr_o.value), 0x0000006F)

        data_request = None
        if int(dut.data_req_o.value):
            data_request = (
                bool(dut.data_we_o.value),
                int(dut.data_addr_o.value),
                int(dut.data_wdata_o.value),
            )

        await half_cycle(dut, 1)
        if data_request is not None:
            write, address, data = data_request
            if write and address == SIGNATURE_ADDRESS:
                signature = data
            if write and address == EXIT_ADDRESS:
                assert signature == EXPECTED_SIGNATURE
                dut._log.info(
                    "passed CV32E40P testbench-memory benchmark in %d cycles", cycle
                )
                return

        instr_response = next_instr_response
        data_response = 0 if data_request is not None else None
        await half_cycle(dut, 0)

    raise AssertionError(f"CV32E40P did not finish within {MAX_CYCLES} cycles")
