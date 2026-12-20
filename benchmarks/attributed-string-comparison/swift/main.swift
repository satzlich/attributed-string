import Foundation
import Dispatch

let kindKey = NSAttributedString.Key("kind")
let tagKey = NSAttributedString.Key("tag")
let markKey = NSAttributedString.Key("mark")
let temporaryKey = NSAttributedString.Key("temporary")
let segmentBytes = 256
let queryWidth = 128
let editWidth = 16
let replacement = NSAttributedString(
    string: "Z",
    attributes: [kindKey: 1, tagKey: Int.max]
)

var sink = 0

func argument(_ name: String, default defaultValue: Int) -> Int {
    guard let index = CommandLine.arguments.firstIndex(of: name),
          index + 1 < CommandLine.arguments.count,
          let value = Int(CommandLine.arguments[index + 1]) else {
        return defaultValue
    }
    return value
}
func makeText(bytes: Int) -> String {
    let unit = "The quick brown fox jumps over the lazy dog. "
    let repeated = String(repeating: unit, count: bytes / unit.utf8.count)
    let remainder = bytes % unit.utf8.count
    return repeated + String(unit.prefix(remainder))
}

func makeFragmented(_ text: String) -> NSMutableAttributedString {
    let value = NSMutableAttributedString(string: text)
    let segmentCount = text.utf16.count / segmentBytes
    for tag in 0..<segmentCount {
        let start = tag * segmentBytes
        let length = min(segmentBytes, text.utf16.count - start)
        value.setAttributes(
            [kindKey: tag % 2, tagKey: tag],
            range: NSRange(location: start, length: length)
        )
    }
    return value
}

func positions(length: Int, count: Int, width: Int) -> [Int] {
    (0..<count).map { (($0 * 7_919) + 137) % (length - width) }
}

func measure(
    _ name: String,
    samples: Int,
    operations: Int,
    _ operation: () -> Void
) {
    operation()
    for sample in 0..<samples {
        let start = DispatchTime.now().uptimeNanoseconds
        operation()
        let elapsed = DispatchTime.now().uptimeNanoseconds - start
        let ns = Double(elapsed) / Double(operations)
        print("\(name),\(sample),\(String(format: "%.3f", ns))")
    }
}

let bytes = argument("--bytes", default: 65_536)
let samples = argument("--samples", default: 7)
let iterations = argument("--iterations", default: 256)
precondition(bytes >= 1_024 && bytes % segmentBytes == 0)
precondition(samples > 0 && iterations > 0)

let text = makeText(bytes: bytes)
let offsets = positions(length: text.utf16.count, count: iterations, width: queryWidth)
let value = makeFragmented(text)
let immutable = NSAttributedString(attributedString: value)
let queryRange = NSRange(location: queryWidth, length: queryWidth)
let uniformAttributes: [NSAttributedString.Key: Any] = [kindKey: 1, tagKey: 0]

var matchingRuns = 0
immutable.enumerateAttributes(in: NSRange(location: 0, length: immutable.length)) { attributes, _, _ in
    if (attributes[kindKey] as? Int) == 1 {
        matchingRuns += 1
    }
}
precondition(matchingRuns == bytes / segmentBytes / 2)
var emptyRangeMatches = 0
immutable.enumerateAttributes(in: queryRange) { attributes, _, _ in
    if (attributes[kindKey] as? Int) == 1 {
        emptyRangeMatches += 1
    }
}
precondition(emptyRangeMatches == 0)
for offset in offsets.prefix(32) {
    precondition(offset + queryWidth <= immutable.length)
    let attributes = immutable.attributes(at: offset, effectiveRange: nil)
    precondition((attributes[kindKey] as? Int) == (offset / segmentBytes) % 2)
}

