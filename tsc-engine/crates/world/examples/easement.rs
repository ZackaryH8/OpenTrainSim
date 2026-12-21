use world::{CurveShape, Layer, Route};
fn main() {
    let route = Route::open(std::env::args().nth(1).unwrap()).unwrap();
    let mut shown = 0;
    for tile in route.tiles(Layer::Track).unwrap() {
        for (_, curves) in route.track_curves(tile).unwrap() {
            for w in curves.windows(2) {
                if let CurveShape::Easement { .. } = w[0].shape {
                    let a = w[0];
                    let b = w[1];
                    let pa = a.start.metres();
                    let pb = b.start.metres();
                    println!(
                        "{:?}\n  next start d=({:.3},{:.3}) dir {:?} next {:?}",
                        a,
                        pb[0] - pa[0],
                        pb[1] - pa[1],
                        b.direction,
                        b.shape
                    );
                    shown += 1;
                    if shown > 6 {
                        return;
                    }
                }
            }
        }
    }
}
