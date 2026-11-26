use crate::SimulationResult;
use std::{collections::VecDeque, fmt::Debug};

pub trait Scoreboard {
    type DriverTransaction;
    type MonitorTransaction;

    fn receive_driver_transaction(
        &mut self,
        transaction: Self::DriverTransaction,
    ) -> SimulationResult;
    fn receive_monitor_transaction(
        &mut self,
        transaction: Self::MonitorTransaction,
    ) -> SimulationResult;
    fn done(&self) -> bool;
    fn describe_state(&self) -> String;
}

pub struct InOrderScoreboard<T> {
    expected: VecDeque<T>,
    actual: VecDeque<T>,
    compared: usize,
    expected_matches: usize,
}

impl<T: Debug + Eq> InOrderScoreboard<T> {
    pub fn new(expected_matches: usize) -> Self {
        Self {
            expected: VecDeque::new(),
            actual: VecDeque::new(),
            compared: 0,
            expected_matches,
        }
    }

    fn compare_available(&mut self) -> SimulationResult {
        while !self.expected.is_empty() && !self.actual.is_empty() {
            let expected = self.expected.pop_front().unwrap();
            let actual = self.actual.pop_front().unwrap();
            if actual != expected {
                return Err(format!(
                    "transaction {} differed: expected {expected:02x?}, got {actual:02x?}",
                    self.compared
                )
                .into());
            }
            self.compared += 1;
        }
        if self.compared > self.expected_matches
            || self.actual.len() > self.expected_matches - self.compared
        {
            return Err("scoreboard received more monitor transactions than expected".into());
        }
        Ok(())
    }
}

impl<T: Debug + Eq> Scoreboard for InOrderScoreboard<T> {
    type DriverTransaction = T;
    type MonitorTransaction = T;

    fn receive_driver_transaction(&mut self, transaction: T) -> SimulationResult {
        self.expected.push_back(transaction);
        self.compare_available()
    }

    fn receive_monitor_transaction(&mut self, transaction: T) -> SimulationResult {
        self.actual.push_back(transaction);
        self.compare_available()
    }

    fn done(&self) -> bool {
        self.compared == self.expected_matches
    }

    fn describe_state(&self) -> String {
        format!(
            "matched {} of {} transactions ({} missing)",
            self.compared,
            self.expected_matches,
            self.expected_matches - self.compared
        )
    }
}
