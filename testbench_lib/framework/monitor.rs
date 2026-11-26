pub trait MonitorProtocol {
    type Transaction;

    fn drive(&mut self);
    fn sample(&mut self) -> Option<Self::Transaction>;
}

pub struct Monitor<P: MonitorProtocol> {
    protocol: P,
}

impl<P: MonitorProtocol> Monitor<P> {
    pub fn new(protocol: P) -> Self {
        Self { protocol }
    }

    pub(crate) fn drive(&mut self) {
        self.protocol.drive();
    }

    pub(crate) fn sample(&mut self) -> Option<P::Transaction> {
        self.protocol.sample()
    }
}
