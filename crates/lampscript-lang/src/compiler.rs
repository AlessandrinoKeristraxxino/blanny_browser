//! Bytecode compiler from LampScript AST (`.las`) to `lampscript_vm::LampProgram` (`LMP0`).

use crate::parser::{BinOp, Expr, Stmt, UnOp};
use lampscript_vm::{ConstValue, FunctionChunk, LampProgram, Opcode};
use std::collections::{HashMap, HashSet};
use std::fmt;

#[derive(Debug, Clone)]
pub struct CompileError(pub String);

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "LampScript compile error: {}", self.0)
    }
}

impl std::error::Error for CompileError {}

#[derive(Debug, Clone, Copy)]
enum VarStorage {
    Local(u16),
    Global(u16),
}

#[derive(Debug, Clone, Copy)]
struct VarInfo {
    storage: VarStorage,
    mutable: bool,
}

struct LoopContext {
    start_ip: usize,
    break_jumps: Vec<usize>,
}

struct FnBuilder {
    name: String,
    param_count: u8,
    next_local: u16,
    code: Vec<Opcode>,
    scopes: Vec<HashMap<String, VarInfo>>,
    captured_names: HashSet<String>,
    loops: Vec<LoopContext>,
}

impl FnBuilder {
    fn new(name: String, param_count: u8, captured_names: HashSet<String>) -> Self {
        Self {
            name,
            param_count,
            next_local: 0,
            code: Vec::new(),
            scopes: vec![HashMap::new()],
            captured_names,
            loops: Vec::new(),
        }
    }

    fn emit(&mut self, op: Opcode) -> usize {
        let idx = self.code.len();
        self.code.push(op);
        idx
    }

    fn patch_jump(&mut self, jump_idx: usize, target_ip: usize) {
        match self.code.get_mut(jump_idx) {
            Some(Opcode::Jump(addr)) | Some(Opcode::JumpIfFalse(addr)) => {
                *addr = target_ip as u32;
            }
            _ => {}
        }
    }

    fn lookup_local(&self, name: &str) -> Option<VarInfo> {
        for scope in self.scopes.iter().rev() {
            if let Some(&info) = scope.get(name) {
                return Some(info);
            }
        }
        None
    }
}

struct Compiler {
    constants: Vec<ConstValue>,
    functions: Vec<FunctionChunk>,
    fn_indices: HashMap<String, u16>,
    globals: HashMap<String, VarInfo>,
    next_global: u16,
    closure_counter: usize,
}

impl Compiler {
    fn new() -> Self {
        Self {
            constants: Vec::new(),
            functions: Vec::new(),
            fn_indices: HashMap::new(),
            globals: HashMap::new(),
            next_global: 0,
            closure_counter: 0,
        }
    }

    fn add_const(&mut self, val: ConstValue) -> u16 {
        if let Some(pos) = self.constants.iter().position(|c| c == &val) {
            return pos as u16;
        }
        let idx = self.constants.len() as u16;
        self.constants.push(val);
        idx
    }

    fn alloc_global(&mut self, name: &str, mutable: bool) -> u16 {
        if let Some(existing) = self.globals.get(name) {
            return match existing.storage {
                VarStorage::Global(g) => g,
                VarStorage::Local(_) => unreachable!(),
            };
        }
        let slot = self.next_global;
        self.next_global += 1;
        self.globals.insert(
            name.to_string(),
            VarInfo {
                storage: VarStorage::Global(slot),
                mutable,
            },
        );
        slot
    }

