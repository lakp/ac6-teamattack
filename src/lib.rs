//! The DLL that me3 loads. Sets `TeamAttackEffectivity` to 0 for every enemy, so that none of them waits its turn to
//! attack.

#[cfg(windows)]
mod dll;
#[cfg(windows)]
mod log;
pub mod params;
#[cfg(windows)]
mod process;
