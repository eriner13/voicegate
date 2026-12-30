"""Offline standard-library checks for the example exporter."""

import importlib.util
import json
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
EXAMPLES = ROOT / "examples" / "regllm"
SCRIPT = ROOT / "scripts" / "export-regllm-records.py"
SPEC = importlib.util.spec_from_file_location("export_regllm", SCRIPT)
EXPORTER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(EXPORTER)


class ExportTests(unittest.TestCase):
    def test_cli_is_deterministic_and_preserves_label_data(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory)
            out = path / "calls.jsonl"
            cmd = [sys.executable, str(SCRIPT), "--output", str(out)]
            subprocess.run(cmd, cwd=path, check=True, capture_output=True)
            first = out.read_bytes()
            subprocess.run(cmd, cwd=path, check=True, capture_output=True)
            self.assertEqual(first, out.read_bytes())
        rows = [json.loads(line) for line in first.splitlines()]
        with (EXAMPLES / "labels.toml").open("rb") as stream:
            labels = sorted(tomllib.load(stream)["transcripts"], key=lambda row: row["file"])
        self.assertEqual(len(rows), 12)
        self.assertEqual(len(rows), len(labels))
        self.assertEqual({row["metadata"]["expected_label"] for row in rows}, {"yes", "no"})
        self.assertEqual(len({row["id"] for row in rows}), len(rows))
        for row, label in zip(rows, labels):
            with self.subTest(row=row["id"]):
                transcript = (EXAMPLES / "transcripts" / label["file"]).read_text().strip()
                self.assertIn(transcript, row["messages"][0]["content"])
                self.assertIn(label["question"], row["messages"][0]["content"])
                self.assertEqual(row["messages"][0]["role"], "user")
                self.assertEqual(row["task"], "compliance_check")
                self.assertEqual(row["reference"], label["reference"])
                self.assertEqual(row["generator"], label["generator"])
                self.assertEqual(row["citations"], [label["provision"]])
                self.assertEqual(row["provenance"], {label["provision"]: label["provision_hash"]})
                self.assertEqual(row["metadata"]["origin_system"], "voicegate")
                self.assertEqual(row["metadata"]["expected_label"], label["expected_label"])
                self.assertEqual(row["metadata"]["labels"], ["yes", "no"])
                self.assertIs(row["metadata"]["synthetic"], True)

    def test_fixture_labels_do_not_leak_through_ids_or_questions(self):
        with (EXAMPLES / "labels.toml").open("rb") as stream:
            labels = tomllib.load(stream)["transcripts"]
        by_parity = defaultdict(Counter)
        by_question = defaultdict(Counter)
        for label in labels:
            text = (EXAMPLES / "transcripts" / label["file"]).read_text()
            advisor = re.search(r"DEMO-A(\d+)", text)
            self.assertIsNotNone(advisor)
            case = int(Path(label["file"]).stem.split("-")[-1])
            self.assertEqual(int(advisor.group(1)), case)
            verdict = label["expected_label"]
            by_parity[case % 2][verdict] += 1
            by_question[label["question"]][verdict] += 1
        self.assertEqual(by_parity, {
            0: Counter(yes=3, no=3), 1: Counter(yes=3, no=3),
        })
        self.assertEqual(len(by_question), 6)
        for question, counts in by_question.items():
            with self.subTest(question=question):
                self.assertEqual(counts, Counter(yes=1, no=1))

    def test_generator_comes_from_each_label(self):
        with tempfile.TemporaryDirectory() as directory:
            examples = Path(directory) / "regllm"
            shutil.copytree(EXAMPLES, examples)
            labels = examples / "labels.toml"
            # A distinct test generator value demonstrates that it isn't hard-coded.
            labels.write_text(labels.read_text().replace("llm:openai", "llm:test-provider", 1))
            rows = EXPORTER.records(examples)
            self.assertEqual(rows[0]["generator"], "llm:test-provider")
            self.assertTrue(all(row["generator"] == "llm:openai" for row in rows[1:]))

    def test_missing_transcript_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            examples = Path(directory) / "regllm"
            shutil.copytree(EXAMPLES, examples)
            (examples / "transcripts" / "call-001.txt").unlink()
            with self.assertRaisesRegex(ValueError, "each transcript exactly once"):
                EXPORTER.records(examples)

    def test_inconsistent_verdict_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            examples = Path(directory) / "regllm"
            shutil.copytree(EXAMPLES, examples)
            labels = examples / "labels.toml"
            labels.write_text(labels.read_text().replace('expected_label = "yes"', 'expected_label = "no"', 1))
            with self.assertRaisesRegex(ValueError, "inconsistent expected answer"):
                EXPORTER.records(examples)


if __name__ == "__main__":
    unittest.main()
