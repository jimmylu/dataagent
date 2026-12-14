use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;
use std::time::Duration;

use mysql::prelude::Queryable;
use mysql::{Conn, Row};

use crate::{Error, LocalReader};

enum Signal {
    Cancel,
    Finished,
}

#[derive(Clone)]
pub struct CancelHandle(SyncSender<Signal>);

impl CancelHandle {
    pub fn cancel(&self) {
        let _ = self.0.try_send(Signal::Cancel);
    }
}

pub struct Control {
    events: Receiver<Signal>,
    finish: Finish,
}

struct Finish(SyncSender<Signal>);

impl Drop for Finish {
    fn drop(&mut self) {
        let _ = self.0.try_send(Signal::Finished);
    }
}

pub fn control() -> (CancelHandle, Control) {
    let (sender, events) = sync_channel(1);
    let finish = Finish(sender.clone());
    (CancelHandle(sender), Control { events, finish })
}

impl Control {
    pub(super) fn check(&self) -> Result<(), Error> {
        if self.events.try_recv().is_ok() {
            return Err(Error::Cancelled);
        }
        Ok(())
    }

    pub(super) fn run<T>(
        self,
        reader: &LocalReader,
        connection: &mut Conn,
        job: impl FnOnce(&mut Conn) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.check()?;
        let id = connection.connection_id();
        let owner = session(connection, id)
            .map_err(|_| Error::Session)?
            .ok_or(Error::Session)?;
        self.check()?;
        let Self { events, finish } = self;
        thread::scope(|scope| {
            let monitor = thread::Builder::new()
                .spawn_scoped(scope, move || match events.recv() {
                    Ok(Signal::Finished) => Ok(()),
                    Ok(Signal::Cancel) => {
                        terminate(reader, id, owner)?;
                        Err(Error::Cancelled)
                    }
                    Err(_) => Err(Error::CancelUnconfirmed),
                })
                .map_err(|_| Error::Session)?;
            let result = job(connection);
            drop(finish);
            monitor.join().map_err(|_| Error::CancelUnconfirmed)??;
            result
        })
    }
}

#[derive(PartialEq)]
struct Session {
    host: String,
    login: String,
}

fn session(connection: &mut Conn, id: u32) -> Result<Option<Session>, Error> {
    let rows = connection
        .query::<Row, _>("SHOW PROCESSLIST")
        .map_err(|_| Error::CancelUnconfirmed)?;
    let mut visible = false;
    let mut found = None;
    for row in rows {
        let field = |name: &str| {
            row.get_opt::<String, _>(name)
                .and_then(Result::ok)
                .ok_or(Error::CancelUnconfirmed)
        };
        let current: u32 = field("Id")?.parse().map_err(|_| Error::CancelUnconfirmed)?;
        visible |= current == connection.connection_id();
        if current == id {
            if field("User")? != "metric_reader" || found.is_some() {
                return Err(Error::CancelUnconfirmed);
            }
            found = Some(Session {
                host: field("Host")?,
                login: field("LoginTime")?,
            });
        }
    }
    visible.then_some(found).ok_or(Error::CancelUnconfirmed)
}

fn terminate(reader: &LocalReader, id: u32, owner: Session) -> Result<(), Error> {
    let timeout = Some(Duration::from_secs(2));
    let options = reader
        .options
        .clone()
        .read_timeout(timeout)
        .write_timeout(timeout);
    let mut control = Conn::new(options).map_err(|_| Error::CancelUnconfirmed)?;
    if control.connection_id() == id || session(&mut control, id)? != Some(owner) {
        return Err(Error::CancelUnconfirmed);
    }
    control
        .query_drop(format!("KILL CONNECTION {id}"))
        .map_err(|_| Error::CancelUnconfirmed)?;
    for _ in 0..10 {
        if session(&mut control, id)?.is_none() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(25));
    }
    Err(Error::CancelUnconfirmed)
}
