mod clock;
mod common;
mod driver;
mod event_simulator;
mod monitor;
mod reset;
mod scoreboard;
mod utils;

use std::error::Error;

pub use clock::ClockDriver;
pub use common::LogicLevel;
pub use driver::{Driver, DriverProtocol};
pub use monitor::{Monitor, MonitorProtocol};
pub use reset::ResetDriver;
pub use scoreboard::{InOrderScoreboard, Scoreboard};
pub use utils::{init_random, low_bit_mask, with_random};

pub type SimulationResult<T = ()> = Result<T, Box<dyn Error>>;

pub const DEFAULT_TIMEOUT_CYCLES: usize = 10_000;
pub const DEFAULT_MAX_CYCLES: usize = 1_000_000;

pub trait SimulationModel {
    fn eval(&mut self);
}

type ClockIndex = usize;

fn bind_clocks<T, Clock: Eq>(
    components: Vec<(T, Clock)>,
    clocks: &[ClockDriver<Clock>],
) -> Vec<(T, ClockIndex)> {
    components
        .into_iter()
        .map(|(component, id)| {
            let index = clocks
                .iter()
                .position(|clock| clock.id == id)
                .expect("component references an unconfigured clock");
            (component, index)
        })
        .collect()
}

pub struct Environment<Model, Clock, DriverP, MonitorP, ScoreboardP>
where
    Model: SimulationModel,
    Clock: Copy + Eq,
    DriverP: DriverProtocol,
    MonitorP: MonitorProtocol,
    ScoreboardP: Scoreboard<
        DriverTransaction = DriverP::Transaction,
        MonitorTransaction = MonitorP::Transaction,
    >,
{
    model: Model,
    clocks: Vec<ClockDriver<Clock>>,
    resets: Vec<(ResetDriver, ClockIndex)>,
    drivers: Vec<(Driver<DriverP>, ClockIndex)>,
    monitors: Vec<(Monitor<MonitorP>, ClockIndex)>,
    scoreboard: ScoreboardP,
    timeout_cycles: usize,
    max_cycles: usize,
}

impl<Model, Clock, DriverP, MonitorP, ScoreboardP>
    Environment<Model, Clock, DriverP, MonitorP, ScoreboardP>
where
    Model: SimulationModel,
    Clock: Copy + Eq,
    DriverP: DriverProtocol,
    MonitorP: MonitorProtocol,
    ScoreboardP: Scoreboard<
        DriverTransaction = DriverP::Transaction,
        MonitorTransaction = MonitorP::Transaction,
    >,
{
    pub fn new(
        model: Model,
        clocks: Vec<ClockDriver<Clock>>,
        resets: Vec<(ResetDriver, Clock)>,
        drivers: Vec<(Driver<DriverP>, Clock)>,
        monitors: Vec<(Monitor<MonitorP>, Clock)>,
        scoreboard: ScoreboardP,
    ) -> Self {
        assert!(!clocks.is_empty());
        for (index, clock) in clocks.iter().enumerate() {
            assert!(!clocks[..index].iter().any(|other| other.id == clock.id));
        }
        let resets = bind_clocks(resets, &clocks);
        let drivers = bind_clocks(drivers, &clocks);
        let monitors = bind_clocks(monitors, &clocks);
        Self {
            model,
            clocks,
            resets,
            drivers,
            monitors,
            scoreboard,
            timeout_cycles: DEFAULT_TIMEOUT_CYCLES,
            max_cycles: DEFAULT_MAX_CYCLES,
        }
    }

    pub fn set_timeout_cycles(mut self, timeout_cycles: usize) -> Self {
        self.timeout_cycles = timeout_cycles;
        self
    }

    pub fn set_max_cycles(mut self, max_cycles: usize) -> Self {
        self.max_cycles = max_cycles;
        self
    }

    pub fn run(mut self) -> SimulationResult<usize> {
        // Count cycles on the first driver's clock, or the first clock in a passive test.
        let cycle_clock = self.drivers.first().map_or(0, |(_, clock)| *clock);
        self.init();
        let mut rising = vec![false; self.clocks.len()];
        let mut completed_cycles = 0;
        let mut total_cycles = 0;
        let mut driver_done_at = None;
        loop {
            let next_time = self.next_clock_event(&mut rising);
            total_cycles += usize::from(rising[cycle_clock]);
            if self.process_agents(next_time, &rising)? && rising[cycle_clock] {
                completed_cycles += 1;
            }
            self.advance_clocks(next_time);
            self.advance_resets(&rising);

            if self.drivers.iter().all(|(driver, _)| driver.done())
                && self.resets.iter().all(|(reset, _)| reset.completed())
            {
                if self.scoreboard.done() {
                    return Ok(completed_cycles);
                }
                let done_at = *driver_done_at.get_or_insert(total_cycles);
                if total_cycles - done_at >= self.timeout_cycles {
                    return Err(format!(
                        "scoreboard drain timed out: {}",
                        self.scoreboard.describe_state()
                    )
                    .into());
                }
            }
            if total_cycles >= self.max_cycles {
                return Err(format!(
                    "simulation reached its maximum of {} cycles",
                    self.max_cycles
                )
                .into());
            }
        }
    }

    pub fn run_event_driven(self) -> SimulationResult<usize> {
        event_simulator::run(self)
    }

    fn init(&mut self) {
        for clock in &mut self.clocks {
            clock.init();
        }
        for (reset, _) in &mut self.resets {
            reset.init();
        }
        self.model.eval();
    }

    fn next_clock_event(&self, rising: &mut [bool]) -> usize {
        rising.fill(false);
        let next_time = self
            .clocks
            .iter()
            .map(|clock| clock.next_toggle)
            .min()
            .unwrap();
        for (index, clock) in self.clocks.iter().enumerate() {
            rising[index] = clock.next_toggle == next_time && clock.level == LogicLevel::Low;
        }
        next_time
    }

    fn process_agents(&mut self, time: usize, rising: &[bool]) -> SimulationResult<bool> {
        if !self.resets.iter().all(|(reset, _)| reset.completed()) {
            return Ok(false);
        }
        for (driver, clock) in &mut self.drivers {
            if rising[*clock] {
                if let Some(transaction) = driver.sample() {
                    self.scoreboard.receive_driver_transaction(transaction)?;
                }
            }
        }
        for (monitor, clock) in &mut self.monitors {
            if rising[*clock] {
                if let Some(transaction) = monitor.sample() {
                    self.scoreboard.receive_monitor_transaction(transaction)?;
                }
            }
        }
        for (driver, clock) in &mut self.drivers {
            if !rising[*clock] && self.clocks[*clock].next_toggle == time {
                driver.drive();
            }
        }
        for (monitor, clock) in &mut self.monitors {
            if !rising[*clock] && self.clocks[*clock].next_toggle == time {
                monitor.drive();
            }
        }
        Ok(true)
    }

    fn advance_clocks(&mut self, next_time: usize) {
        for clock in &mut self.clocks {
            if clock.next_toggle == next_time {
                clock.toggle();
            }
        }
        self.model.eval();
    }

    fn advance_resets(&mut self, rising: &[bool]) {
        let mut reset_changed = false;
        for (reset, clock) in &mut self.resets {
            if rising[*clock] {
                reset_changed |= reset.on_rising_edge();
            }
        }
        if reset_changed {
            self.model.eval();
        }
    }
}

