//! JSON out of a file, with a bound on what it takes in memory. Three bytes of text (`{},`) become some eighty, so a
//! limit on the text alone would let a file of a few megabytes, packed small, take all the memory there is.

use serde_json::Value;

/// Values one file's JSON may hold: some two million points, where a full figure has thousands.
const MOST_VALUES: usize = 20_000_000;

pub const TOO_MUCH: &str = "Could not open project - it holds far more data than a project should contain.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonError {
    TooMuch,
    NotJson,
}

pub fn parse(text: &str) -> Result<Value, JsonError> {
    parse_up_to(text, MOST_VALUES)
}

/// Every value but the first follows one of these, so their number is never less than the values; marks inside
/// names only count for more.
fn parse_up_to(text: &str, most: usize) -> Result<Value, JsonError> {
    if text.bytes().filter(|b| matches!(b, b',' | b':' | b'[' | b'{')).count() > most {
        return Err(JsonError::TooMuch);
    }
    serde_json::from_str(text).map_err(|_| JsonError::NotJson)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_it_would_take_in_memory_is_known_before_it_is_read() {
        let many = |n: usize| format!("[{}{{}}]", "{},".repeat(n - 1));
        assert_eq!(parse_up_to(&many(100), 200).unwrap().as_array().unwrap().len(), 100);
        assert_eq!(parse_up_to(&many(101), 200), Err(JsonError::TooMuch));
        assert_eq!(parse_up_to("[1,", 200), Err(JsonError::NotJson));
    }
}
