//! Sets `TeamAttackEffectivity` to 0 in the param tables of the running game.

use std::fmt;

const TABLE: &str = "NpcThinkParam";
/// Version of the table's layout that `EFFECTIVITY` belongs to.
const LAYOUT: u16 = 9;
/// Offset of `TeamAttackEffectivity` in a row. It is one byte, from 0 to 100. The higher it is, the fewer
/// members of a team attack at the same time.
const EFFECTIVITY: u64 = 0x54;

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
    /// The game has not come far enough yet, for this reason.
    NotReady(&'static str),
    /// The table has this version of its layout, in which the offset may belong to something else.
    UnknownLayout(u16),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotReady(reason) => write!(f, "{reason}, so enemies still take turns"),
            Self::UnknownLayout(found) => write!(
                f,
                "{TABLE} has layout version {found}, but only {LAYOUT} is known. Enemies were left unchanged, \
                 this version of the game needs an update of the mod"
            ),
        }
    }
}

const NO_LIST: Error = Error::NotReady("the list of tables is not there");
const NO_TABLE: Error = Error::NotReady("NpcThinkParam is not in the list of tables");
const NO_DATA: Error = Error::NotReady("NpcThinkParam is not loaded");
const NO_WRITING: Error = Error::NotReady("NpcThinkParam could not be changed");

/// The table in the running game, as it was when it was found.
#[derive(Debug)]
pub struct Table {
    address: u64,
    rows: u16,
    /// Address of every `TeamAttackEffectivity` that is not 0.
    nonzero: Vec<u64>,
}

impl fmt::Display for Table {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { address, rows, nonzero } = self;
        write!(
            f,
            "{TABLE} at {address:#x}: {} of {rows} rows were not 0",
            nonzero.len()
        )
    }
}

impl Table {
    pub fn find(memory: &impl Memory, manager: u64) -> Result<Self, Error> {
        let address = find_data(memory, manager)?;
        let header = memory.bytes(address, 0xC).ok_or(NO_DATA)?;
        let rows = match u16_at(&header, 0x8) {
            LAYOUT => u16_at(&header, 0xA),
            other => return Err(Error::UnknownLayout(other)),
        };
        let nonzero = find_nonzero(memory, address, rows).ok_or(NO_DATA)?;
        Ok(Self { address, rows, nonzero })
    }

    /// Sets every `TeamAttackEffectivity` to 0.
    pub fn clear(&self, memory: &mut impl Memory) -> Result<(), Error> {
        // SAFETY: the field goes from 0 to 100, so 0 is as valid as what was there.
        let cleared = self.nonzero.iter().all(|field| unsafe { memory.write(*field, &[0]) });
        cleared.then_some(()).ok_or(NO_WRITING)
    }
}

/// Address of the table's data. The manager has a vector of pointers to tables at +0x18.
fn find_data(memory: &impl Memory, manager: u64) -> Result<u64, Error> {
    let list = read_list(memory, manager).ok_or(NO_LIST)?;
    let table = list
        .into_iter()
        .find(|table| has_name(memory, *table))
        .ok_or(NO_TABLE)?;
    let file = memory.pointer(table + 0x80).ok_or(NO_DATA)?;
    memory.pointer(file + 0x80).ok_or(NO_DATA)
}

fn read_list(memory: &impl Memory, manager: u64) -> Option<Vec<u64>> {
    const MOST: u64 = 4096;
    let begin = memory.pointer(manager + 0x18)?;
    let end = memory.pointer(manager + 0x20)?;
    let size = end.checked_sub(begin).filter(|size| *size <= 8 * MOST)?;
    let list = memory.bytes(begin, size as usize)?;
    Some(list.as_chunks::<8>().0.iter().map(|p| u64::from_le_bytes(*p)).collect())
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
fn find_nonzero(memory: &impl Memory, table: u64, rows: u16) -> Option<Vec<u64>> {
    /// Far more than the table has. A bigger one is being loaded or freed right now.
    const LARGEST: u64 = 0x200_0000;
    let index = memory.bytes(table + 0x40, usize::from(rows) * 0x18)?;
    let offsets: Vec<_> = index.as_chunks::<0x18>().0.iter().map(|row| u64_at(row, 0x8)).collect();
    let last = offsets.iter().copied().max().unwrap_or(0);
    if last > LARGEST {
        return None;
    }
    // All at once, since each read is a call to the system.
    let data = memory.bytes(table, (last + EFFECTIVITY + 1) as usize)?;
    let fields = offsets.iter().map(|offset| offset + EFFECTIVITY);
    Some(
        fields
            .filter(|field| data[*field as usize] != 0)
            .map(|field| table + field)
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

    fn clear(fake: &mut Fake) -> Result<(), Error> {
        Table::find(fake, BASE)?.clear(fake)
    }

    #[test]
    fn says_how_many_rows_are_not_0() {
        let mut fake = Fake::new(&[(1, 70), (2, 0), (3, 25)]);
        let table = Table::find(&fake, BASE).unwrap();
        assert_eq!(table.to_string(), "NpcThinkParam at 0x11000: 2 of 3 rows were not 0");
        assert_eq!(table.clear(&mut fake), Ok(()));
        let table = Table::find(&fake, BASE).unwrap();
        assert_eq!(table.to_string(), "NpcThinkParam at 0x11000: 0 of 3 rows were not 0");
    }

    #[test]
    fn changes_every_row_and_nothing_else() {
        // A walker, an AC, a row that is 0 already, and one from another mod.
        let ids = [30_000_000, 10_200_000, 51_000_000, 4_000_000_000];
        let mut fake = Fake::new(&[(ids[0], 70), (ids[1], 25), (ids[2], 0), (ids[3], 100)]);
        assert_eq!(clear(&mut fake), Ok(()));
        let expected = Fake::new(&ids.map(|id| (id, 0)));
        assert!(fake.bytes == expected.bytes, "bytes other than the field changed");
        // There is nothing left to write.
        fake.read_only = true;
        assert_eq!(clear(&mut fake), Ok(()));
    }

    #[test]
    fn refuses_another_layout() {
        let mut fake = Fake::new(&[(1, 70)]);
        fake.put(TABLE_AT + 0x8, &[10]);
        let before = fake.bytes.clone();
        let error = clear(&mut fake).unwrap_err();
        assert_eq!(error, Error::UnknownLayout(10));
        assert!(error.to_string().contains("layout version 10, but only 9 is known"));
        assert!(fake.bytes == before);
    }

    #[test]
    fn is_not_ready_while_anything_is_out_of_reach() {
        let not_ready = |mut fake: Fake, error| assert_eq!(clear(&mut fake), Err(error));
        not_ready(Fake::empty(0), NO_LIST);
        not_ready(Fake::empty(0x100), NO_LIST);
        let mut other = Fake::new(&[(1, 70)]);
        other.put(0x700, b"X");
        not_ready(other, NO_TABLE);
        for offset in [0x10_0000, u64::MAX] {
            let mut broken = Fake::new(&[(1, 70)]);
            broken.put(TABLE_AT + 0x48, &offset.to_le_bytes());
            not_ready(broken, NO_DATA);
        }
        let mut fixed = Fake::new(&[(1, 70)]);
        fixed.read_only = true;
        not_ready(fixed, NO_WRITING);
    }

    #[test]
    fn accepts_a_table_without_rows() {
        assert_eq!(clear(&mut Fake::new(&[])), Ok(()));
    }
}
