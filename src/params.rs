//! Sets `TeamAttackEffectivity` to 0 in the param tables of the running game.

use std::fmt;

const TABLE: &str = "NpcThinkParam";
/// Version of the table's layout that `EFFECTIVITY` belongs to.
const LAYOUT: u16 = 9;
/// Offset of `TeamAttackEffectivity` in a row. It is one byte, from 0 to 100. The higher it is, the fewer
/// members of a team attack at the same time.
const EFFECTIVITY: u64 = 0x54;
/// Length of what is read of the table's header. It has the layout version at +0x8 and the number of rows at +0xA.
const HEADER: usize = 0xC;

/// An address space. Reads and writes fail, instead of faulting, where there is no memory for them.
pub trait Memory {
    fn read(&self, address: u64, buffer: &mut [u8]) -> bool;

    /// # Safety
    /// Whatever uses the memory must tolerate the change.
    unsafe fn write(&mut self, address: u64, data: &[u8]) -> bool;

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

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The table is not there, or the game is loading or freeing it right now.
    NotReady,
    /// The table has this version of its layout, in which the offset may belong to something else.
    UnknownLayout(u16),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotReady => write!(f, "{TABLE} could not be found or changed, so enemies still take turns"),
            Self::UnknownLayout(found) => write!(
                f,
                "{TABLE} has layout version {found}, but only {LAYOUT} is known. Enemies were left unchanged, \
                 this version of the game needs an update of the mod"
            ),
        }
    }
}

/// A table that was cleared, and how to tell it from one that the game has loaded since.
pub struct Cleared {
    /// Position in the manager's list.
    position: u64,
    table: u64,
    header: Vec<u8>,
    /// Address of a field that was not 0 before. The game can load a table to where the last one was, and then this
    /// is not 0 again.
    changed: Option<u64>,
}

impl Cleared {
    fn is_current(&self, memory: &impl Memory, manager: u64) -> bool {
        let entry = memory.pointer(manager + 0x18).map(|begin| begin + 8 * self.position);
        let table = entry.and_then(|entry| data_of(memory, memory.pointer(entry)?));
        table == Some(self.table)
            && memory.bytes(self.table, HEADER).as_ref() == Some(&self.header)
            && self.changed.is_none_or(|field| memory.bytes(field, 1) == Some(vec![0]))
    }
}

/// Sets every `TeamAttackEffectivity` to 0 if the game has loaded the table since `last`. Costs next to nothing if not.
pub fn clear_if_loaded(memory: &mut impl Memory, manager: u64, last: &mut Option<Cleared>) -> Result<(), Error> {
    if !last.as_ref().is_some_and(|last| last.is_current(memory, manager)) {
        *last = Some(clear(memory, manager)?);
    }
    Ok(())
}

/// Sets every `TeamAttackEffectivity` to 0.
fn clear(memory: &mut impl Memory, manager: u64) -> Result<Cleared, Error> {
    let (position, table) = find(memory, manager).ok_or(Error::NotReady)?;
    let header = memory.bytes(table, HEADER).ok_or(Error::NotReady)?;
    match u16_at(&header, 0x8) {
        LAYOUT => {
            let changed = clear_rows(memory, table, u16_at(&header, 0xA)).ok_or(Error::NotReady)?;
            Ok(Cleared {
                position,
                table,
                header,
                changed,
            })
        }
        other => Err(Error::UnknownLayout(other)),
    }
}

/// Position of the table in the manager's list, and address of its data. The list is a vector of pointers at +0x18.
fn find(memory: &impl Memory, manager: u64) -> Option<(u64, u64)> {
    const MOST: u64 = 4096;
    let begin = memory.pointer(manager + 0x18)?;
    let end = memory.pointer(manager + 0x20)?;
    let size = end.checked_sub(begin).filter(|size| *size <= 8 * MOST)?;
    let list = memory.bytes(begin, size as usize)?;
    let tables = list.as_chunks::<8>().0.iter().map(|p| u64::from_le_bytes(*p));
    let (position, table) = tables.enumerate().find(|(_, table)| has_name(memory, *table))?;
    Some((position as u64, data_of(memory, table)?))
}

