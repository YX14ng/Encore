//! The connections that have not shown their token yet. Anyone who knows the host's port can
//! open one, so they are counted: only so many wait at once, and only a few of those from the
//! same place, so that one computer cannot keep every place taken and the invited outside.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Arc, Mutex};

/// Connections waiting to say hello at once. Without a limit, a flood of silent ones would use
/// up every file Encore may open.
const MAX_WAITING: usize = 16;

/// How many of those may come from the same place.
const MAX_FROM_ONE_PLACE: usize = 4;

/// Who waits to say hello: how many connections from each place.
#[derive(Default)]
pub struct Waiting(Mutex<HashMap<IpAddr, usize>>);

/// A place among the waiting, given back when dropped.
pub struct Turn {
    waiting: Arc<Waiting>,
    place: IpAddr,
}

impl Waiting {
    /// A place for a new connection from `address`, if there is one left for it.
    pub fn admit(self: &Arc<Self>, address: IpAddr) -> Option<Turn> {
        let place = place_of(address);
        let mut held = self.0.lock().ok()?;
        let all: usize = held.values().sum();
        let from_here = held.get(&place).copied().unwrap_or(0);
        if all >= MAX_WAITING || from_here >= MAX_FROM_ONE_PLACE {
            return None;
        }
        held.insert(place, from_here + 1);
        Some(Turn {
            waiting: Arc::clone(self),
            place,
        })
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let Ok(mut held) = self.waiting.0.lock() else {
            return;
        };
        match held.get_mut(&self.place) {
            Some(count) if *count > 1 => *count -= 1,
            _ => {
                held.remove(&self.place);
            }
        }
    }
}

/// Where `address` counts as coming from: itself for IPv4 (also when it arrives on the IPv6
/// socket), and for IPv6 its /64, since a home or a server is given a whole one to pick
/// addresses from.
fn place_of(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(address) => {
            let network = u128::from(address) & !u128::from(u64::MAX);
            IpAddr::V6(Ipv6Addr::from(network))
        }
        address @ IpAddr::V4(_) => address,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(text: &str) -> IpAddr {
        text.parse().expect("an address")
    }

    #[test]
    fn one_place_cannot_take_every_turn() {
        let waiting = Arc::new(Waiting::default());
        let flood: Vec<Turn> = (0..100)
            .filter_map(|_| waiting.admit(address("203.0.113.7")))
            .collect();
        assert_eq!(flood.len(), MAX_FROM_ONE_PLACE);
        assert!(
            waiting.admit(address("198.51.100.20")).is_some(),
            "someone else still gets in"
        );
    }

    #[test]
    fn a_turn_comes_back_when_its_connection_said_hello_or_left() {
        let waiting = Arc::new(Waiting::default());
        let mut turns: Vec<Turn> = (0..MAX_FROM_ONE_PLACE)
            .filter_map(|_| waiting.admit(address("203.0.113.7")))
            .collect();
        assert!(waiting.admit(address("203.0.113.7")).is_none());
        turns.pop();
        assert!(waiting.admit(address("203.0.113.7")).is_some());
        drop(turns);
        assert!(waiting.0.lock().expect("lock").is_empty());
    }

    #[test]
    fn only_so_many_wait_at_once_wherever_they_come_from() {
        let waiting = Arc::new(Waiting::default());
        let turns: Vec<Turn> = (0..100u8)
            .filter_map(|host| waiting.admit(IpAddr::from([198, 51, 100, host])))
            .collect();
        assert_eq!(turns.len(), MAX_WAITING);
    }

    #[test]
    fn addresses_of_one_network_are_one_place() {
        assert_eq!(
            place_of(address("2001:db8:1:2:aaaa::1")),
            place_of(address("2001:db8:1:2:bbbb::9"))
        );
        assert_ne!(
            place_of(address("2001:db8:1:2::1")),
            place_of(address("2001:db8:1:3::1"))
        );
        // An IPv4 guest on the IPv6 socket.
        assert_eq!(
            place_of(address("::ffff:203.0.113.7")),
            address("203.0.113.7")
        );
    }
}
