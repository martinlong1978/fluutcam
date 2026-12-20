// SPDX-License-Identifier: MIT OR Apache-2.0

//! The post options of a machine in the Machines window (#111): one form
//! built from the option table of the machine's default post. The texts of
//! an option (its name, help, unit and choices) are the post's, so they are
//! data here, not messages.
//!
//! - An option without a value has the post's default (or the value of the
//!   machine this one extends). A value given here is stored, also when it
//!   equals the default; **Use default** takes it out again.
//! - A value from the file stays as it is until it is changed here, so one
//!   the post does not accept is shown with its reason, and a length is not
//!   rounded by a project in inches.
//! - A value the default post does not declare is never changed, with one
//!   exception: when the post is changed here, the values that only the old
//!   post had are dropped, and the window names them first.

use super::{Errors, Field, MachineEditor};
use crate::posts::PostChoice;
use crate::text::{data, tr, tr_args};
use crate::vm::entry::{EntryUnit, evaluate, length_unit};
use fluut_i18n::{format_number, unit_symbol};
use fluut_model::FieldKind;
use fluut_model::project::DisplayUnit;
use fluut_post::{OptionProblem, OptionType, OptionValue, PostOption};
use std::collections::BTreeMap;
use toml::Value;

/// A value given to an option.
#[derive(Clone, PartialEq, Debug)]
pub enum OptionEntry {
    /// From the file, or chosen from a list: as it is in the file.
    Stored(Value),
    /// A number or text as typed, and its value when the post takes it.
    Typed(String, Option<Value>),
}

/// An option as the form shows it.
#[derive(Clone, PartialEq, Debug)]
pub struct OptionRow {
    pub name: String,
    /// The post's declaration, with what the machine changes in it.
    pub def: PostOption,
    /// The value given here, if there is one.
    pub entry: Option<OptionEntry>,
    /// The value of the machine this one extends, if that gives one.
    pub inherited: Option<Value>,
    unit: DisplayUnit,
}

/// A value that saving takes out of the file, as its new post does not have
/// the option.
#[derive(Clone, PartialEq, Debug)]
pub struct Dropped {
    pub name: String,
    /// The option's label and value, for the message.
    pub text: String,
}

/// What a number with the unit `unit` measures. Lengths and feeds are shown
/// in the project's unit.
fn kind(unit: &str) -> FieldKind {
    match unit {
        "mm" => FieldKind::Length,
        "mm/min" => FieldKind::Feed,
        _ => FieldKind::Count,
    }
}

/// `v` as a file has it: a whole number without a point, and without the
/// noise of a unit conversion.
fn stored(v: f64) -> Value {
    let r = (v * 1e6).round() / 1e6;
    let v = if (r - v).abs() <= 1e-9 * v.abs().max(1.0) {
        r
    } else {
        v
    };
    if v.fract() == 0.0 && v.abs() < 1e15 {
        Value::Integer(v as i64)
    } else {
        Value::Float(v)
    }
}

fn yes_no(b: bool) -> String {
    tr(if b { "inspector-yes" } else { "inspector-no" })
}

impl OptionRow {
    pub fn label(&self) -> String {
        data(self.def.shown_label(&self.name))
    }

    pub fn help(&self) -> String {
        data(&self.def.help)
    }

    pub fn ty(&self) -> OptionType {
        self.def.ty.unwrap_or(OptionType::Text)
    }

    /// The unit shown beside a number; empty for none.
    pub fn unit_label(&self) -> String {
        match kind(&self.def.unit) {
            FieldKind::Count => data(&self.def.unit),
            k => unit_symbol(EntryUnit::of(k, self.unit).dim, length_unit(self.unit)).to_owned(),
        }
    }

    fn scale(&self) -> EntryUnit {
        EntryUnit::of(kind(&self.def.unit), self.unit)
    }

    /// Six decimals: a blend tolerance of 0.01 mm is 0.000394 in.
    fn number(&self, v: f64) -> String {
        format_number(v / self.scale().scale, 6, &crate::text::locale())
    }

