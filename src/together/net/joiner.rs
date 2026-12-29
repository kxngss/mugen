//! The side of someone who joined: reaching the host, and hearing what comes from there.

use super::ALPN;
use super::Ask;
use super::FROM_HOST;
use super::LAST;
use super::LIVE_WAITING;
use super::News;
use super::Over;
use super::REACH;
use super::Tell;
use super::WAITING;
use super::close;
use super::code;
use super::endpoint;
use super::host_hub::{left, over, public};
use super::join_code::Code;
use super::note;
use super::write;
use crate::together::shared_document::Doc;
use crate::together::wire::{
    self, Hello, Live, MOST_LIVE, Malformed, Note, Table, Tables, VERSION,
};
use iroh::endpoint::{Connection, RecvStream, SendStream};
use iroh::{Endpoint, EndpointAddr, RelayMode, RelayUrl, TransportAddr};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::timeout;

pub(super) async fn run_join(
    code: Code,
    name: String,
    masked: bool,
    mut asks: mpsc::UnboundedReceiver<Ask>,
    tell: Tell,
) -> (Over, Option<Endpoint>) {
    let endpoint = tokio::select! {
        endpoint = endpoint(masked) => endpoint,
        () = left(&mut asks) => return (Over::Left, None),
    };
    let Some(endpoint) = endpoint else {
        return (Over::Offline, None);
    };
    let reached = tokio::select! {
        reached = timeout(REACH, reach(&endpoint, &code, name, masked)) => reached,
        () = left(&mut asks) => return (Over::Left, Some(endpoint)),
    };
    let (connection, send, mut recv) = match reached {
        Ok(Ok(reached)) => reached,
        Ok(Err(over)) => return (over, Some(endpoint)),
        Err(_) => return (Over::Unreachable, Some(endpoint)),
    };
    let tables = Table::new(FROM_HOST);
    let board = tokio::select! {
        board = receive(&mut recv, &tables, &tell) => board,
        () = left(&mut asks) => {
            close(&connection, code::LEFT);
            return (Over::Left, Some(endpoint));
        }
    };
    if let Err(malformed) = board {
        let over = match malformed {
            Some(Malformed) => Over::Broken,
            None => ended(&connection).await,
        };
        close(&connection, code::LEFT);
        return (over, Some(endpoint));
    }
    let (notes, to_write) = mpsc::channel(WAITING);
    let (live, live_to_write) = mpsc::channel(LIVE_WAITING);
    let mut writer = tokio::spawn(write(send, to_write, tables.clone()));
    if let Ok((send, recv)) = connection.open_bi().await {
        let tables = Table::new(0);
        tokio::spawn(write(send, live_to_write, tables.clone()));
        tokio::spawn(follow_live(recv, tables, tell.clone()));
        // The other side hears of the stream with the first thing in it.
        let nowhere = Live {
            page: 0,
            at: None,
            ink: None,
            beam: None,
        };
        let _ = live.try_send(Note::Live {
            who: 0,
            live: nowhere,
        });
    }
    let mut follow = tokio::spawn(follow(recv, tables, tell));
    let over = loop {
        tokio::select! {
            ask = asks.recv() => match ask {
                None | Some(Ask::Leave) => {
                    drop(notes);
                    let _ = timeout(LAST, &mut writer).await;
                    break Over::Left;
                }
                Some(Ask::Ops { count, ops }) => {
                    let note = Note::Ops { count, ops, odd: false };
                    if notes.send(note).await.is_err() {
                        break ended(&connection).await;
                    }
                }
                Some(Ask::Live(one)) => {
                    let _ = live.try_send(Note::Live { who: 0, live: one });
                }
                Some(Ask::Act(act)) => {
                    if notes.send(Note::Act(act)).await.is_err() {
                        break ended(&connection).await;
                    }
                }
                // Only for whoever shares the board.
                Some(
                    Ask::Doc(_) | Ask::Level(..) | Ask::Kick(_) | Ask::Rules(_) | Ask::View(_),
                ) => {}
            },
            malformed = &mut follow => {
                break if malformed.unwrap_or(true) {
                    Over::Broken
                } else {
                    ended(&connection).await
                };
            }
        }
    };
    close(&connection, code::LEFT);
    (over, Some(endpoint))
}

