//! Finding the host of a Mix Room on the local network by its announcement, when the address saved for it no longer
//! answers (the router gave it another). The announcement carries the host key; only a host with the key that was
//! paired is taken, and the connection that follows checks that key again (a name on the network proves nothing).
//! mDNS stays on the local link: it does not reach other networks.

use std::net::IpAddr;
use std::time::Duration;

pub const SERVICE_TYPE: &str = "_vibedeck-link._tcp.local.";

/// The addresses and the port of the host announcing `key` (its key as the pairing saved it), if one answers in `wait`.
pub fn find(key: &str, wait: Duration) -> Option<(Vec<IpAddr>, u16)> {
    #[cfg(target_os = "android")]
    {
        crate::android_mix_discovery::find(key, wait)
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        use mdns_sd::{IfKind, ServiceDaemon, ServiceEvent};
        use std::time::Instant;
        let daemon = ServiceDaemon::new().ok()?;
        let _ = daemon.disable_interface(IfKind::IPv6);
        let receiver = daemon.browse(SERVICE_TYPE).ok()?;
        let until = Instant::now() + wait;
        let mut result = None;
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            match receiver.recv_timeout(left) {
                Ok(ServiceEvent::ServiceResolved(info)) if info.get_property_val_str("k") == Some(key) => {
                    let addresses: Vec<IpAddr> = info.get_addresses_v4().into_iter().map(IpAddr::V4).collect();
                    if !addresses.is_empty() {
                        result = Some((addresses, info.get_port()));
                        break;
                    }
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        let _ = daemon.shutdown();
        result
    }
    #[cfg(target_os = "ios")]
    {
        let _ = (key, wait);
        None
    }
}
