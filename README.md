# hardware-monorepo

My personal repository for hardware related projects. I mostly use this for playing around with new tools and quick evaluations.

## Setup

### Dependancies

- [Verilator](https://verilator.org/guide/latest/install.html)
- [Surfer](https://surfer-project.org/)
- [Buck2](https://buck2.build/)

## Running Simulations

```bash
# Build and run the AXI4S skid buffer testbench:
buck2 build //common_hdl_lib/axi/tb:axi4s_skid_buffer_tb

# View the dump.fst output file:
surfer dump.fst
```
