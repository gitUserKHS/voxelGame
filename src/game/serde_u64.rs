//! TOML integers are signed 64-bit, so full-range `u64` seeds are saved as strings.
//! Loading accepts both forms for older saves.

use serde::{Deserialize, Deserializer, Serializer};

pub fn serialize<S: Serializer>(value: &u64, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&value.to_string())
}

pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either {
        Int(i64),
        Text(String),
    }
    match Either::deserialize(d)? {
        Either::Int(v) => Ok(v as u64),
        Either::Text(t) => t.parse().map_err(serde::de::Error::custom),
    }
}
