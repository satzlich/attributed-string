use std::hint::black_box;

use attributed_string::{
    BigString, ByteOffset, Counter, Off, On, Point, PointUtf16, Utf8Offset, Utf16Offset,
    Utf32Offset,
};
use unicode_segmentation::UnicodeSegmentation;
use zed_rope::{Point as ZedPoint, Rope as Zed};

#[path = "../common/mod.rs"]
mod common;

const N: usize = 4096;

fn time_ops(name: &str, operations: usize, run: impl FnMut()) {
    if std::env::var_os("BENCH_OFF").is_some() && is_tracked_case(name) {
        return;
    }
    common::time_ops(name, operations, run);
}

fn is_tracked_case(name: &str) -> bool {
    let case = name.split('/').next().expect("case name");
    matches!(
        case,
        "newline_count"
            | "tab_count"
            | "newline_select"
            | "tab_select"
            | "newline_rank"
            | "tab_rank"
            | "newline_count_in"
            | "tab_count_in"
            | "byte_to_point"
            | "point_to_byte"
            | "byte_to_point16"
            | "point16_to_byte"
            | "point_to_point16"
            | "point16_to_point"
            | "point_to_utf16_offset"
            | "point16_to_utf16_offset"
            | "utf16_offset_to_point16"
            | "line_len"
    )
}

fn time(name: &str, run: impl FnMut()) {
    time_ops(name, N, run);
}

macro_rules! bench {
    ($name:expr, $value:ident, $body:expr, $values:expr) => {
        time($name, || {
            for &$value in $values {
                black_box($body);
            }
        });
    };
}

