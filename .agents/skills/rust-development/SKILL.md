---
name: rust-development
description: Develop and review Rust code with an emphasis on directness, strict data handling, small functions, useful abstractions, and low boilerplate. Use for Rust implementation, refactoring, code generation, CLI tools, parsing, and FFI wrappers.
---

# Rust Development

Write straightforward, idiomatic Rust whose structure makes assumptions visible.

- Prefer established, focused crates for solved problems such as argument parsing, serialization, and indented templates. Consider dependency and compile-time cost, but account for the build system's caching before duplicating library functionality.
- Parse known formats through their documented structure. Avoid permissive recursive searches or speculative fallbacks when an unexpected shape should be treated as an error.
- Propagate library errors directly with `?` when they already carry useful diagnostics. Add or transform errors only when doing so contributes domain-specific context or changes the error type as required.
- Split long functions around coherent responsibilities. Keep the orchestration function short, while avoiding tiny helpers that merely obscure a single obvious expression.
- Do not duplicate guarantees already supplied by the producer, parser, type system, or compiler unless validating a real trust boundary or producing a materially earlier diagnostic.
- Use types and visibility to enforce the intended API: keep raw pointers and unsafe machinery private, expose narrow safe operations, and document the safety invariants next to the unsafe boundary.
- Preserve transparent ownership and data flow. Prefer direct representations and zero-cost wrappers over string-based lookup or unnecessary runtime indirection when generating static interfaces.

After changes, run formatting and the narrowest relevant build or tests. For generators, verify both that the generator compiles and that representative generated output compiles or runs.
