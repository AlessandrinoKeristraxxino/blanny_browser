pub mod bytecode;
pub mod host;
pub mod vm;

pub use bytecode::{
    decode, encode, BytecodeError, ConstValue, FunctionChunk, LampProgram, Opcode,
    BYTECODE_VERSION, MAGIC,
};
pub use host::{DomHost, Value};
pub use vm::{LampVm, VmConfig, VmError};
