use std::ops::Not;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LogicLevel {
    Low,
    High,
}

impl Not for LogicLevel {
    type Output = Self;

    fn not(self) -> Self::Output {
        match self {
            Self::Low => Self::High,
            Self::High => Self::Low,
        }
    }
}

impl From<LogicLevel> for u8 {
    fn from(level: LogicLevel) -> Self {
        match level {
            LogicLevel::Low => 0,
            LogicLevel::High => 1,
        }
    }
}
