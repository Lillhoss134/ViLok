# Candidate exact matrix and vector library

This is an **opt-in proposal**, not an approved catalog addition. All calls
require `--features candidate-matrix-library`; the default release grammar
and the approved 1.2.0 catalog remain unchanged. Calls use the closed pure
library checker, shared interpreter and shared list/work budgets. Inputs
are existing in-memory ViLok values; there is no host access or dynamic
registration.

Run the engineering example with:

```sh
cargo run --locked --features candidate-matrix-library -- check examples/candidates/matrix-engineering.vilok
cargo run --locked --features candidate-matrix-library -- run examples/candidates/matrix-engineering.vilok
```

Expected output:

```text
2.0909
1.3636
11
7
0.2727
0.0909
yes
25
5
```

## Calls and shapes

| Call | Inputs → result | Contract |
| --- | --- | --- |
| `matrix.identity` | whole size → numeric matrix | Square identity matrix. |
| `matrix.diagonal` | nonempty number list → numeric matrix | Copies the list to the diagonal; other cells are zero. |
| `matrix.is_square` | numeric matrix → boolean | Tests equal row and column counts. |
| `matrix.trace` | square numeric matrix → number | Exact checked diagonal sum. |
| `matrix.determinant` | square numeric matrix → number | Exact fraction-free elimination; no division rounding. A result outside Number's range is an error. |
| `matrix.inverse` | square matrix, decimal places → numeric matrix | Singular matrices fail. Pivot divisions and final entries round to the requested 0–10 places, ties away from zero; other arithmetic is exact. |
| `matrix.solve` | square matrix, number list, decimal places → number list | Finds a unique solution. Consistent non-unique systems report singular; inconsistent systems report inconsistent. Intermediate arithmetic and final rounding follow the same contract as inverse. |
| `vector.add` | two number lists → number list | Equal nonzero lengths; exact checked addition. |
| `vector.scale` | number list, number → number list | Exact checked multiplication. |
| `vector.dot` | two number lists → number | Left-to-right exact checked products and sum. |
| `vector.norm` | number list, decimal places → number | Euclidean norm rounded to 0–10 places, ties away from zero. The square root is computed with exact decimal comparisons, not binary floating point. |

Matrix inputs are the existing rectangular numeric matrix values; output
matrices remain typed fixed collections and can be read through existing
`cell row, column of matrix` expressions. Vector inputs and outputs are
homogeneous lists of ordinary Number values. BigDecimal is not implicitly
accepted or returned.

Matrix construction remains bounded by the existing 1,024-axis and 10,000
cell limits. Identity/diagonal creation is capped at 100 per side. Exact
determinants, inverse and solve are capped at 24 rows/columns; vector lists
use the existing 10,000-item bound. Operations charge work before their
loops and use the BigDecimal cumulative arithmetic-work budget for wide
intermediates. Shared live collection storage applies to newly returned
matrices/lists. Resource exhaustion is not catchable.

Shape mismatches, singular or inconsistent systems, overflow, invalid
precision and an exact result that does not fit Number are recoverable data
errors. Matrix solve classifies rank with exact fraction-free elimination
before computing a rounded solution; it does not infer singularity from a
rounded pivot. Scaling the entire augmented system preserves its solution and only final values round; no intermediate pivot is rounded.

The smallest typed bridge is through the registry's existing `Kind::Fixed`
signature for numeric matrices. It passes only a typed matrix name as one
call input and returns the same existing `Value::Fixed` representation; no
whole-matrix printing, mutation, coercion, new literal syntax or new
collection representation is introduced.