/// How it ended, a moment after nothing came any more.
async fn ended(connection: &Connection) -> Over {
    let closed = timeout(Duration::from_secs(2), connection.closed()).await;
    closed.map_or(Over::Lost, |error| over(&error))
}

/// Finds the other computer and says hello.
async fn reach(
    endpoint: &Endpoint,
    code: &Code,
    name: String,
    masked: bool,
) -> Result<(Connection, SendStream, RecvStream), Over> {
    // It answers through whichever relay is nearest to it.
    let relays: Vec<RelayUrl> = RelayMode::Default.relay_map().urls();
    let relays = relays.into_iter().map(TransportAddr::Relay);
    let to = EndpointAddr::from_parts(code.host, relays);
    let connection = endpoint.connect(to, ALPN).await;
    let connection = connection.map_err(|_| Over::Unreachable)?;
    let hello = Note::Hello(Hello {
        version: VERSION,
        secret: code.secret,
        name,
        masked,
        address: if masked { None } else { public(endpoint) },
    });
    let hello = wire::pack(&hello, &Table::new(0)).map_err(|_| Over::Broken)?;
    let opened = connection.open_bi().await;
    let (mut send, recv) = opened.map_err(|error| over(&error))?;
    if send.write_all(&hello).await.is_err() {
        return Err(ended(&connection).await);
    }
    Ok((connection, send, recv))
}

/// Takes the board in. An error that is not over something malformed is over the connection.
async fn receive(
    from: &mut RecvStream,
    tables: &Tables,
    tell: &Tell,
) -> Result<(), Option<Malformed>> {
    let mut doc = Doc::blank();
    let mut welcome = None;
    let mut later = Vec::new();
    loop {
        let said = note(from, usize::MAX, tables).await.ok_or(None)?;
        match (said.map_err(Some)?, welcome) {
            (Note::Welcome { you }, None) => {
                welcome = Some(you);
                tell.send(News::Reached);
            }
            (Note::Ops { ops, .. }, Some(_)) => {
                doc = doc.with(&ops);
                if !doc.fits() {
                    return Err(Some(Malformed));
                }
            }
            (Note::Ready, Some(you)) if !doc.pages.is_empty() => {
                tell.send(News::Start { you, doc });
                later.into_iter().for_each(|news| tell.send(news));
                return Ok(());
            }
            (Note::People(_), _) => {}
            // Before the board is there, so it is known what may be done with it.
            (Note::State(state), Some(_)) => tell.send(News::State(state)),
            (Note::Authors { names, of }, Some(_)) => later.push(News::Authors { names, of }),
            (Note::View(view), Some(_)) => later.push(News::View(view)),
            _ => return Err(Some(Malformed)),
        }
    }
}

/// Hears what happens to the board until nothing comes any more. Returns whether that was over
/// something malformed.
async fn follow(mut from: RecvStream, tables: Tables, tell: Tell) -> bool {
    while let Some(note) = note(&mut from, usize::MAX, &tables).await {
        tell.send(match note {
            Ok(Note::Ops { ops, .. }) => News::Ops(ops),
            Ok(Note::Ack { count, kept }) => News::Ack { count, kept },
            Ok(Note::People(people)) => News::People(people),
            Ok(Note::State(state)) => News::State(state),
            Ok(Note::Authors { names, of }) => News::Authors { names, of },
            Ok(Note::View(view)) => News::View(view),
            _ => return true,
        });
    }
    false
}

async fn follow_live(mut from: RecvStream, tables: Tables, tell: Tell) {
    while let Some(Ok(Note::Live { who, live })) = note(&mut from, MOST_LIVE, &tables).await {
        tell.send(News::Live(who, live));
    }
}
