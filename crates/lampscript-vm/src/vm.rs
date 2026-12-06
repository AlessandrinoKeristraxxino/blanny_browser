//! Stack-based bytecode Virtual Machine for LampScript.

use crate::bytecode::{ConstValue, LampProgram, Opcode};
use crate::host::{DomHost, Value};
use std::fmt;

#[derive(Debug, Clone, Copy)]
pub struct VmConfig {
    pub max_steps: usize,
    pub max_call_depth: usize,
}

impl Default for VmConfig {
    fn default() -> Self {
        Self {
            max_steps: 250_000,
            max_call_depth: 128,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VmError {
    InvalidFunction(u16),
    InvalidConstant(u16),
    InvalidLocal(u16),
    InvalidGlobal(u16),
    StackUnderflow,
    CallStackOverflow,
    DivisionByZero,
    TypeMismatch(&'static str),
    StepLimitExceeded,
    InvalidJumpTarget(u32),
}

impl fmt::Display for VmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFunction(id) => write!(f, "invalid function id {id}"),
            Self::InvalidConstant(id) => write!(f, "invalid constant index {id}"),
            Self::InvalidLocal(id) => write!(f, "invalid local slot {id}"),
            Self::InvalidGlobal(id) => write!(f, "invalid global slot {id}"),
            Self::StackUnderflow => write!(f, "VM stack underflow"),
            Self::CallStackOverflow => write!(f, "VM call stack overflow"),
            Self::DivisionByZero => write!(f, "division by zero"),
            Self::TypeMismatch(msg) => write!(f, "type mismatch: {msg}"),
            Self::StepLimitExceeded => write!(f, "VM step limit exceeded"),
            Self::InvalidJumpTarget(addr) => write!(f, "invalid jump target {addr}"),
        }
    }
}

impl std::error::Error for VmError {}

struct Frame {
    func_id: u16,
    ip: usize,
    locals: Vec<Value>,
}

pub struct LampVm {
    config: VmConfig,
    stack: Vec<Value>,
    globals: Vec<Value>,
}

impl Default for LampVm {
    fn default() -> Self {
        Self::new(VmConfig::default())
    }
}

impl LampVm {
    pub fn new(config: VmConfig) -> Self {
        Self {
            config,
            stack: Vec::with_capacity(64),
            globals: Vec::new(),
        }
    }

    pub fn execute(
        &mut self,
        program: &LampProgram,
        host: &mut dyn DomHost,
    ) -> Result<Value, VmError> {
        self.globals = vec![Value::Null; program.global_count as usize];
        self.call_function(program, program.entry, &[], host)
    }

