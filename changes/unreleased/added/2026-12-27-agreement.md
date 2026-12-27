- **The C and the circuit do the same, proved** (step 62c): `qed agree DIR... --model MODEL` proves
  that the generated C (read by CBMC) and the generated SystemVerilog (read by Yosys) do what the
  model says, from any object it allows and any arguments, and so the same as each other after
  any number of events; a difference is shown as a case. The meaning of an event is written as SMT-LIB
  straight from the procedures, and is run back to back with the interpreter. It reads no contract, so it
  finds mistakes of a printer that the proof of one target alone accepts
  ([guide](docs/guide/agreement.md), [results](docs/benchmarks/proofs.md)). `scripts/check-agreement.sh` in
  CI, `qed-bench agreement`, `scripts/install-cbmc.sh`.
