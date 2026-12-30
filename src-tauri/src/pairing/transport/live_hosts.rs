//! The hosts a search finds, each handed over with an open connection as soon as it accepts one,
//! while the search goes on. A browse can return an announcement still cached from a session that
//! ended, or from a device that has left the Wi-Fi (its name carries an address,
//! `discovery::connect_instance_name`, so no lookup weeds it out). Such a host never holds up one
//! that answers, and joining it would show "the link broke" instead of falling back to AirDrop or
//! Quick Share.

use crate::pairing::{
    discovery::{self, Sighting, MAX_DISCOVERED_HOSTS},
    protocol::DiscoveredHost,
};
use futures_util::{future::BoxFuture, stream::FuturesUnordered, StreamExt};
use std::{
    collections::{HashMap, VecDeque},
    net::IpAddr,
    time::Duration,
};
use tokio::{
    net::TcpStream,
    sync::mpsc,
    time::{timeout, Instant},
};
use uuid::Uuid;

/// How long a device the joiner found has to accept a connection before it counts as gone.
const REACHABLE_TIMEOUT: Duration = Duration::from_secs(2);
/// The least it gets, even when the search is nearly over.
const MIN_REACHABLE_TIMEOUT: Duration = Duration::from_millis(500);

/// A host that accepted a connection. The key exchange runs on that same connection: the host
/// takes one that closes without it as a bad attempt and pauses before the next.
pub struct ConnectedHost {
    pub host: DiscoveredHost,
    pub stream: TcpStream,
}

#[derive(PartialEq)]
enum Contact {
    /// Connecting, or connected.
    Made,
    /// It did not answer. Tried again when the search reports it again.
    Gone,
}

pub struct LiveHosts {
    sightings: mpsc::Receiver<Sighting>,
    searching: bool,
    deadline: Instant,
    connecting: FuturesUnordered<BoxFuture<'static, (Uuid, Option<ConnectedHost>)>>,
    known: HashMap<Uuid, Contact>,
    ready: VecDeque<ConnectedHost>,
    /// Why the search has found no one, if it is not simply that no one is there.
    problem: Option<String>,
}

impl LiveHosts {
    /// Searches the local network for at most `within`.
    pub fn search(within: Duration) -> Self {
        Self::follow(discovery::search(within), within)
    }

    pub(crate) fn follow(sightings: mpsc::Receiver<Sighting>, within: Duration) -> Self {
        Self {
            sightings,
            searching: true,
            deadline: Instant::now() + within,
            connecting: FuturesUnordered::new(),
            known: HashMap::new(),
            ready: VecDeque::new(),
            problem: None,
        }
    }

    /// Waits until a host has answered, or says why none did.
    pub async fn found_one(&mut self) -> Result<(), String> {
        if self.ready.is_empty() {
            let first = self.next().await;
            self.ready.extend(first);
        }
        if self.ready.is_empty() {
            Err(self
                .problem
                .clone()
                .unwrap_or_else(|| discovery::NOT_FOUND.to_string()))
        } else {
            Ok(())
        }
    }

    /// How many devices were found that did not answer.
    pub fn gone(&self) -> usize {
        self.known
            .values()
            .filter(|contact| **contact == Contact::Gone)
            .count()
    }

    /// The next host that answers; `None` once the search is over. Nothing is lost if this is
    /// dropped before it finishes.
    pub async fn next(&mut self) -> Option<ConnectedHost> {
        loop {
            if let Some(host) = self.ready.pop_front() {
                return Some(host);
            }
            if !self.searching && self.connecting.is_empty() {
                return None;
            }
            tokio::select! {
                sighting = self.sightings.recv(), if self.searching => match sighting {
                    Some(Sighting::Host(host)) => self.connect(host),
                    Some(Sighting::Problem(problem)) => self.problem = Some(problem),
                    None => self.searching = false,
                },
                Some((id, connected)) = self.connecting.next(), if !self.connecting.is_empty() => {
                    match connected {
                        Some(host) => self.ready.push_back(host),
                        None => {
                            self.known.insert(id, Contact::Gone);
                        }
                    }
                }
            }
        }
    }

    fn connect(&mut self, host: DiscoveredHost) {
        let id = host.session_id;
        match self.known.get(&id) {
            Some(Contact::Made) => return,
            None if self.known.len() >= MAX_DISCOVERED_HOSTS => return,
            Some(Contact::Gone) | None => {}
        }
        self.known.insert(id, Contact::Made);
        // Within what is left of the search, so the file route waits no longer for a gone device.
        let within = self
            .deadline
            .saturating_duration_since(Instant::now())
            .clamp(MIN_REACHABLE_TIMEOUT, REACHABLE_TIMEOUT);
        self.connecting.push(Box::pin(async move {
            let stream = open_connection(&host, within).await;
            (id, stream.map(|stream| ConnectedHost { host, stream }))
        }));
    }
}

async fn open_connection(host: &DiscoveredHost, within: Duration) -> Option<TcpStream> {
    let ip = host.host.parse::<IpAddr>().ok()?;
    crate::platform::lan_binding::route_pairing_connection(ip).await;
    timeout(within, TcpStream::connect((ip, host.port)))
        .await
        .ok()?
        .ok()
}
