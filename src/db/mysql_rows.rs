//! 处理 MySQL 字段的解码差异，为业务记录和元组提供统一的行映射。

use sqlx::{ColumnIndex, Row, ValueRef, mysql::MySqlRow};

/// 解码一个字段，处理 MySQL 对文本与二进制列的不同标记。
pub trait Field: Sized {
    fn field<I: ColumnIndex<MySqlRow> + Copy>(row: &MySqlRow, index: I) -> sqlx::Result<Self>;
}

impl Field for String {
    fn field<I: ColumnIndex<MySqlRow> + Copy>(row: &MySqlRow, index: I) -> sqlx::Result<Self> {
        // 二进制排序规则沿用 SQLite 的逐字节比较；MySQL 可能把文本列标记为二进制，
        // 因此按字节读取，再显式校验 UTF-8。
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

// 业务类型为 SQLite 派生行映射，MySQL 映射则复用此处的字段解码规则。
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
