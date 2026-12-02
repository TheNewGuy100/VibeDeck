//! Lab for the device link (docs/device-link.md). It answers one question per run: on this network, with
//! these two machines, does the discovery work, how fast, and does the connection that follows?
//!
//!   host [--name N] [--port P] [--seconds S]   advertises the service and answers a line on a TCP port
//!   find [--seconds S]                         browses, then tries to connect to every address found
//!   interfaces                                 lists the addresses this machine could announce
//!
//! It sends nothing about any account or about what is playing: the advertisement has a version and a random id.

use mdns_sd::{IfKind, ServiceDaemon, ServiceEvent, ServiceInfo};
use std::io::{BufRead, BufReader, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SERVICE: &str = "_vibedeck-lab._tcp.local.";
const CONNECT_TIMEOUT: Duration = Duration::from_millis(1500);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("host") => host(&args[1..]),
        Some("find") => find(&args[1..]),
        Some("interfaces") => interfaces(),
        Some("crypto-check") => crypto_check(),
        _ => {
            eprintln!("usage: device-link-lab host [--name N] [--port P] [--seconds S] | find [--seconds S] | interfaces");
            2
        }
    };
    std::process::exit(code);
}

fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|arg| arg == name).and_then(|at| args.get(at + 1)).map(String::as_str)
}

fn number(args: &[String], name: &str, default: u64) -> u64 {
    option(args, name).and_then(|value| value.parse().ok()).unwrap_or(default)
}

/// Random enough to tell two runs apart; it is not a secret and not an identity.
fn short_id() -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|time| time.subsec_nanos()).unwrap_or(0);
    format!("{:08x}", nanos ^ std::process::id().rotate_left(16))
}

fn computer_name() -> String {
    let raw = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "vibedeck-lab".into());
    raw.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect()
}

/// The address this machine uses to reach beyond itself: the interface of the local network. Connecting a UDP
/// socket sends nothing; it only makes the system choose the route (and so the interface) for that destination.
fn route_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    socket.connect(("192.0.2.1", 9)).ok()?;
    socket.local_addr().ok().map(|address| address.ip()).filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
}

/// Announces and asks on the local network's interface only, over IPv4. Without it the daemon uses every
/// interface: loopback, the virtual ones of WSL and Hyper-V, and each IPv6 link-local address. `--all-interfaces`
/// turns this off, to compare.
fn limit_to_lan(daemon: &ServiceDaemon, args: &[String]) {
    if args.iter().any(|arg| arg == "--all-interfaces") {
        println!("interfaces: all");
        return;
    }
    match route_address() {
        Some(ip) => {
            let _ = daemon.disable_interface(IfKind::All);
            let _ = daemon.enable_interface(IfKind::Addr(ip));
            let _ = daemon.disable_interface(IfKind::IPv6);
            println!("interfaces: only {ip} (IPv4)");
        }
        None => {
            // No route (no network at all): keep the daemon from announcing loopback and IPv6 anyway.
            let _ = daemon.disable_interface(IfKind::LoopbackV4);
            let _ = daemon.disable_interface(IfKind::LoopbackV6);
            let _ = daemon.disable_interface(IfKind::IPv6);
            println!("interfaces: no route found, only loopback and IPv6 turned off");
        }
    }
}

