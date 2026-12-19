use std::hint::black_box;

use attributed_string::{BigString, ByteOffset, Counter, Off, On};
use zed_rope::Rope as Zed;

#[path = "../common/mod.rs"]
#[allow(dead_code)]
mod common;

const N: usize = 4096;

fn time(name: &str, case: &str, run: impl FnMut()) {
    common::time_ops(&format!("edge_{name}_{case}"), N, run);
}

fn main() {
    if std::env::var_os("BENCH_OFF").is_some() {
        run::<Off, Off>();
    } else {
        run::<On, On>();
    }
}

fn run<N: Counter, T: Counter>() {
    let fixtures = [
        ("empty", String::new()),
        ("small", "x".to_owned()),
        ("newline_free", "newline-free 😀".to_owned()),
        ("trailing_newline", "a\n".to_owned()),
        ("crlf", "a\r\nb\t\n".to_owned()),
        ("chunk_seam", format!("{}é😀\n", "a".repeat(127))),
    ];
    if std::env::var_os("BENCH_LIST_FIXTURES").is_some() {
        for (name, text) in fixtures {
            print!("{name},");
            for byte in text.bytes() {
                print!("{byte:02x}");
            }
            println!();
        }
        return;
    }
    if !common::check_only() {
        println!("case,sample,ns_per_operation");
    }
    for (name, text) in fixtures {
        let big = BigString::<N, T>::from_text(&text);
        let zed = Zed::from(text.as_str());
        let same_big = big.clone();
        let same_zed = zed.clone();
        let distinct_big = BigString::<N, T>::from_text(&text);
        let distinct_zed = Zed::from(text.as_str());
        let replacement = BigString::<N, T>::from_text("X");
        let end = text.len();
        let expected = format!("{text}X");
        assert_eq!(
            big.substring(ByteOffset(0)..ByteOffset(end))
                .chunks()
                .flatten()
                .copied()
                .collect::<Vec<_>>(),
            text.as_bytes()
        );
        assert_eq!(zed.slice(0..end).chunks().collect::<String>(), text);
        assert_eq!(
            big.chars_in_range(ByteOffset(0)..ByteOffset(end))
                .collect::<String>(),
            text
        );
        assert_eq!(
            zed.chunks_in_range(0..end)
                .flat_map(str::chars)
                .collect::<String>(),
            text
        );
        assert_eq!(
            big.insert(ByteOffset(end), &replacement)
                .chunks()
                .flatten()
                .copied()
                .collect::<Vec<_>>(),
            expected.as_bytes()
        );
        let mut edited = zed.clone();
        edited.replace(end..end, "X");
        assert_eq!(edited.chunks().collect::<String>(), expected);
        assert!(big == same_big && big == distinct_big);
        assert!(
            zed.chunks()
                .flat_map(str::bytes)
                .eq(distinct_zed.chunks().flat_map(str::bytes))
        );
        if common::check_only() {
            continue;
        }
        time(name, "construct/big", || {
            for _ in 0..N {
                black_box(BigString::<N, T>::from_text(black_box(&text)));
            }
        });
        time(name, "construct/zed", || {
            for _ in 0..N {
                black_box(Zed::from(black_box(text.as_str())));
            }
        });
        time(name, "substring/big", || {
            for _ in 0..N {
                black_box(big.substring(ByteOffset(0)..ByteOffset(black_box(end))));
            }
        });
        time(name, "substring/zed", || {
            for _ in 0..N {
                black_box(zed.slice(0..black_box(end)));
            }
        });
        time(name, "chars/big", || {
            for _ in 0..N {
                black_box(
                    big.chars_in_range(ByteOffset(0)..ByteOffset(black_box(end)))
                        .count(),
                );
            }
        });
        time(name, "chars/zed", || {
            for _ in 0..N {
                black_box(
                    zed.chunks_in_range(0..black_box(end))
                        .flat_map(str::chars)
                        .count(),
                );
            }
        });
        for (case, other_big, other_zed) in [
            ("equal_snapshot", &same_big, &same_zed),
            ("equal_distinct", &distinct_big, &distinct_zed),
        ] {
            time(name, &format!("{case}/big"), || {
                for _ in 0..N {
                    black_box(black_box(&big) == black_box(other_big));
                }
            });
            time(name, &format!("{case}/zed_composed"), || {
                for _ in 0..N {
                    black_box(
                        black_box(&zed)
                            .chunks()
                            .flat_map(str::bytes)
                            .eq(black_box(other_zed).chunks().flat_map(str::bytes)),
                    );
                }
            });
        }
        time(name, "insert/big", || {
            for _ in 0..N {
                black_box(big.insert(ByteOffset(black_box(end)), &replacement));
            }
        });
        time(name, "insert/zed", || {
            for _ in 0..N {
                let mut out = zed.clone();
                out.replace(black_box(end)..end, "X");
                black_box(out);
            }
        });
    }
}