    pub fn call_function(
        &mut self,
        program: &LampProgram,
        func_id: u16,
        args: &[Value],
        host: &mut dyn DomHost,
    ) -> Result<Value, VmError> {
        self.stack.clear();
        if self.globals.len() < program.global_count as usize {
            self.globals.resize(program.global_count as usize, Value::Null);
        }
        let entry_frame = make_frame(program, func_id, args)?;
        let mut frames = vec![entry_frame];
        let mut steps = 0usize;

        while let Some(frame) = frames.last_mut() {
            let chunk = program
                .functions
                .get(frame.func_id as usize)
                .ok_or(VmError::InvalidFunction(frame.func_id))?;

            if frame.ip >= chunk.code.len() {
                frames.pop();
                if frames.is_empty() {
                    return Ok(self.stack.pop().unwrap_or(Value::Null));
                }
                continue;
            }

            steps += 1;
            if steps > self.config.max_steps {
                return Err(VmError::StepLimitExceeded);
            }

            let op = chunk.code[frame.ip];
            frame.ip += 1;

            match op {
                Opcode::Nop => {}
                Opcode::Halt => {
                    return Ok(self.stack.pop().unwrap_or(Value::Null));
                }
                Opcode::LoadNull => self.stack.push(Value::Null),
                Opcode::LoadConst(idx) => {
                    let val = match program.constants.get(idx as usize) {
                        Some(ConstValue::Int(v)) => Value::Int(*v),
                        Some(ConstValue::Float(v)) => Value::Float(*v),
                        Some(ConstValue::Bool(v)) => Value::Bool(*v),
                        Some(ConstValue::Str(s)) => Value::Str(s.clone()),
                        Some(ConstValue::Func(fid)) => Value::Func(*fid),
                        None => return Err(VmError::InvalidConstant(idx)),
                    };
                    self.stack.push(val);
                }
                Opcode::LoadLocal(idx) => {
                    let val = frame
                        .locals
                        .get(idx as usize)
                        .cloned()
                        .ok_or(VmError::InvalidLocal(idx))?;
                    self.stack.push(val);
                }
                Opcode::StoreLocal(idx) => {
                    let val = self.pop()?;
                    let slot = frame
                        .locals
                        .get_mut(idx as usize)
                        .ok_or(VmError::InvalidLocal(idx))?;
                    *slot = val;
                }
                Opcode::LoadGlobal(idx) => {
                    let val = self
                        .globals
                        .get(idx as usize)
                        .cloned()
                        .ok_or(VmError::InvalidGlobal(idx))?;
                    self.stack.push(val);
                }
                Opcode::StoreGlobal(idx) => {
                    let val = self.pop()?;
                    let slot = self
                        .globals
                        .get_mut(idx as usize)
                        .ok_or(VmError::InvalidGlobal(idx))?;
                    *slot = val;
                }
                Opcode::Pop => {
                    let _ = self.pop()?;
                }
                Opcode::Dup => {
                    let top = self.stack.last().cloned().ok_or(VmError::StackUnderflow)?;
                    self.stack.push(top);
                }
                Opcode::Add => self.binary_num_or_str(|a, b| a + b, |a, b| a + b, true)?,
                Opcode::Sub => self.binary_num_or_str(|a, b| a - b, |a, b| a - b, false)?,
                Opcode::Mul => self.binary_num_or_str(|a, b| a * b, |a, b| a * b, false)?,
                Opcode::Div => {
                    let rhs = self.pop()?;
                    let lhs = self.pop()?;
                    match (lhs, rhs) {
                        (Value::Int(_), Value::Int(0)) => return Err(VmError::DivisionByZero),
                        (Value::Int(a), Value::Int(b)) => self.stack.push(Value::Int(a / b)),
                        (Value::Float(a), Value::Float(b)) => {
                            if b == 0.0 {
                                return Err(VmError::DivisionByZero);
                            }
                            self.stack.push(Value::Float(a / b));
                        }
                        _ => return Err(VmError::TypeMismatch("numeric operands expected for Div")),
                    }
                }
                Opcode::Mod => {
                    let rhs = self.pop()?;
                    let lhs = self.pop()?;
                    match (lhs, rhs) {
                        (Value::Int(_), Value::Int(0)) => return Err(VmError::DivisionByZero),
                        (Value::Int(a), Value::Int(b)) => self.stack.push(Value::Int(a % b)),
                        _ => return Err(VmError::TypeMismatch("int operands expected for Mod")),
                    }
                }
                Opcode::Eq => {
                    let rhs = self.pop()?;
                    let lhs = self.pop()?;
                    self.stack.push(Value::Bool(lhs == rhs));
                }
                Opcode::Neq => {
                    let rhs = self.pop()?;
                    let lhs = self.pop()?;
                    self.stack.push(Value::Bool(lhs != rhs));
                }
                Opcode::Lt => self.compare_num(|a, b| a < b, |a, b| a < b)?,
                Opcode::Gt => self.compare_num(|a, b| a > b, |a, b| a > b)?,
                Opcode::Lte => self.compare_num(|a, b| a <= b, |a, b| a <= b)?,
                Opcode::Gte => self.compare_num(|a, b| a >= b, |a, b| a >= b)?,
                Opcode::Not => {
                    let v = self.pop()?;
                    self.stack.push(Value::Bool(!v.is_truthy()));
                }
                Opcode::Neg => match self.pop()? {
                    Value::Int(v) => self.stack.push(Value::Int(-v)),
                    Value::Float(v) => self.stack.push(Value::Float(-v)),
                    _ => return Err(VmError::TypeMismatch("numeric operand expected for Neg")),
                },
                Opcode::Jump(addr) => {
                    if addr as usize >= chunk.code.len() {
                        return Err(VmError::InvalidJumpTarget(addr));
                    }
                    frame.ip = addr as usize;
                }
                Opcode::JumpIfFalse(addr) => {
                    let cond = self.pop()?;
                    if !cond.is_truthy() {
                        if addr as usize >= chunk.code.len() {
                            return Err(VmError::InvalidJumpTarget(addr));
                        }
                        frame.ip = addr as usize;
                    }
                }
                Opcode::Call { func_id, argc } => {
                    if frames.len() >= self.config.max_call_depth {
                        return Err(VmError::CallStackOverflow);
                    }
                    let mut call_args = vec![Value::Null; argc as usize];
                    for slot in call_args.iter_mut().rev() {
                        *slot = self.pop()?;
                    }
                    frames.push(make_frame(program, func_id, &call_args)?);
                }
                Opcode::Ret => {
                    let ret_val = self.stack.pop().unwrap_or(Value::Null);
                    frames.pop();
                    if frames.is_empty() {
                        return Ok(ret_val);
                    }
                    self.stack.push(ret_val);
                }
                Opcode::DomGetById => {
                    let id = self.pop_string()?;
                    let out = match host.get_by_id(&id) {
                        Some(node_id) => Value::Node(node_id),
                        None => Value::Null,
                    };
                    self.stack.push(out);
                }
                Opcode::DomCreateElement => {
                    let tag = self.pop_string()?;
                    let node_id = host.create_element(&tag);
                    self.stack.push(Value::Node(node_id));
                }
                Opcode::DomAppendChild => {
                    let child = self.pop_node()?;
                    let parent = self.pop_node()?;
                    let ok = host.append_child(parent, child);
                    self.stack.push(Value::Bool(ok));
                }
                Opcode::DomSetText => {
                    let text = self.pop_string()?;
                    let node = self.pop_node()?;
                    let ok = host.set_text(node, &text);
                    self.stack.push(Value::Bool(ok));
                }
                Opcode::DomGetText => {
                    let node = self.pop_node()?;
                    let out = match host.get_text(node) {
                        Some(s) => Value::Str(s),
                        None => Value::Null,
                    };
                    self.stack.push(out);
                }
                Opcode::DomSetAttr => {
                    let val = self.pop_string()?;
                    let name = self.pop_string()?;
                    let node = self.pop_node()?;
                    let ok = host.set_attr(node, &name, &val);
                    self.stack.push(Value::Bool(ok));
                }
                Opcode::DomSetStyle => {
                    let val = self.pop_string()?;
                    let prop = self.pop_string()?;
                    let node = self.pop_node()?;
                    let ok = host.set_style(node, &prop, &val);
                    self.stack.push(Value::Bool(ok));
                }
                Opcode::DomRegisterHandler => {
                    let func_val = self.pop()?;
                    let event = self.pop_string()?;
                    let node = self.pop_node()?;
                    let fn_id = match func_val {
                        Value::Func(id) => id,
                        Value::Int(id) => id as u16,
                        _ => return Err(VmError::TypeMismatch("function reference expected")),
                    };
                    let ok = host.register_event(node, &event, fn_id);
                    self.stack.push(Value::Bool(ok));
                }
                Opcode::Log => {
                    let val = self.pop()?;
                    host.log(&val.as_str_lossy());
                }
                Opcode::TimerWait => {
                    let func_val = self.pop()?;
                    let delay_val = self.pop()?;
                    let fn_id = match func_val {
                        Value::Func(id) => id,
                        Value::Int(id) => id as u16,
                        _ => return Err(VmError::TypeMismatch("timer callback function expected")),
                    };
                    let delay_ms = match delay_val {
                        Value::Int(ms) => ms.max(0) as u64,
                        Value::Float(ms) => ms.max(0.0) as u64,
                        _ => return Err(VmError::TypeMismatch("timer delay milliseconds expected")),
                    };
                    let timer_id = host.set_timeout(delay_ms, fn_id);
                    self.stack.push(Value::Int(timer_id as i64));
                }
            }
        }

        Ok(Value::Null)
    }

