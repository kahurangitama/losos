//! `lzma pack|unpack IN OUT`: files for the hardware unpacker, and what it would make of them.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let [_, what, from, to] = &a[..] else { panic!("lzma pack|unpack IN OUT") };
    let data = std::fs::read(from).unwrap();
    let mut out;
    let n = if what == "pack" {
        out = vec![0; data.len() * 9 / 8 + 64];
        sc_lzma::pack(&data, &mut out, &mut vec![0; 1 << 16], &mut vec![0; sc_lzma::WINDOW], 1000).unwrap()
    } else {
        out = vec![0; sc_lzma::unpacked_len(&data).expect("another variant")];
        sc_lzma::unpack(&data, &mut out).expect("damaged")
    };
    std::fs::write(to, &out[..n]).unwrap();
    println!("{} -> {n}", data.len());
}
