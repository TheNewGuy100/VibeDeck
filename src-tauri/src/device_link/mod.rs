//! The device link (docs/device-link.md): one device controls the player of another on the local network.
//!
//! Alpha, milestones 1 and 2: the core and the host connection, tested over loopback with a fake player.
//! `wire` frames TCP, `host` serves a connection, `client` is the controller side. What is here can be tested alone:
//! - `protocol`: the messages, with their limits and the permissions of each role;
//! - `pairing`: the one-time secret of a pairing (what a QR code carries) and its window;
//! - `session`: the Noise handshakes and the encrypted channel;
//! - `trust`: the devices that were paired, and which of them may connect.
//!
//! Nothing here is wired to the app yet.
#![allow(dead_code)]

pub mod client;
pub mod host;
pub mod pairing;
pub mod protocol;
pub mod session;
pub mod trust;
pub mod wire;
