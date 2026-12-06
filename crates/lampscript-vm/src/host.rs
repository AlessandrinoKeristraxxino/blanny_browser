//! Host bridge trait allowing the LampScript VM to manipulate the browser's
//! arena DOM directly via numeric `u32` node handles and schedule async timers.

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    /// Direct handle into the browser's arena DOM (`blanny_dom::NodeId`).
    Node(u32),
    /// Reference to a compiled function chunk inside the current `LampProgram`.
    Func(u16),
}

impl Value {
    pub fn is_truthy(&self) -> bool {
        match self {
            Self::Null => false,
            Self::Bool(b) => *b,
            Self::Int(n) => *n != 0,
            Self::Float(f) => *f != 0.0 && !f.is_nan(),
            Self::Str(s) => !s.is_empty(),
            Self::Node(_) | Self::Func(_) => true,
        }
    }

    pub fn as_str_lossy(&self) -> String {
        match self {
            Self::Null => "null".to_string(),
            Self::Bool(b) => b.to_string(),
            Self::Int(n) => n.to_string(),
            Self::Float(f) => f.to_string(),
            Self::Str(s) => s.clone(),
            Self::Node(id) => format!("Node({id})"),
            Self::Func(id) => format!("Fn({id})"),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str_lossy())
    }
}

/// Trait implemented by the browser runtime to expose direct DOM primitives
/// and async timers to LampScript bytecode without JS/WASM serialization overhead.
pub trait DomHost {
    fn get_by_id(&mut self, id: &str) -> Option<u32>;
    fn create_element(&mut self, tag: &str) -> u32;
    fn append_child(&mut self, parent: u32, child: u32) -> bool;
    fn set_text(&mut self, node: u32, text: &str) -> bool;
    fn get_text(&mut self, node: u32) -> Option<String>;
    fn set_attr(&mut self, node: u32, name: &str, value: &str) -> bool;
    fn set_style(&mut self, node: u32, prop: &str, value: &str) -> bool;
    fn register_event(&mut self, node: u32, event: &str, func_id: u16) -> bool;
    fn set_timeout(&mut self, delay_ms: u64, func_id: u16) -> u32;
    fn log(&mut self, message: &str);
}