    fn compile_program(mut self, stmts: &[Stmt]) -> Result<LampProgram, CompileError> {
        // Reserve function slot 0 for `__entry__`.
        self.functions.push(FunctionChunk {
            name: "__entry__".to_string(),
            param_count: 0,
            local_count: 0,
            code: Vec::new(),
        });

        // Pre-register named functions so calls can resolve forward references.
        for stmt in stmts {
            if let Stmt::Fn { name, params, .. } = stmt {
                let id = self.functions.len() as u16;
                self.fn_indices.insert(name.clone(), id);
                self.functions.push(FunctionChunk {
                    name: name.clone(),
                    param_count: params.len() as u8,
                    local_count: 0,
                    code: Vec::new(),
                });
            }
        }

        // Compile named functions.
        for stmt in stmts {
            if let Stmt::Fn { name, params, body } = stmt {
                let fid = self.fn_indices[name];
                let captured = collect_captured_vars(body);
                let mut builder = FnBuilder::new(name.clone(), params.len() as u8, captured);
                for p in params {
                    let slot = builder.next_local;
                    builder.next_local += 1;
                    builder.scopes[0].insert(
                        p.clone(),
                        VarInfo {
                            storage: VarStorage::Local(slot),
                            mutable: false,
                        },
                    );
                }
                for s in body {
                    self.compile_stmt(&mut builder, s, false)?;
                }
                builder.emit(Opcode::LoadNull);
                builder.emit(Opcode::Ret);
                self.functions[fid as usize] = FunctionChunk {
                    name: builder.name,
                    param_count: builder.param_count,
                    local_count: builder.next_local,
                    code: builder.code,
                };
            }
        }

        // Compile top-level statements into `__entry__` (is_top_level = true).
        let captured = collect_captured_vars(stmts);
        let mut entry_builder = FnBuilder::new("__entry__".to_string(), 0, captured);
        for stmt in stmts {
            if !matches!(stmt, Stmt::Fn { .. }) {
                self.compile_stmt(&mut entry_builder, stmt, true)?;
            }
        }
        if let Some(&main_id) = self.fn_indices.get("main") {
            entry_builder.emit(Opcode::Call {
                func_id: main_id,
                argc: 0,
            });
            entry_builder.emit(Opcode::Halt);
        } else {
            entry_builder.emit(Opcode::LoadNull);
            entry_builder.emit(Opcode::Halt);
        }

        self.functions[0] = FunctionChunk {
            name: entry_builder.name,
            param_count: 0,
            local_count: entry_builder.next_local,
            code: entry_builder.code,
        };

        Ok(LampProgram {
            constants: self.constants,
            functions: self.functions,
            entry: 0,
            global_count: self.next_global,
        })
    }

