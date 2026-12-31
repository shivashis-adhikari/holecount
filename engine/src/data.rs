//! A survey file as it was read: columns of numbers or text, before anything is made of them.

#[derive(Clone, Debug, PartialEq)]
pub enum Cells { Number(Vec<f64>), Text(Vec<String>) }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Measure { #[default] Unknown, Nominal, Ordinal, Scale }

/// A value the file itself declares missing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Missing { Value(f64), Range(f64, f64) }

#[derive(Clone, Debug)]
pub struct Column {
    pub name: String,
    pub label: String,
    /// Missing numbers are NaN, missing text is empty.
    pub cells: Cells,
    pub labels: Vec<(f64, String)>,
    /// The same for text columns that hold codes.
    pub words: Vec<(String, String)>,
    pub missing: Vec<Missing>,
    pub measure: Measure,
    pub date: bool,
}

impl Column {
    pub fn new(name: impl Into<String>, cells: Cells) -> Self {
        Self { name: name.into(), label: String::new(), cells, labels: vec![], words: vec![], missing: vec![], measure: Measure::Unknown, date: false }
    }
    pub fn len(&self) -> usize {
        match &self.cells { Cells::Number(v) => v.len(), Cells::Text(v) => v.len() }
    }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    pub fn is_missing(&self, x: f64) -> bool {
        x.is_nan() || self.missing.iter().any(|m| match *m { Missing::Value(v) => v == x, Missing::Range(a, b) => a <= x && x <= b })
    }
    pub fn numbers(&self) -> &[f64] {
        match &self.cells { Cells::Number(v) => v, Cells::Text(_) => &[] }
    }
    pub fn texts(&self) -> &[String] {
        match &self.cells { Cells::Text(v) => v, Cells::Number(_) => &[] }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Data {
    pub columns: Vec<Column>,
    pub rows: usize,
    /// The column the file says to weight by.
    pub weight: Option<usize>,
    /// Multiple-response sets the file declares: name, label, columns, counted value.
    pub sets: Vec<Set>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Set { pub name: String, pub label: String, pub columns: Vec<usize>, pub counted: Option<String> }
