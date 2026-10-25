use std::{collections::VecDeque, error::Error};

use axi4s_skid_buffer_rs_dut::Dut;

const NUM_TRANSACTIONS: usize = 1_000;
const MAX_PACKET_SIZE: usize = 64;
const AXI_BYTES: usize = 8;
const RESET_CYCLES: usize = 10;
const TIMEOUT_CYCLES: usize = 1_000_000;
const STALL_PERCENTAGES: [u64; 3] = [0, 10, 95];

type Packet = Vec<u8>;
type TestResult<T = ()> = Result<T, Box<dyn Error>>;

#[derive(Clone, Copy, Default)]
struct MasterDrive {
    data: u64,
    valid: bool,
    last: bool,
    keep: u8,
}

struct Random(u64);

impl Random {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }

    fn passes_stall(&mut self, stall_percentage: u64) -> bool {
        self.next() % 100 >= stall_percentage
    }
}

struct Axi4sDriver {
    packets: Vec<Packet>,
    packet_index: usize,
    byte_offset: usize,
    packet_announced: bool,
    valid: bool,
    stall_percentage: u64,
    random: Random,
}

impl Axi4sDriver {
    fn new(packets: Vec<Packet>, stall_percentage: u64, seed: u64) -> Self {
        Self {
            packets,
            packet_index: 0,
            byte_offset: 0,
            packet_announced: false,
            valid: false,
            stall_percentage,
            random: Random::new(seed),
        }
    }

    fn drive(&mut self, dut: &mut Dut, expected: &mut VecDeque<Packet>) {
        if !self.packet_announced {
            if let Some(packet) = self.packets.get(self.packet_index) {
                expected.push_back(packet.clone());
                self.packet_announced = true;
            }
        }

        let drive = self.next_drive();
        dut.m_tdata_i.drive(drive.data);
        dut.m_tvalid_i.drive(drive.valid as u8);
        dut.m_tlast_i.drive(drive.last as u8);
        dut.m_tkeep_i.drive(drive.keep);
    }

    fn sample(&mut self, dut: &Dut) {
        self.accept_if_ready(self.valid && dut.m_tready_o.sample() != 0);
    }

    fn completed(&self) -> bool {
        self.packet_index == self.packets.len()
    }

    fn next_drive(&mut self) -> MasterDrive {
        let Some(packet) = self.packets.get(self.packet_index) else {
            return MasterDrive::default();
        };
        let chunk = &packet[self.byte_offset..packet.len().min(self.byte_offset + AXI_BYTES)];
        let mut bytes = [0; AXI_BYTES];
        bytes[..chunk.len()].copy_from_slice(chunk);
        if !self.valid {
            self.valid = self.random.passes_stall(self.stall_percentage);
        }
        MasterDrive {
            data: u64::from_le_bytes(bytes),
            valid: self.valid,
            last: self.byte_offset + AXI_BYTES >= packet.len(),
            keep: ((1_u16 << chunk.len()) - 1) as u8,
        }
    }

    fn accept_if_ready(&mut self, handshake: bool) {
        if !handshake {
            return;
        }
        self.valid = false;
        self.byte_offset += AXI_BYTES;
        if self.byte_offset >= self.packets[self.packet_index].len() {
            self.packet_index += 1;
            self.byte_offset = 0;
            self.packet_announced = false;
        }
    }
}

struct Axi4sMonitor {
    packet: Packet,
    received_packets: usize,
    ready: bool,
    stall_percentage: u64,
    random: Random,
}

impl Axi4sMonitor {
    fn new(stall_percentage: u64, seed: u64) -> Self {
        Self {
            packet: Packet::new(),
            received_packets: 0,
            ready: false,
            stall_percentage,
            random: Random::new(seed),
        }
    }

    fn drive(&mut self, dut: &mut Dut) {
        self.ready = self.random.passes_stall(self.stall_percentage);
        dut.s_tready_i.drive(self.ready as u8);
    }

    fn sample(&mut self, dut: &Dut, actual: &mut VecDeque<Packet>) {
        if self.received_packets == NUM_TRANSACTIONS || dut.s_tvalid_o.sample() == 0 || !self.ready
        {
            return;
        }

        let data = dut.s_tdata_o.sample().to_le_bytes();
        let keep = dut.s_tkeep_o.sample();
        for (index, byte) in data.into_iter().enumerate() {
            if keep & (1 << index) != 0 {
                self.packet.push(byte);
            }
        }
        if dut.s_tlast_o.sample() != 0 {
            actual.push_back(std::mem::take(&mut self.packet));
            self.received_packets += 1;
        }
    }
}

#[derive(Default)]
struct Scoreboard {
    compared: usize,
    first_mismatch: Option<String>,
}