    fn compile_stmt(
        &mut self,
        b: &mut FnBuilder,
        stmt: &Stmt,
        is_top_level: bool,
    ) -> Result<(), CompileError> {
        match stmt {
            Stmt::Empty | Stmt::Load(_) => {}
            Stmt::Fn { .. } => {
                // Top-level functions are already compiled; ignore nested fn declarations for now.
            }
            Stmt::Let {
                name,
                mutable,
                value,
            } => {
                self.compile_expr(b, value)?;
                if is_top_level || b.captured_names.contains(name) {
                    let gslot = self.alloc_global(name, *mutable);
                    b.emit(Opcode::StoreGlobal(gslot));
                    // Also record in scope so inner shadowing or lookup works.
                    b.scopes.last_mut().unwrap().insert(
                        name.clone(),
                        VarInfo {
                            storage: VarStorage::Global(gslot),
                            mutable: *mutable,
                        },
                    );
                } else {
                    let slot = b.next_local;
                    b.next_local += 1;
                    b.scopes.last_mut().unwrap().insert(
                        name.clone(),
                        VarInfo {
                            storage: VarStorage::Local(slot),
                            mutable: *mutable,
                        },
                    );
                    b.emit(Opcode::StoreLocal(slot));
                }
            }
            Stmt::Assign { target, value } => match target {
                Expr::Ident(name) => {
                    let info = b
                        .lookup_local(name)
                        .or_else(|| self.globals.get(name).copied())
                        .ok_or_else(|| {
                            CompileError(format!("cannot assign to undeclared variable '{name}'"))
                        })?;
                    if !info.mutable {
                        return Err(CompileError(format!(
                            "cannot assign twice to immutable variable '{name}' (declare with 'let {name}: mod = ...')"
                        )));
                    }
                    self.compile_expr(b, value)?;
                    match info.storage {
                        VarStorage::Local(slot) => b.emit(Opcode::StoreLocal(slot)),
                        VarStorage::Global(slot) => b.emit(Opcode::StoreGlobal(slot)),
                    };
                }
                Expr::Member(obj, field) => {
                    match field.as_str() {
                        "text" | "textContent" | "innerText" => {
                            self.compile_dom_target(b, obj)?;
                            self.compile_expr(b, value)?;
                            b.emit(Opcode::DomSetText);
                            b.emit(Opcode::Pop);
                        }
                        other => {
                            return Err(CompileError(format!(
                                "unsupported property assignment '.{other} = ...' (use .text or .set_attr(\"{other}\", ...))"
                            )));
                        }
                    }
                }
                _ => {
                    return Err(CompileError("invalid assignment target".to_string()));
                }
            },
            Stmt::If {
                cond,
                then_block,
                else_block,
            } => {
                self.compile_expr(b, cond)?;
                let jump_else = b.emit(Opcode::JumpIfFalse(0));
                b.scopes.push(HashMap::new());
                for s in then_block {
                    self.compile_stmt(b, s, false)?;
                }
                b.scopes.pop();
                if let Some(else_stmts) = else_block {
                    let jump_end = b.emit(Opcode::Jump(0));
                    let else_start = b.code.len();
                    b.patch_jump(jump_else, else_start);
                    b.scopes.push(HashMap::new());
                    for s in else_stmts {
                        self.compile_stmt(b, s, false)?;
                    }
                    b.scopes.pop();
                    let end_ip = b.code.len();
                    b.patch_jump(jump_end, end_ip);
                } else {
                    let end_ip = b.code.len();
                    b.patch_jump(jump_else, end_ip);
                }
            }
            Stmt::Loop(body) => {
                let start_ip = b.code.len();
                b.loops.push(LoopContext {
                    start_ip,
                    break_jumps: Vec::new(),
                });
                b.scopes.push(HashMap::new());
                for s in body {
                    self.compile_stmt(b, s, false)?;
                }
                b.scopes.pop();
                b.emit(Opcode::Jump(start_ip as u32));
                let after_loop = b.code.len();
                let ctx = b.loops.pop().unwrap();
                for j in ctx.break_jumps {
                    b.patch_jump(j, after_loop);
                }
            }
            Stmt::Break => {
                let jump_idx = b.emit(Opcode::Jump(0));
                let ctx = b
                    .loops
                    .last_mut()
                    .ok_or_else(|| CompileError("'break' used outside of 'loop'".to_string()))?;
                ctx.break_jumps.push(jump_idx);
            }
            Stmt::Continue => {
                let start_ip = b
                    .loops
                    .last()
                    .ok_or_else(|| CompileError("'continue' used outside of 'loop'".to_string()))?
                    .start_ip;
                b.emit(Opcode::Jump(start_ip as u32));
            }
            Stmt::Return(expr) => {
                if let Some(e) = expr {
                    self.compile_expr(b, e)?;
                } else {
                    b.emit(Opcode::LoadNull);
                }
                b.emit(Opcode::Ret);
            }
            Stmt::Expr(expr) => {
                self.compile_expr(b, expr)?;
                b.emit(Opcode::Pop);
            }
        }
        Ok(())
    }

    /// Evaluates an expression as a DOM node target; if an undeclared bare identifier
    /// is used (e.g. `text_one` in `text_one.text = "Clicked"`), resolves it via `DomGetById`.
    fn compile_dom_target(&mut self, b: &mut FnBuilder, expr: &Expr) -> Result<(), CompileError> {
        if let Expr::Ident(name) = expr
            && b.lookup_local(name).is_none()
            && !self.globals.contains_key(name)
        {
            let c = self.add_const(ConstValue::Str(name.clone()));
            b.emit(Opcode::LoadConst(c));
            b.emit(Opcode::DomGetById);
            return Ok(());
        }
        self.compile_expr(b, expr)
    }

