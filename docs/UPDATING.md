# Updating

How to update Jarvish to the latest version.

> Part of the [Jarvish](../README.md) documentation.

## 🔄 Updating

Jarvish has a built-in `update` command that updates itself to the latest version.

```bash
update            # Update to the latest version from GitHub Releases
update --check    # Check if a newer version is available (without installing)
```

If jarvish was installed via Homebrew, the command will detect this and guide you to use `brew upgrade jarvish` instead.

### Updating from a Local Binary

For developers who build from source, you can update from a locally compiled binary:

```bash
update --local                    # Use default path (target/release/jarvish)
update --local /path/to/jarvish   # Use a custom binary path
update --check --local            # Check the local binary version without installing
```

After a successful update, jarvish automatically restarts to apply the new version.
