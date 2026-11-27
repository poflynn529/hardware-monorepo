use crate::SimulationResult;

pub(crate) struct ClockEvent<'a> {
    pub time: usize,
    pub rising: &'a [bool],
}

pub(crate) trait EventEnvironment: Sized {
    fn init(&mut self);
    fn clock_count(&self) -> usize;
    fn next_event(&self, rising: &mut [bool]) -> usize;
    fn before_clock_event(&mut self, event: &ClockEvent<'_>) -> SimulationResult<bool>;
    fn apply_clock_event(&mut self, event: &ClockEvent<'_>);
    fn evaluate(&mut self);
    fn after_clock_event(&mut self, event: &ClockEvent<'_>) -> bool;
    fn cycle_clock(&self) -> usize;
    fn check_finished(
        &self,
        total_cycles: usize,
        completed_cycles: usize,
        driver_done_at: &mut Option<usize>,
    ) -> SimulationResult<Option<usize>>;
}

pub(crate) fn run<Environment: EventEnvironment>(
    mut environment: Environment,
) -> SimulationResult<usize> {
    let cycle_clock = environment.cycle_clock();
    let mut completed_cycles = 0;
    let mut total_cycles = 0;
    let mut driver_done_at = None;
    let mut rising = vec![false; environment.clock_count()];

    environment.init();
    environment.evaluate();
    loop {
        let time = environment.next_event(&mut rising);
        let event = ClockEvent {
            time,
            rising: &rising,
        };
        total_cycles += usize::from(event.rising[cycle_clock]);
        if environment.before_clock_event(&event)? && event.rising[cycle_clock] {
            completed_cycles += 1;
        }

        environment.apply_clock_event(&event);
        environment.evaluate();
        if environment.after_clock_event(&event) {
            environment.evaluate();
        }

        if let Some(result) =
            environment.check_finished(total_cycles, completed_cycles, &mut driver_done_at)?
        {
            return Ok(result);
        }
    }
}