    fn pop(&mut self) -> Result<Value, VmError> {
        self.stack.pop().ok_or(VmError::StackUnderflow)
    }

    fn pop_string(&mut self) -> Result<String, VmError> {
        match self.pop()? {
            Value::Str(s) => Ok(s),
            other => Ok(other.as_str_lossy()),
        }
    }

    fn pop_node(&mut self) -> Result<u32, VmError> {
        match self.pop()? {
            Value::Node(id) => Ok(id),
            _ => Err(VmError::TypeMismatch("DOM Node handle expected")),
        }
    }

    fn binary_num_or_str(
        &mut self,
        int_op: fn(i64, i64) -> i64,
        float_op: fn(f64, f64) -> f64,
        allow_str_concat: bool,
    ) -> Result<(), VmError> {
        let rhs = self.pop()?;
        let lhs = self.pop()?;
        match (lhs, rhs) {
            (Value::Int(a), Value::Int(b)) => self.stack.push(Value::Int(int_op(a, b))),
            (Value::Float(a), Value::Float(b)) => self.stack.push(Value::Float(float_op(a, b))),
            (Value::Int(a), Value::Float(b)) => {
                self.stack.push(Value::Float(float_op(a as f64, b)))
            }
            (Value::Float(a), Value::Int(b)) => {
                self.stack.push(Value::Float(float_op(a, b as f64)))
            }
            (Value::Str(a), b) if allow_str_concat => {
                self.stack.push(Value::Str(format!("{a}{}", b.as_str_lossy())))
            }
            (a, Value::Str(b)) if allow_str_concat => {
                self.stack.push(Value::Str(format!("{}{b}", a.as_str_lossy())))
            }
            _ => return Err(VmError::TypeMismatch("numeric operands expected")),
        }
        Ok(())
    }

