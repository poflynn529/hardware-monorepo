use crate::common::LogicLevel;
use verilator_ports::Input;

pub struct ClockDriver<Clock> {
    pub(crate) id: Clock,
    port: Input<u8>,
    half_period: usize,
    pub(crate) next_toggle: usize,
    pub(crate) level: LogicLevel,
}

impl<Clock> ClockDriver<Clock> {
    pub fn new(id: Clock, port: Input<u8>, half_period: usize, phase: usize) -> Self {
        assert!(half_period > 0);
        Self {
            id,
            port,
            half_period,
            next_toggle: phase + half_period,
            level: LogicLevel::Low,
        }
    }

    pub(crate) fn init(&mut self) {
        self.port.drive(self.level.into());
    }

    pub(crate) fn toggle(&mut self) {
        self.level = !self.level;
        self.port.drive(self.level.into());
        self.next_toggle += self.half_period;
    }
}
