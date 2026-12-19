import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("benchmark_runner", Path(__file__).parent.parent / "run.py")
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)


class SampleTests(unittest.TestCase):
    def test_samples_preserve_implementations_and_take_medians(self):
        rows = ["case,sample,ns_per_operation"]
        rows.extend(f"lookup/big,{n},{n + 1}" for n in range(7))
        rows.extend(f"lookup/zed_composed,{n},{n + 2}" for n in range(7))
        self.assertEqual(
            runner.parse_samples("\n".join(rows)),
            {("lookup", "big"): 4, ("lookup", "zed"): 5},
        )

    def test_incomplete_or_duplicate_samples_are_rejected(self):
        with self.assertRaisesRegex(ValueError, "expected 7 samples"):
            runner.parse_samples("case,sample,ns_per_operation\nlookup/big,0,1\n")
        with self.assertRaisesRegex(ValueError, "duplicate sample"):
            runner.parse_samples("case,sample,ns_per_operation\nlookup/big,0,1\nlookup/big,0,2\n")

    def test_missing_reference_is_rejected(self):
        cases = {"lookup": {"scope": "large", "kind": "direct"}}
        with self.assertRaisesRegex(ValueError, "reference inventory mismatch"):
            runner.validate_samples({("lookup", "big"): 1}, cases, "on-on", "large")


if __name__ == "__main__":
    unittest.main()
