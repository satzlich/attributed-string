use std::{env, time::Instant};

const SAMPLES: usize = 7;

pub fn text() -> String {
    if let Some(path) = env::var_os("BENCH_INPUT") {
        let text = std::fs::read_to_string(path).expect("BENCH_INPUT must be a UTF-8 file");
        assert!(text.len() > 1024, "benchmark input must exceed 1024 bytes");
        return text;
    }
    let target: usize = env::var("BENCH_BYTES")
        .unwrap_or_else(|_| "1048576".into())
        .parse()
        .expect("BENCH_BYTES must be an integer");
    let unit = if env::var_os("BENCH_LONG_LINES").is_some() {
        format!("{}\n\t", "fn café😀 xyz; ".repeat(512))
    } else if env::var_os("BENCH_DENSE").is_some() {
        "😀é日漢🇺🇸a\n\t".to_owned()
    } else if env::var_os("BENCH_ASCII").is_some() {
        "fn main() { let x = \"abc xyz\"; }\n\t".to_owned()
    } else {
        "fn main() { let x = \"café 😀\"; }\n\t".to_owned()
    };
    let text = unit.repeat(target / unit.len());
    assert!(
        text.len() > 1024,
        "BENCH_BYTES must produce more than 1024 bytes"
    );
    text
}

pub fn time_ops(name: &str, operations: usize, mut run: impl FnMut()) {
    run();
    for sample in 0..SAMPLES {
        let start = Instant::now();
        run();
        let ns = start.elapsed().as_nanos() as f64 / operations as f64;
        println!("{name},{sample},{ns:.6}");
    }
}

pub fn check_only() -> bool {
    env::var_os("BENCH_CHECK_ONLY").is_some()
}
