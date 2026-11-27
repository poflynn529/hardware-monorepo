use crate::utils::with_random;
use rand::RngExt;

#[derive(Clone, Copy, Default)]
pub struct DelayRange {
    min: usize,
    max: usize,
}

impl DelayRange {
    pub const fn new(min: usize, max: usize) -> Self {
        assert!(min <= max);
        Self { min, max }
    }

    fn get_random(self) -> usize {
        if self.min == self.max {
            self.min
        } else {
            with_random(|random| random.random_range(self.min..=self.max))
        }
    }
}

pub trait DriverProtocol {
    type Transaction;

    fn drive_idle(&mut self);
    fn drive(&mut self, transaction: &Self::Transaction);

    /// Returns true when the active transaction is complete.
    fn sample(&mut self) -> bool {
        true
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DriverState {
    NextPacket,
    PreDelay(usize),
    Driving,
    PostDelay(usize),
    Done,
}

pub struct Driver<P: DriverProtocol> {
    protocol: P,
    pending: std::vec::IntoIter<P::Transaction>,
    current: Option<P::Transaction>,
    pre_packet_delay: DelayRange,
    post_packet_delay: DelayRange,
    state: DriverState,
}

impl<P: DriverProtocol> Driver<P> {
    pub fn new(protocol: P, transactions: Vec<P::Transaction>) -> Self {
        let pending = transactions.into_iter();
        let state = if pending.as_slice().is_empty() {
            DriverState::Done
        } else {
            DriverState::NextPacket
        };
        Self {
            protocol,
            pending,
            current: None,
            pre_packet_delay: DelayRange::default(),
            post_packet_delay: DelayRange::default(),
            state,
        }
    }

    pub fn set_packet_delays(mut self, pre: DelayRange, post: DelayRange) -> Self {
        self.pre_packet_delay = pre;
        self.post_packet_delay = post;
        self
    }

    pub(crate) fn drive(&mut self) {
        loop {
            match self.state {
                DriverState::NextPacket => {
                    self.state = DriverState::PreDelay(self.pre_packet_delay.get_random());
                }
                DriverState::PreDelay(0) => {
                    self.current = self.pending.next();
                    self.state = if self.current.is_some() {
                        DriverState::Driving
                    } else {
                        DriverState::Done
                    };
                }
                DriverState::PreDelay(remaining) => {
                    self.state = DriverState::PreDelay(remaining - 1);
                    self.protocol.drive_idle();
                    return;
                }
                DriverState::Driving => {
                    self.protocol.drive(self.current.as_ref().unwrap());
                    return;
                }
                DriverState::PostDelay(0) => {
                    self.state = if self.pending.as_slice().is_empty() {
                        DriverState::Done
                    } else {
                        DriverState::NextPacket
                    };
                }
                DriverState::PostDelay(remaining) => {
                    let remaining = remaining - 1;
                    self.state = if remaining == 0 && self.pending.as_slice().is_empty() {
                        DriverState::Done
                    } else {
                        DriverState::PostDelay(remaining)
                    };
                    self.protocol.drive_idle();
                    return;
                }
                DriverState::Done => {
                    self.protocol.drive_idle();
                    return;
                }
            }
        }
    }

    pub(crate) fn sample(&mut self) -> Option<P::Transaction> {
        if self.state != DriverState::Driving || !self.protocol.sample() {
            return None;
        }
        let post_delay = self.post_packet_delay.get_random();
        self.state = if post_delay == 0 && self.pending.as_slice().is_empty() {
            DriverState::Done
        } else {
            DriverState::PostDelay(post_delay)
        };
        self.current.take()
    }

    pub(crate) fn done(&self) -> bool {
        self.state == DriverState::Done
    }
}
