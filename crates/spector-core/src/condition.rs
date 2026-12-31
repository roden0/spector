//! The small language used by `when`, such as `has rusty-key and not cellar_open`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Everything the game remembers. A fact that was never set counts as `false`.
pub type Facts = BTreeMap<String, Value>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Text(String),
}

impl Value {
    fn parse(word: &str) -> Self {
        match word {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            _ => match word.parse() {
                Ok(number) => Value::Int(number),
                Err(_) => Value::Text(word.to_owned()),
            },
        }
    }

    fn is_truthy(&self) -> bool {
        match self {
            Value::Bool(value) => *value,
            Value::Int(value) => *value != 0,
            Value::Text(value) => !value.is_empty(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Condition(Expr);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Expr {
    Fact(String),
    Has(String),
    Wears(String),
    Compare {
        fact: String,
        value: Value,
        equal: bool,
    },
    Not(Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
}

impl Condition {
    pub fn parse(source: &str) -> Result<Self, String> {
        let mut parser = Parser {
            tokens: tokenize(source)?,
            position: 0,
        };
        let expr = parser.or()?;
        match parser.next() {
            None => Ok(Condition(expr)),
            Some(extra) => Err(format!("unexpected `{extra}` in condition `{source}`")),
        }
    }

    pub fn holds(&self, facts: &Facts, inventory: &[String], worn: &[String]) -> bool {
        eval(&self.0, facts, inventory, worn)
    }

    /// Calls `on_fact` and `on_object` for every name the condition mentions.
    pub(crate) fn visit<'a>(
        &'a self,
        on_fact: &mut dyn FnMut(&'a str),
        on_object: &mut dyn FnMut(&'a str),
    ) {
        fn walk<'a>(
            expr: &'a Expr,
            on_fact: &mut dyn FnMut(&'a str),
            on_object: &mut dyn FnMut(&'a str),
        ) {
            match expr {
                Expr::Fact(fact) | Expr::Compare { fact, .. } => on_fact(fact),
                Expr::Has(object) | Expr::Wears(object) => on_object(object),
                Expr::Not(inner) => walk(inner, on_fact, on_object),
                Expr::And(left, right) | Expr::Or(left, right) => {
                    walk(left, on_fact, on_object);
                    walk(right, on_fact, on_object);
                }
            }
        }
        walk(&self.0, on_fact, on_object);
    }
}

impl TryFrom<String> for Condition {
    type Error = String;

    fn try_from(source: String) -> Result<Self, String> {
        Condition::parse(&source)
    }
}

fn eval(expr: &Expr, facts: &Facts, inventory: &[String], worn: &[String]) -> bool {
    match expr {
        Expr::Fact(fact) => facts.get(fact).is_some_and(Value::is_truthy),
        Expr::Has(object) => inventory.contains(object),
        Expr::Wears(object) => worn.contains(object),
        Expr::Compare { fact, value, equal } => {
            (facts.get(fact).unwrap_or(&Value::Bool(false)) == value) == *equal
        }
        Expr::Not(inner) => !eval(inner, facts, inventory, worn),
        Expr::And(left, right) => {
            eval(left, facts, inventory, worn) && eval(right, facts, inventory, worn)
        }
        Expr::Or(left, right) => {
            eval(left, facts, inventory, worn) || eval(right, facts, inventory, worn)
        }
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

fn tokenize(source: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut chars = source.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            _ if c.is_whitespace() => {}
            '(' | ')' => tokens.push(c.to_string()),
            '=' | '!' if chars.peek() == Some(&'=') => {
                chars.next();
                tokens.push(format!("{c}="));
            }
            _ if is_word_char(c) => {
                let mut word = c.to_string();
                while let Some(next) = chars.next_if(|next| is_word_char(*next)) {
                    word.push(next);
                }
                tokens.push(word);
            }
            _ => return Err(format!("unexpected `{c}` in condition `{source}`")),
        }
    }
    Ok(tokens)
}

struct Parser {
    tokens: Vec<String>,
    position: usize,
}

impl Parser {
    fn next(&mut self) -> Option<String> {
        let token = self.tokens.get(self.position).cloned();
        self.position += 1;
        token
    }

    fn accept(&mut self, expected: &str) -> bool {
        let found = self
            .tokens
            .get(self.position)
            .is_some_and(|t| t == expected);
        if found {
            self.position += 1;
        }
        found
    }

    fn word(&mut self, expected: &str) -> Result<String, String> {
        match self.next() {
            Some(word)
                if word.starts_with(is_word_char)
                    && !matches!(word.as_str(), "and" | "or" | "not" | "has" | "wears") =>
            {
                Ok(word)
            }
            Some(other) => Err(format!("expected {expected} but found `{other}`")),
            None => Err(format!("expected {expected} at the end of the condition")),
        }
    }

    fn or(&mut self) -> Result<Expr, String> {
        let mut left = self.and()?;
        while self.accept("or") {
            left = Expr::Or(Box::new(left), Box::new(self.and()?));
        }
        Ok(left)
    }

    fn and(&mut self) -> Result<Expr, String> {
        let mut left = self.unary()?;
        while self.accept("and") {
            left = Expr::And(Box::new(left), Box::new(self.unary()?));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expr, String> {
        if self.accept("not") {
            return Ok(Expr::Not(Box::new(self.unary()?)));
        }
        if self.accept("(") {
            let inner = self.or()?;
            return if self.accept(")") {
                Ok(inner)
            } else {
                Err("missing `)` in condition".to_owned())
            };
        }
        if self.accept("has") {
            return Ok(Expr::Has(self.word("an object id after `has`")?));
        }
        if self.accept("wears") {
            return Ok(Expr::Wears(self.word("an object id after `wears`")?));
        }
        let fact = self.word("a fact")?;
        let equal = self.accept("==");
        if equal || self.accept("!=") {
            let value = Value::parse(&self.word("a value")?);
            return Ok(Expr::Compare { fact, value, equal });
        }
        Ok(Expr::Fact(fact))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holds(source: &str) -> bool {
        let facts = Facts::from([
            ("open".to_owned(), Value::Bool(true)),
            ("coins".to_owned(), Value::Int(3)),
            ("mood".to_owned(), Value::Text("happy".to_owned())),
        ]);
        Condition::parse(source).unwrap().holds(
            &facts,
            &["rusty-key".to_owned()],
            &["hat".to_owned()],
        )
    }

    #[test]
    fn evaluates_conditions() {
        assert!(holds("open"));
        assert!(!holds("unknown"));
        assert!(holds("unknown == false"));
        assert!(holds("has rusty-key and not unknown"));
        assert!(holds("coins == 3 and mood != sad"));
        assert!(holds("wears hat and not wears rusty-key"));
        assert!(holds("open or unknown and unknown"));
        assert!(!holds("(open or unknown) and unknown"));
    }

    #[test]
    fn rejects_malformed_conditions() {
        for source in [
            "",
            "and",
            "open and",
            "(open",
            "open closed",
            "has",
            "a = b",
            "a > 1",
        ] {
            assert!(Condition::parse(source).is_err(), "accepted `{source}`");
        }
    }
}
