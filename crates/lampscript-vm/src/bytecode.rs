//! LampScript custom binary bytecode format (`LMP0`).

use std::fmt;

pub const MAGIC: [u8; 4] = *b"LMP0";
pub const BYTECODE_VERSION: u16 = 2;

#[derive(Debug, Clone, PartialEq)]
pub enum ConstValue {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Func(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Opcode {
    Nop = 0x00,
    Halt = 0x01,
    LoadConst(u16) = 0x02,
    LoadLocal(u16) = 0x03,
    StoreLocal(u16) = 0x04,
    Pop = 0x05,
    Dup = 0x06,
    LoadGlobal(u16) = 0x07,
    StoreGlobal(u16) = 0x08,
    LoadNull = 0x09,

    Add = 0x10,
    Sub = 0x11,
    Mul = 0x12,
    Div = 0x13,
    Mod = 0x14,
    Eq = 0x15,
    Lt = 0x16,
    Gt = 0x17,
    Not = 0x18,
    Neg = 0x19,
    Neq = 0x1A,
    Lte = 0x1B,
    Gte = 0x1C,

    Jump(u32) = 0x20,
    JumpIfFalse(u32) = 0x21,
    Call { func_id: u16, argc: u8 } = 0x22,
    Ret = 0x23,

    // Direct DOM & runtime host opcodes (zero JS/WASM marshaling).
    DomGetById = 0x30,
    DomCreateElement = 0x31,
    DomAppendChild = 0x32,
    DomSetText = 0x33,
    DomGetText = 0x34,
    DomSetAttr = 0x35,
    DomSetStyle = 0x36,
    DomRegisterHandler = 0x37,
    Log = 0x38,
    TimerWait = 0x39,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionChunk {
    pub name: String,
    pub param_count: u8,
    pub local_count: u16,
    pub code: Vec<Opcode>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LampProgram {
    pub constants: Vec<ConstValue>,
    pub functions: Vec<FunctionChunk>,
    pub entry: u16,
    pub global_count: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BytecodeError {
    InvalidMagic,
    UnsupportedVersion(u16),
    UnexpectedEof,
    InvalidTag(u8),
    InvalidUtf8,
}

impl fmt::Display for BytecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMagic => write!(f, "invalid LampScript magic header (expected LMP0)"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported LampScript bytecode version {v}"),
            Self::UnexpectedEof => write!(f, "unexpected end of LampScript bytecode"),
            Self::InvalidTag(t) => write!(f, "invalid LampScript tag/opcode byte 0x{t:02x}"),
            Self::InvalidUtf8 => write!(f, "invalid UTF-8 string in LampScript constant pool"),
        }
    }
}

impl std::error::Error for BytecodeError {}

pub fn encode(program: &LampProgram) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&MAGIC);
    buf.extend_from_slice(&BYTECODE_VERSION.to_le_bytes());
    buf.extend_from_slice(&program.entry.to_le_bytes());
    buf.extend_from_slice(&program.global_count.to_le_bytes());

    buf.extend_from_slice(&(program.constants.len() as u32).to_le_bytes());
    for c in &program.constants {
        match c {
            ConstValue::Int(v) => {
                buf.push(1);
                buf.extend_from_slice(&v.to_le_bytes());
            }
            ConstValue::Float(v) => {
                buf.push(2);
                buf.extend_from_slice(&v.to_le_bytes());
            }
            ConstValue::Bool(v) => {
                buf.push(3);
                buf.push(u8::from(*v));
            }
            ConstValue::Str(s) => {
                buf.push(4);
                let bytes = s.as_bytes();
                buf.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
                buf.extend_from_slice(bytes);
            }
            ConstValue::Func(id) => {
                buf.push(5);
                buf.extend_from_slice(&id.to_le_bytes());
            }
        }
    }

    buf.extend_from_slice(&(program.functions.len() as u16).to_le_bytes());
    for func in &program.functions {
        let name_bytes = func.name.as_bytes();
        buf.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        buf.extend_from_slice(name_bytes);
        buf.push(func.param_count);
        buf.extend_from_slice(&func.local_count.to_le_bytes());
        buf.extend_from_slice(&(func.code.len() as u32).to_le_bytes());
        for &op in &func.code {
            encode_opcode(op, &mut buf);
        }
    }

    buf
}

fn encode_opcode(op: Opcode, buf: &mut Vec<u8>) {
    match op {
        Opcode::Nop => buf.push(0x00),
        Opcode::Halt => buf.push(0x01),
        Opcode::LoadConst(idx) => {
            buf.push(0x02);
            buf.extend_from_slice(&idx.to_le_bytes());
        }
        Opcode::LoadLocal(idx) => {
            buf.push(0x03);
            buf.extend_from_slice(&idx.to_le_bytes());
        }
        Opcode::StoreLocal(idx) => {
            buf.push(0x04);
            buf.extend_from_slice(&idx.to_le_bytes());
        }
        Opcode::Pop => buf.push(0x05),
        Opcode::Dup => buf.push(0x06),
        Opcode::LoadGlobal(idx) => {
            buf.push(0x07);
            buf.extend_from_slice(&idx.to_le_bytes());
        }
        Opcode::StoreGlobal(idx) => {
            buf.push(0x08);
            buf.extend_from_slice(&idx.to_le_bytes());
        }
        Opcode::LoadNull => buf.push(0x09),
        Opcode::Add => buf.push(0x10),
        Opcode::Sub => buf.push(0x11),
        Opcode::Mul => buf.push(0x12),
        Opcode::Div => buf.push(0x13),
        Opcode::Mod => buf.push(0x14),
        Opcode::Eq => buf.push(0x15),
        Opcode::Lt => buf.push(0x16),
        Opcode::Gt => buf.push(0x17),
        Opcode::Not => buf.push(0x18),
        Opcode::Neg => buf.push(0x19),
        Opcode::Neq => buf.push(0x1A),
        Opcode::Lte => buf.push(0x1B),
        Opcode::Gte => buf.push(0x1C),
        Opcode::Jump(addr) => {
            buf.push(0x20);
            buf.extend_from_slice(&addr.to_le_bytes());
        }
        Opcode::JumpIfFalse(addr) => {
            buf.push(0x21);
            buf.extend_from_slice(&addr.to_le_bytes());
        }
        Opcode::Call { func_id, argc } => {
            buf.push(0x22);
            buf.extend_from_slice(&func_id.to_le_bytes());
            buf.push(argc);
        }
        Opcode::Ret => buf.push(0x23),
        Opcode::DomGetById => buf.push(0x30),
        Opcode::DomCreateElement => buf.push(0x31),
        Opcode::DomAppendChild => buf.push(0x32),
        Opcode::DomSetText => buf.push(0x33),
        Opcode::DomGetText => buf.push(0x34),
        Opcode::DomSetAttr => buf.push(0x35),
        Opcode::DomSetStyle => buf.push(0x36),
        Opcode::DomRegisterHandler => buf.push(0x37),
        Opcode::Log => buf.push(0x38),
        Opcode::TimerWait => buf.push(0x39),
    }
}

pub fn decode(bytes: &[u8]) -> Result<LampProgram, BytecodeError> {
    let mut r = Reader { bytes, pos: 0 };
    let magic = r.read_bytes(4)?;
    if magic != MAGIC {
        return Err(BytecodeError::InvalidMagic);
    }
    let version = r.read_u16()?;
    if version != BYTECODE_VERSION {
        return Err(BytecodeError::UnsupportedVersion(version));
    }
    let entry = r.read_u16()?;
    let global_count = r.read_u16()?;

    let const_len = r.read_u32()? as usize;
    let mut constants = Vec::with_capacity(const_len);
    for _ in 0..const_len {
        let tag = r.read_u8()?;
        let c = match tag {
            1 => ConstValue::Int(r.read_i64()?),
            2 => ConstValue::Float(f64::from_le_bytes(r.read_bytes(8)?.try_into().unwrap())),
            3 => ConstValue::Bool(r.read_u8()? != 0),
            4 => {
                let len = r.read_u32()? as usize;
                let s = std::str::from_utf8(r.read_bytes(len)?)
                    .map_err(|_| BytecodeError::InvalidUtf8)?;
                ConstValue::Str(s.to_string())
            }
            5 => ConstValue::Func(r.read_u16()?),
            other => return Err(BytecodeError::InvalidTag(other)),
        };
        constants.push(c);
    }

    let fn_len = r.read_u16()? as usize;
    let mut functions = Vec::with_capacity(fn_len);
    for _ in 0..fn_len {
        let name_len = r.read_u16()? as usize;
        let name = std::str::from_utf8(r.read_bytes(name_len)?)
            .map_err(|_| BytecodeError::InvalidUtf8)?
            .to_string();
        let param_count = r.read_u8()?;
        let local_count = r.read_u16()?;
        let code_len = r.read_u32()? as usize;
        let mut code = Vec::with_capacity(code_len);
        for _ in 0..code_len {
            code.push(decode_opcode(&mut r)?);
        }
        functions.push(FunctionChunk {
            name,
            param_count,
            local_count,
            code,
        });
    }

    Ok(LampProgram {
        constants,
        functions,
        entry,
        global_count,
    })
}

fn decode_opcode(r: &mut Reader<'_>) -> Result<Opcode, BytecodeError> {
    let op = match r.read_u8()? {
        0x00 => Opcode::Nop,
        0x01 => Opcode::Halt,
        0x02 => Opcode::LoadConst(r.read_u16()?),
        0x03 => Opcode::LoadLocal(r.read_u16()?),
        0x04 => Opcode::StoreLocal(r.read_u16()?),
        0x05 => Opcode::Pop,
        0x06 => Opcode::Dup,
        0x07 => Opcode::LoadGlobal(r.read_u16()?),
        0x08 => Opcode::StoreGlobal(r.read_u16()?),
        0x09 => Opcode::LoadNull,
        0x10 => Opcode::Add,
        0x11 => Opcode::Sub,
        0x12 => Opcode::Mul,
        0x13 => Opcode::Div,
        0x14 => Opcode::Mod,
        0x15 => Opcode::Eq,
        0x16 => Opcode::Lt,
        0x17 => Opcode::Gt,
        0x18 => Opcode::Not,
        0x19 => Opcode::Neg,
        0x1A => Opcode::Neq,
        0x1B => Opcode::Lte,
        0x1C => Opcode::Gte,
        0x20 => Opcode::Jump(r.read_u32()?),
        0x21 => Opcode::JumpIfFalse(r.read_u32()?),
        0x22 => {
            let func_id = r.read_u16()?;
            let argc = r.read_u8()?;
            Opcode::Call { func_id, argc }
        }
        0x23 => Opcode::Ret,
        0x30 => Opcode::DomGetById,
        0x31 => Opcode::DomCreateElement,
        0x32 => Opcode::DomAppendChild,
        0x33 => Opcode::DomSetText,
        0x34 => Opcode::DomGetText,
        0x35 => Opcode::DomSetAttr,
        0x36 => Opcode::DomSetStyle,
        0x37 => Opcode::DomRegisterHandler,
        0x38 => Opcode::Log,
        0x39 => Opcode::TimerWait,
        other => return Err(BytecodeError::InvalidTag(other)),
    };
    Ok(op)
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], BytecodeError> {
        let end = self.pos.checked_add(len).ok_or(BytecodeError::UnexpectedEof)?;
        if end > self.bytes.len() {
            return Err(BytecodeError::UnexpectedEof);
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8, BytecodeError> {
        Ok(self.read_bytes(1)?[0])
    }

    fn read_u16(&mut self) -> Result<u16, BytecodeError> {
        let b: [u8; 2] = self.read_bytes(2)?.try_into().unwrap();
        Ok(u16::from_le_bytes(b))
    }

    fn read_u32(&mut self) -> Result<u32, BytecodeError> {
        let b: [u8; 4] = self.read_bytes(4)?.try_into().unwrap();
        Ok(u32::from_le_bytes(b))
    }

    fn read_i64(&mut self) -> Result<i64, BytecodeError> {
        let b: [u8; 8] = self.read_bytes(8)?.try_into().unwrap();
        Ok(i64::from_le_bytes(b))
    }
}
