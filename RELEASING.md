# Releasing

1. Update the version in `rust/Cargo.toml`, `python/pyproject.toml`,
   `csharp/Lawvereco/Lawvereco.csproj` (`<Version>`), `CITATION.cff` and `CHANGELOG.md`.
2. Make sure CI is green (tests in all languages and the conformance suite).
3. Tag the release. Go modules in a sub-directory need their own tag:

   ```sh
   git tag v0.1.0 && git tag go/v0.1.0 && git push --tags
   ```

4. Publish the packages:

   | Language | Command |
   |---|---|
   | Rust | `cd rust && cargo publish` |
   | Python | `cd python && python3 -m build && python3 -m twine upload dist/*` |
   | C# | `cd csharp && dotnet pack -c Release Lawvereco && dotnet nuget push Lawvereco/bin/Release/*.nupkg` |
   | PHP | register the repository once on packagist.org; new tags are picked up automatically |
   | Go | nothing to do – the `go/v0.1.0` tag is enough for `go get github.com/NickDinges/lawvereco/go` |
