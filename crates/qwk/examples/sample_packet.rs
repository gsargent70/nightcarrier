//! Writes a sample mail packet, to try Offline Mail with:
//! `cargo run -p nightcarrier-qwk --example sample_packet -- VERT.QWK`

use nightcarrier_qwk::testing::{Extras, qwk, sample};

fn main() -> std::io::Result<()> {
    let path = std::env::args().nth(1).unwrap_or_else(|| "VERT.QWK".into());
    let (bbs, conferences, messages) = sample();
    std::fs::write(
        &path,
        qwk(&bbs, &conferences, &messages, Extras::HeadersDat),
    )?;
    println!("wrote {path}");
    Ok(())
}