    fn compare_num(
        &mut self,
        int_cmp: fn(i64, i64) -> bool,
        float_cmp: fn(f64, f64) -> bool,
    ) -> Result<(), VmError> {
        let rhs = self.pop()?;
        let lhs = self.pop()?;
        let res = match (lhs, rhs) {
            (Value::Int(a), Value::Int(b)) => int_cmp(a, b),
            (Value::Float(a), Value::Float(b)) => float_cmp(a, b),
            _ => return Err(VmError::TypeMismatch("matching numeric operands expected")),
        };
        self.stack.push(Value::Bool(res));
        Ok(())
    }
}

fn make_frame(program: &LampProgram, func_id: u16, args: &[Value]) -> Result<Frame, VmError> {
    let chunk = program
        .functions
        .get(func_id as usize)
        .ok_or(VmError::InvalidFunction(func_id))?;
    let total_locals = (chunk.local_count as usize).max(args.len());
    let mut locals = vec![Value::Null; total_locals];
    for (idx, arg) in args.iter().enumerate() {
        locals[idx] = arg.clone();
    }
    Ok(Frame {
        func_id,
        ip: 0,
        locals,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bytecode::{decode, encode, FunctionChunk};
    use std::collections::HashMap;

    struct MockHost {
        texts: HashMap<u32, String>,
        ids: HashMap<String, u32>,
        logs: Vec<String>,
        timers: Vec<(u64, u16)>,
        next_id: u32,
    }

    impl DomHost for MockHost {
        fn get_by_id(&mut self, id: &str) -> Option<u32> {
            self.ids.get(id).copied()
        }
        fn create_element(&mut self, _tag: &str) -> u32 {
            self.next_id += 1;
            self.next_id
        }
        fn append_child(&mut self, _parent: u32, _child: u32) -> bool {
            true
        }
        fn set_text(&mut self, node: u32, text: &str) -> bool {
            self.texts.insert(node, text.to_string());
            true
        }
        fn get_text(&mut self, node: u32) -> Option<String> {
            self.texts.get(&node).cloned()
        }
        fn set_attr(&mut self, _node: u32, _name: &str, _value: &str) -> bool {
            true
        }
        fn set_style(&mut self, _node: u32, _prop: &str, _value: &str) -> bool {
            true
        }
        fn register_event(&mut self, _node: u32, _event: &str, _func_id: u16) -> bool {
            true
        }
        fn set_timeout(&mut self, delay_ms: u64, func_id: u16) -> u32 {
            self.timers.push((delay_ms, func_id));
            self.timers.len() as u32
        }
        fn log(&mut self, message: &str) {
            self.logs.push(message.to_string());
        }
    }

    #[test]
    fn bytecode_roundtrip_and_direct_dom_execution() {
        let program = LampProgram {
            constants: vec![
                ConstValue::Str("status".into()),
                ConstValue::Str("LampScript VM Active!".into()),
                ConstValue::Int(2000),
                ConstValue::Func(1),
            ],
            functions: vec![
                FunctionChunk {
                    name: "main".into(),
                    param_count: 0,
                    local_count: 1,
                    code: vec![
                        Opcode::LoadConst(0),
                        Opcode::DomGetById,
                        Opcode::StoreLocal(0),
                        Opcode::LoadLocal(0),
                        Opcode::LoadConst(1),
                        Opcode::DomSetText,
                        Opcode::Pop,
                        Opcode::LoadConst(2),
                        Opcode::LoadConst(3),
                        Opcode::TimerWait,
                        Opcode::Pop,
                        Opcode::LoadLocal(0),
                        Opcode::DomGetText,
                        Opcode::Dup,
                        Opcode::Log,
                        Opcode::Halt,
                    ],
                },
                FunctionChunk {
                    name: "timer_cb".into(),
                    param_count: 0,
                    local_count: 0,
                    code: vec![Opcode::LoadNull, Opcode::Ret],
                },
            ],
            entry: 0,
            global_count: 0,
        };

        let bytes = encode(&program);
        let decoded = decode(&bytes).expect("decode should succeed");
        assert_eq!(program, decoded);

        let mut host = MockHost {
            texts: HashMap::new(),
            ids: HashMap::from([("status".into(), 42)]),
            logs: Vec::new(),
            timers: Vec::new(),
            next_id: 100,
        };

        let mut vm = LampVm::default();
        let result = vm.execute(&decoded, &mut host).expect("vm should execute");
        assert_eq!(result, Value::Str("LampScript VM Active!".into()));
        assert_eq!(
            host.texts.get(&42).map(String::as_str),
            Some("LampScript VM Active!")
        );
        assert_eq!(host.timers, vec![(2000, 1)]);
        assert_eq!(host.logs, vec!["LampScript VM Active!"]);
    }
}
