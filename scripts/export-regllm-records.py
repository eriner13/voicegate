#!/usr/bin/env python3
"""Export the synthetic Voicegate transcript examples as RegLLM external records."""

import argparse
import json
import re
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
EXAMPLES = ROOT / "examples" / "regllm"
DEFAULT_OUTPUT = ROOT / "out" / "voicegate-calls.jsonl"


def records(examples: Path) -> list[dict]:
    """Read the labels and transcripts in filename order; never infer authorship."""
    with (examples / "labels.toml").open("rb") as stream:
        labels = tomllib.load(stream)["transcripts"]
    files = [label["file"] for label in labels]
    transcripts = examples / "transcripts"
    if len(files) != len(set(files)) or set(files) != {
        file.name for file in transcripts.glob("*.txt")
    }:
        raise ValueError("labels must cover each transcript exactly once")

    result = []
    for label in sorted(labels, key=lambda row: row["file"]):
        filename = label["file"]
        transcript = (transcripts / filename).read_text(encoding="utf-8").strip()
        verdict = label["expected_label"]
        reference = label["reference"]
        if verdict not in {"yes", "no"} or not re.match(
            rf"^{verdict}\b", reference, flags=re.IGNORECASE
        ):
            raise ValueError(f"{filename}: invalid or inconsistent expected answer")
        if not transcript or not label["generator"].strip():
            raise ValueError(f"{filename}: missing transcript or generator")
        citation = label["provision"]
        record_id = f"voicegate-{Path(filename).stem}"
        result.append({
            "id": record_id,
            "task": "compliance_check",
            "messages": [{
                "role": "user",
                "content": (
                    "Synthetic call transcript (fictional):\n"
                    f"{transcript}\n\n"
                    f"Question about {citation}: {label['question']} "
                    "Answer yes or no and explain the transcript evidence. "
                    "This is not an overall legal compliance determination."
                ),
            }],
            "reference": reference,
            "citations": [citation],
            "provenance": {citation: label["provision_hash"]},
            "generator": label["generator"],
            "metadata": {
                "origin_system": "voicegate",
                "case_id": record_id,
                "synthetic": True,
                "labels": ["yes", "no"],
                "expected_label": verdict,
            },
        })
    if not result:
        raise ValueError("no labelled transcripts")
    return result


def export(output: Path, examples: Path = EXAMPLES) -> int:
    rows = records(examples)
    output.parent.mkdir(parents=True, exist_ok=True)
    with output.open("w", encoding="utf-8", newline="\n") as stream:
        for row in rows:
            stream.write(json.dumps(row, ensure_ascii=False, sort_keys=True) + "\n")
    return len(rows)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=DEFAULT_OUTPUT)
    args = parser.parse_args()
    print(f"Exported {export(args.output)} records to {args.output}")


if __name__ == "__main__":
    main()
