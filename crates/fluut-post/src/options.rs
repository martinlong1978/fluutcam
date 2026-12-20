// SPDX-License-Identifier: MIT OR Apache-2.0

//! Post options (issue #78): named, typed settings of a post with a default
//! and a help text, for controller behaviour that depends on the
//! controller's own settings or on the user's shop (Mach3's dwell unit, a
//! spindle start delay, the tool change style).
//!
//! ```toml
//! [options.spindle_start_delay]
//! type    = "number"   # number | text | choice | bool
//! default = 0
//! min     = 0          # number only, optional
//! max     = 60
//! unit    = "s"        # number only, optional
//! label   = "Spindle start delay"
//! help    = "How long to wait after the spindle starts."
//! ```
//!
//! `label`, `unit` and `choice_labels` are for the Machines window (#111),
//! which builds its form from this table: they change no output.
//!
//! A child post, a mixin or a machine (`post_overrides`,
//! `"options.spindle_start_delay.value" = 2`) sets `value`; a child may also
//! change `default`. The value in use is `value`, else `default`. Templates
//! read it as `[option.NAME]` in a line and `option.NAME` in a condition;
//! the engine through `CompiledPost::option`.

use crate::post::{BLEND_TOLERANCE, O_NUMBER, SPINDLE_START_DELAY};
use serde::Deserialize;
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

#[derive(Copy, Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionType {
    Number,
    Text,
    /// One of `choices`.
    Choice,
    /// Yes or no; only for conditions.
    Bool,
}

/// The value of an option, checked against its type.
#[derive(Clone, PartialEq, Debug)]
pub enum OptionValue {
    Num(f64),
    Text(String),
    Bool(bool),
}

/// Why a value is not one an option takes. The text is the engine's; a
/// window words it itself (and gives the limits in its own unit).
#[derive(Clone, PartialEq, Debug, thiserror::Error)]
pub enum OptionProblem {
    #[error("the option has no type")]
    NoType,
    #[error("must be a number")]
    NotNumber,
    #[error("must be text")]
    NotText,
    /// With the choices.
    #[error("must be one of {}", .0.join(", "))]
    NotAChoice(Vec<String>),
    #[error("must be true or false")]
    NotYesNo,
    #[error("must be at least {0}")]
    Below(f64),
    #[error("must be at most {0}")]
    Above(f64),
    #[error("must be a whole number")]
    NotWhole,
}

/// One `[options.<name>]` table as resolved.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct PostOption {
    #[serde(rename = "type")]
    pub ty: Option<OptionType>,
    pub default: Option<toml::Value>,
    /// Set by a child post, a mixin or a machine.
    pub value: Option<toml::Value>,
    /// The allowed values of a `choice` option.
    pub choices: Vec<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// What a number counts. `mm` and `mm/min` are shown, and typed, in the
    /// project's unit; any other text is shown as it is. The value in the
    /// file is always in this unit.
    pub unit: String,
    /// A short name for a settings form; the option's name if empty.
    pub label: String,
    /// The names of the `choices` in a settings form; a choice without one
    /// is shown as it is written.
    pub choice_labels: BTreeMap<String, String>,
    pub help: String,
}

