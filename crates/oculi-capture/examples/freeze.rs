//! Spike: how long freezing every display takes, and what it found.
//! `cargo run -p oculi-capture --example freeze --release -- <out-dir>`
fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    for _ in 0..3 {
        let t = std::time::Instant::now();
        let frames = oculi_capture::freeze_all().expect("capture");
        println!("froze {} display(s) in {:?}", frames.len(), t.elapsed());
        for f in &frames {
            println!(
                "  display {} at {:?}, {:?} pt, scale {}, {}x{} px, {} windows",
                f.display_id,
                f.origin,
                f.points,
                f.scale,
                f.image.width(),
                f.image.height(),
                f.windows.len()
            );
            for w in f.windows.iter().take(5) {
                println!("    {:?} {} — {}", w.rect, w.app, w.title);
            }
            f.image.save(format!("{out}/display-{}.png", f.display_id)).unwrap();
        }
    }
}
