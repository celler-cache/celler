# Changelog

All notable changes to Celler will be documented here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Global `--endpoint` and `--token` options for the client, also configurable with the `CELLER_ENDPOINT` and `CELLER_TOKEN` environment variables. They override the config file, so commands can run without `celler login` and without storing a token in `~/.config/celler/config.toml`.

### Changed

- Faster garbage collection on large databases thanks to new database indexes. Backported from Attic [PR #343](https://github.com/zhaofengli/attic/pull/343).
- The code base moved to Rust Edition 2024.
- `celler use` now adds the cache to `extra-substituters` and `extra-trusted-public-keys` in `nix.conf`, so it no longer overrides existing `substituters` and `trusted-public-keys` settings. Thank you, [flaviomartil](https://github.com/celler-cache/celler/pull/124)!

### Removed

- Automatic recovery of missing chunks. Uploading a chunk again no longer repairs other NARs that use it. The corresponding database changes are not downgradable. Backported from Attic [PR #345](https://github.com/zhaofengli/attic/pull/345).

### Fixed

- SQLite performance settings (such as `synchronous=normal`) are now applied to every database connection, not only the first one. Previously, they were lost once that connection was replaced after 10–30 minutes. Thank you, [Rowan](https://github.com/celler-cache/celler/pull/127)!
- All PostgreSQL installations now use the same database schema. Primary keys of databases created before Celler 1.0.0-rc.1 are converted from `bigserial` to identity columns ([#125](https://github.com/celler-cache/celler/issues/125)).
- `celler use` now stores the access token in the `netrc` file set by `netrc-file` in `nix.conf`. Previously, it overwrote that setting and wrote the token to `~/.config/nix/netrc` unconditionally.
- `celler use` no longer leaves leftover text at the end of the `netrc` file when the new content is shorter than the old.

## [1.0.0-rc.1] - 2026-11-09

First release candidate for Celler 1.0.0. Changes are relative to
[Attic](https://github.com/zhaofengli/attic) at commit
`12cbeca141f46e1ade76728bce8adc447f2166c6`. See the [migration
guide](https://celler.x86.lol/admin-guide/attic-migration.html) for upgrading
from Attic.

### Added

- `CELLER_TOKEN` environment variable as an alternative to `celler login`, useful for CI and scripted use.
- `celler push` now prints the total NAR size.

### Changed

- **Breaking**: Binaries renamed: `attic` → `celler`, `atticd` → `cellerd`.
- **Breaking**: NixOS module renamed: `services.atticd` → `services.cellerd`.
- **Breaking**: The client configuration moved from `~/.config/attic/config.toml` to `~/.config/celler/config.toml`. Move the file or run `celler login` again.
- **Breaking**: HTTP headers renamed from `X-Attic-*` to `X-Celler-*`. Attic clients cannot push to a Celler server, and the Celler client cannot push to an Attic server.
- Replaced C++ FFI to `libnixstore` with the pure-Rust `nix-daemon` crate.
- Updated [sea-orm](https://www.sea-ql.org/SeaORM/) to v2.x.
- `celleradm` was integrated into `celler` as `celler admin` subcommand.
- **Breaking**: The server doesn't need private keys anymore. Keys are also not BASE64-encoded anymore. Check the [admin guide](https://celler.x86.lol/admin-guide) for the new configuration format.
- S3 storage now uses the [object_store](https://crates.io/crates/object_store) crate instead of the AWS SDK.
- **Breaking**: S3 credentials are no longer read from AWS profile files (`~/.aws/config`, `~/.aws/credentials`, or the files named by `AWS_CONFIG_FILE`/`AWS_SHARED_CREDENTIALS_FILE`). `AWS_PROFILE` and profile features such as SSO, `credential_process` and assume-role are not supported. Configure credentials in the server configuration or via `AWS_ACCESS_KEY_ID`/`AWS_SECRET_ACCESS_KEY`. Web identity, ECS and EC2 instance metadata credentials keep working. Check the [object_store documentation](https://docs.rs/object_store/latest/object_store/aws/struct.AmazonS3Builder.html#method.from_env) to see what configuration options are available.
- Interrupted uploads to the object store no longer abort their multipart upload. Incomplete parts may remain in the bucket. Configure an [`AbortIncompleteMultipartUpload` lifecycle rule](https://docs.aws.amazon.com/AmazonS3/latest/userguide/mpu-abort-incomplete-mpu-lifecycle-config.html) on the bucket to clean them up.
- **Breaking**: S3 endpoints using plain HTTP (`http://`) are rejected by default. Set the `AWS_ALLOW_HTTP` environment variable to `true` for `cellerd` to allow them.
- The `[chunking]` section in the server configuration is now optional. Without it, chunking is disabled.

### Removed

- Configuration via environment variables: `ATTIC_SERVER_*`, `CELLER_SERVER_*`.
- The `/{cache}/attic-cache-info` API endpoint. Use `GET /_api/v1/cache-config/{cache}` instead, which returns the same data.
- `cellerd` does not create an initial token or a template configuration anymore.
- WASM build target.
- Static package builds.
- Docker containers.

### Fixed

- S3 storage: improved tolerance for transient errors.
- Improved error logging for `push` and `watch-store`.
- `celler login` now fails if the configuration file cannot be written instead of succeeding and confusing the user.
- The client now sends its version in the User-Agent (`Celler/<version> (<distributor>)`) on all API calls. Previously it sent the package name instead of the version, and only on some calls.

[Unreleased]: https://github.com/celler-cache/celler/compare/v1.0.0-rc.1...HEAD
[1.0.0-rc.1]: https://github.com/celler-cache/celler/compare/12cbeca141f46e1ade76728bce8adc447f2166c6...v1.0.0-rc.1