    fn compile_expr(&mut self, b: &mut FnBuilder, expr: &Expr) -> Result<(), CompileError> {
        match expr {
            Expr::Int(v) => {
                let c = self.add_const(ConstValue::Int(*v));
                b.emit(Opcode::LoadConst(c));
            }
            Expr::Float(v) => {
                let c = self.add_const(ConstValue::Float(*v));
                b.emit(Opcode::LoadConst(c));
            }
            Expr::Bool(v) => {
                let c = self.add_const(ConstValue::Bool(*v));
                b.emit(Opcode::LoadConst(c));
            }
            Expr::Str(s) => {
                let c = self.add_const(ConstValue::Str(s.clone()));
                b.emit(Opcode::LoadConst(c));
            }
            Expr::Null => {
                b.emit(Opcode::LoadNull);
            }
            Expr::Ident(name) => {
                if let Some(info) = b
                    .lookup_local(name)
                    .or_else(|| self.globals.get(name).copied())
                {
                    match info.storage {
                        VarStorage::Local(slot) => b.emit(Opcode::LoadLocal(slot)),
                        VarStorage::Global(slot) => b.emit(Opcode::LoadGlobal(slot)),
                    };
                } else {
                    // Fallback: treat bare identifier as a DOM element id handle lookup.
                    let c = self.add_const(ConstValue::Str(name.clone()));
                    b.emit(Opcode::LoadConst(c));
                    b.emit(Opcode::DomGetById);
                }
            }
            Expr::Path(segs) => {
                if let Some(&fid) = segs.last().and_then(|n| self.fn_indices.get(n)) {
                    let c = self.add_const(ConstValue::Func(fid));
                    b.emit(Opcode::LoadConst(c));
                } else {
                    return Err(CompileError(format!(
                        "unresolved path '{}'",
                        segs.join("::")
                    )));
                }
            }
            Expr::Member(obj, field) => {
                self.compile_dom_target(b, obj)?;
                match field.as_str() {
                    "text" | "textContent" | "innerText" => {
                        b.emit(Opcode::DomGetText);
                    }
                    other => {
                        return Err(CompileError(format!(
                            "unsupported member read '.{other}'"
                        )));
                    }
                }
            }
            Expr::Unary { op, expr } => {
                self.compile_expr(b, expr)?;
                match op {
                    UnOp::Neg => b.emit(Opcode::Neg),
                    UnOp::Not => b.emit(Opcode::Not),
                };
            }
            Expr::Binary { op, left, right } => {
                self.compile_expr(b, left)?;
                self.compile_expr(b, right)?;
                let opcode = match op {
                    BinOp::Add => Opcode::Add,
                    BinOp::Sub => Opcode::Sub,
                    BinOp::Mul => Opcode::Mul,
                    BinOp::Div => Opcode::Div,
                    BinOp::Mod => Opcode::Mod,
                    BinOp::Eq => Opcode::Eq,
                    BinOp::Neq => Opcode::Neq,
                    BinOp::Lt => Opcode::Lt,
                    BinOp::Lte => Opcode::Lte,
                    BinOp::Gt => Opcode::Gt,
                    BinOp::Gte => Opcode::Gte,
                };
                b.emit(opcode);
            }
            Expr::Closure { params, body } => {
                let fid = self.compile_closure(params, body)?;
                let c = self.add_const(ConstValue::Func(fid));
                b.emit(Opcode::LoadConst(c));
            }
            Expr::Call { callee, args } => {
                self.compile_call(b, callee, args)?;
            }
        }
        Ok(())
    }

