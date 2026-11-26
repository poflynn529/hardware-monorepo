pub trait DriverProtocol {
    type Transaction;

    fn drive_idle(&mut self);
    fn drive(&mut self, transaction: &Self::Transaction);

    /// Returns true when the active transaction is complete.
    fn sample(&mut self) -> bool {
        true
    }
}

pub struct Driver<P: DriverProtocol> {
    protocol: P,
    pending: std::vec::IntoIter<P::Transaction>,
    current: Option<P::Transaction>,
}

impl<P: DriverProtocol> Driver<P> {
    pub fn new(protocol: P, transactions: Vec<P::Transaction>) -> Self {
        Self {
            protocol,
            pending: transactions.into_iter(),
            current: None,
        }
    }

    pub(crate) fn drive(&mut self) {
        if self.current.is_none() {
            self.current = self.pending.next();
        }
        match &self.current {
            Some(transaction) => self.protocol.drive(transaction),
            None => self.protocol.drive_idle(),
        }
    }

    pub(crate) fn sample(&mut self) -> Option<P::Transaction> {
        if self.current.is_some() && self.protocol.sample() {
            self.current.take()
        } else {
            None
        }
    }

    pub(crate) fn done(&self) -> bool {
        self.current.is_none() && self.pending.as_slice().is_empty()
    }
}
