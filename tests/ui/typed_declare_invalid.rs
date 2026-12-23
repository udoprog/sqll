use sqll::{Columns, FromColumn, Ref, Result, Row, TypedColumn, TypedRow, Value, ty};

#[derive(Row)]
struct Person<'stmt> {
    name: &'stmt str,
}

#[derive(FromColumn)]
struct Name<'stmt> {
    value: &'stmt str,
}

struct Custom;

impl FromColumn<'_> for Custom {
    type Type = ty::Integer;

    fn from_column<S>(_: &S, _: ty::Integer) -> Result<Self>
    where
        S: ?Sized + Columns,
    {
        Ok(Self)
    }
}

fn row<T: TypedRow>() {}

fn column<T: TypedColumn>() {}

fn main() {
    // Borrowing has to be declared through a marker.
    column::<&'static str>();
    column::<Option<&'static [u8]>>();
    column::<Value<'static>>();
    column::<Name<'static>>();
    row::<(&'static str, i32)>();
    row::<Person<'static>>();

    // Only types which can be read by reference can be used in `Ref`.
    column::<Ref<i32>>();
    column::<Ref<String>>();
    column::<Ref<[u8; 4]>>();
    column::<Ref<[i32]>>();
    column::<Ref<Ref<str>>>();

    // These are not single columns.
    column::<()>();
    column::<(i32,)>();
    row::<((i32,), i32)>();
    row::<Option<(i32, i32)>>();

    // There is no way to tell these apart.
    column::<Option<Option<i32>>>();

    // Implemented by hand, or not at all.
    column::<Custom>();
    column::<char>();
}
