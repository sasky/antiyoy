//! Dev tool: print the sRGB hex of pixels in a PNG (colour checks against the spec).
//!
//! `cargo run --release -p antiyoy-game --example sample -- <file.png> <x> <y> [<x> <y> ...]`

use std::fs::File;
use std::io::BufReader;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: sample <file.png> <x> <y> [<x> <y> ...]";
    if args.len() < 3 || args.len().is_multiple_of(2) {
        eprintln!("{usage}");
        std::process::exit(2);
    }
    let file = File::open(&args[0]).unwrap_or_else(|e| panic!("{}: {e}", args[0]));
    let mut decoder = png::Decoder::new(BufReader::new(file));
    // 16-bit → 8-bit, palette/grey → RGB(A).
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().expect("PNG header");
    let mut buf = vec![0; reader.output_buffer_size().expect("buffer size")];
    let info = reader.next_frame(&mut buf).expect("PNG frame");
    let channels = info.color_type.samples();
    for xy in args[1..].chunks(2) {
        let (x, y): (u32, u32) = (xy[0].parse().expect("x"), xy[1].parse().expect("y"));
        if x >= info.width || y >= info.height {
            eprintln!("({x}, {y}) is outside {}x{}", info.width, info.height);
            std::process::exit(1);
        }
        let i = (y as usize * info.width as usize + x as usize) * channels;
        let px = &buf[i..i + channels];
        let (r, g, b) = if channels >= 3 {
            (px[0], px[1], px[2])
        } else {
            (px[0], px[0], px[0])
        };
        println!("{x},{y} #{r:02X}{g:02X}{b:02X}");
    }
}
