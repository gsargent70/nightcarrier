# Arch User Repository packages

Two packages, kept here and copied to the AUR:

- `nightcarrier-bin`: installs the release tarball's prebuilt program.
- `nightcarrier`: builds the release's source with cargo (and runs the
  tests).

Both install the program, the launcher, the icon at every size, the docs
and the licence under `/usr`. They conflict, so only one can be installed.

## After each release

Once the GitHub release is published:

```sh
sh packaging/aur/update.sh 1.0.2      # pkgver, checksums and .SRCINFO for both
```

Commit the result here, then for each package copy `PKGBUILD` and
`.SRCINFO` into its AUR clone, commit and push:

```sh
git clone ssh://aur@aur.archlinux.org/nightcarrier-bin.git ~/aur/nightcarrier-bin
cd ~/aur/nightcarrier-bin
git config user.email 11890383+gsargent70@users.noreply.github.com
cp ~/Work/nightcarrier/packaging/aur/nightcarrier-bin/{PKGBUILD,.SRCINFO} .
git add PKGBUILD .SRCINFO && git commit -m "Update to 1.0.2" && git push
```

The first push creates the package on the AUR. Pushing needs an AUR account
with an SSH key (aur.archlinux.org → My Account → SSH Public Key).

## Testing

Build without installing, in a scratch folder:

```sh
cd packaging/aur/nightcarrier-bin
BUILDDIR=/tmp/aur PKGDEST=/tmp/aur SRCDEST=/tmp/aur makepkg -f
```