fn host(args: &[String]) -> i32 {
    let seconds = number(args, "--seconds", 600);
    let id = short_id();
    let name = option(args, "--name").map(str::to_string).unwrap_or_else(|| format!("lab-{id}"));
    let listener = match TcpListener::bind(("0.0.0.0", number(args, "--port", 0) as u16)) {
        Ok(listener) => listener,
        Err(error) => return fail(&format!("could not listen: {error}")),
    };
    let port = listener.local_addr().map(|address| address.port()).unwrap_or(0);
    let daemon = match ServiceDaemon::new() {
        Ok(daemon) => daemon,
        Err(error) => return fail(&format!("could not start mDNS: {error}")),
    };
    limit_to_lan(&daemon, args);
    let host_name = format!("{}.local.", computer_name());
    let properties = [("v", "1"), ("id", id.as_str())];
    let info = match ServiceInfo::new(SERVICE, &name, &host_name, "", port, &properties[..]) {
        // The addresses come from the machine's own interfaces, and follow them when they change.
        Ok(info) => info.enable_addr_auto(),
        Err(error) => return fail(&format!("bad service: {error}")),
    };
    let fullname = info.get_fullname().to_string();
    if let Err(error) = daemon.register(info) {
        return fail(&format!("could not advertise: {error}"));
    }
    println!("advertising {fullname} on port {port} (host {host_name}); Enter, or {seconds} s, to stop");

    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            thread::spawn(move || answer(stream));
        }
    });

    let (stop, stopped) = mpsc::channel::<()>();
    thread::spawn(move || {
        let mut line = String::new();
        // Only a line stops the run. With no terminal the input ends at once, and a dropped sender would
        // stop it too: the sender is kept alive instead, and the time limit decides.
        if matches!(std::io::stdin().read_line(&mut line), Ok(read) if read > 0) {
            let _ = stop.send(());
        } else {
            loop {
                thread::park();
            }
        }
    });
    let _ = stopped.recv_timeout(Duration::from_secs(seconds));

    // The goodbye packet is what lets the others forget this host at once; without it they wait for the TTL.
    if let Ok(done) = daemon.unregister(&fullname) {
        let _ = done.recv_timeout(Duration::from_secs(2));
    }
    thread::sleep(Duration::from_millis(500));
    let _ = daemon.shutdown();
    println!("stopped (goodbye sent)");
    0
}

fn answer(stream: TcpStream) {
    let peer = stream.peer_addr().map(|address| address.to_string()).unwrap_or_default();
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut line = String::new();
    let mut reader = BufReader::new(&stream);
    if reader.read_line(&mut line).is_ok() && !line.is_empty() {
        let mut writer = &stream;
        let _ = writeln!(writer, "pong {}", line.trim_end());
        println!("answered {peer}: {}", line.trim_end());
    }
}

fn find(args: &[String]) -> i32 {
    let seconds = number(args, "--seconds", 15);
    let daemon = match ServiceDaemon::new() {
        Ok(daemon) => daemon,
        Err(error) => return fail(&format!("could not start mDNS: {error}")),
    };
    limit_to_lan(&daemon, args);
    let events = match daemon.browse(SERVICE) {
        Ok(events) => events,
        Err(error) => return fail(&format!("could not search: {error}")),
    };
    let start = Instant::now();
    let deadline = start + Duration::from_secs(seconds);
    let (mut found, mut reached, mut first) = (0, 0, None);
    println!("searching {SERVICE} for {seconds} s");

    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let Ok(event) = events.recv_timeout(left) else { break };
        let at = start.elapsed().as_millis();
        match event {
            ServiceEvent::ServiceResolved(info) => {
                found += 1;
                first.get_or_insert(at);
                let port = info.get_port();
                let mut addresses: Vec<IpAddr> = info.get_addresses().iter().map(|address| address.to_ip_addr()).collect();
                addresses.sort();
                println!("[{at:>5} ms] found {} port {port} addresses {addresses:?}", info.get_fullname());
                for address in addresses {
                    match ping(address, port) {
                        Ok(round_trip) => {
                            reached += 1;
                            println!("          {address}: answered in {round_trip} ms");
                        }
                        Err(error) => println!("          {address}: {error}"),
                    }
                }
            }
            ServiceEvent::ServiceRemoved(_, name) => println!("[{at:>5} ms] gone  {name}"),
            _ => {}
        }
    }
    let _ = daemon.shutdown();
    match first {
        Some(at) => println!("summary: {found} found, first after {at} ms, {reached} address(es) answered"),
        None => println!("summary: nothing found (network that isolates devices or blocks multicast, a VPN, or a firewall?)"),
    }
    if reached > 0 { 0 } else { 1 }
}

/// One line out and back. Link-local IPv6 needs an interface scope, which a plain address does not carry: skipped.
fn ping(address: IpAddr, port: u16) -> Result<u128, String> {
    if let IpAddr::V6(v6) = address {
        if (v6.segments()[0] & 0xffc0) == 0xfe80 {
            return Err("link-local IPv6, not tried".into());
        }
    }
    let start = Instant::now();
    let mut stream = TcpStream::connect_timeout(&SocketAddr::new(address, port), CONNECT_TIMEOUT).map_err(|error| error.to_string())?;
    let _ = stream.set_read_timeout(Some(CONNECT_TIMEOUT));
    writeln!(stream, "ping").map_err(|error| error.to_string())?;
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line).map_err(|error| error.to_string())?;
    if line.starts_with("pong") { Ok(start.elapsed().as_millis()) } else { Err(format!("unexpected answer: {line:?}")) }
}

