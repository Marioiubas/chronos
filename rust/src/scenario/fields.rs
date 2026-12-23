//! Reading one value of a `chronos-scenario/1` object: what every modelled system's reader needs.

use crate::error::{argument, Result};
use crate::evidence::Json;

pub fn text(json: &Json, key: &str) -> Result<String> {
    match json.get(key) {
        None => argument(format!("Missing the key {key}")),
        Some(Json::Str(text)) => Ok(text.clone()),
        Some(_) => argument(format!("{key} must be text")),
    }
}

pub fn int(json: &Json, key: &str) -> Result<i64> {
    match json.get(key) {
        None => argument(format!("Missing the key {key}")),
        Some(Json::Int(value)) => {
            i64::try_from(*value).or_else(|_| argument(format!("{key} is out of range: {value}")))
        }
        Some(_) => argument(format!("{key} must be an integer")),
    }
}

pub fn ranged(json: &Json, key: &str, low: i64, high: i64) -> Result<i64> {
    let value = int(json, key)?;
    if !(low..=high).contains(&value) {
        return argument(format!("{key} must be {low} to {high}: {value}"));
    }
    Ok(value)
}

pub fn at_of(entry: &Json, horizon: i64) -> Result<i64> {
    let at = int(entry, "at")?;
    if !(1..=horizon).contains(&at) {
        return argument(format!("at must be 1 to the horizon {horizon}: {at}"));
    }
    Ok(at)
}

pub fn only_keys(entry: &Json, keys: &[&str], what: &str) -> Result<()> {
    let Json::Object(fields) = entry else {
        return argument(format!("A {what} entry is an object"));
    };
    for (key, _) in fields {
        if !keys.contains(&key.as_str()) {
            return argument(format!("Unknown key {key} in a {what} entry"));
        }
    }
    Ok(())
}
