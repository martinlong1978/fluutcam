// SPDX-License-Identifier: MIT OR Apache-2.0

//! The keyboard shortcuts (S 08 §8.8, #112): the keys of every command, the
//! user's changes to them, and which keys cannot be given away. No `egui`
//! here: a key is its `egui` name.

use super::ribbon::Command;
use std::collections::BTreeMap;

/// A key with its modifiers. `command` is Ctrl, or Cmd on macOS.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Chord {
    pub command: bool,
    pub alt: bool,
    pub shift: bool,
    /// `egui`'s name of the key: `A`, `7`, `F2`, `Delete`.
    pub key: String,
}

/// Keys a text field uses with Ctrl.
const TEXT_KEYS: [&str; 14] = [
    "A",
    "H",
    "U",
    "W",
    "Y",
    "Z",
    "Left",
    "Right",
    "Up",
    "Down",
    "Home",
    "End",
    "Backspace",
    "Delete",
];

/// Why a chord cannot be given to a command.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Reserved {
    /// Copy, cut and paste never reach the program as keys.
    Clipboard,
    /// Escape, Tab, Enter, Space and the arrows work the window.
    Window,
    /// Ctrl with plus, minus or zero sizes the whole window.
    Zoom,
    /// Opens the command palette.
    Palette,
}

impl Reserved {
    pub fn message_id(self) -> &'static str {
        match self {
            Reserved::Clipboard => "shortcuts-reserved-clipboard",
            Reserved::Window => "shortcuts-reserved-window",
            Reserved::Zoom => "shortcuts-reserved-zoom",
            Reserved::Palette => "shortcuts-reserved-palette",
        }
    }
}

impl Chord {
    /// Ctrl and a key.
    pub fn ctrl(key: &str) -> Chord {
        Chord {
            command: true,
            alt: false,
            shift: false,
            key: key.to_owned(),
        }
    }

    pub fn ctrl_shift(key: &str) -> Chord {
        Chord {
            shift: true,
            ..Chord::ctrl(key)
        }
    }

    /// A key with no modifier.
    pub fn plain(key: &str) -> Chord {
        Chord {
            command: false,
            ..Chord::ctrl(key)
        }
    }

    /// As shown, for example `Ctrl+Shift+S`, or `Cmd+Shift+S` on macOS.
    pub fn text(&self) -> String {
        self.text_for(cfg!(target_os = "macos"))
    }

    /// As [`Chord::text`], for either platform.
    pub fn text_for(&self, mac: bool) -> String {
        let mut s = String::new();
        if self.command {
            s.push_str(if mac { "Cmd+" } else { "Ctrl+" });
        }
        if self.alt {
            s.push_str("Alt+");
        }
        if self.shift {
            s.push_str("Shift+");
        }
        s.push_str(if self.key == "Delete" {
            "Del"
        } else {
            &self.key
        });
        s
    }

    /// Reads [`Chord::text`] of either platform; `None` when it is no chord.
    pub fn parse(text: &str) -> Option<Chord> {
        let mut c = Chord::plain("");
        let mut rest = text;
        while let Some((word, after)) = rest.split_once('+') {
            match word {
                "Ctrl" | "Cmd" => c.command = true,
                "Alt" => c.alt = true,
                "Shift" => c.shift = true,
                _ => return None,
            }
            rest = after;
        }
        c.key = match rest {
            "" => return None,
            "Del" => "Delete".to_owned(),
            k => k.to_owned(),
        };
        Some(c)
    }

    pub fn reserved(&self) -> Option<Reserved> {
        let key = self.key.as_str();
        if self.command && !self.alt {
            match key {
                "C" | "X" | "V" => return Some(Reserved::Clipboard),
                "Plus" | "Minus" | "Equals" | "0" => return Some(Reserved::Zoom),
                "K" if !self.shift => return Some(Reserved::Palette),
                _ => {}
            }
        }
        let window = matches!(
            key,
            "Escape" | "Tab" | "Enter" | "Space" | "Left" | "Right" | "Up" | "Down"
        );
        (!self.command && !self.alt && window).then_some(Reserved::Window)
    }

    /// Whether a text field needs the key, so the command waits while the
    /// user types: any key without Ctrl (Alt too, since `AltGr` types
    /// characters), and the editing chords.
    pub fn needed_by_text(&self) -> bool {
        !self.command || self.alt || TEXT_KEYS.contains(&self.key.as_str())
    }
}

/// Why a change was refused.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refused {
    Reserved(Reserved),
    /// Another command has the chord.
    Used {
        chord: Chord,
        by: Command,
    },
}

