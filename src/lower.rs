//! Lower expressions into a flat instruction plan. Branches initially refer to
//! row indices. Widths do not depend on jump distance, so a single prefix sum
//! gives each instruction its own disjoint output slice.
use crate::frontend::{BinOp, Cmp, Expr, Function};

const FRAME: u32 = 0;
const SAVE: u32 = 1;
const LOAD: u32 = 2;
const IMM: u32 = 3;
const PUSH: u32 = 4;
const POP: u32 = 5;
const CALL: u32 = 6;
const CMP: u32 = 7;
const JUMP: u32 = 14;
const RET: u32 = 15;
const STORE: u32 = 16;
const ADD: u32 = 17;
const SUB: u32 = 18;
const MUL: u32 = 19;
const NEG: u32 = 20;

// The conditional opcode represents a jump on the *false* path.
fn branch(c: Cmp) -> u32 {
    match c {
        Cmp::Eq => 8,
        Cmp::Ne => 9,
        Cmp::Lt => 10,
        Cmp::Le => 11,
        Cmp::Gt => 12,
        Cmp::Ge => 13,
    }
}

#[repr(C)]
#[derive(Debug)]
pub struct Row {
    pub op: u32,
    pub arg: u32,
    pub offset: u32,
}
impl Row {
    fn width(&self) -> u32 {
        match self.op {
            FRAME => 11,
            SAVE | MUL => 4,
            CMP | ADD => 3,
            IMM | CALL | JUMP | SUB => 5,
            LOAD | STORE => {
                if self.arg < 32 {
                    3
                } else {
                    6
                }
            }
            NEG => 2,
            PUSH => 1,
            POP => 1 + u32::from(self.arg >= 4),
            8..=13 => 6,
            RET => 2,
            _ => unreachable!(),
        }
    }
}

#[derive(Default)]
struct Builder {
    rows: Vec<Row>,
}

impl Builder {
    fn emit(&mut self, op: u32, arg: u32) -> usize {
        let id = self.rows.len();
        self.rows.push(Row { op, arg, offset: 0 });
        id
    }
    fn patch_here(&mut self, id: usize) {
        self.rows[id].arg = self.rows.len() as u32;
    }

    // EAX holds the result. Previous arguments and the LHS of pending
    // comparisons live on the stack, so nested calls may clobber registers.
    fn expression(&mut self, expr: &Expr, depth: usize) {
        match expr {
            Expr::Lit(n) => {
                self.emit(IMM, *n as u32);
            }
            Expr::Param(i) => {
                self.emit(LOAD, *i as u32);
            }
            Expr::Block { lets, tail } => {
                // The initializer can read the shadowed value. Only install the
                // new value after the expression has finished using its slots.
                for (slot, initializer) in lets {
                    self.expression(initializer, depth);
                    self.emit(STORE, *slot as u32);
                }
                self.expression(tail, depth);
            }
            Expr::Neg(inner) => {
                self.expression(inner, depth);
                self.emit(NEG, 0);
            }
            Expr::Binary { op, left, right } => {
                self.expression(left, depth);
                self.emit(PUSH, 0);
                self.expression(right, depth + 1);
                self.emit(
                    match op {
                        BinOp::Add => ADD,
                        BinOp::Sub => SUB,
                        BinOp::Mul => MUL,
                    },
                    0,
                );
            }
            Expr::Call(target, args) => {
                for (i, arg) in args.iter().enumerate() {
                    self.expression(arg, depth + i);
                    self.emit(PUSH, 0);
                }
                for i in (0..args.len()).rev() {
                    self.emit(POP, i as u32);
                }
                // Keep RSP 16-byte aligned at each SysV call boundary.
                if depth % 2 == 1 {
                    self.emit(PUSH, 0);
                }
                self.emit(CALL, *target as u32);
                if depth % 2 == 1 {
                    self.emit(POP, 3);
                } // discard padding into RCX
            }
            Expr::If {
                left,
                op,
                right,
                yes,
                no,
            } => {
                self.expression(left, depth);
                self.emit(PUSH, 0);
                self.expression(right, depth + 1);
                self.emit(CMP, 0);
                let otherwise = self.emit(branch(*op), 0);
                self.expression(yes, depth);
                let end = self.emit(JUMP, 0);
                self.patch_here(otherwise);
                self.expression(no, depth);
                self.patch_here(end);
            }
        }
    }
}

pub struct Plan<'a> {
    pub rows: Vec<Row>,
    pub symbols: Vec<(&'a str, usize, usize, bool)>,
    pub size: usize,
}

