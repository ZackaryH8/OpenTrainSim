//! Research tool: prints format and size of a .TgPcDx and, for DXT5/DXT3/BGRA, the alpha range of the top mip.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = assets::read_texture(&std::fs::read(&a[1]).unwrap()).unwrap();
    let m = &t.mips[0];
    println!(
        "{:?} {}x{} mips {}",
        t.format,
        m.width,
        m.height,
        t.mips.len()
    );
    let (mut lo, mut hi) = (255u8, 0u8);
    match t.format {
        assets::PixelFormat::Dxt5 => {
            for b in m.data.chunks(16) {
                for v in [b[0], b[1]] {
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
        }
        assets::PixelFormat::Bgra8 => {
            for p in m.data.chunks(4) {
                lo = lo.min(p[3]);
                hi = hi.max(p[3]);
            }
        }
        _ => {}
    }
    println!("alpha endpoints {lo}..{hi}");
    println!("first bytes {:?}", &m.data[..16.min(m.data.len())]);
}
