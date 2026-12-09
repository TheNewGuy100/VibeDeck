//! The devices a host has paired, and the only door to a connection: a key that is not here does not get in.
//!
//! The role of a device is decided here, by the host, when its owner confirms the pairing. A controller never
//! says what it may do. The list is kept by the caller (protected storage); this type only holds and checks it,
//! and turns into text and back for that.

use super::protocol::Role;
use super::session::PublicKey;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};

pub const MAX_DEVICES: usize = 16;
const MAX_NAME_CHARS: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrustError {
    Full,
    AlreadyPaired,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Admission {
    Allowed(Role),
    /// Not paired, or revoked. Close the connection; do not say which.
    Refused,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustedDevice {
    /// Base64 of the static key.
    key: String,
    pub name: String,
    pub role: Role,
    pub revoked: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustStore {
    devices: Vec<TrustedDevice>,
}

impl TrustStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// The name is what the device calls itself: it is only shown, never trusted. Controls and surplus are cut.
    pub fn clean_name(name: &str) -> String {
        let cleaned: String = name.chars().filter(|c| !c.is_control()).take(MAX_NAME_CHARS).collect();
        let cleaned = cleaned.trim().to_string();
        if cleaned.is_empty() { "?".to_string() } else { cleaned }
    }

    /// How a paired device is listed: its own name and the app, as in "Moto G35 VibeDeck".
    pub fn device_label(device_name: &str) -> String {
        format!("{} VibeDeck", Self::clean_name(device_name))
    }

    pub fn add(&mut self, key: &PublicKey, name: &str, role: Role) -> Result<(), TrustError> {
        let key = STANDARD.encode(key);
        if self.devices.iter().any(|d| d.key == key && !d.revoked) {
            return Err(TrustError::AlreadyPaired);
        }
        // A revoked device that pairs again is a new record: the old one stays as it was.
        if self.devices.iter().filter(|d| !d.revoked).count() >= MAX_DEVICES {
            return Err(TrustError::Full);
        }
        self.devices.push(TrustedDevice { key, name: Self::clean_name(name), role, revoked: false });
        Ok(())
    }

    /// Pairing as the owner approved it: a key that is already paired (its device lost the room and asks again) keeps
    /// its one record, with the name and the role of this pairing; any other key is added.
    pub fn pair(&mut self, key: &PublicKey, name: &str, role: Role) -> Result<(), TrustError> {
        let encoded = STANDARD.encode(key);
        match self.devices.iter_mut().find(|d| d.key == encoded && !d.revoked) {
            Some(device) => {
                device.name = Self::clean_name(name);
                device.role = role;
                Ok(())
            }
            None => self.add(key, name, role),
        }
    }

    pub fn revoke(&mut self, key: &PublicKey) -> bool {
        let key = STANDARD.encode(key);
        let mut found = false;
        for device in self.devices.iter_mut().filter(|d| d.key == key) {
            device.revoked = true;
            found = true;
        }
        found
    }

    /// The question a host asks of every connection that gets through the handshake.
    pub fn admit(&self, key: &PublicKey) -> Admission {
        let key = STANDARD.encode(key);
        match self.devices.iter().find(|d| d.key == key && !d.revoked) {
            Some(device) => Admission::Allowed(device.role),
            None => Admission::Refused,
        }
    }

    /// The key of a listed device, as the text a caller can give back to revoke it.
    pub fn key_text(device: &TrustedDevice) -> &str {
        &device.key
    }

    pub fn decode_key(text: &str) -> Option<PublicKey> {
        STANDARD.decode(text).ok()?.try_into().ok()
    }

    pub fn active(&self) -> impl Iterator<Item = &TrustedDevice> {
        self.devices.iter().filter(|d| !d.revoked)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// A list that does not read is no list: better to start empty (nobody gets in) than to guess.
    pub fn from_json(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: PublicKey = [1; 32];
    const B: PublicKey = [2; 32];

    #[test]
    fn only_a_paired_key_gets_in_with_the_role_the_host_gave() {
        let mut store = TrustStore::new();
        assert_eq!(store.admit(&A), Admission::Refused);
        store.add(&A, "Phone", Role::Controller).unwrap();
        assert_eq!(store.admit(&A), Admission::Allowed(Role::Controller));
        assert_eq!(store.admit(&B), Admission::Refused);
    }

    #[test]
    fn a_revoked_key_is_out_and_can_be_paired_again_as_new() {
        let mut store = TrustStore::new();
        store.add(&A, "Phone", Role::Controller).unwrap();
        assert!(store.revoke(&A));
        assert_eq!(store.admit(&A), Admission::Refused);
        assert!(!store.revoke(&B));
        store.add(&A, "Phone", Role::Guest).unwrap();
        assert_eq!(store.admit(&A), Admission::Allowed(Role::Guest));
        assert_eq!(store.active().count(), 1);
    }

    #[test]
    fn the_same_key_cannot_be_added_twice_and_the_list_is_bounded() {
        let mut store = TrustStore::new();
        store.add(&A, "Phone", Role::Controller).unwrap();
        assert_eq!(store.add(&A, "Other", Role::Guest), Err(TrustError::AlreadyPaired));
        for n in 0..(MAX_DEVICES - 1) as u8 {
            store.add(&[10 + n; 32], "x", Role::Guest).unwrap();
        }
        assert_eq!(store.add(&B, "one more", Role::Guest), Err(TrustError::Full));
    }

    #[test]
    fn pairing_again_with_a_known_key_renews_its_record() {
        let mut store = TrustStore::new();
        store.pair(&A, "Phone", Role::Guest).unwrap();
        store.pair(&A, "New name", Role::Controller).unwrap();
        assert_eq!(store.active().count(), 1);
        assert_eq!(store.admit(&A), Admission::Allowed(Role::Controller));
        assert_eq!(store.active().next().unwrap().name, "New name");
    }

    #[test]
    fn a_name_is_only_text_to_show() {
        assert_eq!(TrustStore::clean_name("  Pedro's phone \u{7}\n"), "Pedro's phone");
        assert_eq!(TrustStore::clean_name(&"n".repeat(500)).chars().count(), MAX_NAME_CHARS);
        assert_eq!(TrustStore::clean_name("\n\t"), "?");
        assert_eq!(TrustStore::device_label(" Moto G35\n"), "Moto G35 VibeDeck");
    }

    #[test]
    fn the_list_survives_being_saved_and_a_broken_one_is_empty() {
        let mut store = TrustStore::new();
        store.add(&A, "Phone", Role::Controller).unwrap();
        store.revoke(&A);
        store.add(&B, "TV", Role::Guest).unwrap();
        let again = TrustStore::from_json(&store.to_json());
        assert_eq!(again, store);
        assert_eq!(again.admit(&A), Admission::Refused);
        assert_eq!(again.admit(&B), Admission::Allowed(Role::Guest));
        for broken in ["", "{", "[]", r#"{"devices":[{"key":1}]}"#] {
            assert_eq!(TrustStore::from_json(broken).active().count(), 0);
        }
    }
}
