use std::{cell::RefCell, fmt::Debug};

use rand::{rngs::StdRng, SeedableRng};

use crate::SimulationResult;

thread_local! {
    static RANDOM: RefCell<Option<StdRng>> = const { RefCell::new(None) };
}

pub fn init_random() -> SimulationResult {
    RANDOM.with_borrow_mut(|random| {
        if random.is_none() {
            let seed = match std::env::var("TB_SEED") {
                Ok(seed) => seed.parse()?,
                Err(std::env::VarError::NotPresent) => 0x5eed_0000,
                Err(error) => return Err(error.into()),
            };
            *random = Some(StdRng::seed_from_u64(seed));
        }
        Ok(())
    })
}

pub fn with_random<T>(draw: impl FnOnce(&mut StdRng) -> T) -> T {
    RANDOM.with_borrow_mut(|random| draw(random.as_mut().expect("call init_random before drawing")))
}

pub fn low_bit_mask<T>(width: usize) -> T
where
    T: TryFrom<u128>,
    T::Error: Debug,
{
    assert!(width <= u128::BITS as usize);
    let mask = if width == u128::BITS as usize {
        u128::MAX
    } else {
        (1_u128 << width) - 1
    };
    T::try_from(mask).expect("mask does not fit in the requested integer type")
}
