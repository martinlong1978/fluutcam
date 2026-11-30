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
//! help    = "Seconds to wait after the spindle starts."
//! ```
//!
//! A child post, a mixin or a machine (`post_overrides`,
//! `"options.spindle_start_delay.value" = 2`) sets `value`; a child may also
//! change `default`. The value in use is `value`, else `default`. Templates
//! read it as `[option.NAME]` in a line and `option.NAME` in a condition;
//! the engine through `CompiledPost::option`.

use serde::Deserialize;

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
    /// A short name for a settings form; the option's name if empty.
    pub label: String,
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

    /// `v` as this option's type, or why not.
    fn typed(&self, v: &toml::Value) -> Result<OptionValue, String> {
        use toml::Value as V;
        let ty = self.ty.ok_or("the option has no type")?;
        match (ty, v) {
            (OptionType::Number, V::Integer(i)) => self.number(*i as f64),
            (OptionType::Number, V::Float(f)) if f.is_finite() => self.number(*f),
            (OptionType::Number, _) => Err("must be a number".into()),
            (OptionType::Text, V::String(s)) => Ok(OptionValue::Text(s.clone())),
            (OptionType::Text, _) => Err("must be text".into()),
            (OptionType::Choice, V::String(s)) if self.choices.contains(s) => {
                Ok(OptionValue::Text(s.clone()))
            }
            (OptionType::Choice, _) => Err(format!("must be one of {}", self.choices.join(", "))),
            (OptionType::Bool, V::Boolean(b)) => Ok(OptionValue::Bool(*b)),
            (OptionType::Bool, _) => Err("must be true or false".into()),
        }
    }

    fn number(&self, n: f64) -> Result<OptionValue, String> {
        if let Some(min) = self.min
            && n < min
        {
            return Err(format!("must be at least {min}"));
        }
        if let Some(max) = self.max
            && n > max
        {
            return Err(format!("must be at most {max}"));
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
