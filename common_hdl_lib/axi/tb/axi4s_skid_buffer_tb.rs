use axi4s_skid_buffer_rs_dut::{Dut, Input, Output};
use rand::RngExt;
use simulation::{
    init_random, low_bit_mask, with_random, ClockDriver, Driver, DriverProtocol, Environment,
    InOrderScoreboard, LogicLevel, Monitor, MonitorProtocol, ResetDriver, SimulationResult,
};

const NUM_TRANSACTIONS: usize = 1_000;
const MAX_PACKET_SIZE: usize = 64;
const AXI_BYTE_WIDTH: usize = 8;
const RESET_CYCLES: usize = 10;
const STALL_PERCENTAGES: [u32; 3] = [0, 10, 95];

type Packet = Vec<u8>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Clock {
    Main,
}

struct Axi4sSourcePort {
    data: Input<u64>,
    valid: Input<u8>,
    ready: Output<u8>,
    last: Input<u8>,
    keep: Input<u8>,
}

struct Axi4sDriverProtocol {
    port: Axi4sSourcePort,
    byte_offset: usize,
    valid: bool,
    last: bool,
    stall_percentage: u32,
}

impl Axi4sDriverProtocol {
    fn new(port: Axi4sSourcePort, stall_percentage: u32) -> Self {
        assert!(stall_percentage <= 100);
        Self {
            port,
            byte_offset: 0,
            valid: false,
            last: false,
            stall_percentage,
        }
    }
}

impl DriverProtocol for Axi4sDriverProtocol {
    type Transaction = Packet;

    fn drive_idle(&mut self) {
        self.port.data.drive(with_random(|random| random.random()));
        self.port.valid.drive(false as u8);
        self.port.last.drive(false as u8);
        self.port.keep.drive(0);
    }
    fn drive(&mut self, packet: &Packet) {
        let end = packet.len().min(self.byte_offset + AXI_BYTE_WIDTH);
        let chunk = &packet[self.byte_offset..end];
        let mut bytes = [0; AXI_BYTE_WIDTH];
        bytes[..chunk.len()].copy_from_slice(chunk);
        if !self.valid {
            self.valid =
                with_random(|random| random.random_ratio(100 - self.stall_percentage, 100));
        }

        self.port.data.drive(u64::from_le_bytes(bytes));
        self.port.valid.drive(self.valid as u8);
        self.last = end == packet.len();
        self.port.last.drive(self.last as u8);
        self.port.keep.drive(low_bit_mask::<u8>(chunk.len()));
    }

    fn sample(&mut self) -> bool {
        if !self.valid || self.port.ready.sample() == 0 {
            return false;
        }
        self.valid = false;
        if self.last {
            self.byte_offset = 0;
        } else {
            self.byte_offset += AXI_BYTE_WIDTH;
        }
        self.last
    }
}

struct Axi4sSinkPort {
    data: Output<u64>,
    valid: Output<u8>,
    ready: Input<u8>,
    last: Output<u8>,
    keep: Output<u8>,
}

struct Axi4sMonitor {
    port: Axi4sSinkPort,
    packet: Packet,
    ready: bool,
    stall_percentage: u32,
}

impl Axi4sMonitor {
    fn new(port: Axi4sSinkPort, stall_percentage: u32) -> Self {
        assert!(stall_percentage <= 100);
        Self {
            port,
            packet: Packet::new(),
            ready: false,
            stall_percentage,
        }
    }
}

impl MonitorProtocol for Axi4sMonitor {
    type Transaction = Packet;

    fn drive(&mut self) {
        self.ready = with_random(|random| random.random_ratio(100 - self.stall_percentage, 100));
        self.port.ready.drive(self.ready as u8);
    }

    fn sample(&mut self) -> Option<Packet> {
        if self.port.valid.sample() == 0 || !self.ready {
            return None;
        }

        let data = self.port.data.sample().to_le_bytes();
        let keep = self.port.keep.sample();
        for (index, byte) in data.into_iter().enumerate() {
            if keep & (1 << index) != 0 {
                self.packet.push(byte);
            }
        }
        (self.port.last.sample() != 0).then(|| std::mem::take(&mut self.packet))
    }
}

fn random_packets() -> Vec<Packet> {
    with_random(|random| {
        (0..NUM_TRANSACTIONS)
            .map(|_| {
                let length = random.random_range(1..=MAX_PACKET_SIZE);
                let mut packet = vec![0; length];
                random.fill(&mut packet);
                packet
            })
            .collect()
    })
}

fn run_test(master_stall: u32, slave_stall: u32) -> SimulationResult<usize> {
    let packets = random_packets();
    let Dut { model, ports } = Dut::new();
    let clock = Clock::Main;

    let protocol = Axi4sDriverProtocol::new(
        Axi4sSourcePort {
            data: ports.m_tdata_i,
            valid: ports.m_tvalid_i,
            ready: ports.m_tready_o,
            last: ports.m_tlast_i,
            keep: ports.m_tkeep_i,
        },
        master_stall,
    );
    let driver = Driver::new(protocol, packets);
    let monitor = Monitor::new(Axi4sMonitor::new(
        Axi4sSinkPort {
            data: ports.s_tdata_o,
            valid: ports.s_tvalid_o,
            ready: ports.s_tready_i,
            last: ports.s_tlast_o,
            keep: ports.s_tkeep_o,
        },
        slave_stall,
    ));

    let environment = Environment::new(
        model,
        vec![ClockDriver::new(clock, ports.clk_i, 1, 0)],
        vec![(
            ResetDriver::new(ports.rst_i, LogicLevel::High, RESET_CYCLES, 1),
            clock,
        )],
        vec![(driver, clock)],
        vec![(monitor, clock)],
        InOrderScoreboard::new(NUM_TRANSACTIONS),
    );
    if std::env::var_os("TB_EVENT_DRIVEN").is_some() {
        environment.run_event_driven()
    } else {
        environment.run()
    }
}

fn main() -> SimulationResult {
    init_random()?;
    let mut total_cycles = 0;
    for master_stall in STALL_PERCENTAGES {
        for slave_stall in STALL_PERCENTAGES {
            total_cycles += run_test(master_stall, slave_stall)?;
            println!(
                "passed 1,000 packets with master stall {master_stall}% and slave stall {slave_stall}%"
            );
        }
    }
    println!("passed 9,000 packets in {total_cycles} simulated cycles");
    Ok(())
}
