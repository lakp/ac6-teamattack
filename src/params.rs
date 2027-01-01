//! Finds `TeamAttackEffectivity` in the param tables of the running game.

use std::fmt;

const TABLE: &str = "NpcThinkParam";
/// Version of the table's layout that `EFFECTIVITY` belongs to.
const LAYOUT: u16 = 9;
/// Offset of `TeamAttackEffectivity` in a row. It is one byte, from 0 to 100. The higher it is, the fewer
/// members of a team attack at the same time.
const EFFECTIVITY: u64 = 0x54;

/// Reads from an address space. They fail, instead of faulting, where nothing can be read.
pub trait Memory {
    fn read(&self, address: u64, buffer: &mut [u8]) -> bool;

    fn bytes(&self, address: u64, len: usize) -> Option<Vec<u8>> {
        let mut buffer = vec![0; len];
        self.read(address, &mut buffer).then_some(buffer)
    }

    /// Reads a pointer, treating null as missing.
    fn pointer(&self, address: u64) -> Option<u64> {
        let mut buffer = [0; 8];
        let read = self.read(address, &mut buffer);
        Some(u64::from_le_bytes(buffer)).filter(|p| read && *p != 0)
    }
}

/// The table has another layout than the one this mod knows, so the offset may belong to something else.
#[derive(Debug, PartialEq, Eq)]
pub struct UnknownLayout(u16);

impl fmt::Display for UnknownLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(found) = self;
        write!(
            f,
            "{TABLE} has layout version {found}, but only {LAYOUT} is known. Enemies were left unchanged, \
             this version of the game needs an update of the mod"
        )
    }
}

/// Addresses of every `TeamAttackEffectivity` that is not 0. `None` while the table is not loaded.
pub fn nonzero(memory: &impl Memory, manager: u64) -> Result<Option<Vec<u64>>, UnknownLayout> {
    let Some(table) = find(memory, manager) else {
        return Ok(None);
    };
    let Some(header) = memory.bytes(table, 0xC) else {
        return Ok(None);
    };
    match u16_at(&header, 0x8) {
        LAYOUT => Ok(read(memory, table, u16_at(&header, 0xA))),
        other => Err(UnknownLayout(other)),
    }
}

/// Address of the table's data. The manager has a vector of pointers to tables at +0x18.
fn find(memory: &impl Memory, manager: u64) -> Option<u64> {
    const MOST: u64 = 4096;
    let begin = memory.pointer(manager + 0x18)?;
    let end = memory.pointer(manager + 0x20)?;
    let size = end.checked_sub(begin).filter(|size| *size <= 8 * MOST)?;
    let list = memory.bytes(begin, size as usize)?;
    let mut tables = list.as_chunks::<8>().0.iter().map(|p| u64::from_le_bytes(*p));
    let table = tables.find(|table| has_name(memory, *table))?;
    memory.pointer(memory.pointer(table + 0x80)? + 0x80)
}

/// The name is a UTF-16 string at +0x18: a pointer to the characters, as it is longer than 7, and the length at +0x10.
fn has_name(memory: &impl Memory, table: u64) -> bool {
    let Some(string) = memory.bytes(table.wrapping_add(0x18), 0x18) else {
        return false;
    };
    if u64_at(&string, 0x10) != TABLE.len() as u64 {
        return false;
    }
    let name: Vec<u8> = TABLE.encode_utf16().flat_map(u16::to_le_bytes).collect();
    memory.bytes(u64_at(&string, 0), name.len()) == Some(name)
}

