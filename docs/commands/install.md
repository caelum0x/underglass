# underglass install

Puts the programs, the service, the configuration, completions and manual pages in place and starts the service.

It writes down the hash of every file it wrote, and overwrites nothing somebody else put there without `--force`.

```text
Put the program, its service, completions and manual pages in place and start it

Usage: underglass install [OPTIONS]

Options:
      --root <ROOT>        Install below this folder instead of /, to make a package; nothing is started [default: /]
      --prefix <PREFIX>    [default: /usr/local]
      --no-start           Put everything in place and do not start the service
      --force              Overwrite files that an earlier install did not write
```

[All commands](README.md)