fn data_of(memory: &impl Memory, table: u64) -> Option<u64> {
    memory.pointer(memory.pointer(table.wrapping_add(0x80))?.wrapping_add(0x80))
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

/// Returns the address of the last field that was not 0 already, if any.
///
/// The index at +0x40 has 0x18 bytes for each row, with the offset of its data at +0x8.
fn clear_rows(memory: &mut impl Memory, table: u64, rows: u16) -> Option<Option<u64>> {
    /// Far more than the table has. A bigger one is being loaded or freed right now.
    const LARGEST: u64 = 0x200_0000;
    let index = memory.bytes(table + 0x40, usize::from(rows) * 0x18)?;
    let offsets: Vec<_> = index.as_chunks::<0x18>().0.iter().map(|row| u64_at(row, 0x8)).collect();
    let last = offsets.iter().copied().max().unwrap_or(0);
    if last > LARGEST {
        return None;
    }
    // All at once, since each read is a call to the system and the game waits for this.
    let data = memory.bytes(table, (last + EFFECTIVITY + 1) as usize)?;
    let mut changed = None;
    for field in offsets.iter().map(|offset| offset + EFFECTIVITY) {
        if data[field as usize] == 0 {
            continue;
        }
        // SAFETY: the field goes from 0 to 100, so 0 is as valid as what was there.
        if !unsafe { memory.write(table + field, &[0]) } {
            return None;
        }
        changed = Some(table + field);
    }
    Some(changed)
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

    struct Fake {
        bytes: Vec<u8>,
        read_only: bool,
    }

    impl Memory for Fake {
        fn read(&self, address: u64, buffer: &mut [u8]) -> bool {
            let start = address.checked_sub(BASE).map(|start| start as usize);
            let source = start.and_then(|start| self.bytes.get(start..start.checked_add(buffer.len())?));
            source.map(|source| buffer.copy_from_slice(source)).is_some()
        }

        unsafe fn write(&mut self, address: u64, data: &[u8]) -> bool {
            if !self.read_only {
                self.put((address - BASE) as usize, data);
            }
            !self.read_only
        }
    }

    impl Fake {
        fn empty(size: usize) -> Self {
            Self {
                bytes: vec![0; size],
                read_only: false,
            }
        }

        fn put(&mut self, at: usize, data: &[u8]) {
            self.bytes[at..at + data.len()].copy_from_slice(data);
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
            let mut fake = Self::empty(0x4000);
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
    }

    fn clear_once(fake: &mut Fake) -> Result<(), Error> {
        clear_if_loaded(fake, BASE, &mut None)
    }

    #[test]
    fn changes_every_row_and_nothing_else() {
        // A walker, an AC, a row that is 0 already, and one from another mod.
        let ids = [30_000_000, 10_200_000, 51_000_000, 4_000_000_000];
        let mut fake = Fake::new(&[(ids[0], 70), (ids[1], 25), (ids[2], 0), (ids[3], 100)]);
        assert_eq!(clear_once(&mut fake), Ok(()));
        let expected = Fake::new(&ids.map(|id| (id, 0)));
        assert!(fake.bytes == expected.bytes, "bytes other than the field changed");
        // There is nothing left to write.
        fake.read_only = true;
        assert_eq!(clear_once(&mut fake), Ok(()));
    }

    #[test]
    fn clears_again_only_when_the_game_has_loaded_the_table() {
        let original = [(1, 0), (2, 70), (3, 25), (4, 0)];
        let clean = Fake::new(&original.map(|(id, _)| (id, 0)));
        let mut last = None;
        let mut fake = Fake::new(&original);
        assert_eq!(clear_if_loaded(&mut fake, BASE, &mut last), Ok(()));
        assert!(fake.bytes == clean.bytes);

        // The name is only looked at to find the table, so this works without it as long as nothing was loaded.
        let mut nameless = Fake::new(&original.map(|(id, _)| (id, 0)));
        nameless.put(0x700, b"X");
        assert_eq!(clear_if_loaded(&mut nameless, BASE, &mut last), Ok(()));

        // Loaded to the same address.
        let mut fake = Fake::new(&original);
        assert_eq!(clear_if_loaded(&mut fake, BASE, &mut last), Ok(()));
        assert!(fake.bytes == clean.bytes);

        // Dropped, and then loaded to another address.
        assert_eq!(
            clear_if_loaded(&mut Fake::empty(0x100), BASE, &mut last),
            Err(Error::NotReady)
        );
        let moved = 0x2800;
        let move_table = |fake: &mut Fake| {
            fake.bytes.copy_within(TABLE_AT..TABLE_AT + 0x1000, moved);
            fake.put_pointer(0x480, moved);
        };
        let (mut fake, mut expected) = (Fake::new(&original), Fake::new(&original));
        move_table(&mut fake);
        move_table(&mut expected);
        for row in 0..original.len() {
            expected.put(moved + ROWS_AT + row * ROW + 0x54, &[0]);
        }
        assert_eq!(clear_if_loaded(&mut fake, BASE, &mut last), Ok(()));
        assert!(fake.bytes == expected.bytes);

        // Loaded with another number of rows.
        let mut fake = Fake::new(&original[..1]);
        fake.put(TABLE_AT + ROWS_AT + 0x54, &[9]);
        assert_eq!(clear_if_loaded(&mut fake, BASE, &mut last), Ok(()));
        assert_eq!(fake.bytes[TABLE_AT + ROWS_AT + 0x54], 0);
    }

    #[test]
    fn refuses_another_layout() {
        let mut fake = Fake::new(&[(1, 70)]);
        fake.put(TABLE_AT + 0x8, &[10]);
        let before = fake.bytes.clone();
        let error = clear_once(&mut fake).unwrap_err();
        assert_eq!(error, Error::UnknownLayout(10));
        assert!(error.to_string().contains("layout version 10, but only 9 is known"));
        assert!(fake.bytes == before);
    }

    #[test]
    fn is_not_ready_while_anything_is_out_of_reach() {
        let not_ready = |mut fake: Fake, why| assert_eq!(clear_once(&mut fake), Err(Error::NotReady), "{why}");
        not_ready(Fake::empty(0), "no memory");
        not_ready(Fake::empty(0x100), "no tables");
        let mut other = Fake::new(&[(1, 70)]);
        other.put(0x700, b"X");
        not_ready(other, "no table of that name");
        for offset in [0x10_0000, u64::MAX] {
            let mut broken = Fake::new(&[(1, 70)]);
            broken.put(TABLE_AT + 0x48, &offset.to_le_bytes());
            not_ready(broken, "a row outside of the table");
        }
        let mut fixed = Fake::new(&[(1, 70)]);
        fixed.read_only = true;
        not_ready(fixed, "no writing");
    }

    #[test]
    fn accepts_a_table_without_rows() {
        assert_eq!(clear_once(&mut Fake::new(&[])), Ok(()));
    }
}
