//! The traits used without SQLite, with a statement which is kept in memory.

use core::ffi::{CStr, c_int};

use sqll_core::{
    Bind, Code, Column, Columns, Error, Index, OwnedValue, Parameters, Result, Row, Text, ValueType,
};

#[derive(Default)]
struct Memory {
    names: Vec<&'static CStr>,
    values: Vec<OwnedValue>,
}

impl Memory {
    fn new(names: &[&'static CStr]) -> Self {
        Self {
            names: names.to_vec(),
            values: vec![OwnedValue::null(); names.len()],
        }
    }

    fn bind(&mut self, index: Index, value: OwnedValue) -> Result<()> {
        let slot = usize::try_from(index.raw() - 1)
            .ok()
            .and_then(|n| self.values.get_mut(n));

        *slot.ok_or_else(|| Error::new(Code::RANGE, "no such parameter"))? = value;
        Ok(())
    }

    fn get(&self, column: Column) -> Option<&OwnedValue> {
        self.values.get(usize::try_from(column.raw()).ok()?)
    }
}

impl Parameters for Memory {
    fn bind_parameter_index(&self, parameter: &CStr) -> Option<Index> {
        let n = self.names.iter().position(|name| *name == parameter)?;
        Some(Index::BIND + n)
    }

    fn bind_null(&mut self, index: Index) -> Result<()> {
        self.bind(index, OwnedValue::null())
    }

    fn bind_integer(&mut self, index: Index, value: i64) -> Result<()> {
        self.bind(index, OwnedValue::integer(value))
    }

    fn bind_float(&mut self, index: Index, value: f64) -> Result<()> {
        self.bind(index, OwnedValue::float(value))
    }

    fn bind_text(&mut self, index: Index, value: &Text) -> Result<()> {
        let value = value.to_str().map_err(Error::conversion)?;
        self.bind(index, OwnedValue::from(value))
    }

    fn bind_blob(&mut self, index: Index, value: &[u8]) -> Result<()> {
        self.bind(index, OwnedValue::from(value))
    }
}

impl Columns for Memory {
    fn column_count(&self) -> c_int {
        c_int::try_from(self.values.len()).unwrap()
    }

    fn column_type(&self, column: Column) -> ValueType {
        self.get(column)
            .map_or(ValueType::NULL, |value| value.column_type())
    }

    fn column_name(&self, _: Column) -> Option<&Text> {
        None
    }

    fn column_len(&mut self, column: Column) -> Result<usize> {
        if let Ok(text) = self.column_text(column) {
            return Ok(text.as_bytes().len());
        }

        Ok(self.column_blob(column)?.len())
    }

    fn column_integer(&self, column: Column) -> Result<i64> {
        self.get(column)
            .and_then(OwnedValue::as_integer)
            .ok_or_else(|| Error::mismatch("not an integer"))
    }

    fn column_float(&self, column: Column) -> Result<f64> {
        self.get(column)
            .and_then(OwnedValue::as_float)
            .ok_or_else(|| Error::mismatch("not a float"))
    }

    fn column_text(&self, column: Column) -> Result<&Text> {
        self.get(column)
            .and_then(OwnedValue::as_text)
            .ok_or_else(|| Error::mismatch("not text"))
    }

    fn column_blob(&self, column: Column) -> Result<&[u8]> {
        self.get(column)
            .and_then(OwnedValue::as_blob)
            .ok_or_else(|| Error::mismatch("not a blob"))
    }
}

#[derive(Debug, PartialEq, Bind, Row)]
#[sql(named)]
struct Entry<'stmt> {
    id: i64,
    score: f64,
    name: &'stmt str,
    data: &'stmt [u8],
    note: Option<i64>,
}

const ENTRY: Entry<'static> = Entry {
    id: 1,
    score: 2.5,
    name: "Alice",
    data: b"\x01\x02",
    note: None,
};

#[test]
fn round_trip() -> Result<()> {
    let mut stmt = Memory::new(&[c":id", c":score", c":name", c":data", c":note"]);
    ENTRY.bind(&mut stmt)?;
    assert_eq!(Entry::from_row(&mut stmt)?, ENTRY);
    Ok(())
}

#[test]
fn errors_name_the_field() {
    let mut stmt = Memory::new(&[c":id"]);
    let e = ENTRY.bind(&mut stmt).unwrap_err();
    assert_eq!(e.code(), Code::MISMATCH);

    #[derive(Debug, Row)]
    #[allow(dead_code)]
    struct Id {
        id: i64,
    }

    let e = Id::from_row(&mut Memory::new(&[c":id"])).unwrap_err();
    assert_eq!(e.code(), Code::MISMATCH);

    assert_eq!(
        e.to_string(),
        "field `id` from column 0: expected INTEGER but found NULL"
    );
}

#[test]
fn trait_objects() -> Result<()> {
    let mut stmt = Memory::new(&[c":a", c":b"]);
    let params: &mut dyn Parameters = &mut stmt;
    (1i64, "b").bind(params)?;

    let columns: &mut dyn Columns = &mut stmt;
    assert_eq!(<(i64, &str)>::from_row(columns)?, (1, "b"));
    Ok(())
}
