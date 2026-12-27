//! Messages as lines of text.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::app::Heard;

/// The version of what is said. It changes when one side would misunderstand the other.
pub const PROTOCOL: u32 = 1;

/// What JSON-RPC calls itself.
const VERSION: &str = "2.0";

/// What every program says and is told.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub(crate) enum Common {
    /// The program listens. The first that it says.
    Ready { protocol: u32 },
    /// The program is to end, as if the user had left it.
    Quit,
}

#[derive(Serialize)]
struct Envelope<'a, T> {
    jsonrpc: &'static str,
    #[serde(flatten)]
    message: &'a T,
}

/// The `message` as a line, without its end. A message is an enum with the name of the variant
/// as `method` and what is in it as `params`. `None` if JSON cannot have it, which is logged.
pub fn line(message: &impl Serialize) -> Option<String> {
    let envelope = Envelope {
        jsonrpc: VERSION,
        message,
    };
    serde_json::to_string(&envelope)
        .inspect_err(|error| tracing::error!(%error, "this cannot be said"))
        .ok()
}

/// The line that asks a program to end.
pub fn quit() -> String {
    line(&Common::Quit).unwrap_or_default()
}

/// What a program said with this `line`. `None` if that is not for the caller: a line that makes
/// no sense or something this version does not know is only logged, and so is what all programs
/// say.
pub fn read<T: DeserializeOwned>(line: &str) -> Option<T> {
    let value = message(line)?;
    match serde_json::from_value(value.clone()) {
        Ok(Common::Ready { protocol }) => {
            if protocol != PROTOCOL {
                tracing::warn!(
                    protocol,
                    own = PROTOCOL,
                    "the program is of another version"
                );
            }
            return None;
        }
        Ok(Common::Quit) | Err(_) => {}
    }
    serde_json::from_value(value)
        .inspect_err(|error| tracing::warn!(%error, line, "not understood"))
        .ok()
}

/// What Hub said with this `line`, if it makes sense.
pub(crate) fn hear<T: DeserializeOwned>(line: &str) -> Option<Heard<T>> {
    let value = message(line)?;
    if let Ok(Common::Quit) = serde_json::from_value(value.clone()) {
        return Some(Heard::Quit);
    }
    serde_json::from_value(value)
        .inspect_err(|error| tracing::warn!(%error, line, "not understood"))
        .ok()
        .map(Heard::Asked)
}

/// The message in a `line`.
fn message(line: &str) -> Option<Value> {
    let value: Value = serde_json::from_str(line)
        .inspect_err(|error| tracing::warn!(%error, line, "this is no message"))
        .ok()?;
    let is_message = value
        .get("jsonrpc")
        .is_some_and(|version| version == VERSION);
    if !is_message {
        tracing::warn!(line, "this is no message");
    }
    is_message.then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(PartialEq, Serialize, Deserialize, Debug)]
    #[serde(tag = "method", content = "params", rename_all = "kebab-case")]
    enum Said {
        Page { path: String, page: u32 },
        Nothing,
    }

    #[test]
    fn a_message_is_one_line_of_json_rpc() {
        let page = Said::Page {
            path: "/c/Một \"1\"\n.cbz".into(),
            page: 3,
        };
        let text = line(&page).unwrap();
        assert_eq!(
            text,
            r#"{"jsonrpc":"2.0","method":"page","params":{"path":"/c/Một \"1\"\n.cbz","page":3}}"#
        );
        assert_eq!(read(&text), Some(page));
        assert_eq!(quit(), r#"{"jsonrpc":"2.0","method":"quit"}"#);
        assert_eq!(hear::<Said>(&quit()), Some(Heard::Quit));
        assert_eq!(
            hear(&text),
            Some(Heard::Asked(read::<Said>(&text).unwrap()))
        );
        assert_eq!(read(&line(&Said::Nothing).unwrap()), Some(Said::Nothing));
    }

    #[test]
    fn what_is_not_understood_is_left_out() {
        for text in [
            "",
            "Gtk-WARNING: no theme",
            "{\"jsonrpc\":\"2.0\",\"meth",
            r#"{"method":"nothing"}"#,
            r#"{"jsonrpc":"2.0","method":"dance"}"#,
            r#"{"jsonrpc":"2.0","method":"page","params":{"page":-1}}"#,
            r#"{"jsonrpc":"2.0","method":"ready","params":{"protocol":1}}"#,
            r#"{"jsonrpc":"2.0","method":"ready","params":{"protocol":99}}"#,
        ] {
            assert_eq!(read::<Said>(text), None, "{text}");
            assert_eq!(hear::<Said>(text), None, "{text}");
        }
        // Something more is no harm, so that a message can grow.
        let more = r#"{"jsonrpc":"2.0","method":"page","params":{"path":"a","page":1,"new":2}}"#;
        assert!(read::<Said>(more).is_some());
    }
}
