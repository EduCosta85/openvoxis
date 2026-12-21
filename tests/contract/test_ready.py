import json
import unittest
from pathlib import Path

from jsonschema import Draft202012Validator

ROOT = Path(__file__).resolve().parents[2]


class ReadyContract(unittest.TestCase):
    def test_examples(self):
        schema = json.loads((ROOT / "contracts/v1/ready.json").read_text())
        Draft202012Validator.check_schema(schema)
        validator = Draft202012Validator(schema)
        for name, expected in [("ready", True), ("incompatible", False)]:
            data = json.loads((ROOT / f"tests/fixtures/{name}.json").read_text())
            self.assertEqual(validator.is_valid(data), expected)