/// The keys of the commands: the defaults, and the user's changes.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Keymap {
    /// By command id. An empty list: the command has no key.
    changes: BTreeMap<String, Vec<Chord>>,
}

impl Keymap {
    /// From the settings file. An id or a chord that is not known (an older
    /// or hand-edited file) is left out.
    pub fn from_settings(stored: &BTreeMap<String, Vec<String>>) -> Keymap {
        let all = Command::all();
        let changes = stored
            .iter()
            .filter(|(id, _)| all.iter().any(|c| c.id() == id.as_str()))
            .filter_map(|(id, texts)| {
                let chords: Vec<Chord> = texts
                    .iter()
                    .filter_map(|t| Chord::parse(t))
                    .filter(|c| c.reserved().is_none())
                    .collect();
                // Nothing readable: the default, not "no key".
                (texts.is_empty() || !chords.is_empty()).then(|| (id.clone(), chords))
            })
            .collect();
        Keymap { changes }
    }

    pub fn to_settings(&self) -> BTreeMap<String, Vec<String>> {
        self.changes
            .iter()
            .map(|(id, chords)| {
                let texts = chords.iter().map(|c| c.text_for(false)).collect();
                (id.clone(), texts)
            })
            .collect()
    }

    /// The chords that run `c`. A default chord that the user gave to
    /// another command is not among them.
    pub fn chords(&self, c: Command) -> Vec<Chord> {
        if let Some(own) = self.changes.get(c.id()) {
            return own.clone();
        }
        let mut chords = c.default_chords();
        chords.retain(|d| !self.changes.values().any(|v| v.contains(d)));
        chords
    }

    /// The keys as tooltips and lists show them: the first chord.
    pub fn text(&self, c: Command) -> Option<String> {
        self.chords(c).first().map(Chord::text)
    }

    /// All the chords, for the list of shortcuts.
    pub fn all_text(&self, c: Command) -> String {
        let texts: Vec<String> = self.chords(c).iter().map(Chord::text).collect();
        texts.join(", ")
    }

    pub fn is_changed(&self, c: Command) -> bool {
        self.changes.contains_key(c.id())
    }

    pub fn any_changed(&self) -> bool {
        !self.changes.is_empty()
    }

    /// The command, other than `but`, that `chord` runs.
    pub fn used_by(&self, chord: &Chord, but: Command) -> Option<Command> {
        Command::all()
            .into_iter()
            .find(|&c| c != but && self.chords(c).contains(chord))
    }

    fn store(&mut self, c: Command, chords: Vec<Chord>) {
        if chords == c.default_chords() {
            self.changes.remove(c.id());
        } else {
            self.changes.insert(c.id().to_owned(), chords);
        }
    }

    /// Gives `c` the one chord, or none. Refused for a reserved chord and
    /// for one another command has.
    pub fn set(&mut self, c: Command, chord: Option<Chord>) -> Result<(), Refused> {
        if let Some(chord) = &chord {
            if let Some(why) = chord.reserved() {
                return Err(Refused::Reserved(why));
            }
            if let Some(by) = self.used_by(chord, c) {
                return Err(Refused::Used {
                    chord: chord.clone(),
                    by,
                });
            }
        }
        self.store(c, chord.into_iter().collect());
        Ok(())
    }

    /// Takes `chord` from every other command.
    fn free(&mut self, chord: &Chord, keeper: Command) {
        while let Some(other) = self.used_by(chord, keeper) {
            let mut left = self.chords(other);
            left.retain(|c| c != chord);
            self.store(other, left);
        }
    }

    /// As [`Keymap::set`], taking the chord from the command that has it.
    pub fn take(&mut self, c: Command, chord: Chord) -> Result<(), Refused> {
        self.free(&chord, c);
        self.set(c, Some(chord))
    }

    /// Back to the default keys of `c`. Refused when another command has
    /// one of them now.
    pub fn reset(&mut self, c: Command) -> Result<(), Refused> {
        for chord in c.default_chords() {
            if let Some(by) = self.used_by(&chord, c) {
                return Err(Refused::Used { chord, by });
            }
        }
        self.changes.remove(c.id());
        Ok(())
    }

    /// As [`Keymap::reset`], taking the default keys back.
    pub fn take_back(&mut self, c: Command) {
        for chord in c.default_chords() {
            self.free(&chord, c);
        }
        self.changes.remove(c.id());
    }

    pub fn reset_all(&mut self) {
        self.changes.clear();
    }
}

#[cfg(test)]
mod tests;
