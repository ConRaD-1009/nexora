//! 为 SQLite 与 MySQL 提供统一的类型化查询接口，运行时值始终通过参数绑定。

use super::{Pool, Transaction, mysql_rows};
use sqlx::{
    Arguments, Decode, Encode, FromRow, Row, Type, mysql::MySqlArguments, sqlite::SqliteArguments,
};
use std::marker::PhantomData;

/// 在连接池上执行独立请求，或在调用方已有的事务中复用连接。
pub enum Executor<'a> {
    Pool(&'a Pool),
    Transaction(&'a mut Transaction),
}

impl<'a> From<&'a Pool> for Executor<'a> {
    fn from(pool: &'a Pool) -> Self {
        Self::Pool(pool)
    }
}
impl<'a> From<&'a mut Transaction> for Executor<'a> {
    fn from(tx: &'a mut Transaction) -> Self {
        Self::Transaction(tx)
    }
}

pub struct Query<'q, M = ()> {
    sqlite: &'q str,
    mysql: &'q str,
    sqlite_args: SqliteArguments<'q>,
    mysql_args: MySqlArguments,
    error: Option<sqlx::Error>,
    mapping: PhantomData<M>,
}

pub fn query(sql: &str) -> Query<'_> {
    Query::shared(sql)
}
pub fn query_scalar<O>(sql: &str) -> Query<'_, Scalar<O>> {
    Query::shared(sql)
}
pub fn query_as<O>(sql: &str) -> Query<'_, Record<O>> {
    Query::shared(sql)
}
/// 在同一操作需要不同 SQL 方言时分别提供语句，参数绑定顺序保持一致。
pub fn query_dialect<'q>(sqlite: &'q str, mysql: &'q str) -> Query<'q> {
    Query::new(sqlite, mysql)
}
pub fn rows_dialect<'q, O>(sqlite: &'q str, mysql: &'q str) -> Query<'q, Record<O>> {
    Query::new(sqlite, mysql)
}

impl<'q, M> Query<'q, M> {
    fn shared(sql: &'q str) -> Self {
        Self::new(sql, sql)
    }

    fn new(sqlite: &'q str, mysql: &'q str) -> Self {
        Self {
            sqlite,
            mysql,
            sqlite_args: Default::default(),
            mysql_args: Default::default(),
            error: None,
            mapping: PhantomData,
        }
    }

    /// 同时准备两种驱动的参数，执行时只使用当前后端对应的一份。
    pub fn bind<T>(mut self, value: T) -> Self
    where
        T: Clone
            + Encode<'q, sqlx::Sqlite>
            + Type<sqlx::Sqlite>
            + Encode<'q, sqlx::MySql>
            + Type<sqlx::MySql>
            + 'q,
    {
        if self.error.is_none() {
            self.error = self
                .sqlite_args
                .add(value.clone())
                .and_then(|()| self.mysql_args.add(value))
                .err()
                .map(sqlx::Error::Encode);
        }
        self
    }
}

/// 统一写操作的受影响行数及新增记录 ID。
pub struct ResultInfo {
    affected: u64,
    insert_id: Option<i64>,
}
impl ResultInfo {
    pub fn rows_affected(&self) -> u64 {
        self.affected
    }
    pub fn insert_id(&self) -> sqlx::Result<i64> {
        self.insert_id.ok_or(sqlx::Error::RowNotFound)
    }
}

impl Query<'_> {
    pub async fn execute<'a>(self, executor: impl Into<Executor<'a>>) -> sqlx::Result<ResultInfo> {
        match executor.into() {
            Executor::Pool(pool) => {
                let mut tx = pool.write().await?;
                let result = self.execute_in(&mut tx).await?;
                tx.commit().await?;
                Ok(result)
            }
            Executor::Transaction(tx) => self.execute_in(tx).await,
        }
    }

    async fn execute_in(self, tx: &mut Transaction) -> sqlx::Result<ResultInfo> {
        if let Some(error) = self.error {
            return Err(error);
        }
        Ok(match tx {
            Transaction::Sqlite(tx) => {
                let result = sqlx::query_with(self.sqlite, self.sqlite_args)
                    .execute(&mut **tx)
                    .await?;
                ResultInfo {
                    affected: result.rows_affected(),
                    insert_id: Some(result.last_insert_rowid()),
                }
            }
            Transaction::MySql(tx) => {
                let result = sqlx::query_with(self.mysql, self.mysql_args)
                    .execute(&mut **tx)
                    .await?;
                ResultInfo {
                    affected: result.rows_affected(),
                    insert_id: i64::try_from(result.last_insert_id()).ok(),
                }
            }
        })
    }
}

pub struct Record<O>(PhantomData<O>);
pub struct Scalar<O>(PhantomData<O>);
pub trait Mapping {
    type Output: Send + Unpin;
    fn sqlite(row: sqlx::sqlite::SqliteRow) -> sqlx::Result<Self::Output>;
    fn mysql(row: sqlx::mysql::MySqlRow) -> sqlx::Result<Self::Output>;
}
impl<O> Mapping for Record<O>
where
    O: Send + Unpin + for<'r> FromRow<'r, sqlx::sqlite::SqliteRow> + mysql_rows::Record,
{
    type Output = O;
    fn sqlite(row: sqlx::sqlite::SqliteRow) -> sqlx::Result<O> {
        O::from_row(&row)
    }
    fn mysql(row: sqlx::mysql::MySqlRow) -> sqlx::Result<O> {
        O::from_mysql(&row)
    }
}
impl<O> Mapping for Scalar<O>
where
    O: Send + Unpin + Type<sqlx::Sqlite> + for<'r> Decode<'r, sqlx::Sqlite> + mysql_rows::Field,
{
    type Output = O;
    fn sqlite(row: sqlx::sqlite::SqliteRow) -> sqlx::Result<O> {
        row.try_get(0)
    }
    fn mysql(row: sqlx::mysql::MySqlRow) -> sqlx::Result<O> {
        O::field(&row, 0)
    }
}

// 标量和行映射采用相同的后端分发逻辑，避免事务查询与连接池查询出现行为差异。
macro_rules! fetch {
    ($method:ident, $out:ty) => {
        pub async fn $method<'a>(self, src: impl Into<Executor<'a>>) -> sqlx::Result<$out> {
            if let Some(error) = self.error {
                return Err(error);
            }
            match src.into() {
                Executor::Pool(Pool::Sqlite(db)) => {
                    sqlx::query_with(self.sqlite, self.sqlite_args)
                        .try_map(M::sqlite)
                        .$method(db)
                        .await
                }
                Executor::Pool(Pool::MySql(db)) => {
                    sqlx::query_with(self.mysql, self.mysql_args)
                        .try_map(M::mysql)
                        .$method(db)
                        .await
                }
                Executor::Transaction(Transaction::Sqlite(tx)) => {
                    sqlx::query_with(self.sqlite, self.sqlite_args)
                        .try_map(M::sqlite)
                        .$method(&mut **tx)
                        .await
                }
                Executor::Transaction(Transaction::MySql(tx)) => {
                    sqlx::query_with(self.mysql, self.mysql_args)
                        .try_map(M::mysql)
                        .$method(&mut **tx)
                        .await
                }
            }
        }
    };
}
impl<M: Mapping> Query<'_, M> {
    fetch!(fetch_one, M::Output);
    fetch!(fetch_optional, Option<M::Output>);
    fetch!(fetch_all, Vec<M::Output>);
}