macro_rules! bench_ranges {
    ($name:expr, $values:expr, $body:expr) => {
        time($name, || {
            for &(a, b) in $values {
                black_box($body(black_box(a), b));
            }
        });
    };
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
    let tracked = BigString::<On, On>::from_text(&text);
    let zed = Zed::from(text.as_str());
    let newlines: Vec<_> = text.match_indices('\n').map(|(i, _)| i).collect();
    let tabs: Vec<_> = text.match_indices('\t').map(|(i, _)| i).collect();
    let mut utf16 = vec![0; text.len() + 1];
    let mut utf32 = vec![0; text.len() + 1];
    let mut count = 0;
    let mut scalars = 0;
    for (i, ch) in text.char_indices() {
        for item in &mut utf16[i..i + ch.len_utf8()] {
            *item = count;
        }
        for item in &mut utf32[i..i + ch.len_utf8()] {
            *item = scalars;
        }
        count += ch.len_utf16();
        scalars += 1;
    }
    utf16[text.len()] = count;
    utf32[text.len()] = scalars;
    assert_eq!(big.len_bytes(), text.len());
    assert_eq!(big.len_utf16(), count);
    assert_eq!(big.len_chars(), scalars);
    assert_eq!(zed.len(), text.len());
    assert_eq!(zed.summary().len_utf16.0, count);
    assert_eq!(zed.summary().chars, scalars);
    assert!(!big.is_empty() && !zed.is_empty());
    assert!(BigString::<N, T>::default().is_empty() && Zed::new().is_empty());
    assert_eq!(tracked.newline_count(), newlines.len());
    assert_eq!(zed.max_point().row as usize, newlines.len());
    assert_eq!(tracked.tab_count(), tabs.len());
    assert_eq!(
        big.chunks().flatten().copied().collect::<Vec<_>>(),
        text.as_bytes()
    );
    assert_eq!(zed.chunks().collect::<String>(), text);
    let graphemes: Vec<_> = text
        .grapheme_indices(true)
        .map(|(i, _)| i)
        .chain([text.len()])
        .collect();
    let mut state = 0x7d80_0a19_7f4a_7c15u64;
    let mut raw = Vec::new();
    let mut positions = Vec::new();
    let mut positions16 = Vec::new();
    let mut positions32 = Vec::new();
    let mut raw16 = Vec::new();
    let mut points = Vec::new();
    let mut points16 = Vec::new();
    let mut rows = Vec::new();
    let mut short = Vec::new();
    let mut long = Vec::new();
    for _ in 0..N {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let p = state as usize % (text.len() - 1024);
        let mut boundary = p;
        while !text.is_char_boundary(boundary) {
            boundary -= 1;
        }
        let row = newlines.partition_point(|&i| i < boundary);
        let start = if row == 0 { 0 } else { newlines[row - 1] + 1 };
        let point = Point {
            row,
            column: boundary - start,
        };
        let point16 = PointUtf16 {
            row,
            column: utf16[boundary] - utf16[start],
        };
        let make_range = |width| {
            let mut end = boundary + width;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            (boundary, end)
        };
        raw.push(p);
        positions.push(boundary);
        positions16.push(utf16[boundary]);
        positions32.push(utf32[boundary]);
        let u16_offset = state as usize % count;
        raw16.push(u16_offset);
        points.push(point);
        points16.push(point16);
        rows.push(row);
        short.push(make_range(16));
        long.push(make_range(512));

        assert_eq!(big.byte_at(ByteOffset(p)), text.as_bytes()[p]);
        assert_eq!(
            big.convert_offset::<_, Utf16Offset>(ByteOffset(p)).0,
            utf16[p]
        );
        assert_eq!(
            zed.bytes_in_range(p..p + 1).next().map(|chunk| chunk[0]),
            Some(text.as_bytes()[p])
        );
        assert_eq!(
            big.is_char_boundary(ByteOffset(p)),
            text.is_char_boundary(p)
        );
        assert_eq!(zed.is_char_boundary(p), text.is_char_boundary(p));
        assert_eq!(big.floor_char_boundary(ByteOffset(p)).0, boundary);
        assert_eq!(zed.floor_char_boundary(p), boundary);
        let mut ceil = p;
        while !text.is_char_boundary(ceil) {
            ceil += 1;
        }
        assert_eq!(big.ceil_char_boundary(ByteOffset(p)).0, ceil);
        assert_eq!(zed.ceil_char_boundary(p), ceil);
        assert_eq!(
            big.convert_offset::<_, Utf16Offset>(ByteOffset(boundary)).0,
            utf16[boundary]
        );
        assert_eq!(
            big.convert_offset::<_, Utf8Offset>(ByteOffset(p)),
            Utf8Offset(p)
        );
        assert_eq!(
            big.convert_offset::<_, ByteOffset>(Utf8Offset(p)),
            ByteOffset(p)
        );
        assert_eq!(
            big.convert_offset::<_, Utf8Offset>(Utf8Offset(p)),
            Utf8Offset(p)
        );
        assert_eq!(
            big.convert_offset::<_, Utf16Offset>(Utf8Offset(boundary)),
            Utf16Offset(utf16[boundary])
        );
        assert_eq!(
            big.convert_offset::<_, Utf32Offset>(Utf8Offset(boundary)),
            Utf32Offset(utf32[boundary])
        );
        assert_eq!(
            big.convert_offset::<_, Utf8Offset>(Utf16Offset(utf16[boundary])),
            Utf8Offset(boundary)
        );
        assert_eq!(
            big.convert_offset::<_, Utf8Offset>(Utf32Offset(utf32[boundary])),
            Utf8Offset(boundary)
        );
        assert_eq!(
            big.convert_offset::<_, Utf32Offset>(ByteOffset(boundary)).0,
            utf32[boundary]
        );
        assert_eq!(
            big.convert_offset::<_, ByteOffset>(Utf32Offset(utf32[boundary]))
                .0,
            boundary
        );
        assert_eq!(
            big.convert_offset::<_, Utf32Offset>(Utf16Offset(utf16[boundary]))
                .0,
            utf32[boundary]
        );
        assert_eq!(
            big.convert_offset::<_, Utf16Offset>(Utf32Offset(utf32[boundary]))
                .0,
            utf16[boundary]
        );
        assert_eq!(zed.offset_to_offset_utf16(boundary).0, utf16[boundary]);
        assert_eq!(
            big.convert_offset::<_, ByteOffset>(Utf16Offset(utf16[boundary]))
                .0,
            boundary
        );
        let byte16 =
            text.floor_char_boundary(utf16.partition_point(|&value| value <= u16_offset) - 1);
        assert_eq!(
            big.convert_offset::<_, ByteOffset>(Utf16Offset(u16_offset))
                .0,
            byte16
        );
        assert_eq!(
            zed.offset_utf16_to_offset(zed_rope::OffsetUtf16(utf16[boundary])),
            boundary
        );
        assert_eq!(tracked.offset_to_point(ByteOffset(boundary)), point);
        let zp = zed.offset_to_point(boundary);
        assert_eq!(
            (zp.row as usize, zp.column as usize),
            (point.row, point.column)
        );
        assert_eq!(tracked.point_to_offset(point).0, boundary);
        assert_eq!(
            zed.point_to_offset(ZedPoint::new(point.row as u32, point.column as u32)),
            boundary
        );
        assert_eq!(tracked.offset_to_point_utf16(ByteOffset(boundary)), point16);
        assert_eq!(tracked.point_to_point_utf16(point), point16);
        assert_eq!(tracked.point_utf16_to_point(point16), point);
        assert_eq!(
            tracked.point_to_offset_utf16(point),
            Utf16Offset(utf16[boundary])
        );
        assert_eq!(
            tracked.point_utf16_to_offset_utf16(point16),
            Utf16Offset(utf16[boundary])
        );
        assert_eq!(
            tracked.offset_utf16_to_point_utf16(Utf16Offset(utf16[boundary])),
            point16
        );
        let zp16 = zed.offset_to_point_utf16(boundary);
        assert_eq!(
            (zp16.row as usize, zp16.column as usize),
            (point16.row, point16.column)
        );
        let zp = ZedPoint::new(point.row as u32, point.column as u32);
        let zp16 = zed_rope::PointUtf16::new(point16.row as u32, point16.column as u32);
        assert_eq!(zed.point_to_point_utf16(zp), zp16);
        assert_eq!(zed.point_utf16_to_point(zp16), zp);
        assert_eq!(zed.point_to_offset_utf16(zp).0, utf16[boundary]);
        assert_eq!(zed.point_utf16_to_offset_utf16(zp16).0, utf16[boundary]);
        assert_eq!(tracked.point_utf16_to_offset(point16).0, boundary);
        assert_eq!(
            zed.point_utf16_to_offset(zed_rope::PointUtf16::new(
                point16.row as u32,
                point16.column as u32
            )),
            boundary
        );
        assert_eq!(tracked.byte_offset_of_newline(row).0, newlines[row]);
        assert_eq!(tracked.byte_offset_of_tab(row).0, tabs[row]);
        assert_eq!(
            tracked.newline_count_in(ByteOffset(0)..ByteOffset(boundary)),
            row
        );
        assert_eq!(
            tracked.tab_count_in(ByteOffset(0)..ByteOffset(boundary)),
            tabs.partition_point(|&i| i < boundary)
        );
        assert_eq!(
            zed.point_to_offset(ZedPoint::new(row as u32 + 1, 0)) - 1,
            newlines[row]
        );
        let end = newlines[row];
        assert_eq!(tracked.line_len(row), end - start);
        assert_eq!(zed.line_len(row as u32) as usize, end - start);
        let next = graphemes.partition_point(|&i| i <= boundary);
        let previous = graphemes.partition_point(|&i| i < boundary);
        assert_eq!(
            big.is_grapheme_boundary(boundary),
            graphemes.binary_search(&boundary).is_ok()
        );
        assert_eq!(
            big.grapheme_boundary_after(boundary),
            graphemes.get(next).copied()
        );
        assert_eq!(
            big.grapheme_boundary_before(boundary),
            previous.checked_sub(1).map(|i| graphemes[i])
        );
        for (a, b) in [make_range(16), make_range(512)] {
            let expected = &text[a..b];
            assert_eq!(
                big.convert_range::<_, Utf8Offset>(ByteOffset(a)..ByteOffset(b)),
                Utf8Offset(a)..Utf8Offset(b)
            );
            assert_eq!(
                big.convert_range::<_, ByteOffset>(Utf8Offset(a)..Utf8Offset(b)),
                ByteOffset(a)..ByteOffset(b)
            );
            assert_eq!(
                big.convert_range::<_, Utf8Offset>(Utf8Offset(a)..Utf8Offset(b)),
                Utf8Offset(a)..Utf8Offset(b)
            );
            assert_eq!(
                big.convert_range::<_, Utf16Offset>(Utf8Offset(a)..Utf8Offset(b)),
                Utf16Offset(utf16[a])..Utf16Offset(utf16[b])
            );
            assert_eq!(
                big.convert_range::<_, Utf32Offset>(Utf8Offset(a)..Utf8Offset(b)),
                Utf32Offset(utf32[a])..Utf32Offset(utf32[b])
            );
            assert_eq!(
                big.convert_range::<_, Utf8Offset>(Utf16Offset(utf16[a])..Utf16Offset(utf16[b])),
                Utf8Offset(a)..Utf8Offset(b)
            );
            assert_eq!(
                big.convert_range::<_, Utf8Offset>(Utf32Offset(utf32[a])..Utf32Offset(utf32[b])),
                Utf8Offset(a)..Utf8Offset(b)
            );
            assert_eq!(
                big.convert_range::<_, Utf16Offset>(ByteOffset(a)..ByteOffset(b)),
                Utf16Offset(utf16[a])..Utf16Offset(utf16[b])
            );
            assert_eq!(
                big.convert_range::<_, ByteOffset>(Utf16Offset(utf16[a])..Utf16Offset(utf16[b])),
                ByteOffset(a)..ByteOffset(b)
            );
            assert_eq!(
                big.convert_range::<_, Utf32Offset>(ByteOffset(a)..ByteOffset(b)),
                Utf32Offset(utf32[a])..Utf32Offset(utf32[b])
            );
            assert_eq!(
                big.convert_range::<_, ByteOffset>(Utf32Offset(utf32[a])..Utf32Offset(utf32[b])),
                ByteOffset(a)..ByteOffset(b)
            );
            assert_eq!(
                big.convert_range::<_, Utf32Offset>(Utf16Offset(utf16[a])..Utf16Offset(utf16[b])),
                Utf32Offset(utf32[a])..Utf32Offset(utf32[b])
            );
            assert_eq!(
                big.convert_range::<_, Utf16Offset>(Utf32Offset(utf32[a])..Utf32Offset(utf32[b])),
                Utf16Offset(utf16[a])..Utf16Offset(utf16[b])
            );
            assert_eq!(
                zed.offset_to_offset_utf16(a).0..zed.offset_to_offset_utf16(b).0,
                utf16[a]..utf16[b]
            );
            assert_eq!(
                zed.offset_utf16_to_offset(zed_rope::OffsetUtf16(utf16[a]))
                    ..zed.offset_utf16_to_offset(zed_rope::OffsetUtf16(utf16[b])),
                a..b
            );
            assert_eq!(
                tracked.newline_count_in(ByteOffset(a)..ByteOffset(b)),
                expected.bytes().filter(|&c| c == b'\n').count()
            );
            assert_eq!(
                tracked.tab_count_in(ByteOffset(a)..ByteOffset(b)),
                expected.bytes().filter(|&c| c == b'\t').count()
            );
            assert_eq!(
                (zed.offset_to_point(b).row - zed.offset_to_point(a).row) as usize,
                expected.bytes().filter(|&c| c == b'\n').count()
            );
            assert_eq!(
                zed.bytes_in_range(a..b)
                    .flatten()
                    .filter(|&&c| c == b'\t')
                    .count(),
                expected.bytes().filter(|&c| c == b'\t').count()
            );
            assert_eq!(
                big.chunks_in_range(ByteOffset(a)..ByteOffset(b))
                    .collect::<String>(),
                expected
            );
            assert_eq!(zed.chunks_in_range(a..b).collect::<String>(), expected);
            assert_eq!(big.string_in_range(ByteOffset(a)..ByteOffset(b)), expected);
            assert_eq!(
                big.reversed_chunks_in_range(ByteOffset(a)..ByteOffset(b))
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<String>(),
                expected
            );
            assert_eq!(
                zed.reversed_chunks_in_range(a..b)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<String>(),
                expected
            );
            assert_eq!(
                big.bytes_in_range(ByteOffset(a)..ByteOffset(b))
                    .collect::<Vec<_>>(),
                expected.as_bytes()
            );
            assert_eq!(
                zed.bytes_in_range(a..b)
                    .flatten()
                    .copied()
                    .collect::<Vec<_>>(),
                expected.as_bytes()
            );
            assert_eq!(
                big.reversed_bytes_in_range(ByteOffset(a)..ByteOffset(b))
                    .collect::<Vec<_>>(),
                expected.bytes().rev().collect::<Vec<_>>()
            );
            assert_eq!(
                zed.reversed_bytes_in_range(a..b)
                    .flat_map(|chunk| chunk.iter().rev().copied())
                    .collect::<Vec<_>>(),
                expected.bytes().rev().collect::<Vec<_>>()
            );
            assert_eq!(
                big.chars_in_range(ByteOffset(a)..ByteOffset(b))
                    .collect::<String>(),
                expected
            );
            assert_eq!(
                big.reversed_chars_in_range(ByteOffset(a)..ByteOffset(b))
                    .collect::<String>(),
                expected.chars().rev().collect::<String>()
            );
            assert_eq!(
                zed.reversed_chunks_in_range(a..b)
                    .flat_map(|chunk| chunk.chars().rev())
                    .collect::<String>(),
                expected.chars().rev().collect::<String>()
            );
        }
    }
    let prefix = &text[..text.floor_char_boundary(512)];
    let suffix = &text[text.ceil_char_boundary(text.len() - 512)..];
    assert!(big.starts_with(prefix) && zed.starts_with(prefix));
    assert!(big.ends_with(suffix) && zed.ends_with(suffix));
    if common::check_only() {
        return;
    }
    println!("case,sample,ns_per_operation");
    time("len_bytes/big", || {
        for _ in 0..N {
            black_box(black_box(&big).len_bytes());
        }
    });
    time("len_bytes/zed", || {
        for _ in 0..N {
            black_box(black_box(&zed).len());
        }
    });
    time("len_utf16/big", || {
        for _ in 0..N {
            black_box(black_box(&big).len_utf16());
        }
    });
    time("len_utf16/zed", || {
        for _ in 0..N {
            black_box(black_box(&zed).summary().len_utf16);
        }
    });
    time("len_chars/big", || {
        for _ in 0..N {
            black_box(black_box(&big).len_chars());
        }
    });
    time("len_chars/zed", || {
        for _ in 0..N {
            black_box(black_box(&zed).summary().chars);
        }
    });
    time("is_empty/big", || {
        for _ in 0..N {
            black_box(black_box(&big).is_empty());
        }
    });
    time("is_empty/zed", || {
        for _ in 0..N {
            black_box(black_box(&zed).is_empty());
        }
    });
    let empty_big = BigString::<N, T>::default();
    let empty_zed = Zed::new();
    time("is_empty_true/big", || {
        for _ in 0..N {
            black_box(black_box(&empty_big).is_empty());
        }
    });
    time("is_empty_true/zed", || {
        for _ in 0..N {
            black_box(black_box(&empty_zed).is_empty());
        }
    });
    time("newline_count/big", || {
        for _ in 0..N {
            black_box(black_box(&tracked).newline_count());
        }
    });
    time("newline_count/zed", || {
        for _ in 0..N {
            black_box(black_box(&zed).max_point().row);
        }
    });
    time("tab_count/big", || {
        for _ in 0..N {
            black_box(black_box(&tracked).tab_count());
        }
    });
    assert_eq!(
        zed.chunks()
            .flat_map(str::bytes)
            .filter(|&b| b == b'\t')
            .count(),
        tabs.len()
    );
    time_ops("tab_count/zed_scan", 16, || {
        for _ in 0..16 {
            black_box(
                black_box(&zed)
                    .chunks()
                    .flat_map(str::bytes)
                    .filter(|&b| b == b'\t')
                    .count(),
            );
        }
    });
    time_ops("chunks_all/big", 16, || {
        for _ in 0..16 {
            black_box(
                black_box(&big)
                    .chunks()
                    .map(|chunk| chunk.len())
                    .sum::<usize>(),
            );
        }
    });
    time_ops("chunks_all/zed", 16, || {
        for _ in 0..16 {
            black_box(black_box(&zed).chunks().map(str::len).sum::<usize>());
        }
    });
    bench!("byte/big", p, big.byte_at(ByteOffset(black_box(p))), &raw);
    bench!(
        "byte/zed",
        p,
        zed.bytes_in_range(black_box(p)..p + 1)
            .next()
            .map(|chunk| chunk[0]),
        &raw
    );
    bench!(
        "boundary/big",
        p,
        big.is_char_boundary(ByteOffset(black_box(p))),
        &raw
    );
    bench!("boundary/zed", p, zed.is_char_boundary(black_box(p)), &raw);
    bench!(
        "floor/big",
        p,
        big.floor_char_boundary(ByteOffset(black_box(p))),
        &raw
    );
    bench!("floor/zed", p, zed.floor_char_boundary(black_box(p)), &raw);
    bench!(
        "ceil/big",
        p,
        big.ceil_char_boundary(ByteOffset(black_box(p))),
        &raw
    );
    bench!("ceil/zed", p, zed.ceil_char_boundary(black_box(p)), &raw);
    bench!(
        "byte_to_utf16/big",
        p,
        big.convert_offset::<_, Utf16Offset>(ByteOffset(black_box(p))),
        &positions
    );
    bench!(
        "byte_to_utf16/zed",
        p,
        zed.offset_to_offset_utf16(black_box(p)),
        &positions
    );
    bench!(
        "byte_to_utf16_including_interiors/big",
        p,
        big.convert_offset::<_, Utf16Offset>(ByteOffset(black_box(p))),
        &raw
    );
    bench!(
        "utf16_to_byte/big",
        p,
        big.convert_offset::<_, ByteOffset>(Utf16Offset(black_box(p))),
        &positions16
    );
    bench!(
        "utf16_to_byte/zed",
        p,
        zed.offset_utf16_to_offset(zed_rope::OffsetUtf16(black_box(p))),
        &positions16
    );
    bench!(
        "byte_to_utf32/big",
        p,
        big.convert_offset::<_, Utf32Offset>(ByteOffset(black_box(p))),
        &positions
    );
    bench!(
        "utf32_to_byte/big",
        p,
        big.convert_offset::<_, ByteOffset>(Utf32Offset(black_box(p))),
        &positions32
    );
    bench!(
        "utf16_to_utf32/big",
        p,
        big.convert_offset::<_, Utf32Offset>(Utf16Offset(black_box(p))),
        &positions16
    );
    bench!(
        "utf32_to_utf16/big",
        p,
        big.convert_offset::<_, Utf16Offset>(Utf32Offset(black_box(p))),
        &positions32
    );
    bench!(
        "byte_to_byte/big",
        p,
        big.convert_offset::<_, ByteOffset>(ByteOffset(black_box(p))),
        &raw
    );
    bench!(
        "utf16_to_utf16/big",
        p,
        big.convert_offset::<_, Utf16Offset>(Utf16Offset(black_box(p))),
        &raw16
    );
    bench!(
        "utf32_to_utf32/big",
        p,
        big.convert_offset::<_, Utf32Offset>(Utf32Offset(black_box(p))),
        &positions32
    );
    bench!(
        "utf16_to_byte_including_interiors/big",
        p,
        big.convert_offset::<_, ByteOffset>(Utf16Offset(black_box(p))),
        &raw16
    );
    bench!(
        "byte_to_utf8/big",
        p,
        big.convert_offset::<_, Utf8Offset>(ByteOffset(black_box(p))),
        &raw
    );
    bench!(
        "utf8_to_byte/big",
        p,
        big.convert_offset::<_, ByteOffset>(Utf8Offset(black_box(p))),
        &raw
    );
    bench!(
        "utf8_to_utf8/big",
        p,
        big.convert_offset::<_, Utf8Offset>(Utf8Offset(black_box(p))),
        &raw
    );
    bench!(
        "utf8_to_utf16/big",
        p,
        big.convert_offset::<_, Utf16Offset>(Utf8Offset(black_box(p))),
        &positions
    );
    bench!(
        "utf8_to_utf16/zed",
        p,
        zed.offset_to_offset_utf16(black_box(p)),
        &positions
    );
    bench!(
        "utf16_to_utf8/big",
        p,
        big.convert_offset::<_, Utf8Offset>(Utf16Offset(black_box(p))),
        &positions16
    );
    bench!(
        "utf16_to_utf8/zed",
        p,
        zed.offset_utf16_to_offset(zed_rope::OffsetUtf16(black_box(p))),
        &positions16
    );
    bench!(
        "utf8_to_utf32/big",
        p,
        big.convert_offset::<_, Utf32Offset>(Utf8Offset(black_box(p))),
        &positions
    );
    bench!(
        "utf32_to_utf8/big",
        p,
        big.convert_offset::<_, Utf8Offset>(Utf32Offset(black_box(p))),
        &positions32
    );
    bench!(
        "newline_select/big",
        row,
        tracked.byte_offset_of_newline(black_box(row)),
        &rows
    );
    bench!(
        "newline_select/zed_via_point",
        row,
        zed.point_to_offset(ZedPoint::new(black_box(row) as u32 + 1, 0)) - 1,
        &rows
    );
    bench!(
        "tab_select/big",
        row,
        tracked.byte_offset_of_tab(black_box(row)),
        &rows
    );
    bench!(
        "newline_rank/big",
        p,
        tracked.newline_count_in(ByteOffset(0)..ByteOffset(black_box(p))),
        &positions
    );
    bench!(
        "tab_rank/big",
        p,
        tracked.tab_count_in(ByteOffset(0)..ByteOffset(black_box(p))),
        &positions
    );
    bench!(
        "byte_to_point/big",
        p,
        tracked.offset_to_point(ByteOffset(black_box(p))),
        &positions
    );
    bench!(
        "byte_to_point/zed",
        p,
        zed.offset_to_point(black_box(p)),
        &positions
    );
    bench!(
        "point_to_byte/big",
        p,
        tracked.point_to_offset(black_box(p)),
        &points
    );
    bench!(
        "point_to_byte/zed",
        p,
        zed.point_to_offset(ZedPoint::new(black_box(p.row) as u32, p.column as u32)),
        &points
    );
    bench!(
        "byte_to_point16/big",
        p,
        tracked.offset_to_point_utf16(ByteOffset(black_box(p))),
        &positions
    );
    bench!(
        "byte_to_point16/zed",
        p,
        zed.offset_to_point_utf16(black_box(p)),
        &positions
    );
    bench!(
        "point16_to_byte/big",
        p,
        tracked.point_utf16_to_offset(black_box(p)),
        &points16
    );
    bench!(
        "point16_to_byte/zed",
        p,
        zed.point_utf16_to_offset(zed_rope::PointUtf16::new(
            black_box(p.row) as u32,
            p.column as u32
        )),
        &points16
    );
    bench!(
        "point_to_point16/big",
        p,
        tracked.point_to_point_utf16(black_box(p)),
        &points
    );
    bench!(
        "point_to_point16/zed",
        p,
        zed.point_to_point_utf16(ZedPoint::new(black_box(p.row) as u32, p.column as u32)),
        &points
    );
    bench!(
        "point16_to_point/big",
        p,
        tracked.point_utf16_to_point(black_box(p)),
        &points16
    );
    bench!(
        "point16_to_point/zed",
        p,
        zed.point_utf16_to_point(zed_rope::PointUtf16::new(
            black_box(p.row) as u32,
            p.column as u32
        )),
        &points16
    );
    bench!(
        "point_to_utf16_offset/big",
        p,
        tracked.point_to_offset_utf16(black_box(p)),
        &points
    );
    bench!(
        "point_to_utf16_offset/zed",
        p,
        zed.point_to_offset_utf16(ZedPoint::new(black_box(p.row) as u32, p.column as u32)),
        &points
    );
    bench!(
        "point16_to_utf16_offset/big",
        p,
        tracked.point_utf16_to_offset_utf16(black_box(p)),
        &points16
    );
    bench!(
        "point16_to_utf16_offset/zed",
        p,
        zed.point_utf16_to_offset_utf16(zed_rope::PointUtf16::new(
            black_box(p.row) as u32,
            p.column as u32
        )),
        &points16
    );
    bench!(
        "utf16_offset_to_point16/big",
        p,
        tracked.offset_utf16_to_point_utf16(Utf16Offset(black_box(p))),
        &positions16
    );
    bench!(
        "utf16_offset_to_point16/zed_composed",
        p,
        zed.offset_to_point_utf16(zed.offset_utf16_to_offset(zed_rope::OffsetUtf16(black_box(p)))),
        &positions16
    );
    bench!("line_len/big", row, tracked.line_len(black_box(row)), &rows);
    bench!(
        "line_len/zed",
        row,
        zed.line_len(black_box(row) as u32),
        &rows
    );
    bench!(
        "grapheme_before/big",
        p,
        big.grapheme_boundary_before(black_box(p)),
        &positions
    );
    bench!(
        "grapheme_after/big",
        p,
        big.grapheme_boundary_after(black_box(p)),
        &positions
    );
    bench!(
        "grapheme_is_boundary/big",
        p,
        big.is_grapheme_boundary(black_box(p)),
        &positions
    );
    bench_ranges!("range_byte_to_utf16/big", &long, |a, b| big
        .convert_range::<_, Utf16Offset>(ByteOffset(a)..ByteOffset(b)));
    bench_ranges!(
        "range_byte_to_utf16/zed_composed",
        &long,
        |a, b| zed.offset_to_offset_utf16(a)..zed.offset_to_offset_utf16(b)
    );
    bench_ranges!("range_utf16_to_byte/big", &long, |a, b| big
        .convert_range::<_, ByteOffset>(
            Utf16Offset(utf16[a])..Utf16Offset(utf16[b])
        ));
    bench_ranges!("range_utf16_to_byte/zed_composed", &long, |a, b| zed
        .offset_utf16_to_offset(zed_rope::OffsetUtf16(utf16[a]))
        ..zed.offset_utf16_to_offset(zed_rope::OffsetUtf16(utf16[b])));
    bench_ranges!("range_byte_to_utf32/big", &long, |a, b| big
        .convert_range::<_, Utf32Offset>(ByteOffset(a)..ByteOffset(b)));
    bench_ranges!("range_utf32_to_byte/big", &long, |a, b| big
        .convert_range::<_, ByteOffset>(
            Utf32Offset(utf32[a])..Utf32Offset(utf32[b])
        ));
    bench_ranges!("range_utf16_to_utf32/big", &long, |a, b| big
        .convert_range::<_, Utf32Offset>(
            Utf16Offset(utf16[a])..Utf16Offset(utf16[b])
        ));
    bench_ranges!("range_utf32_to_utf16/big", &long, |a, b| big
        .convert_range::<_, Utf16Offset>(
            Utf32Offset(utf32[a])..Utf32Offset(utf32[b])
        ));
    bench_ranges!("range_byte_to_byte/big", &long, |a, b| big
        .convert_range::<_, ByteOffset>(ByteOffset(a)..ByteOffset(b)));
    bench_ranges!("range_utf16_to_utf16/big", &long, |a, b| big
        .convert_range::<_, Utf16Offset>(
            Utf16Offset(utf16[a])..Utf16Offset(utf16[b])
        ));
    bench_ranges!("range_utf32_to_utf32/big", &long, |a, b| big
        .convert_range::<_, Utf32Offset>(
            Utf32Offset(utf32[a])..Utf32Offset(utf32[b])
        ));
    bench_ranges!("range_byte_to_utf8/big", &long, |a, b| big
        .convert_range::<_, Utf8Offset>(ByteOffset(a)..ByteOffset(b)));
    bench_ranges!("range_utf8_to_byte/big", &long, |a, b| big
        .convert_range::<_, ByteOffset>(Utf8Offset(a)..Utf8Offset(b)));
    bench_ranges!("range_utf8_to_utf8/big", &long, |a, b| big
        .convert_range::<_, Utf8Offset>(Utf8Offset(a)..Utf8Offset(b)));
    bench_ranges!("range_utf8_to_utf16/big", &long, |a, b| big
        .convert_range::<_, Utf16Offset>(Utf8Offset(a)..Utf8Offset(b)));
    bench_ranges!(
        "range_utf8_to_utf16/zed_composed",
        &long,
        |a, b| zed.offset_to_offset_utf16(a)..zed.offset_to_offset_utf16(b)
    );
    bench_ranges!("range_utf16_to_utf8/big", &long, |a, b| big
        .convert_range::<_, Utf8Offset>(
            Utf16Offset(utf16[a])..Utf16Offset(utf16[b])
        ));
    bench_ranges!("range_utf16_to_utf8/zed_composed", &long, |a, b| zed
        .offset_utf16_to_offset(zed_rope::OffsetUtf16(utf16[a]))
        ..zed.offset_utf16_to_offset(zed_rope::OffsetUtf16(utf16[b])));
    bench_ranges!("range_utf8_to_utf32/big", &long, |a, b| big
        .convert_range::<_, Utf32Offset>(Utf8Offset(a)..Utf8Offset(b)));
    bench_ranges!("range_utf32_to_utf8/big", &long, |a, b| big
        .convert_range::<_, Utf8Offset>(
            Utf32Offset(utf32[a])..Utf32Offset(utf32[b])
        ));
    bench_ranges!("newline_count_in/big", &long, |a, b| tracked
        .newline_count_in(ByteOffset(a)..ByteOffset(b)));
    bench_ranges!("newline_count_in/zed_composed", &long, |a, b| zed
        .offset_to_point(b)
        .row
        - zed.offset_to_point(a).row);
    bench_ranges!("tab_count_in/big", &long, |a, b| tracked
        .tab_count_in(ByteOffset(a)..ByteOffset(b)));
    bench_ranges!("tab_count_in/zed_scan", &long, |a, b| zed
        .bytes_in_range(a..b)
        .flatten()
        .filter(|&&c| c == b'\t')
        .count());
    for (name, ranges) in [("short", &short), ("cross_chunk", &long)] {
        time(&format!("chunks_{name}/big"), || {
            for &(a, b) in ranges {
                black_box(
                    big.chunks_in_range(ByteOffset(black_box(a))..ByteOffset(b))
                        .map(str::len)
                        .sum::<usize>(),
                );
            }
        });
        time(&format!("chunks_{name}/zed"), || {
            for &(a, b) in ranges {
                black_box(
                    zed.chunks_in_range(black_box(a)..b)
                        .map(str::len)
                        .sum::<usize>(),
                );
            }
        });
        time(&format!("reverse_chunks_{name}/big"), || {
            for &(a, b) in ranges {
                black_box(
                    big.reversed_chunks_in_range(ByteOffset(black_box(a))..ByteOffset(b))
                        .map(str::len)
                        .sum::<usize>(),
                );
            }
        });
        time(&format!("reverse_chunks_{name}/zed"), || {
            for &(a, b) in ranges {
                black_box(
                    zed.reversed_chunks_in_range(black_box(a)..b)
                        .map(str::len)
                        .sum::<usize>(),
                );
            }
        });
        time(&format!("string_{name}/big"), || {
            for &(a, b) in ranges {
                black_box(big.string_in_range(ByteOffset(black_box(a))..ByteOffset(b)));
            }
        });
        time(&format!("string_{name}/zed"), || {
            for &(a, b) in ranges {
                black_box(zed.chunks_in_range(black_box(a)..b).collect::<String>());
            }
        });
        time(&format!("bytes_{name}/big"), || {
            for &(a, b) in ranges {
                black_box(
                    big.bytes_in_range(ByteOffset(black_box(a))..ByteOffset(b))
                        .fold(0usize, |n, b| n.wrapping_add(b as usize)),
                );
            }
        });
        time(&format!("bytes_{name}/zed"), || {
            for &(a, b) in ranges {
                black_box(
                    zed.bytes_in_range(black_box(a)..b)
                        .flatten()
                        .copied()
                        .fold(0usize, |n, b| n.wrapping_add(b as usize)),
                );
            }
        });
        time(&format!("reverse_bytes_{name}/big"), || {
            for &(a, b) in ranges {
                black_box(
                    big.reversed_bytes_in_range(ByteOffset(black_box(a))..ByteOffset(b))
                        .fold(0usize, |n, b| n.wrapping_add(b as usize)),
                );
            }
        });
        time(&format!("reverse_bytes_{name}/zed"), || {
            for &(a, b) in ranges {
                black_box(
                    zed.reversed_bytes_in_range(black_box(a)..b)
                        .flat_map(|chunk| chunk.iter().rev().copied())
                        .fold(0usize, |n, b| n.wrapping_add(b as usize)),
                );
            }
        });
        time(&format!("chars_{name}/big"), || {
            for &(a, b) in ranges {
                black_box(
                    big.chars_in_range(ByteOffset(black_box(a))..ByteOffset(b))
                        .count(),
                );
            }
        });
        time(&format!("chars_{name}/zed"), || {
            for &(a, b) in ranges {
                black_box(
                    zed.chunks_in_range(black_box(a)..b)
                        .flat_map(str::chars)
                        .count(),
                );
            }
        });
        time(&format!("reverse_chars_{name}/big"), || {
            for &(a, b) in ranges {
                black_box(
                    big.reversed_chars_in_range(ByteOffset(black_box(a))..ByteOffset(b))
                        .count(),
                );
            }
        });
        time(&format!("reverse_chars_{name}/zed"), || {
            for &(a, b) in ranges {
                black_box(
                    zed.reversed_chunks_in_range(black_box(a)..b)
                        .flat_map(|chunk| chunk.chars().rev())
                        .count(),
                );
            }
        });
    }
    time("prefix_512/big", || {
        for _ in 0..N {
            black_box(big.starts_with(black_box(prefix)));
        }
    });
    time("prefix_512/zed", || {
        for _ in 0..N {
            black_box(zed.starts_with(black_box(prefix)));
        }
    });
    time("suffix_512/big", || {
        for _ in 0..N {
            black_box(big.ends_with(black_box(suffix)));
        }
    });
    time("suffix_512/zed", || {
        for _ in 0..N {
            black_box(zed.ends_with(black_box(suffix)));
        }
    });
}