    fn compile_closure(
        &mut self,
        params: &[String],
        body: &[Stmt],
    ) -> Result<u16, CompileError> {
        let fid = self.functions.len() as u16;
        let name = format!("__closure_{}", self.closure_counter);
        self.closure_counter += 1;
        // Placeholder slot so nested closures get distinct indices.
        self.functions.push(FunctionChunk {
            name: name.clone(),
            param_count: params.len() as u8,
            local_count: 0,
            code: Vec::new(),
        });

        let captured = collect_captured_vars(body);
        let mut cb = FnBuilder::new(name.clone(), params.len() as u8, captured);
        for p in params {
            let slot = cb.next_local;
            cb.next_local += 1;
            cb.scopes[0].insert(
                p.clone(),
                VarInfo {
                    storage: VarStorage::Local(slot),
                    mutable: false,
                },
            );
        }
        for s in body {
            self.compile_stmt(&mut cb, s, false)?;
        }
        cb.emit(Opcode::LoadNull);
        cb.emit(Opcode::Ret);

        self.functions[fid as usize] = FunctionChunk {
            name,
            param_count: cb.param_count,
            local_count: cb.next_local,
            code: cb.code,
        };
        Ok(fid)
    }

    fn compile_call(
        &mut self,
        b: &mut FnBuilder,
        callee: &Expr,
        args: &[Expr],
    ) -> Result<(), CompileError> {
        // Builtin: println(...) or std::las::println(...)
        if is_println_callee(callee) {
            if let Some(arg) = args.first() {
                self.compile_expr(b, arg)?;
            } else {
                let c = self.add_const(ConstValue::Str(String::new()));
                b.emit(Opcode::LoadConst(c));
            }
            b.emit(Opcode::Log);
            b.emit(Opcode::LoadNull);
            return Ok(());
        }

        // Builtin: std::las::Time.wait.from_millis(ms, () { ... })
        if is_time_wait_callee(callee) {
            if args.len() != 2 {
                return Err(CompileError(
                    "Time.wait.from_millis expects 2 arguments (millis, callback)".to_string(),
                ));
            }
            self.compile_expr(b, &args[0])?;
            self.compile_expr(b, &args[1])?;
            b.emit(Opcode::TimerWait);
            return Ok(());
        }

        // Builtin: dom.get(id) / dom.create(tag)
        if let Expr::Member(obj, method) = callee {
            if matches!(obj.as_ref(), Expr::Ident(n) if n == "dom") {
                match method.as_str() {
                    "get" if args.len() == 1 => {
                        self.compile_expr(b, &args[0])?;
                        b.emit(Opcode::DomGetById);
                        return Ok(());
                    }
                    "create" if args.len() == 1 => {
                        self.compile_expr(b, &args[0])?;
                        b.emit(Opcode::DomCreateElement);
                        return Ok(());
                    }
                    _ => {}
                }
            }

            // Instance DOM methods on a node target.
            match method.as_str() {
                "append" if args.len() == 1 => {
                    self.compile_dom_target(b, obj)?;
                    self.compile_expr(b, &args[0])?;
                    b.emit(Opcode::DomAppendChild);
                    return Ok(());
                }
                "set_attr" if args.len() == 2 => {
                    self.compile_dom_target(b, obj)?;
                    self.compile_expr(b, &args[0])?;
                    self.compile_expr(b, &args[1])?;
                    b.emit(Opcode::DomSetAttr);
                    return Ok(());
                }
                "set_style" if args.len() == 2 => {
                    self.compile_dom_target(b, obj)?;
                    self.compile_expr(b, &args[0])?;
                    self.compile_expr(b, &args[1])?;
                    b.emit(Opcode::DomSetStyle);
                    return Ok(());
                }
                "on" if args.len() == 2 => {
                    self.compile_dom_target(b, obj)?;
                    self.compile_expr(b, &args[0])?;
                    self.compile_expr(b, &args[1])?;
                    b.emit(Opcode::DomRegisterHandler);
                    return Ok(());
                }
                "on_click" if args.len() == 1 => {
                    self.compile_dom_target(b, obj)?;
                    let ev = self.add_const(ConstValue::Str("click".to_string()));
                    b.emit(Opcode::LoadConst(ev));
                    self.compile_expr(b, &args[0])?;
                    b.emit(Opcode::DomRegisterHandler);
                    return Ok(());
                }
                _ => {}
            }
        }

        // User-defined function call `foo(a, b)`
        let fn_name = match callee {
            Expr::Ident(n) => Some(n.as_str()),
            Expr::Path(segs) => segs.last().map(String::as_str),
            _ => None,
        };
        if let Some(name) = fn_name
            && let Some(&fid) = self.fn_indices.get(name)
        {
            for arg in args {
                self.compile_expr(b, arg)?;
            }
            b.emit(Opcode::Call {
                func_id: fid,
                argc: args.len() as u8,
            });
            return Ok(());
        }

        Err(CompileError(format!("unknown function call: {callee:?}")))
    }
}

