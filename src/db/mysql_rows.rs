use sqlx::{ColumnIndex, Row, ValueRef, mysql::MySqlRow};

pub trait Field: Sized {
    fn field<I: ColumnIndex<MySqlRow> + Copy>(row: &MySqlRow, index: I) -> sqlx::Result<Self>;
}

impl Field for String {
    fn field<I: ColumnIndex<MySqlRow> + Copy>(row: &MySqlRow, index: I) -> sqlx::Result<Self> {
        // Binary collations preserve the byte-exact keys used by SQLite. MySQL
        // can flag even TEXT columns with these collations as binary in its
        // metadata, so accept text bytes and validate UTF-8 explicitly.
        let bytes: Vec<u8> = row.try_get(index)?;
        String::from_utf8(bytes).map_err(|error| sqlx::Error::ColumnDecode {
            index: format!("{index:?}"),
            source: Box::new(error.utf8_error()),
        })
    }
}

macro_rules! native_fields {
    ($($t:ty),+ $(,)?) => {
        $(impl Field for $t {
            fn field<I: ColumnIndex<MySqlRow> + Copy>(row: &MySqlRow, index: I) -> sqlx::Result<Self> {
                row.try_get(index)
            }
        })+
    };
}
native_fields!(i64, bool);

impl<T: Field> Field for Option<T> {
    fn field<I: ColumnIndex<MySqlRow> + Copy>(row: &MySqlRow, index: I) -> sqlx::Result<Self> {
        if row.try_get_raw(index)?.is_null() {
            Ok(None)
        } else {
            T::field(row, index).map(Some)
        }
    }
}

pub trait Record: Sized {
    fn from_mysql(row: &MySqlRow) -> sqlx::Result<Self>;
}
macro_rules! tuples {
    ($($type:ident : $idx:tt),+ $(,)?) => {
        impl<$($type:Field),+> Record for ($($type,)+) {
            fn from_mysql(row: &MySqlRow) -> sqlx::Result<Self> {
                Ok(($($type::field(row, $idx)?,)+))
            }
        }
    }
}
tuples!(A:0);
tuples!(A:0,B:1);
tuples!(A:0,B:1,C:2);
tuples!(A:0,B:1,C:2,D:3);
tuples!(A:0,B:1,C:2,D:3,E:4);
tuples!(A:0,B:1,C:2,D:3,E:4,F:5);
tuples!(A:0,B:1,C:2,D:3,E:4,F:5,G:6);

macro_rules! mysql_record {
    ($name:ident {$($field:ident),+ $(,)?}) => {
        impl $crate::db::mysql_rows::Record for $name {
            fn from_mysql(row: &sqlx::mysql::MySqlRow) -> sqlx::Result<Self> {
                Ok(Self {
                    $($field: $crate::db::mysql_rows::Field::field(row, stringify!($field))?,)+
                })
            }
        }
    }
}
pub(crate) use mysql_record;
