//! Lines that tell the player and developers what is on the GPU.

use render::Renderer;

/// Kinds of things told apart; the rest are small.
const KINDS: usize = 8;

fn megabytes(bytes: u64) -> f64 {
    bytes as f64 / f64::from(1 << 20)
}

/// The memory on the GPU by what it is for, and what the last frame drew.
pub fn lines(renderer: &Renderer) -> Vec<String> {
    let counts = renderer.counts();
    let drawn = format!(
        "{} draw calls, {} copies, {} triangles",
        counts.calls, counts.copies, counts.triangles
    );
    let Some(memory) = renderer.memory() else {
        return vec![drawn];
    };
    let mut lines = vec![format!(
        "GPU memory: {:.0} MB used, {:.0} MB reserved in {} blocks",
        megabytes(memory.used),
        megabytes(memory.reserved),
        memory.blocks
    )];
    let kinds = memory.kinds.iter().take(KINDS);
    lines.extend(
        kinds.map(|(name, count, bytes)| {
            format!("  {name}: {:.1} MB in {count}", megabytes(*bytes))
        }),
    );
    lines.push(drawn);
    lines
}