/// The index at +0x40 has 0x18 bytes for each row, with the offset of its data at +0x8.
fn read(memory: &impl Memory, table: u64, rows: u16) -> Option<Vec<u64>> {
    /// Far more than the table has. A bigger one is being loaded or freed right now.
    const LARGEST: u64 = 0x200_0000;
    let index = memory.bytes(table + 0x40, usize::from(rows) * 0x18)?;
    let offsets: Vec<_> = index.as_chunks::<0x18>().0.iter().map(|row| u64_at(row, 0x8)).collect();
    let Some(last) = offsets.iter().max() else {
        return Some(Vec::new());
    };
    if *last > LARGEST {
        return None;
    }
    // All at once, since this runs every second and each read is a call to the system.
    let data = memory.bytes(table, (last + EFFECTIVITY + 1) as usize)?;
    let fields = offsets.iter().map(|offset| offset + EFFECTIVITY);
    Some(
        fields
            .filter(|at| data[*at as usize] != 0)
            .map(|at| table + at)
            .collect(),
    )
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(std::array::from_fn(|i| bytes[at + i]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Address of the first byte. Everything outside is unmapped.
    const BASE: u64 = 0x10000;
    const TABLE_AT: usize = 0x1000;
    const ROWS_AT: usize = 0x400;
    const ROW: usize = 0x1A0;

    struct Fake(Vec<u8>);

    impl Memory for Fake {
        fn read(&self, address: u64, buffer: &mut [u8]) -> bool {
            let start = address.checked_sub(BASE).map(|start| start as usize);
            let source = start.and_then(|start| self.0.get(start..start.checked_add(buffer.len())?));
            source.map(|source| buffer.copy_from_slice(source)).is_some()
        }
    }

    impl Fake {
        fn put(&mut self, at: usize, data: &[u8]) {
            self.0[at..at + data.len()].copy_from_slice(data);
        }

        fn put_pointer(&mut self, at: usize, to: usize) {
            self.put(at, &(BASE + to as u64).to_le_bytes());
        }

        fn put_name(&mut self, table: usize, text: usize, name: &str) {
            let units: Vec<_> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
            self.put(text, &units);
            self.put_pointer(table + 0x18, text);
            self.put(table + 0x28, &[name.len() as u8]);
        }

        /// A manager with two tables, of which the second is the one wanted. All other bytes of a row are 0xFF.
        fn new(rows: &[(u32, u8)]) -> Self {
            let mut fake = Self(vec![0; 0x4000]);
            fake.put_pointer(0x18, 0x100);
            fake.put_pointer(0x20, 0x110);
            fake.put_pointer(0x100, 0x200);
            fake.put_pointer(0x108, 0x300);
            fake.put_name(0x200, 0x600, "ItemLotParam1");
            fake.put_name(0x300, 0x700, TABLE);
            fake.put_pointer(0x380, 0x400);
            fake.put_pointer(0x480, TABLE_AT);
            fake.put(TABLE_AT + 0x8, &[LAYOUT as u8, 0, rows.len() as u8, 0]);
            for (i, (id, value)) in rows.iter().enumerate() {
                let data = ROWS_AT + i * ROW;
                fake.put(TABLE_AT + 0x40 + i * 0x18, &id.to_le_bytes());
                fake.put(TABLE_AT + 0x48 + i * 0x18, &(data as u64).to_le_bytes());
                fake.put(TABLE_AT + data, &[0xFF; ROW]);
                fake.put(TABLE_AT + data + 0x54, &[*value]);
            }
            fake
        }

        /// What the mod does once a second. Returns how many values it changed.
        fn apply(&mut self) -> Option<usize> {
            let found = nonzero(self, BASE).unwrap()?;
            for address in &found {
                self.put((address - BASE) as usize, &[0]);
            }
            Some(found.len())
        }
    }

    #[test]
    fn changes_every_row_and_nothing_else() {
        // A walker, an AC, a row that is 0 already, and one from another mod.
        let ids = [30_000_000, 10_200_000, 51_000_000, 4_000_000_000];
        let row = |value| move |id| (id, value);
        let mut fake = Fake::new(&[(ids[0], 70), (ids[1], 25), (ids[2], 0), (ids[3], 100)]);
        assert_eq!(fake.apply(), Some(3));
        let expected = Fake::new(&ids.map(row(0)));
        assert!(fake.0 == expected.0, "bytes other than the field changed");
        assert_eq!(fake.apply(), Some(0));
    }

    #[test]
    fn follows_the_table_when_it_is_loaded_again() {
        let mut fake = Fake::new(&[(1, 70)]);
        assert_eq!(fake.apply(), Some(1));
        fake.put(0x18, &[0; 16]);
        assert_eq!(fake.apply(), None);
        fake = Fake::new(&[(1, 70), (2, 70)]);
        assert_eq!(fake.apply(), Some(2));
    }

    #[test]
    fn refuses_another_layout() {
        let mut fake = Fake::new(&[(1, 70)]);
        fake.put(TABLE_AT + 0x8, &[10]);
        let error = nonzero(&fake, BASE).unwrap_err();
        assert_eq!(error, UnknownLayout(10));
        assert!(error.to_string().contains("layout version 10, but only 9 is known"));
    }

    #[test]
    fn treats_anything_unreadable_as_not_loaded() {
        assert_eq!(nonzero(&Fake(Vec::new()), BASE), Ok(None));
        let mut other = Fake::new(&[(1, 70)]);
        other.put(0x700, b"X");
        assert_eq!(nonzero(&other, BASE), Ok(None), "no table of that name");
        for offset in [0x10_0000, u64::MAX] {
            let mut broken = Fake::new(&[(1, 70)]);
            broken.put(TABLE_AT + 0x48, &offset.to_le_bytes());
            assert_eq!(nonzero(&broken, BASE), Ok(None), "row at {offset:#x}");
        }
    }

    #[test]
    fn accepts_a_table_without_rows() {
        assert_eq!(nonzero(&Fake::new(&[]), BASE), Ok(Some(Vec::new())));
    }
}
