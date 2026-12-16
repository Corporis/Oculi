//! Send captures somewhere else, without ever making the capture wait.
//!
//! The destination is anything that speaks the public Cerebri API
//! (`POST /api/v1/items`). Oculi shares that format with it and nothing more:
//! no code, no database, no process. A capture is first written to a queue on
//! disk; a thread sends what is there, oldest first, and keeps what it could
//! not send until it can.

mod destination;
mod outbox;
mod wire;

pub use destination::{ConnectError, Connection, Settings, Store};
pub use outbox::{Outbox, State, Status};
pub use wire::{Intent, Item, Source, Verdict};