    fn quantity(&self, v: f64) -> String {
        match self.unit_label().as_str() {
            "" => self.number(v),
            u => format!("{} {u}", self.number(v)),
        }
    }

    /// `v` in the box of the option: one of the wrong type as the file has
    /// it.
    fn value_text(&self, v: &Value) -> String {
        match (self.ty(), v) {
            (OptionType::Number, Value::Integer(i)) => self.number(*i as f64),
            (OptionType::Number, Value::Float(f)) => self.number(*f),
            (OptionType::Text, Value::String(s)) => data(s),
            (OptionType::Choice, Value::String(s)) => data(self.def.choice_label(s)),
            (OptionType::Bool, Value::Boolean(b)) => yes_no(*b),
            _ => data(v.to_string()),
        }
    }

    /// `v` in a sentence, with its unit.
    fn value_words(&self, v: &Value) -> String {
        match self.def.check(&self.name, v) {
            Ok(OptionValue::Num(n)) => self.quantity(n),
            Ok(OptionValue::Text(s)) if s.is_empty() => tr("machines-option-empty"),
            _ => self.value_text(v),
        }
    }

    /// The text of the option's box or list now; empty without a value.
    pub fn text(&self) -> String {
        match &self.entry {
            None => String::new(),
            Some(OptionEntry::Typed(t, _)) => t.clone(),
            Some(OptionEntry::Stored(v)) => self.value_text(v),
        }
    }

    /// What applies without a value here: the value of the machine this one
    /// extends, else the post's default.
    fn base(&self) -> Option<Value> {
        self.inherited
            .clone()
            .or_else(|| self.def.value.clone())
            .or_else(|| self.def.default.clone())
    }

    /// The text of [`OptionRow::base`], for an empty box.
    pub fn hint(&self) -> String {
        self.base()
            .map_or_else(String::new, |v| self.value_text(&v))
    }

    /// The list entry for no value here.
    pub fn default_choice(&self) -> String {
        let value = self
            .base()
            .map_or_else(String::new, |v| self.value_words(&v));
        tr_args("machines-option-default-choice", &[("value", &value)])
    }

    /// What applies without a value here, and the allowed range, both in the
    /// unit beside the box. Empty for a list that shows its default.
    pub fn note(&self) -> String {
        let mut parts = Vec::new();
        let base = self.hint();
        if self.inherited.is_some() {
            parts.push(tr_args("machines-option-inherited", &[("value", &base)]));
        } else if self.entry.is_some() || !self.is_list() {
            let base = if base.is_empty() {
                tr("machines-option-empty")
            } else {
                base
            };
            parts.push(tr_args("machines-option-default", &[("value", &base)]));
        }
        if self.ty() == OptionType::Number {
            let range = match (self.def.min, self.def.max) {
                (Some(lo), Some(hi)) => Some(tr_args(
                    "machines-option-range",
                    &[("min", &self.number(lo)), ("max", &self.number(hi))],
                )),
                (Some(lo), None) => Some(tr_args(
                    "machines-option-from",
                    &[("min", &self.number(lo))],
                )),
                (None, Some(hi)) => {
                    Some(tr_args("machines-option-to", &[("max", &self.number(hi))]))
                }
                (None, None) => None,
            };
            parts.extend(range);
        }
        parts.join(" ")
    }

    /// The option is shown as a list, not a box.
    pub fn is_list(&self) -> bool {
        matches!(self.ty(), OptionType::Choice | OptionType::Bool)
    }

    /// The choices of a list: the value and its name. A `choice` option has
    /// the post's, a yes or no option the two.
    pub fn choices(&self) -> Vec<(Value, String)> {
        match self.ty() {
            OptionType::Choice => self
                .def
                .choices
                .iter()
                .map(|c| (Value::String(c.clone()), data(self.def.choice_label(c))))
                .collect(),
            OptionType::Bool => [true, false]
                .map(|b| (Value::Boolean(b), yes_no(b)))
                .to_vec(),
            _ => Vec::new(),
        }
    }

