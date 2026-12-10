# Contributing

Thanks for helping improve Orryn.

1. Open an issue before starting a large change.
2. Branch from `main` and open a pull request. Direct pushes to `main` are blocked.
3. Before pushing, run:

   ```bash
   cargo test --no-default-features
   cargo build --no-default-features
   ```

4. For UI changes, attach before and after snapshots
   (`cargo run --no-default-features -- --snap out.png --scene chat`).

Never commit signing keys, model files, user data or screenshots that show
personal information.

By contributing you agree that your contribution is licensed under the MIT
License of this repository.
