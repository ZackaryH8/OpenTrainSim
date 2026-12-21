//! Print the code of a compiled script: `cargo run -p lua --example disasm -- FILE.out`
use lua::{Proto, Value};

fn show(p: &Proto, depth: usize) {
    let pad = "  ".repeat(depth);
    println!(
        "{pad}function @{} params {} vararg {}",
        p.line_defined, p.num_params, p.is_vararg
    );
    for (pc, i) in p.code.iter().enumerate() {
        let mut line = format!("{pad}  {pc:4} {}", lua::opcode::disasm(*i));
        if let Some(Value::Str(s)) = p.k.get(lua::opcode::bx(*i))
            && matches!(
                lua::opcode::op(*i),
                lua::opcode::GETGLOBAL | lua::opcode::LOADK
            )
        {
            line.push_str(&format!("   ; {}", String::from_utf8_lossy(s)));
        }
        let (b, c) = (lua::opcode::b(*i), lua::opcode::c(*i));
        for operand in [b, c] {
            if operand >= 250
                && let Some(Value::Str(text)) = p.k.get(operand - 250)
            {
                line.push_str(&format!("   ; '{}'", String::from_utf8_lossy(text)));
            }
        }
        println!("{line}");
    }
    for child in &p.p {
        show(child, depth + 1);
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("file");
    let bytes = std::fs::read(path).expect("read");
    show(&lua::undump(&bytes, "x").expect("undump"), 0);
}