    /// The value in use here: `None` for the default, or why the post does
    /// not take it.
    pub fn value(&self) -> Result<Option<Value>, String> {
        let v = match &self.entry {
            None => return Ok(None),
            Some(OptionEntry::Stored(v)) => v.clone(),
            Some(OptionEntry::Typed(t, _)) => self.read(t)?,
        };
        match self.def.check(&self.name, &v) {
            Ok(_) => Ok(Some(v)),
            Err(p) => Err(self.problem(&p)),
        }
    }

    fn read(&self, typed: &str) -> Result<Value, String> {
        if self.ty() == OptionType::Number {
            evaluate(typed, self.scale(), None)
                .map(stored)
                .map_err(|_| tr("machines-error-number"))
        } else {
            Ok(Value::String(typed.to_owned()))
        }
    }

    fn problem(&self, p: &OptionProblem) -> String {
        match p {
            OptionProblem::NoType | OptionProblem::NotText => tr("machines-error-option-text"),
            OptionProblem::NotNumber => tr("machines-error-number"),
            OptionProblem::NotAChoice(all) => {
                let names: Vec<&str> = all.iter().map(|c| self.def.choice_label(c)).collect();
                tr_args(
                    "machines-error-option-choice",
                    &[("choices", &names.join(", "))],
                )
            }
            OptionProblem::NotYesNo => tr("machines-error-option-yes-no"),
            OptionProblem::Below(v) => {
                tr_args("machines-error-option-below", &[("min", &self.number(*v))])
            }
            OptionProblem::Above(v) => {
                tr_args("machines-error-option-above", &[("max", &self.number(*v))])
            }
            OptionProblem::NotWhole => tr("machines-error-option-whole"),
        }
    }
}

impl MachineEditor {
    /// The options of the machine's default post, by label; none when the
    /// library does not have the post.
    pub fn options(&self, posts: &[PostChoice]) -> Vec<OptionRow> {
        let Some(post) = self.form.post_in(posts) else {
            return Vec::new();
        };
        let mut rows: Vec<OptionRow> = post
            .options
            .iter()
            .map(|(name, def)| self.row(name, def))
            .collect();
        rows.sort_by_cached_key(|r| (r.label().to_lowercase(), r.name.clone()));
        rows
    }

    fn row(&self, name: &str, def: &PostOption) -> OptionRow {
        let mut def = def.clone();
        for o in self.option_keys.iter().filter(|o| o.name == name) {
            def.override_key(&o.key, &o.value);
        }
        OptionRow {
            name: name.to_owned(),
            def,
            entry: self.form.options.get(name).cloned(),
            inherited: self.inherited(name).cloned(),
            unit: self.unit,
        }
    }

    fn inherited(&self, name: &str) -> Option<&Value> {
        self.parent.as_ref()?.options.get(name)
    }

    /// The text typed in the box of option `i`. An emptied number has the
    /// default again; an emptied text is an empty text.
    pub fn type_option(&mut self, posts: &[PostChoice], i: usize, text: &str) {
        let Some(mut row) = self.options(posts).into_iter().nth(i) else {
            return;
        };
        let name = row.name.clone();
        // Typed back to what the file has: the file's value, not its text.
        row.entry = self.saved.options.get(&name).cloned();
        let back = row.entry.is_some() && row.text() == text && row.value().is_ok();
        let entry = if back {
            row.entry
        } else if row.ty() == OptionType::Number && text.trim().is_empty() {
            None
        } else {
            row.entry = Some(OptionEntry::Typed(text.to_owned(), None));
            let value = row.value().ok().flatten();
            Some(OptionEntry::Typed(text.to_owned(), value))
        };
        self.set_option(Field::Option(i), &name, entry);
    }

