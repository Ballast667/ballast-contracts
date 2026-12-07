# Contributing

1. Pick an issue (see `docs/wave-issues.md`) and comment on it before starting.
2. Keep pull requests focused; use Conventional Commit messages (`feat:`, `fix:`, `test:`, `docs:`).
3. Before opening a PR run:

   ```sh
   cargo fmt --all --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   stellar contract build
   ```

4. Contract behaviour changes need a test. Changes to the signed NAV format also need the golden vector updated
   here and in `ballast-sdk`.
5. Never commit keys or `.env` files. Testnet and local networks only.
6. Open the PR with `Closes #<issue>`.
