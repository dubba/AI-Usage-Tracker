//! JSON that holds sign-ins, without leaving copies of them behind in memory.
//!
//! `serde_json::to_vec` grows its buffer as it writes, and each time the buffer moves the old one
//! is freed with its contents still in it. These functions measure first and then write into one
//! buffer of the right size, which is wiped when it is dropped.
//!
//! This is best effort: text a parser copies while reading, and anything the operating system
//! swapped or a crash dumped, is out of reach.

use serde::Serialize;
use zeroize::Zeroizing;

/// Counts what is written to it and keeps none of it.
#[derive(Default)]
struct Length(usize);

impl std::io::Write for Length {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// How many bytes `value` takes as JSON.
pub(crate) fn length<T: Serialize>(value: &T) -> serde_json::Result<usize> {
    let mut length = Length::default();
    serde_json::to_writer(&mut length, value)?;
    Ok(length.0)
}

/// `value` as JSON, in one buffer that is wiped when dropped.
pub(crate) fn to_vec<T: Serialize>(value: &T) -> serde_json::Result<Zeroizing<Vec<u8>>> {
    let mut json = Zeroizing::new(Vec::with_capacity(length(value)?));
    serde_json::to_writer(&mut *json, value)?;
    Ok(json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_json_is_the_usual_one_and_its_buffer_never_grows() {
        let value = serde_json::json!({ "token": "x\"é\n".repeat(5_000), "n": [1, null, true] });
        let expected = serde_json::to_vec(&value).unwrap();
        assert_eq!(length(&value).unwrap(), expected.len());
        let json = to_vec(&value).unwrap();
        assert_eq!(*json, expected);
        // A buffer that had grown would have spare room.
        assert_eq!(json.capacity(), expected.len());
    }
}
