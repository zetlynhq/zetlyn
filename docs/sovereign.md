# The verified outside model

Zetlyn thinks with a model on this computer. For what that model cannot do well enough, you can let
Zetlyn use a model outside it, but only one whose provider provably cannot see what it reads
(decided 2026-12-28). It is off unless you switch it on (Settings → Model).

## What "provably" means here

The provider is [Tinfoil](https://tinfoil.sh). Its models run in enclaves: AMD SEV-SNP or Intel TDX
machines with NVIDIA GPUs in confidential-computing mode. Before anything is sent, Zetlyn itself
checks, on this computer:

1. **The hardware report:** signed by AMD or Intel, for the machine that answers.
2. **The code:** the report's measurement is the one published and signed (Sigstore) for the code
   on GitHub that the enclave says it runs, for example `tinfoilsh/confidential-model-router`.
3. **The connection:** it is pinned to the key that the report endorses, so what Zetlyn sends
   reaches that enclave and nothing else.

The check uses Tinfoil's open-source Rust crates (`tinfoil-rs`, Apache-2.0), pinned to one commit.
"Check now" in Settings shows each layer, the code and its digest, and the key; it sends nothing
of yours. Tinfoil keeps no prompts or answers and trains on none; the code that enforces this is
the code the check proves.

A failed check (no valid report, other code, the provider unreachable) **sends nothing**: the step
runs with the model on this computer, and Today says the check failed and why.

## When it is used

- Only in the areas of life you switch it on for, with your own API key (sealed on this computer;
  you pay the provider for what you use).
- Only for a model step you mark (a mandate's Description: "may use the verified outside model"),
  or a step the model on this computer failed. The model here stays first.
- Things about health and feelings never leave, whatever the area.
- Switched off in Tools, or with everything paused, it is not used.

## What is recorded

Each step sent: when, for which mandate and step, why (marked, or the model here failed), the model
and the verified code. Never its content. You see them in Settings → Model, in Tools ("Verified
outside model") and as a line on Today.

## Privatemode

Privatemode (Edgeless Systems, Germany) works the same way in principle, but today its check runs
only in its own proxy program (Docker, or a desktop app that asks you to trust a local
certificate). It comes once Zetlyn can run and check it itself.
