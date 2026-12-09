//! The device link (docs/device-link.md): one device controls the player of another on the local network.
//!
//! Alpha, milestones 1 and 2: the core and the host connection, tested over loopback with a fake player.
//! `wire` frames TCP, `host` serves a connection, `client` is the controller side. What is here can be tested alone:
//! - `protocol`: the messages, with their limits and the permissions of each role;
//! - `pairing`: the one-time secret of a pairing (what a QR code carries) and its window;
//! - `session`: the Noise handshakes and the encrypted channel;
//! - `trust`: the devices that were paired, and which of them may connect.
//!
//! `service` (desktop) is the host inside the app; its commands are registered in debug builds only, for now.
#![allow(dead_code)]

pub mod app_backend;
pub mod client;
pub mod discovery;
pub mod host;
pub mod pairing;
pub mod protocol;
pub mod queue_ops;
pub mod remote;
pub mod remote_service;
pub mod session;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod service;
pub mod trust;
pub mod wire;
