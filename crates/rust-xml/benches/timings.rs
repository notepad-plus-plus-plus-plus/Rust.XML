//! Simple timing harness. Run with `cargo bench` or `BENCH=1`; exits
//! immediately under plain `cargo test`. Prints measurements, asserts
//! nothing.

use std::time::Instant;

use rust_xml::{parse, to_xml, to_xml_pretty, xpath};

fn enabled() -> bool {
    std::env::args().any(|a| a == "--bench") || std::env::var("BENCH").is_ok_and(|v| v == "1")
}

fn bench(name: &str, iterations: usize, mut f: impl FnMut()) {
    let start = Instant::now();
    for _ in 0..iterations {
        f();
    }
    let elapsed = start.elapsed();
    let per_op = elapsed / iterations as u32;
    println!("{name:<38} {iterations:>6} iterations  {per_op:>12?}/op");
}

fn build_document(elements: usize) -> String {
    let mut xml = String::from("<catalog>\n");
    for i in 0..elements {
        xml.push_str(&format!(
            "  <book id=\"bk{i:05}\" lang=\"en\"><title>Title number {i}</title>\
             <author>Author {i}</author><price>{:.2}</price></book>\n",
            i as f64 * 1.5
        ));
    }
    xml.push_str("</catalog>");
    xml
}

fn main() {
    if !enabled() {
        eprintln!("benchmarks skipped (run with `cargo bench` or BENCH=1)");
        return;
    }
    let xml = build_document(2000);
    println!("document: {} bytes", xml.len());

    bench("parse / 2000 elements", 50, || {
        let _ = parse(&xml).unwrap();
    });
    let doc = parse(&xml).unwrap();
    bench("serialize compact", 100, || {
        let _ = to_xml(&doc);
    });
    bench("serialize pretty", 50, || {
        let _ = to_xml_pretty(&doc);
    });
    bench("xpath //title", 200, || {
        let _ = xpath(&doc, "//title").unwrap();
    });
    bench("xpath predicate", 200, || {
        let _ = xpath(&doc, "/catalog/book[@lang='en'][1]/title/text()").unwrap();
    });
}
