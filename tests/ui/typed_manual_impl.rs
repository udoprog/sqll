use sqll::{TypedColumn, TypedRow};

enum ManualRow {}

impl TypedRow for ManualRow {
    type Row<'stmt> = &'stmt str;
}

enum ManualColumn {}

impl TypedColumn for ManualColumn {
    type Column<'stmt> = &'stmt str;
}

fn main() {}