print("case,sample,ns_per_operation")
measure("construct_uniform/swift", samples: samples, operations: 1) {
    let created = NSAttributedString(string: text, attributes: uniformAttributes)
    sink &+= created.length
}
measure("snapshot_copy/swift", samples: samples, operations: iterations) {
    for _ in 0..<iterations {
        let copy = immutable.copy() as! NSAttributedString
        sink &+= copy.length
    }
}
measure("lookup_attributes/swift", samples: samples, operations: iterations) {
    for offset in offsets {
        var effectiveRange = NSRange()
        let attributes = immutable.attributes(at: offset, effectiveRange: &effectiveRange)
        sink &+= attributes.count + effectiveRange.length
    }
}
measure("property_run_at/swift", samples: samples, operations: iterations) {
    for offset in offsets {
        var effectiveRange = NSRange()
        let attributes = immutable.attributes(at: offset, effectiveRange: &effectiveRange)
        if (attributes[kindKey] as? Int) == 1 {
            sink &+= effectiveRange.length
        }
    }
}
measure("property_run_count/swift", samples: samples, operations: iterations) {
    for _ in 0..<iterations {
        var count = 0
        immutable.enumerateAttributes(
            in: NSRange(location: 0, length: immutable.length)
        ) { attributes, _, _ in
            if (attributes[kindKey] as? Int) == 1 {
                count += 1
            }
        }
        sink &+= count
    }
}
measure("property_run_count_in/swift", samples: samples, operations: iterations) {
    for offset in offsets {
        var count = 0
        immutable.enumerateAttributes(
            in: NSRange(location: offset, length: queryWidth)
        ) { attributes, _, _ in
            if (attributes[kindKey] as? Int) == 1 {
                count += 1
            }
        }
        sink &+= count
    }
}
measure("property_runs/swift", samples: samples, operations: iterations) {
    for offset in offsets {
        var count = 0
        immutable.enumerateAttributes(
            in: NSRange(location: offset, length: queryWidth)
        ) { attributes, _, _ in
            if (attributes[kindKey] as? Int) == 1 {
                count += 1
            }
        }
        sink &+= count
    }
}
measure("enumerate_runs/swift", samples: samples, operations: iterations) {
    for offset in offsets {
        var count = 0
        immutable.enumerateAttributes(
            in: NSRange(location: offset, length: queryWidth)
        ) { _, _, _ in
            count += 1
        }
        sink &+= count
    }
}
measure("substring_128/swift", samples: samples, operations: iterations) {
    for offset in offsets {
        let substring = immutable.attributedSubstring(
            from: NSRange(location: offset, length: queryWidth)
        )
        sink &+= substring.length
    }
}

let setValue = makeFragmented(text)
measure("set_attributes_16/swift", samples: samples, operations: iterations) {
    for (index, offset) in offsets.enumerated() {
        setValue.setAttributes(
            [kindKey: index % 2, tagKey: index],
            range: NSRange(location: offset, length: editWidth)
        )
    }
    sink &+= setValue.length
}
let addValue = makeFragmented(text)
measure("add_attribute_16/swift", samples: samples, operations: iterations) {
    for (index, offset) in offsets.enumerated() {
        addValue.addAttribute(
            markKey,
            value: index % 2,
            range: NSRange(location: offset, length: editWidth)
        )
    }
    sink &+= addValue.length
}
let removeValue = makeFragmented(text)
measure("add_remove_attribute_cycle_16/swift", samples: samples, operations: iterations) {
    for offset in offsets {
        let range = NSRange(location: offset, length: editWidth)
        removeValue.addAttribute(temporaryKey, value: 1, range: range)
        removeValue.removeAttribute(temporaryKey, range: range)
    }
    sink &+= removeValue.length
}
let textValue = makeFragmented(text)
measure("replace_text_1/swift", samples: samples, operations: iterations) {
    for (index, offset) in offsets.enumerated() {
        textValue.replaceCharacters(
            in: NSRange(location: offset, length: 1),
            with: index % 2 == 0 ? "X" : "Y"
        )
    }
    sink &+= textValue.length
}
let attributedValue = makeFragmented(text)
measure("replace_attributed_1/swift", samples: samples, operations: iterations) {
    for offset in offsets {
        attributedValue.replaceCharacters(
            in: NSRange(location: offset, length: 1),
            with: replacement
        )
    }
    sink &+= attributedValue.length
}
