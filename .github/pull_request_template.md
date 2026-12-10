## Summary

What changed and why. Link the roadmap item, issue or audit finding if there
is one.

## Testing

Commands run and their result. Name anything you could not run, and why.

```text
cargo test --workspace --all-targets
cargo clippy --release --workspace --all-targets -- -D warnings
```

UI changes: attachment or link to a dark-theme screenshot with demo data.

## Risk

- [ ] user-visible change (`GUI_VERSION` + CHANGELOG)
- [ ] state / journal / health shape change
- [ ] delete, path-safety or update-trust behaviour
- [ ] packaging or release workflow
- [ ] dependency or licence change

Anything a reviewer should check by hand.
