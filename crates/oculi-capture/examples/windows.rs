fn main() {
    let all = xcap::Window::all().expect("windows");
    println!("{} windows", all.len());
    for w in all.iter().take(15) {
        println!(
            "{:?} {:?} {:?} min={:?} pid={:?} {:?}x{:?}@{:?},{:?} z={:?}",
            w.app_name(),
            w.title(),
            w.id(),
            w.is_minimized(),
            w.pid(),
            w.width(),
            w.height(),
            w.x(),
            w.y(),
            w.z()
        );
    }
}
