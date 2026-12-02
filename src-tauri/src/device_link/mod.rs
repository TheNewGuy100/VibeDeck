//! The device link (docs/device-link.md): one device controls the player of another on the local network.
//!
//! Alpha, milestone 1: the core, with no network and no interface. What is here can be tested alone:
//! - `protocol`: the messages, with their limits and the permissions of each role;
//! - `pairing`: the one-time secret of a pairing (what a QR code carries) and its window;
//! - `session`: the Noise handshakes and the encrypted channel;
//! - `trust`: the devices that were paired, and which of them may connect.
//!
//! Nothing here is wired to the app yet.
#![allow(dead_code)]

pub mod pairing;
pub mod protocol;
pub mod session;
pub mod trust;
