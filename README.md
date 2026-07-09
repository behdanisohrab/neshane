<p align="center">
  <img src="neshane.svg" width="120" alt="neshane">
</p>

# neshane

> **WIP** -- functional but rough. breaking changes expected.

Tag-based directory jumper. Point it at a project root and it indexes every directory under it, derives short aliases from path suffixes, and resolves multi-word tag queries like `n foo games` to `/foo/bar/games`.

```
eval "$(neshane init zsh)"

neshane scan ~/projects 5
neshane add ~/scratch

n games           # /tmp/foo/bar/games
n cli src         # /foo/var/cli/src
n bar games       # /foo/bar/games
```

Unlike zoxide (which only learns from cd history), neshane creates bookmarks upfront from a declarative filesystem walk. The alias collision resolver automatically disambiguates duplicate leaf names by extending backward through the path until each alias is unique. No manual naming needed.

Storage is sled, matching is exact alias then prefix-on-segments, gitignore is respected during scans, and stale entries decay on miss.

```
Commands:
  add     bookmark a single path
  scan    walk a root and index all subdirectories
  rm      remove by query
  list    show all entries
  go      resolve a query to a path (used by shell function)
  init    print shell integration (bash/zsh/fish)
  prune   sweep dead entries
```

```
Build:
  make           cargo build --release
  make install   install binary + man page to $PREFIX (/usr/local)
  make uninstall remove installed files
  make clean     cargo clean
```

licensed under [BSD 3-Clause](LICENSE).
