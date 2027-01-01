//! A versioned text view of the host plan. Use actual row boundaries so the
//! inspector never has to duplicate the backend's instruction-width rules.
use crate::lower::Plan;
use std::fmt::Write;

const OPS: [&str; 21] = [
    "FRAME", "SAVE", "LOAD", "IMM", "PUSH", "POP", "CALL", "CMP", "JNE", "JE", "JGE", "JG", "JLE",
    "JL", "JMP", "RET", "STORE", "ADD", "SUB", "MUL", "NEG",
];

pub fn dump(plan: &Plan<'_>) -> String {
    let mut text = format!(
        "gpurust-plan-v1 bytes={} rows={}\n",
        plan.size,
        plan.rows.len()
    );
    let mut symbols = plan.symbols.iter().copied().peekable();
    for (id, r) in plan.rows.iter().enumerate() {
        let offset = r.offset as usize;
        if let Some((name, start, size, export)) = symbols.next_if(|s| s.1 == offset) {
            let binding = if export { "global" } else { "local" };
            writeln!(text, "fn {name} {binding} offset={start} size={size}").unwrap();
        }
        let end = plan
            .rows
            .get(id + 1)
            .map_or(plan.size, |next| next.offset as usize);
        let width = end - offset;
        let op = OPS[r.op as usize];
        // Only immediate values carry signed operands. For control transfers,
        // the operand is the target row ID and rel32 is relative to the end.
        let arg = if r.op == 3 {
            i64::from(r.arg as i32)
        } else {
            i64::from(r.arg)
        };
        write!(
            text,
            "row {id} offset={offset} width={width} op={op} arg={arg}"
        )
        .unwrap();
        if matches!(r.op, 6 | 8..=14) {
            let target = plan.rows[r.arg as usize].offset;
            let delta = i64::from(target) - end as i64;
            write!(text, " target={target} rel32={delta:+}").unwrap();
        }
        text.push('\n');
    }
    text
}
