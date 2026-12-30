# Synthetic call examples for RegLLM

These 12 text transcripts are fictional training exercises, not recordings or
transcriptions of real calls. They cover warnings given before a recommendation,
warnings given afterward, and omitted warnings. Six expected answers are yes
and six are no. The questions test what the representative actually said and
when, not an overall determination of legal compliance.
The cases are mixed across odd and even identifiers, and each of the six
questions has both a yes and a no example. These checks reduce obvious
shortcuts based on identifiers or question wording rather than the transcript.

Each entry in `labels.toml` links a transcript to its question, expected label,
reference answer, provision ID and hash, and generator. These examples were
AI-authored (`llm:openai`); use `human:synthetic` only for synthetic transcripts
and references written by a person. The exporter copies the generator separately
for each transcript.
References paraphrase the relevance of provisions from RegLLM's
`examples/corpus`, without copying the regulator text into the fixtures.

Real transcripts may be used only inside the firm's deployment, with its opt-in
and after redaction (see [#29](https://github.com/esploro-group/voicegate/issues/29)).
Never commit real audio, transcripts, names, numbers or other personal data here,
or send them to an outside service.

## Export and check

From the Voicegate repository root, use Python 3.11 or later. The exporter
requires only the standard library.

```sh
python3 scripts/export-regllm-records.py
cp out/voicegate-calls.jsonl out/first-run.jsonl
python3 scripts/export-regllm-records.py
cmp out/first-run.jsonl out/voicegate-calls.jsonl
rm out/first-run.jsonl
python3 -m unittest discover -s examples/regllm -v
```

The exporter writes `out/voicegate-calls.jsonl` in filename order with stable
IDs. The output is generated locally and is not committed.

## Import into RegLLM

The provision hash is pinned to RegLLM commit
`8dc9934a3066f91d095e921e0c1a30fa02d8e98e` (the companion
[RegLLM #324](https://github.com/esploro-group/regllm/pull/324) merge).
Use that version's corpus and importer for a reproducible check:

```sh
voicegate_dir="$PWD"
check_dir="$(mktemp -d)"
git clone https://github.com/esploro-group/regllm.git "$check_dir/regllm"
git -C "$check_dir/regllm" checkout 8dc9934a3066f91d095e921e0c1a30fa02d8e98e
uvx --from "$check_dir/regllm" regllm build "$check_dir/regllm/examples/corpus" \
  --records-from "$voicegate_dir/out" -o "$check_dir/result"
uvx --from "$check_dir/regllm" regllm validate "$check_dir/result"
```

The build should keep all 12 records and reject none. The default AI grounding
threshold remains 0.3 and compares the reference against the cited provision,
not the transcript. The examples cite one provision, so the default
citation-based split puts all records on the same side. They are not a
standalone training/evaluation split.
