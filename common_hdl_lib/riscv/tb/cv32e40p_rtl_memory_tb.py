import cocotb
from cocotb.handle import Immediate
from cocotb.triggers import Timer

RESET_CYCLES = 10
MAX_CYCLES = 600_000
EXPECTED_SIGNATURE = 100_000


async def half_cycle(dut, level: int) -> None:
    dut.clk_i.set(Immediate(level))
    await Timer(1, unit="ns")


@cocotb.test()
async def test_cv32e40p_rtl_memory(dut) -> None:
    dut.rst_ni.set(Immediate(0))
    await half_cycle(dut, 0)
    for _ in range(RESET_CYCLES):
        await half_cycle(dut, 1)
        await half_cycle(dut, 0)

    dut.rst_ni.set(Immediate(1))
    for cycle in range(1, MAX_CYCLES + 1):
        await half_cycle(dut, 1)
        if int(dut.done_o.value):
            assert int(dut.signature_o.value) == EXPECTED_SIGNATURE
            dut._log.info("passed CV32E40P RTL-memory benchmark in %d cycles", cycle)
            return
        await half_cycle(dut, 0)

    raise AssertionError(f"CV32E40P did not finish within {MAX_CYCLES} cycles")
