//! The DLL that me3 loads. Keeps `TeamAttackEffectivity` at 0 for every enemy, so that none of them waits its turn to
//! attack.

#[cfg(windows)]
mod dll;
#[cfg(windows)]
mod hook;
#[cfg(windows)]
mod log;
pub mod params;
#[cfg(windows)]
mod process;
pub mod steps;
