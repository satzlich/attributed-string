use std::hint::black_box;

use attributed_string::{BigString, ByteOffset, Counter, Off, On};
use zed_rope::Rope as Zed;

#[path = "../common/mod.rs"]
mod common;

const N: usize = 512;
use common::time_ops as time;

fn different_char(ch: char) -> char {
    let first = match ch.len_utf8() {
        1 => 'x',
        2 => 'é',
        3 => '日',
        4 => '😀',
        _ => unreachable!(),
    };
    if ch == first {
        match ch.len_utf8() {
            1 => 'y',
            2 => 'ø',
            3 => '漢',
            4 => '🚀',
            _ => unreachable!(),
        }
    } else {
        first
    }
}

fn main() {
    if std::env::var_os("BENCH_OFF").is_some() {
        run::<Off, Off>();
    } else {
        run::<On, On>();
    }
}

fn run<N: Counter, T: Counter>() {
    let text = common::text();
    let big = BigString::<N, T>::from_text(&text);
    let zed = Zed::from(text.as_str());
    let replacement = BigString::<N, T>::from_text("X");
    let tail = BigString::<N, T>::from_text("🚀abc\n");
    let zed_tail = Zed::from("🚀abc\n");
    let mut state = 0x7d80_0a19_7f4a_7c15u64;
    let mut positions = Vec::new();
    for _ in 0..N {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let mut p = state as usize % (text.len() - 1024);
        while !text.is_char_boundary(p) || !text.is_char_boundary(p + 1) {
            p += 1;
        }
        positions.push(p);
    }
    let make_ranges = |width| {
        positions
            .iter()
            .map(|&p| {
                let mut end = p + width;
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                (p, end)
            })
            .collect::<Vec<_>>()
    };
    let ranges16 = make_ranges(16);
    let ranges512 = make_ranges(512);
    for &(p, end) in ranges16.iter().chain(&ranges512) {
        assert_eq!(
            big.substring(ByteOffset(p)..ByteOffset(end))
                .chunks()
                .flatten()
                .copied()
                .collect::<Vec<_>>(),
            text.as_bytes()[p..end]
        );
        assert_eq!(zed.slice(p..end).chunks().collect::<String>(), text[p..end]);
    }
    for &p in &positions[..64] {
        let mut expected = text.clone();
        expected.replace_range(p..p + 1, "X");
        assert_eq!(
            big.replace(ByteOffset(p)..ByteOffset(p + 1), &replacement)
                .chunks()
                .flatten()
                .copied()
                .collect::<Vec<_>>(),
            expected.as_bytes()
        );
        let mut z = zed.clone();
        z.replace(p..p + 1, "X");
        assert_eq!(z.chunks().collect::<String>(), expected);
        expected = text.clone();
        expected.insert(p, 'X');
        assert_eq!(
            big.insert(ByteOffset(p), &replacement)
                .chunks()
                .flatten()
                .copied()
                .collect::<Vec<_>>(),
            expected.as_bytes()
        );
        let mut z = zed.clone();
        z.replace(p..p, "X");
        assert_eq!(z.chunks().collect::<String>(), expected);
        expected = text.clone();
        expected.replace_range(p..p + 1, "");
        assert_eq!(
            big.delete(ByteOffset(p)..ByteOffset(p + 1))
                .chunks()
                .flatten()
                .copied()
                .collect::<Vec<_>>(),
            expected.as_bytes()
        );
        let mut z = zed.clone();
        z.replace(p..p + 1, "");
        assert_eq!(z.chunks().collect::<String>(), expected);
    }
    let expected = format!("{text}🚀abc\n");
    assert_eq!(
        big.concat(&tail)
            .chunks()
            .flatten()
            .copied()
            .collect::<Vec<_>>(),
        expected.as_bytes()
    );
    let mut z = zed.clone();
    z.append(zed_tail.clone());
    assert_eq!(z.chunks().collect::<String>(), expected);
    let same_big = big.clone();
    let same_zed = zed.clone();
    let distinct_big = BigString::<N, T>::from_text(&text);
    let distinct_zed = Zed::from(text.as_str());
    let mut split = 64;
    while !text.is_char_boundary(split) {
        split += 1;
    }
    let segmented_big =
        BigString::<N, T>::from_text(&text[..split]).concat(&BigString::from_text(&text[split..]));
    let mut segmented_zed = Zed::from(&text[..split]);
    segmented_zed.append(Zed::from(&text[split..]));
    assert_ne!(
        big.chunks().next().unwrap().len(),
        segmented_big.chunks().next().unwrap().len()
    );
    let different_at = |index: usize, ch: char| {
        let mut result = text.clone();
        result.replace_range(
            index..index + ch.len_utf8(),
            &different_char(ch).to_string(),
        );
        result
    };
    let first = text.char_indices().next().unwrap();
    let last = text.char_indices().next_back().unwrap();
    let first_difference = different_at(first.0, first.1);
    let last_difference = different_at(last.0, last.1);
    let first_big = BigString::<N, T>::from_text(&first_difference);
    let first_zed = Zed::from(first_difference.as_str());
    let last_big = BigString::<N, T>::from_text(&last_difference);
    let last_zed = Zed::from(last_difference.as_str());
    let comparisons = [
        ("equal_snapshot", &same_big, &same_zed, true),
        ("equal_distinct", &distinct_big, &distinct_zed, true),
        ("equal_segmented", &segmented_big, &segmented_zed, true),
        ("unequal_first", &first_big, &first_zed, false),
        ("unequal_last", &last_big, &last_zed, false),
    ];
    for (_, other_big, other_zed, expected) in &comparisons {
        assert_eq!(&big == *other_big, *expected);
        assert_eq!(
            zed.chunks()
                .flat_map(str::bytes)
                .eq(other_zed.chunks().flat_map(str::bytes)),
            *expected
        );
    }

    if common::check_only() {
        return;
    }
    println!("case,sample,ns_per_operation");
    time("construct/big", 1, || {
        black_box(BigString::<N, T>::from_text(black_box(&text)));
    });
    time("construct/zed", 1, || {
        black_box(Zed::from(black_box(text.as_str())));
    });
    time("empty/big", 20_000, || {
        for _ in 0..20_000 {
            black_box(BigString::<N, T>::default());
        }
    });
    time("empty/zed", 20_000, || {
        for _ in 0..20_000 {
            black_box(Zed::new());
        }
    });
    time("clone/big", 20_000, || {
        for _ in 0..20_000 {
            black_box(black_box(&big).clone());
        }
    });
    time("clone/zed", 20_000, || {
        for _ in 0..20_000 {
            black_box(black_box(&zed).clone());
        }
    });
    for (name, other_big, other_zed, _) in comparisons {
        let iterations = if name == "unequal_first" { 4096 } else { 16 };
        time(&format!("{name}/big"), iterations, || {
            for _ in 0..iterations {
                black_box(black_box(&big) == black_box(other_big));
            }
        });
        time(&format!("{name}/zed_composed"), iterations, || {
            for _ in 0..iterations {
                black_box(
                    black_box(&zed)
                        .chunks()
                        .flat_map(str::bytes)
                        .eq(black_box(other_zed).chunks().flat_map(str::bytes)),
                );
            }
        });
    }
    for (width, ranges) in [(16, &ranges16), (512, &ranges512)] {
        time(&format!("substring_{width}/big"), N, || {
            for &(p, end) in ranges {
                black_box(big.substring(ByteOffset(black_box(p))..ByteOffset(end)));
            }
        });
        time(&format!("substring_{width}/zed"), N, || {
            for &(p, end) in ranges {
                black_box(zed.slice(black_box(p)..end));
            }
        });
    }
    time("replace_1/big", N, || {
        for &p in &positions {
            black_box(big.replace(ByteOffset(black_box(p))..ByteOffset(p + 1), &replacement));
        }
    });
    time("replace_1/zed", N, || {
        for &p in &positions {
            let mut out = zed.clone();
            out.replace(black_box(p)..p + 1, "X");
            black_box(out);
        }
    });
    time("insert_1/big", N, || {
        for &p in &positions {
            black_box(big.insert(ByteOffset(black_box(p)), &replacement));
        }
    });
    time("insert_1/zed", N, || {
        for &p in &positions {
            let mut out = zed.clone();
            out.replace(black_box(p)..p, "X");
            black_box(out);
        }
    });
    time("delete_1/big", N, || {
        for &p in &positions {
            black_box(big.delete(ByteOffset(black_box(p))..ByteOffset(p + 1)));
        }
    });
    time("delete_1/zed", N, || {
        for &p in &positions {
            let mut out = zed.clone();
            out.replace(black_box(p)..p + 1, "");
            black_box(out);
        }
    });
    time("concat_small/big", N, || {
        for _ in 0..N {
            black_box(black_box(&big).concat(black_box(&tail)));
        }
    });
    time("concat_small/zed", N, || {
        for _ in 0..N {
            let mut out = black_box(&zed).clone();
            out.append(black_box(&zed_tail).clone());
            black_box(out);
        }
    });
}