impl<Model, Clock, DriverP, MonitorP, ScoreboardP> event_simulator::EventEnvironment
    for Environment<Model, Clock, DriverP, MonitorP, ScoreboardP>
where
    Model: SimulationModel,
    Clock: Copy + Eq,
    DriverP: DriverProtocol,
    MonitorP: MonitorProtocol,
    ScoreboardP: Scoreboard<
        DriverTransaction = DriverP::Transaction,
        MonitorTransaction = MonitorP::Transaction,
    >,
{
    fn init(&mut self) {
        for clock in &mut self.clocks {
            clock.init();
        }
        for (reset, _) in &mut self.resets {
            reset.init();
        }
    }

    fn clock_count(&self) -> usize {
        self.clocks.len()
    }

    fn next_event(&self, rising: &mut [bool]) -> usize {
        self.next_clock_event(rising)
    }

    fn before_clock_event(
        &mut self,
        event: &event_simulator::ClockEvent<'_>,
    ) -> SimulationResult<bool> {
        self.process_agents(event.time, event.rising)
    }

    fn apply_clock_event(&mut self, event: &event_simulator::ClockEvent<'_>) {
        for clock in &mut self.clocks {
            if clock.next_toggle == event.time {
                clock.toggle();
            }
        }
    }

    fn evaluate(&mut self) {
        self.model.eval();
    }

    fn after_clock_event(&mut self, event: &event_simulator::ClockEvent<'_>) -> bool {
        let mut reset_changed = false;
        for (reset, clock) in &mut self.resets {
            if event.rising[*clock] {
                reset_changed |= reset.on_rising_edge();
            }
        }
        reset_changed
    }

    fn cycle_clock(&self) -> usize {
        self.drivers.first().map_or(0, |(_, clock)| *clock)
    }

    fn check_finished(
        &self,
        total_cycles: usize,
        completed_cycles: usize,
        driver_done_at: &mut Option<usize>,
    ) -> SimulationResult<Option<usize>> {
        if self.drivers.iter().all(|(driver, _)| driver.done())
            && self.resets.iter().all(|(reset, _)| reset.completed())
        {
            if self.scoreboard.done() {
                return Ok(Some(completed_cycles));
            }
            let done_at = *driver_done_at.get_or_insert(total_cycles);
            if total_cycles - done_at >= self.timeout_cycles {
                return Err(format!(
                    "scoreboard drain timed out: {}",
                    self.scoreboard.describe_state()
                )
                .into());
            }
        }
        if total_cycles >= self.max_cycles {
            return Err(format!(
                "simulation reached its maximum of {} cycles",
                self.max_cycles
            )
            .into());
        }
        Ok(None)
    }
}