pub fn plan(functions: &[Function]) -> Result<Plan<'_>, String> {
    let mut b = Builder::default();
    let mut starts = Vec::new();
    for f in functions {
        // A single frame for parameters and locals. Completed blocks
        // can reuse the same slots without changing stack alignment.
        let frame = (f.slots * 4).next_multiple_of(16);
        starts.push(b.emit(FRAME, frame as u32));
        for i in 0..f.params.len() {
            b.emit(SAVE, i as u32);
        }
        b.expression(&f.body, 0);
        b.emit(RET, 0);
    }
    let mut size = 0u32;
    for r in &mut b.rows {
        if r.op == CALL {
            r.arg = starts[r.arg as usize] as u32;
        }
        r.offset = size;
        size = size
            .checked_add(r.width())
            .filter(|n| *n <= i32::MAX as u32)
            .ok_or("text exceeds the rel32 range")?;
    }
    let size = size as usize;
    let mut symbols = Vec::new();
    for (i, f) in functions.iter().enumerate() {
        let begin = b.rows[starts[i]].offset as usize;
        let end = starts
            .get(i + 1)
            .map_or(size, |&j| b.rows[j].offset as usize);
        symbols.push((f.name.as_str(), begin, end - begin, f.export));
    }
    Ok(Plan {
        rows: b.rows,
        symbols,
        size,
    })
}

impl Plan<'_> {
    pub fn encode(&self) -> Vec<u8> {
        let mut output = Vec::with_capacity(self.size);
        // Register numbers for RDI, RSI, RDX, RCX, R8, R9 (low three bits).
        let reg = [7u8, 6, 2, 1, 0, 1];
        for r in &self.rows {
            let i = r.arg as usize;
            debug_assert_eq!(output.len(), r.offset as usize);
            match r.op {
                FRAME => {
                    output.extend([0x55, 0x48, 0x89, 0xe5, 0x48, 0x81, 0xec]);
                    output.extend(r.arg.to_le_bytes());
                }
                SAVE => output.extend([
                    if i < 4 { 0x40 } else { 0x44 },
                    0x89,
                    0x45 | (reg[i] << 3),
                    slot(i) as u8,
                ]),
                LOAD | STORE => {
                    output.push(if r.op == LOAD { 0x8b } else { 0x89 });
                    if i < 32 {
                        output.extend([0x45, slot(i) as u8]);
                    } else {
                        output.push(0x85);
                        output.extend(slot(i).to_le_bytes());
                    }
                }
                // Pop the saved left operand into ECX. Retain only the low
                // 32 bits of each operation (overflow checks disabled).
                ADD => output.extend([0x59, 0x01, 0xc8]),
                SUB => output.extend([0x59, 0x29, 0xc1, 0x89, 0xc8]),
                MUL => output.extend([0x59, 0x0f, 0xaf, 0xc1]),
                NEG => output.extend([0xf7, 0xd8]),
                IMM => {
                    output.push(0xb8);
                    output.extend(r.arg.to_le_bytes());
                }
                PUSH => output.push(0x50),
                POP => {
                    if i >= 4 {
                        output.push(0x41);
                    }
                    output.push(0x58 + reg[i]);
                }
                CMP => output.extend([0x59, 0x39, 0xc1]), // pop rcx, cmp ecx,eax
                CALL | 8..=13 | JUMP => {
                    match r.op {
                        CALL => output.push(0xe8),
                        JUMP => output.push(0xe9),
                        _ => output.extend([
                            0x0f,
                            [0x85, 0x84, 0x8d, 0x8f, 0x8e, 0x8c][(r.op - 8) as usize],
                        ]),
                    }
                    let delta = self.rows[i].offset as i32 - (r.offset + r.width()) as i32;
                    output.extend(delta.to_le_bytes());
                }
                RET => output.extend([0xc9, 0xc3]),
                _ => unreachable!(),
            }
        }
        assert_eq!(output.len(), self.size);
        output
    }
}

fn slot(i: usize) -> i32 {
    -4 * (i as i32 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontend::parse;

    #[test]
    fn stack_displacement_boundary() {
        let mut code = String::from("fn many()->i32{");
        for i in 0..33 {
            code.push_str(&format!("let v{i}={i};"));
        }
        code.push_str("v31-v32}");
        let f = parse(&code).unwrap();
        let p = plan(&f).unwrap();
        let text = p.encode();
        assert_eq!(p.rows[0].arg, 144);
        assert!(text.windows(3).any(|b| b == [0x8b, 0x45, 0x80]));
        assert!(text
            .windows(6)
            .any(|b| b == [0x8b, 0x85, 0x7c, 0xff, 0xff, 0xff]));
    }

    #[test]
    fn offsets_and_calls_are_resolved() {
        let f = parse("fn a()->i32{b(3)} fn b(x:i32)->i32{if x>0{x}else{-1}}").unwrap();
        let p = plan(&f).unwrap();
        let bytes = p.encode();
        for row in &p.rows {
            if matches!(row.op, CALL | 8..=13 | JUMP) {
                let end = (row.offset + row.width()) as usize;
                let delta = i32::from_le_bytes(bytes[end - 4..end].try_into().unwrap());
                assert_eq!(end as i32 + delta, p.rows[row.arg as usize].offset as i32);
            }
        }
        assert_eq!(p.symbols[1].1, p.symbols[0].2);
        assert_eq!(p.symbols.iter().map(|s| s.2).sum::<usize>(), bytes.len());
    }
}