fn interfaces() -> i32 {
    match if_addrs::get_if_addrs() {
        Ok(list) => {
            for interface in list {
                let ip = interface.ip();
                let kind = match ip {
                    _ if ip.is_loopback() => "loopback",
                    IpAddr::V4(v4) if v4.is_link_local() => "link-local",
                    IpAddr::V6(v6) if (v6.segments()[0] & 0xffc0) == 0xfe80 => "link-local",
                    _ => "usable",
                };
                println!("{:<32} {:<40} {kind}", interface.name, ip);
            }
            0
        }
        Err(error) => fail(&format!("could not list the interfaces: {error}")),
    }
}

/// Pairing handshake candidate, in this process and nowhere near a network: Noise XX with a pre-shared secret
/// (the one a QR code would carry) mixed in at the last message. Each side ends up knowing the other's static
/// key, which is what later connections pin. A wrong secret must fail, and the channel must carry data.
fn crypto_check() -> i32 {
    const PATTERN: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";
    match pair(&[7u8; 32], &[7u8; 32]) {
        Ok(text) => println!("same secret: {text}"),
        Err(error) => return fail(&format!("same secret failed: {error}")),
    }
    match pair(&[7u8; 32], &[8u8; 32]) {
        Ok(_) => return fail("a WRONG secret was accepted"),
        Err(error) => println!("wrong secret: refused as it must ({error})"),
    }
    println!("pattern {PATTERN} ok on {}", std::env::consts::ARCH);
    0
}

fn pair(initiator_secret: &[u8; 32], responder_secret: &[u8; 32]) -> Result<String, String> {
    let params: snow::params::NoiseParams = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s".parse().map_err(|e: snow::Error| e.to_string())?;
    let failed = |e: snow::Error| e.to_string();
    let initiator_keys = snow::Builder::new(params.clone()).generate_keypair().map_err(failed)?;
    let responder_keys = snow::Builder::new(params.clone()).generate_keypair().map_err(failed)?;
    let mut initiator = snow::Builder::new(params.clone())
        .local_private_key(&initiator_keys.private).map_err(failed)?
        .psk(3, initiator_secret).map_err(failed)?
        .build_initiator().map_err(failed)?;
    let mut responder = snow::Builder::new(params)
        .local_private_key(&responder_keys.private).map_err(failed)?
        .psk(3, responder_secret).map_err(failed)?
        .build_responder().map_err(failed)?;
    let (mut wire, mut sink) = ([0u8; 512], [0u8; 512]);
    // -> e   <- e, ee, s, es   -> s, se (and the secret)
    let n = initiator.write_message(&[], &mut wire).map_err(failed)?;
    responder.read_message(&wire[..n], &mut sink).map_err(failed)?;
    let n = responder.write_message(&[], &mut wire).map_err(failed)?;
    initiator.read_message(&wire[..n], &mut sink).map_err(failed)?;
    let n = initiator.write_message(&[], &mut wire).map_err(failed)?;
    responder.read_message(&wire[..n], &mut sink).map_err(failed)?;
    if !initiator.is_handshake_finished() || !responder.is_handshake_finished() {
        return Err("the handshake did not finish".into());
    }
    let knows_responder = initiator.get_remote_static() == Some(&responder_keys.public[..]);
    let knows_initiator = responder.get_remote_static() == Some(&initiator_keys.public[..]);
    let (mut a, mut b) = (initiator.into_transport_mode().map_err(failed)?, responder.into_transport_mode().map_err(failed)?);
    let n = a.write_message(b"ping", &mut wire).map_err(failed)?;
    let read = b.read_message(&wire[..n], &mut sink).map_err(failed)?;
    Ok(format!("static keys exchanged {knows_responder}/{knows_initiator}, channel carried {:?}", String::from_utf8_lossy(&sink[..read])))
}

fn fail(message: &str) -> i32 {
    eprintln!("{message}");
    1
}