    /// Chooses the value of option `i` from its list; `None` for the
    /// default.
    pub fn choose_option(&mut self, posts: &[PostChoice], i: usize, value: Option<Value>) {
        let Some(row) = self.options(posts).into_iter().nth(i) else {
            return;
        };
        // A choice is a step of its own.
        self.end_typing();
        self.set_option(Field::Option(i), &row.name, value.map(OptionEntry::Stored));
        self.end_typing();
    }

    fn set_option(&mut self, field: Field, name: &str, entry: Option<OptionEntry>) {
        self.edit(field, |f| {
            match entry {
                Some(e) => f.options.insert(name.to_owned(), e),
                None => f.options.remove(name),
            };
        });
    }

    /// The options that have a value here but are not in the default post.
    fn undeclared(&self, posts: &[PostChoice]) -> Vec<&String> {
        let Some(post) = self.form.post_in(posts) else {
            // Nothing is known of the post: nothing is dropped.
            return Vec::new();
        };
        self.form
            .options
            .keys()
            .filter(|n| !post.options.contains_key(*n))
            .collect()
    }

    /// Whether the value of `name` is not this form's to take out: written
    /// by hand for another post, or of the machine this one extends.
    fn is_kept(&self, name: &str) -> bool {
        self.foreign.contains(name)
            || match (self.form.options.get(name), self.inherited(name)) {
                (Some(OptionEntry::Stored(v) | OptionEntry::Typed(_, Some(v))), Some(p)) => v == p,
                _ => false,
            }
    }

    /// The values that saving drops, as the default post was changed to one
    /// without these options.
    pub fn dropped(&self, posts: &[PostChoice]) -> Vec<Dropped> {
        // The post that declares it: the file's, else the first.
        let old = self.saved.post_in(posts);
        self.undeclared(posts)
            .into_iter()
            .filter(|n| !self.is_kept(n))
            .map(|name| {
                let def = old
                    .into_iter()
                    .chain(posts)
                    .find_map(|p| p.options.get(name));
                let text = match def {
                    Some(def) => {
                        let row = self.row(name, def);
                        let value = match row.value() {
                            Ok(Some(v)) => row.value_words(&v),
                            _ => row.text(),
                        };
                        format!("{} ({value})", row.label())
                    }
                    None => data(name),
                };
                Dropped {
                    name: name.clone(),
                    text,
                }
            })
            .collect()
    }

    /// The options the file gives a value, though its post does not have
    /// them: kept, and ignored in posting.
    pub fn ignored(&self, posts: &[PostChoice]) -> Vec<String> {
        self.undeclared(posts)
            .into_iter()
            .filter(|n| self.is_kept(n))
            .cloned()
            .collect()
    }

    /// The values to save, or the error of each option that is wrong.
    pub(super) fn option_values(
        &self,
        posts: &[PostChoice],
    ) -> Result<BTreeMap<String, Value>, Errors> {
        let mut errs = Errors::new();
        let mut out = BTreeMap::new();
        for (i, row) in self.options(posts).iter().enumerate() {
            match row.value() {
                Ok(Some(v)) => {
                    out.insert(row.name.clone(), v);
                }
                Ok(None) => {}
                Err(why) => {
                    errs.insert(Field::Option(i), why);
                }
            }
        }
        let dropped = self.dropped(posts);
        let declared = self.form.post_in(posts).map(|p| &p.options);
        for (name, e) in &self.form.options {
            if declared.is_some_and(|d| d.contains_key(name))
                || dropped.iter().any(|d| &d.name == name)
            {
                continue;
            }
            // Not in the post, or the post is not in the library.
            let v = match e {
                OptionEntry::Stored(v) | OptionEntry::Typed(_, Some(v)) => Some(v),
                // A wrong entry, whose post is gone: the file's value.
                OptionEntry::Typed(_, None) => match self.saved.options.get(name) {
                    Some(OptionEntry::Stored(v) | OptionEntry::Typed(_, Some(v))) => Some(v),
                    _ => None,
                },
            };
            if let Some(v) = v {
                out.insert(name.clone(), v.clone());
            }
        }
        if errs.is_empty() { Ok(out) } else { Err(errs) }
    }
}
