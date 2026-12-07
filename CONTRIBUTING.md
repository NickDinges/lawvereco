# Contributing to lawvereco

Thank you for your interest! A few rules keep the five implementations in lock-step.

## Ground rules

1. **Every change goes into all five languages** (Rust, Go, C#, Python, PHP), with the same
   behaviour, the same names (in each language's usual casing) and the same output.
2. **The conformance suite must pass:** `conformance/run.sh` runs every example in every
   language and compares the output byte-for-byte with `conformance/golden/`. Only regenerate
   the golden files (`UPDATE_GOLDEN=1 conformance/run.sh rust`) when a change in output is
   intended, and explain why in the pull request.
3. **Tests in every language** for new behaviour. Mathematical properties (laws) are tested
   with randomized inputs on an exact (dyadic) grid.
4. **English only** in code, comments, identifiers and program output. Documentation exists in
   English and German.
5. **No runtime dependencies.** The standard library of each language is enough.
6. **License headers:** every source file starts with the MPL-2.0 notice used in the existing
   files. By contributing you agree that your contribution is licensed under the MPL-2.0.

## Running everything locally

```sh
(cd rust && cargo fmt --check && cargo clippy --all-targets && cargo test)
(cd go && gofmt -l . && go vet ./... && go test ./...)
(cd python && python3 -m unittest discover -s tests)
(cd php && php tests/run.php)
(cd csharp && dotnet run --project Tests)
conformance/run.sh
```

## Pull requests

Keep pull requests focused, describe the motivation, and mention whether the golden files
changed. Larger changes (new modules, new calculation rules) are best discussed in an issue
first.