impl Scoreboard {
    fn sample(&mut self, expected: &mut VecDeque<Packet>, actual: &mut VecDeque<Packet>) {
        while !expected.is_empty() && !actual.is_empty() {
            let expected = expected.pop_front().unwrap();
            let actual = actual.pop_front().unwrap();
            if actual != expected && self.first_mismatch.is_none() {
                self.first_mismatch = Some(format!(
                    "transaction {} differed: expected {expected:02x?}, got {actual:02x?}",
                    self.compared
                ));
            }
            self.compared += 1;
        }
    }

    fn completed(&self) -> bool {
        self.compared == NUM_TRANSACTIONS
    }

    fn finish(self) -> TestResult {
        match self.first_mismatch {
            Some(error) => Err(error.into()),
            None => Ok(()),
        }
    }
}

struct SimulationAgents {
    driver: Axi4sDriver,
    monitor: Axi4sMonitor,
    scoreboard: Scoreboard,
    expected: VecDeque<Packet>,
    actual: VecDeque<Packet>,
}

impl SimulationAgents {
    fn new(driver: Axi4sDriver, monitor: Axi4sMonitor) -> Self {
        Self {
            driver,
            monitor,
            scoreboard: Scoreboard::default(),
            expected: VecDeque::new(),
            actual: VecDeque::new(),
        }
    }

    fn drive(&mut self, dut: &mut Dut) {
        self.driver.drive(dut, &mut self.expected);
        self.monitor.drive(dut);
    }

    fn sample(&mut self, dut: &Dut) {
        self.driver.sample(dut);
        self.monitor.sample(dut, &mut self.actual);
        self.scoreboard.sample(&mut self.expected, &mut self.actual);
    }

    fn completed(&self) -> bool {
        self.driver.completed() && self.scoreboard.completed()
    }

    fn finish(self) -> TestResult {
        self.scoreboard.finish()
    }
}

struct TestEnvironment {
    dut: Dut,
    agents: SimulationAgents,
}

impl TestEnvironment {
    fn new(master_stall: u64, slave_stall: u64, seed: u64) -> Self {
        let driver = Axi4sDriver::new(random_packets(seed), master_stall, seed ^ 0x1234);
        let monitor = Axi4sMonitor::new(slave_stall, seed ^ 0x5678);
        Self {
            dut: Dut::new(),
            agents: SimulationAgents::new(driver, monitor),
        }
    }

    fn run(mut self) -> TestResult<usize> {
        reset(&mut self.dut);
        for cycle in 1..=TIMEOUT_CYCLES {
            self.agents.drive(&mut self.dut);
            self.dut.eval();
            self.agents.sample(&self.dut);
            tick(&mut self.dut);

            if self.agents.completed() {
                self.agents.finish()?;
                return Ok(cycle);
            }
        }
        Err("test timed out".into())
    }
}

fn random_packets(seed: u64) -> Vec<Packet> {
    let mut random = Random::new(seed);
    (0..NUM_TRANSACTIONS)
        .map(|_| {
            let length = (random.next() as usize % MAX_PACKET_SIZE) + 1;
            (0..length).map(|_| random.next() as u8).collect()
        })
        .collect()
}

fn reset(dut: &mut Dut) {
    dut.m_tvalid_i.drive(0);
    dut.s_tready_i.drive(0);
    dut.rst_i.drive(1);
    for _ in 0..RESET_CYCLES {
        tick(dut);
    }
    dut.rst_i.drive(0);
    tick(dut);
}

fn tick(dut: &mut Dut) {
    dut.clk_i.drive(1);
    dut.eval();
    dut.clk_i.drive(0);
    dut.eval();
}

fn base_seed() -> TestResult<u64> {
    match std::env::var("TB_SEED") {
        Ok(seed) => Ok(seed.parse()?),
        Err(std::env::VarError::NotPresent) => Ok(0x5eed_0000),
        Err(error) => Err(error.into()),
    }
}

fn main() -> TestResult {
    let base_seed = base_seed()?;
    let mut total_cycles = 0;
    for (master_index, master_stall) in STALL_PERCENTAGES.into_iter().enumerate() {
        for (slave_index, slave_stall) in STALL_PERCENTAGES.into_iter().enumerate() {
            let seed = base_seed ^ ((master_index as u64) << 8) ^ slave_index as u64;
            total_cycles += TestEnvironment::new(master_stall, slave_stall, seed).run()?;
            println!(
                "passed 1,000 packets with master stall {master_stall}% and slave stall {slave_stall}%"
            );
        }
    }
    println!("passed 9,000 packets in {total_cycles} simulated cycles");
    Ok(())
}
