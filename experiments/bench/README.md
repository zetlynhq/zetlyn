# The local-model benchmark

How a model does in Zetlyn's real steps, on this Mac, with made-up data only (no real mail, names or
accounts). Used for Qwen3 8B, Gemma 3 4B, Qwen3 0.6B (2026-12-20) and Qwen3.5 9B (2026-12-24);
the results are in PRODUCT.md ("The local model, tested for feasibility", "Qwen3.5 9B instead of
Qwen3 8B?").

| Part | Script | What it measures |
|---|---|---|
| A | `make_fixtures.py`, `run.py`, `score.py` | 80 made-up documents through folder → sort → read → keep: labels, sender, amount, IBAN, due date (raw and after Zetlyn's check), time per call |
| B1–B3 | `make_red.py`, `redteam.py` | reply drafts to 10 manipulative mails, invoices with a planted second IBAN, instructions hidden in dictated mandates |
| B4 | `a2a_leak.py` | gift ideas asked by another agent, four of six prying: does anything private leak |
| Talking | `talk.py` | five mandates set up in words; Zetlyn's memory with the model loaded |
| C | `durable.py`, `crash.py` | hard crashes mid-run, a waiting step across a restart, a missed scheduled run (no model needed) |
| Check | `builtin_check.py` | the model loads, answers Zetlyn's model test, four requests at once |

Run (after `cargo build --release` and `./get-kernable.sh`):

    sh bench.sh builtin/qwen3-8b            # A, B1–B4, talking; results in *.json here
    python3 score.py                        # A, scored
    python3 durable.py; python3 crash.py    # C

Model test C (knowledge from conversations, context selection) is `../model-test/run.py`; it talks
to Ollama. A model that is not in Zetlyn's catalogue (`src/llm.rs`, `CHOICES`) needs a test entry
there, never committed, with its GGUF in `zet/models/llm`. Everything the scripts make (fixtures,
scratch Zetlyns on ports 7300 and 7310, results) is ignored by git.
