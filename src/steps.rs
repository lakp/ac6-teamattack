//! Finds the functions that the game runs as steps of its state machines.

use crate::params::Memory;

/// A part of the game's executable in memory.
#[derive(Clone, Copy)]
pub struct Section {
    pub address: u64,
    pub len: usize,
}

/// Address of the pointer to the function of the step with this name.
///
/// The game has tables of its steps in `data`. An entry is a pointer to the function, then one to the name in `names`,
/// in UTF-16. The game goes through the table each time it runs a step, so changing the pointer redirects the step.
///
/// Returns nothing if there is more than one such entry, as it is unclear which one the game uses then.
pub fn find(memory: &impl Memory, data: Section, names: Section, step: &str) -> Option<u64> {
    let name: Vec<u8> = step.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    let text = memory.bytes(names.address, names.len)?;
    let found = text.windows(name.len()).enumerate().filter(|(_, bytes)| *bytes == name);
    let names: Vec<u64> = found.map(|(at, _)| names.address + at as u64).collect();

    let data_bytes = memory.bytes(data.address, data.len)?;
    let pointers: Vec<u64> = data_bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|p| u64::from_le_bytes(*p))
        .collect();
    let mut entries = pointers
        .windows(2)
        .enumerate()
        .filter(|(_, entry)| entry[0] != 0 && names.contains(&entry[1]));
    let (at, _) = entries.next()?;
    entries.next().is_none().then_some(data.address + at as u64 * 8)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: &str = "CSRegulationStep::STEP_Idle";
    const NAMES: Section = Section {
        address: 0x1000,
        len: 0x200,
    };
    const DATA: Section = Section {
        address: 0x2000,
        len: 0x100,
    };

    struct Fake(Vec<u8>);

    impl Memory for Fake {
        fn read(&self, address: u64, buffer: &mut [u8]) -> bool {
            let source = self.0.get(address as usize..address as usize + buffer.len());
            source.map(|source| buffer.copy_from_slice(source)).is_some()
        }

        unsafe fn write(&mut self, _: u64, _: &[u8]) -> bool {
            unreachable!("finding a step changes nothing")
        }
    }

    impl Fake {
        /// Names that have the one wanted as their start or end come first.
        fn new() -> Self {
            let mut fake = Self(vec![0; 0x3000]);
            for (at, name) in [
                (0x1000, "CSRegulationStep::STEP_IdleWait"),
                (0x1080, "XCSRegulationStep::STEP_Init"),
            ] {
                fake.put_name(at, name);
            }
            fake.put_name(0x1100, STEP);
            fake.put_entry(0x2010, 0xA000, 0x1000);
            fake.put_entry(0x2020, 0xB000, 0x1080);
            fake
        }

        fn put_name(&mut self, at: usize, name: &str) {
            let bytes: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
            self.0[at..at + bytes.len()].copy_from_slice(&bytes);
        }

        fn put_entry(&mut self, at: usize, function: u64, name: u64) {
            self.0[at..at + 8].copy_from_slice(&function.to_le_bytes());
            self.0[at + 8..at + 16].copy_from_slice(&name.to_le_bytes());
        }
    }

    #[test]
    fn finds_the_pointer_to_the_function() {
        let mut fake = Fake::new();
        fake.put_entry(0x2030, 0xC000, 0x1100);
        assert_eq!(find(&fake, DATA, NAMES, STEP), Some(0x2030));
    }

    #[test]
    fn finds_nothing_if_the_step_is_missing_or_ambiguous() {
        let mut fake = Fake::new();
        assert_eq!(find(&fake, DATA, NAMES, STEP), None, "no entry");
        fake.put_entry(0x2030, 0, 0x1100);
        assert_eq!(find(&fake, DATA, NAMES, STEP), None, "no function");
        fake.put_entry(0x2030, 0xC000, 0x1100);
        fake.put_entry(0x2050, 0xD000, 0x1100);
        assert_eq!(find(&fake, DATA, NAMES, STEP), None, "two entries");
    }
}
