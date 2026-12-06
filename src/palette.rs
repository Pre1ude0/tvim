//! The command palette: the leader keys and the : commands in one list, each with its keys
//! beside it.

use crate::suggest::COMMANDS;

// what the leader's keys do, as the keys after Space
const LEADER: &[(&str, &str)] = &[
    ("find a file by name", "f"),
    ("files you opened recently", "r"),
    ("search every file in the project", "g"),
    ("open files", "b"),
    ("git menu", "G"),
    ("markdown preview", "m"),
    ("rename what's under the cursor", "n"),
    ("what the language server can do here", "ca"),
    ("format the file", "cf"),
    ("symbols in the file", "s"),
    ("symbols across the project", "S"),
    ("problems in every open file", "x"),
    ("zen mode", "z"),
    ("undo history", "u"),
    ("stage the change here", "hs"),
    ("put the change here back", "hr"),
    ("show the change here as it was", "hp"),
];

// commands that want more after them, so choosing one leaves the : line open for it
const TAKES_MORE: &[&str] = &[
    "edit",
    "buffer",
    "set",
    "substitute",
    "read",
    "normal",
    "global",
    "vglobal",
    "move",
    "copy",
    "unmap",
    "rename",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub label: String,
    // its key, quieter, on the right
    pub hint: String,
    // what choosing it types, in vim's notation
    pub keys: String,
}

pub fn items() -> Vec<Item> {
    let leader = LEADER.iter().map(|(what, keys)| Item {
        label: what.to_string(),
        hint: format!("␣{}", keys.chars().map(|c| format!(" {c}")).collect::<String>()),
        keys: format!(" {keys}"),
    });
    let commands = COMMANDS.iter().map(|(name, short, what)| Item {
        label: format!(":{name} · {what}"),
        hint: if short.is_empty() {
            String::new()
        } else {
            format!(":{short}")
        },
        keys: if TAKES_MORE.contains(name) {
            format!(":{name} ")
        } else {
            format!(":{name}<CR>")
        },
    });
    leader.chain(commands).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_commands_both_listed() {
        let items = items();
        let find = items.iter().find(|i| i.label == "find a file by name").unwrap();
        assert_eq!((find.hint.as_str(), find.keys.as_str()), ("␣ f", " f"));
        let code = items.iter().find(|i| i.keys == " ca").unwrap();
        assert_eq!(code.hint, "␣ c a");
        let write = items.iter().find(|i| i.label.starts_with(":write ")).unwrap();
        assert_eq!((write.hint.as_str(), write.keys.as_str()), (":w", ":write<CR>"));
        let edit = items.iter().find(|i| i.label.starts_with(":edit ")).unwrap();
        assert_eq!(edit.keys, ":edit ", "waits for a file name");
        let global = items.iter().find(|i| i.label.starts_with(":global ")).unwrap();
        assert_eq!(global.keys, ":global ", "waits for a pattern and a command");
    }
}
