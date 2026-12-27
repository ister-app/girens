//! Finding the receivers on the network: they announce themselves with
//! mDNS as `_googlecast._tcp`.

use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};

use mdns_sd::{ServiceDaemon, ServiceEvent};

use crate::Error;

const SERVICE: &str = "_googlecast._tcp.local.";

/// A receiver that announced itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// What stays the same for a receiver, whatever its name and address.
    pub id: String,
    /// The name its owner gave it.
    pub name: String,
    pub model: String,
    pub address: SocketAddr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Found(Found),
    /// By its `id`.
    Lost(String),
}

fn failed(error: mdns_sd::Error) -> Error {
    Error::Discovery(error.to_string())
}

/// The id is the start of the name the receiver announces itself under,
/// which is all that is told when it leaves.
fn id_of(fullname: &str) -> String {
    fullname.strip_suffix(SERVICE).unwrap_or(fullname).trim_end_matches('.').to_string()
}

fn found(service: &mdns_sd::ResolvedService) -> Option<Found> {
    // An address of the old kind first: one of the new kind may only be
    // reachable through one interface, which a socket address does not tell.
    let mut addresses: Vec<IpAddr> = service.addresses.iter().map(|address| address.to_ip_addr()).collect();
    addresses.sort_by_key(|address| !address.is_ipv4());
    let address = *addresses.first()?;
    let property = |key: &str| service.txt_properties.get_property_val_str(key).unwrap_or_default().to_string();
    let id = id_of(&service.fullname);
    let name = Some(property("fn")).filter(|name| !name.is_empty()).unwrap_or_else(|| id.clone());
    Some(Found { id, name, model: property("md"), address: SocketAddr::new(address, service.port) })
}

/// Keeps looking for receivers until it is dropped.
pub struct Watch {
    daemon: ServiceDaemon,
}

impl Watch {
    /// Starts looking; `heard` is called, on a thread of its own, for every
    /// receiver that shows up, changes or leaves.
    pub fn start(heard: impl Fn(Change) + Send + 'static) -> Result<Self, Error> {
        let daemon = ServiceDaemon::new().map_err(failed)?;
        let events = daemon.browse(SERVICE).map_err(failed)?;
        std::thread::Builder::new()
            .name("girens-cast-discover".into())
            .spawn(move || {
                while let Ok(event) = events.recv() {
                    match event {
                        ServiceEvent::ServiceResolved(service) => {
                            if let Some(found) = found(&service) {
                                heard(Change::Found(found));
                            }
                        }
                        ServiceEvent::ServiceRemoved(_, fullname) => heard(Change::Lost(id_of(&fullname))),
                        _ => {}
                    }
                }
            })
            .map_err(Error::Io)?;
        Ok(Watch { daemon })
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}

/// The receivers that answer within this time. It blocks for all of it.
pub fn search(time: Duration) -> Result<Vec<Found>, Error> {
    let daemon = ServiceDaemon::new().map_err(failed)?;
    let events = daemon.browse(SERVICE).map_err(failed)?;
    let until = Instant::now() + time;
    let mut all: Vec<Found> = Vec::new();
    while let Ok(event) = events.recv_deadline(until) {
        if let ServiceEvent::ServiceResolved(service) = event {
            if let Some(found) = found(&service) {
                all.retain(|known| known.id != found.id);
                all.push(found);
            }
        }
    }
    let _ = daemon.shutdown();
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_id_is_the_name_without_the_service() {
        assert_eq!(id_of("Chromecast-abc123._googlecast._tcp.local."), "Chromecast-abc123");
    }
}
