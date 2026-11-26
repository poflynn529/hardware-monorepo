use crate::common::LogicLevel;
use verilator_ports::Input;

enum ResetState {
    Active(usize),
    Release(usize),
    Complete,
}

pub struct ResetDriver {
    port: Input<u8>,
    active_level: LogicLevel,
    release_cycles: usize,
    state: ResetState,
}

impl ResetDriver {
    pub fn new(
        port: Input<u8>,
        active_level: LogicLevel,
        active_cycles: usize,
        release_cycles: usize,
    ) -> Self {
        assert!(active_cycles > 0);
        Self {
            port,
            active_level,
            release_cycles,
            state: ResetState::Active(active_cycles),
        }
    }

    pub(crate) fn init(&mut self) {
        self.port.drive(self.active_level.into());
    }

    pub(crate) fn on_rising_edge(&mut self) -> bool {
        match &mut self.state {
            ResetState::Active(remaining) => {
                *remaining -= 1;
                if *remaining == 0 {
                    self.port.drive((!self.active_level).into());
                    self.state = if self.release_cycles == 0 {
                        ResetState::Complete
                    } else {
                        ResetState::Release(self.release_cycles)
                    };
                    return true;
                }
            }
            ResetState::Release(remaining) => {
                *remaining -= 1;
                if *remaining == 0 {
                    self.state = ResetState::Complete;
                }
            }
            ResetState::Complete => {}
        }
        false
    }

    pub(crate) fn completed(&self) -> bool {
        matches!(self.state, ResetState::Complete)
    }
}
