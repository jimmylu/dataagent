use std::sync::Mutex;
use std::time::Duration;

use datafusion::common::ScalarValue;
use metric_compiler::CompiledQuery;
#[cfg(test)]
use metric_compiler::backend::{BackendTarget, Policy};
use metric_compiler::backend::{DorisCandidate, Reason};
use metric_compiler::contract::Column;
use metric_db_host::Address;
use mysql::prelude::Queryable;
use mysql::{Conn, OptsBuilder};

mod control;
mod metadata;
pub use control::{CancelHandle, Control, control};
pub use metadata::Metadata;
mod models;
pub use models::Model;
mod numeric;
use numeric::{Output, parameters, wire_column};
mod policy;
pub use policy::{BoundReader, ItemsBinding};
mod registered;
pub use registered::{Contract, ContractColumn, POLICY as REGISTERED_POLICY, RegisteredBinding};
mod text;
pub use text::QueryResponse;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub rows: usize,
    pub bytes: usize,
    pub timeout_secs: u16,
}

#[derive(Debug, PartialEq, Eq)]
pub struct QueryResult {
    pub wire: Vec<Column>,
    pub schema: Vec<Column>,
    pub rows: Vec<Vec<Option<ScalarValue>>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Configuration,
    InvalidRequest,
    Rejected(Reason),
    Connection,
    Session,
    UnsupportedType,
    Query,
    Timeout,
    Overflow,
    DivideByZero,
    Schema,
    Value,
    RowLimit,
    ByteLimit,
    Cancelled,
    CancelUnconfirmed,
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Doris 只读执行失败 {self:?}")
    }
}

impl std::error::Error for Error {}

fn query_error(error: mysql::Error) -> Error {
    match error {
        mysql::Error::MySqlError(server) if server.code == 1105 => {
            let message = server.message.as_str();
            if message.contains("query timeout") {
                Error::Timeout
            } else if message.contains("[E-255]Arithmetic overflow")
                || message.contains("[INVALID_ARGUMENT]")
                    && message.ends_with(" out of range for type bigint")
            {
                Error::Overflow
            } else if message.ends_with("metric divide by zero") {
                Error::DivideByZero
            } else {
                Error::Query
            }
        }
        mysql::Error::IoError(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
            ) =>
        {
            Error::Timeout
        }
        mysql::Error::IoError(_) => Error::Connection,
        _ => Error::Query,
    }
}

pub struct LocalReader {
    options: OptsBuilder,
    limits: Limits,
    idle: Option<Mutex<Option<Conn>>>,
}

impl LocalReader {
    pub fn new(port: u16, password: &str, limits: Limits) -> Result<Self, Error> {
        Self::at(Address::LOCAL, port, password, limits)
    }

    pub fn at(address: Address, port: u16, password: &str, limits: Limits) -> Result<Self, Error> {
        if port == 0
            || password.is_empty()
            || limits.rows == 0
            || limits.bytes == 0
            || limits.timeout_secs == 0
        {
            return Err(Error::Configuration);
        }
        let options = OptsBuilder::new()
            .ip_or_hostname(Some(address.ip().to_string()))
            .tcp_port(port)
            .prefer_socket(false)
            .user(Some("metric_reader"))
            .pass(Some(password))
            .tcp_connect_timeout(Some(Duration::from_secs(2)))
            .read_timeout(Some(Duration::from_secs(
                u64::from(limits.timeout_secs) + 5,
            )))
            .write_timeout(Some(Duration::from_secs(5)));
        Ok(Self {
            options,
            limits,
            idle: None,
        })
    }

    fn checkout(&self) -> Result<Conn, Error> {
        if let Some(idle) = &self.idle {
            let cached = idle.lock().map_err(|_| Error::Session)?.take();
            if let Some(mut connection) = cached
                && connection.ping().is_ok()
            {
                return Ok(connection);
            }
        }
        Conn::new(self.options.clone()).map_err(|_| Error::Connection)
    }

    fn connect(&self) -> Result<Conn, Error> {
        let mut connection = Conn::new(self.options.clone()).map_err(|_| Error::Connection)?;
        self.configure(&mut connection)?;
        Ok(connection)
    }

    fn configure(&self, connection: &mut Conn) -> Result<(), Error> {
        connection
            .query_drop("USE readonly_lab")
            .map_err(|_| Error::Rejected(Reason::ReadBlocked))?;
        let timeout = self.limits.timeout_secs;
        connection
            .query_drop("SET time_zone = '+00:00'")
            .map_err(|_| Error::Session)?;
        connection
            .query_drop(format!("SET query_timeout = {timeout}"))
            .map_err(|_| Error::Session)?;
        connection
            .query_drop("SET enable_materialized_view_rewrite=false, rewrite_count_distinct_to_bitmap_hll=false, enable_decimal256=false")
            .map_err(|_| Error::Session)?;
        let settings = connection
            .query_first_opt("SELECT @@time_zone, @@query_timeout, @@enable_materialized_view_rewrite, @@rewrite_count_distinct_to_bitmap_hll, @@enable_decimal256, @@sql_select_limit, @@default_order_by_limit")
            .map_err(|_| Error::Session)?
            .ok_or(Error::Session)?
            .map_err(|_| Error::Session)?;
        policy::check_session(settings, timeout)
    }

    #[cfg(test)]
    fn execute(&self, plan: &CompiledQuery, target: &BackendTarget) -> Result<QueryResult, Error> {
        if target.policy != Policy::RemoteOnly {
            return Err(Error::Configuration);
        }
        let candidate = plan
            .emit_doris(target)
            .map_err(|error| Error::Rejected(error.reason))?;
        self.run(plan, candidate, None, |_| Ok(()))
    }

    fn run(
        &self,
        plan: &CompiledQuery,
        candidate: DorisCandidate,
        control: Option<Control>,
        verify: impl FnOnce(&mut Conn) -> Result<(), Error>,
    ) -> Result<QueryResult, Error> {
        if let Some(control) = &control {
            control.check()?;
        }
        let output = Output::new(plan, self.limits)?;
        let params = parameters(&candidate.params)?;
        let mut connection = self.checkout()?;
        let execute = |connection: &mut Conn| {
            self.configure(connection)?;
            verify(connection)?;
            Self::read(connection, output, candidate, params)
        };
        let result = match control {
            Some(control) => control.run(self, &mut connection, execute),
            None => execute(&mut connection),
        }?;
        if let Some(idle) = &self.idle {
            let mut slot = idle.lock().map_err(|_| Error::Session)?;
            if slot.is_none() {
                *slot = Some(connection);
            }
        }
        Ok(result)
    }

    fn read(
        connection: &mut Conn,
        mut output: Output<'_>,
        candidate: DorisCandidate,
        params: Vec<mysql::Value>,
    ) -> Result<QueryResult, Error> {
        let statement = connection.prep(&candidate.sql).map_err(query_error)?;
        let mut result = connection
            .exec_iter(&statement, params)
            .map_err(query_error)?;
        let wire = result
            .columns()
            .as_ref()
            .iter()
            .map(wire_column)
            .collect::<Result<Vec<_>, _>>()?;
        candidate
            .validate_result::<ScalarValue>(&wire, &[])
            .map_err(|_| Error::Schema)?;
        for row in result.iter().ok_or(Error::Schema)? {
            let row = row.map_err(query_error)?;
            output.push((0..row.len()).map(|index| row.as_ref(index)))?;
        }
        if result.iter().is_some() {
            return Err(Error::Schema);
        }
        drop(result);
        connection.close(statement).map_err(query_error)?;
        output.finish(&candidate, wire)
    }
}
