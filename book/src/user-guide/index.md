# User Guide

## Logging In

You should have received an `celler login` command from an admin like the following:

```console
$ celler login central https://celler.domain.tld/ eyJ...
```

The `celler` client can work with multiple servers at the same time.
To select the `foo` cache from server `central`, use one of the following:

- `foo`, if the `central` server is configured as the default
- `central:foo`

To configure the default server, set `default-server` in `~/.config/celler/config.toml`.

### Without a Config File

You do not need a config file, or a prior `celler login`, to use the client.
The global `--endpoint` and `--token` options override the config file.
Each option can also be set with an environment variable:
`CELLER_ENDPOINT` for `--endpoint` and `CELLER_TOKEN` for `--token`.
Command line values take precedence over environment variables, which
take precedence over the config file.

For example:

```console
$ CELLER_ENDPOINT=https://celler.domain.tld/ CELLER_TOKEN=eyJ... celler cache create foo
```

```console
$ celler --endpoint https://celler.domain.tld/ cache create foo
```

In the second example, the token comes from `CELLER_TOKEN`.
If only an endpoint is given, the token configured for that server in
the config file is still used when there is one.

This makes it easy to wrap `celler` in a script that gets the token
from a password manager or an encrypted file and passes it through
the environment, without storing it in the config file.

Prefer `CELLER_TOKEN` over `--token`, because command line arguments
can be visible to other processes on the system.

## Enabling a Cache

To configure Nix to automatically use cache `foo`:

```console
$ celler use foo
```

This adds the binary cache to your `~/.config/nix/nix.conf` and configures the credentials required to access it.

If you wish to configure Nix manually, you can view the binary cache endpoint and the cache public key:

```console
$ celler cache info foo
               Public: true
           Public Key: foo:WcnO6s4aVkB6CKRaPPpKvHLZykWXASV6c+/Ssg8uQEY=
Binary Cache Endpoint: https://celler.domain.tld/foo
      Store Directory: /nix/store
             Priority: 41
  Upstream Cache Keys: ["cache.nixos.org-1"]
     Retention Period: Global Default
```

On NixOS, you can configure the cache declaratively in your system configuration with the above information:

```nix
{
  nix.settings = {
    substituters = [
      "https://celler.domain.tld/foo"
    ];
    trusted-public-keys = [
      "foo:WcnO6s4aVkB6CKRaPPpKvHLZykWXASV6c+/Ssg8uQEY="
    ];
  };
}
```

## Disabling a Cache

To configure Nix to no longer use a cache, remove the corresponding entries from the list of `extra-substituters` and `extra-trusted-public-keys` in `~/.config/nix/nix.conf`.

Also remove any secrets from `~/.config/nix/netrc` or another `netrc` file pointed to via the `netrc-file` setting in `nix.conf`.

## Pushing to the Cache

To push a store path to cache `foo`:

```console
$ celler push foo /nix/store/...
```

Other examples include:

```console
$ celler push foo ./result
$ celler push foo /run/current-system
```