fn is_println_callee(callee: &Expr) -> bool {
    match callee {
        Expr::Ident(n) => n == "println",
        Expr::Path(segs) => segs.last().is_some_and(|s| s == "println"),
        _ => false,
    }
}

fn is_time_wait_callee(callee: &Expr) -> bool {
    if let Expr::Member(wait_obj, method) = callee
        && method == "from_millis"
        && let Expr::Member(time_obj, wait_field) = wait_obj.as_ref()
        && wait_field == "wait"
    {
        return match time_obj.as_ref() {
            Expr::Ident(n) => n == "Time",
            Expr::Path(segs) => segs.last().is_some_and(|s| s == "Time"),
            _ => false,
        };
    }
    false
}

/// Scans statements for variables referenced inside any nested `Expr::Closure`,
/// so those variables are promoted to shared global slots instead of dying with the stack frame.
fn collect_captured_vars(stmts: &[Stmt]) -> HashSet<String> {
    let mut out = HashSet::new();
    for s in stmts {
        scan_stmt_closures(s, false, &mut out);
    }
    out
}

fn scan_stmt_closures(stmt: &Stmt, inside_closure: bool, out: &mut HashSet<String>) {
    match stmt {
        Stmt::Let { value, .. } => scan_expr_closures(value, inside_closure, out),
        Stmt::Assign { target, value } => {
            scan_expr_closures(target, inside_closure, out);
            scan_expr_closures(value, inside_closure, out);
        }
        Stmt::If {
            cond,
            then_block,
            else_block,
        } => {
            scan_expr_closures(cond, inside_closure, out);
            for s in then_block {
                scan_stmt_closures(s, inside_closure, out);
            }
            if let Some(eb) = else_block {
                for s in eb {
                    scan_stmt_closures(s, inside_closure, out);
                }
            }
        }
        Stmt::Loop(body) => {
            for s in body {
                scan_stmt_closures(s, inside_closure, out);
            }
        }
        Stmt::Return(Some(e)) | Stmt::Expr(e) => scan_expr_closures(e, inside_closure, out),
        _ => {}
    }
}

fn scan_expr_closures(expr: &Expr, inside_closure: bool, out: &mut HashSet<String>) {
    match expr {
        Expr::Ident(n) if inside_closure => {
            out.insert(n.clone());
        }
        Expr::Member(obj, _) => scan_expr_closures(obj, inside_closure, out),
        Expr::Unary { expr, .. } => scan_expr_closures(expr, inside_closure, out),
        Expr::Binary { left, right, .. } => {
            scan_expr_closures(left, inside_closure, out);
            scan_expr_closures(right, inside_closure, out);
        }
        Expr::Call { callee, args } => {
            scan_expr_closures(callee, inside_closure, out);
            for a in args {
                scan_expr_closures(a, inside_closure, out);
            }
        }
        Expr::Closure { body, .. } => {
            for s in body {
                scan_stmt_closures(s, true, out);
            }
        }
        _ => {}
    }
}

pub fn compile_las(stmts: &[Stmt]) -> Result<LampProgram, CompileError> {
    Compiler::new().compile_program(stmts)
}