/// `[a-z][a-z0-9_]*`.
pub fn valid_name(name: &str) -> bool {
    let mut cs = name.chars();
    cs.next().is_some_and(|c| c.is_ascii_lowercase())
        && cs.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

impl PostOption {
    /// Only a `value`: set by a layer for an option no layer declares.
    pub fn is_undeclared(&self) -> bool {
        self.ty.is_none() && self.default.is_none() && self.help.is_empty()
    }

    /// The value in use: `value`, else `default`. `None` until the option
    /// is valid.
    pub fn effective(&self) -> Option<OptionValue> {
        let v = self.value.as_ref().or(self.default.as_ref())?;
        self.typed(v).ok()
    }

    /// The name a settings form shows for the option `name`.
    pub fn shown_label<'a>(&'a self, name: &'a str) -> &'a str {
        if self.label.trim().is_empty() {
            name
        } else {
            &self.label
        }
    }

    /// The name a settings form shows for `choice`.
    pub fn choice_label<'a>(&'a self, choice: &'a str) -> &'a str {
        self.choice_labels
            .get(choice)
            .map_or(choice, String::as_str)
    }

    /// Changes `key` as a machine's `"options.<name>.<key>"` does, for a
    /// form that shows what the machine's programs use. A value the post
    /// would not read is left out: posting reports it.
    pub fn override_key(&mut self, key: &str, v: &toml::Value) {
        let number = || v.as_float().or_else(|| v.as_integer().map(|i| i as f64));
        match key {
            "default" => self.default = Some(v.clone()),
            "min" => self.min = number().or(self.min),
            "max" => self.max = number().or(self.max),
            "choices" => {
                let all = v.as_array().and_then(|a| {
                    a.iter()
                        .map(|c| c.as_str().map(str::to_owned))
                        .collect::<Option<Vec<_>>>()
                });
                if let Some(c) = all {
                    self.choices = c;
                }
            }
            _ => {}
        }
    }

    /// `v` as the value of the option `name`, or why posting refuses it:
    /// its type, range and choices, and what the engine asks of the options
    /// it reads itself.
    pub fn check(&self, name: &str, v: &toml::Value) -> Result<OptionValue, OptionProblem> {
        let value = self.typed(v)?;
        if let OptionValue::Num(n) = value {
            let amount = [O_NUMBER, SPINDLE_START_DELAY, BLEND_TOLERANCE].contains(&name);
            if amount && n < 0.0 {
                return Err(OptionProblem::Below(0.0));
            }
            if name == O_NUMBER && n.fract() != 0.0 {
                return Err(OptionProblem::NotWhole);
            }
        }
        Ok(value)
    }

    /// `v` as this option's type, or why not.
    fn typed(&self, v: &toml::Value) -> Result<OptionValue, OptionProblem> {
        use OptionProblem as P;
        use toml::Value as V;
        let ty = self.ty.ok_or(P::NoType)?;
        match (ty, v) {
            (OptionType::Number, V::Integer(i)) => self.number(*i as f64),
            (OptionType::Number, V::Float(f)) if f.is_finite() => self.number(*f),
            (OptionType::Number, _) => Err(P::NotNumber),
            (OptionType::Text, V::String(s)) => Ok(OptionValue::Text(s.clone())),
            (OptionType::Text, _) => Err(P::NotText),
            (OptionType::Choice, V::String(s)) if self.choices.contains(s) => {
                Ok(OptionValue::Text(s.clone()))
            }
            (OptionType::Choice, _) => Err(P::NotAChoice(self.choices.clone())),
            (OptionType::Bool, V::Boolean(b)) => Ok(OptionValue::Bool(*b)),
            (OptionType::Bool, _) => Err(P::NotYesNo),
        }
    }

    fn number(&self, n: f64) -> Result<OptionValue, OptionProblem> {
        if let Some(min) = self.min
            && n < min
        {
            return Err(OptionProblem::Below(min));
        }
        if let Some(max) = self.max
            && n > max
        {
            return Err(OptionProblem::Above(max));
        }
        Ok(OptionValue::Num(n))
    }

    /// Errors of `options.<name>`.
    pub fn validate(&self, name: &str) -> Vec<String> {
        let mut e = Vec::new();
        if !valid_name(name) {
            e.push(format!(
                "option name `{name}`: use lower-case letters, digits and `_`, \
                 starting with a letter"
            ));
        }
        let Some(ty) = self.ty else {
            e.push(format!(
                "options.{name} needs a `type` (number, text, choice, bool)"
            ));
            return e;
        };
        if self.help.trim().is_empty() {
            e.push(format!("options.{name} needs a `help` text"));
        }
        if ty == OptionType::Choice && self.choices.is_empty() {
            e.push(format!("options.{name} needs `choices`"));
            return e;
        }
        if ty != OptionType::Number && (self.min.is_some() || self.max.is_some()) {
            e.push(format!(
                "options.{name}: `min` and `max` are for numbers only"
            ));
        }
        if ty != OptionType::Number && !self.unit.is_empty() {
            e.push(format!("options.{name}: `unit` is for numbers only"));
        }
        if ty != OptionType::Choice && !self.choice_labels.is_empty() {
            e.push(format!(
                "options.{name}: `choice_labels` is for a choice only"
            ));
        }
        let labels = self.choice_labels.values().map(|l| ("choice_labels", l));
        for (key, text) in [("label", &self.label), ("unit", &self.unit)]
            .into_iter()
            .chain(labels)
        {
            if text.contains(['\n', '\r']) {
                e.push(format!("options.{name}.{key} must be one line"));
            }
        }
        if let (Some(lo), Some(hi)) = (self.min, self.max)
            && lo > hi
        {
            e.push(format!("options.{name}.min must be <= max"));
        }
        match &self.default {
            None => e.push(format!("options.{name} needs a `default`")),
            Some(v) => {
                if let Err(m) = self.typed(v) {
                    e.push(format!("options.{name}.default {m}"));
                }
            }
        }
        if let Some(v) = &self.value
            && let Err(m) = self.typed(v)
        {
            e.push(format!("options.{name}.value {m}"));
        }
        e
    }
}
