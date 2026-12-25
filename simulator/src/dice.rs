//! Random numbers that can be thrown again.
//!
//! To see what a protection is for, an attack is carried out twice: with and without it. With the same
//! dice, everything else is the same, up to the names of the connections.

use rand_chacha::ChaCha20Rng;
use rand_core::{CryptoRng, Error, OsRng, RngCore, SeedableRng};
use std::{cell::RefCell, rc::Rc};

/// A clone shares the dice: they take turns.
#[derive(Clone)]
pub struct Dice(Rc<RefCell<ChaCha20Rng>>);

impl Dice {
    /// The same seed gives the same numbers.
    pub fn new(seed: u64) -> Dice {
        Dice(Rc::new(RefCell::new(ChaCha20Rng::seed_from_u64(seed))))
    }
}

impl Default for Dice {
    fn default() -> Dice {
        Dice(Rc::new(RefCell::new(ChaCha20Rng::from_rng(OsRng).expect("a source of randomness"))))
    }
}

impl CryptoRng for Dice {}

impl RngCore for Dice {
    fn next_u32(&mut self) -> u32 {
        self.0.borrow_mut().next_u32()
    }
    fn next_u64(&mut self) -> u64 {
        self.0.borrow_mut().next_u64()
    }
    fn fill_bytes(&mut self, bytes: &mut [u8]) {
        self.0.borrow_mut().fill_bytes(bytes)
    }
    fn try_fill_bytes(&mut self, bytes: &mut [u8]) -> Result<(), Error> {
        self.0.borrow_mut().try_fill_bytes(bytes)
    }
}
