# Installing drawplus

Every release on <https://github.com/slaxor/drawplus/releases> carries:

| System | File | Install with |
| --- | --- | --- |
| Debian, Ubuntu | `drawplus_<version>_amd64.deb` (or `arm64`) | `sudo apt install ./drawplus_<version>_amd64.deb` |
| Fedora, openSUSE | `drawplus-<version>-1.x86_64.rpm` (or `aarch64`) | `sudo dnf install ./drawplus-<version>-1.x86_64.rpm` |
| Arch | `drawplus-<version>-1-x86_64.pkg.tar.zst` (or `aarch64`) | `sudo pacman -U ./drawplus-<version>-1-x86_64.pkg.tar.zst` |
| macOS 11+ | `drawplus-<version>-macos.dmg` (Intel and Apple silicon) | open it, drag drawplus to Applications |
| Windows | `drawplus-<version>-windows-x64-setup.exe` | run it |
| anything else | `drawplus-v<version>-<target>.tar.gz` / `.zip` | unpack, run `drawplus` |

`SHA256SUMS` lists the checksums: `sha256sum --check --ignore-missing SHA256SUMS`.

The macOS app is not notarised. The first time, open it with right-click,
Open, or clear the quarantine flag:

```sh
xattr -dr com.apple.quarantine /Applications/drawplus.app
```

The Windows installer is not signed either, so SmartScreen asks once
("More info", "Run anyway").

## Nix

Run it without installing:

```sh
nix run github:slaxor/drawplus
```

Install it into your profile:

```sh
nix profile install github:slaxor/drawplus
```

Or take it into a NixOS or Home Manager flake:

```nix
{
  inputs.drawplus.url = "github:slaxor/drawplus";

  # NixOS
  environment.systemPackages = [ inputs.drawplus.packages.x86_64-linux.default ];
  # Home Manager
  home.packages = [ inputs.drawplus.packages.x86_64-linux.default ];
}
```

## In the browser

<https://slaxor.github.io/drawplus/> runs the version of the latest
release. Its files stay in the browser (local storage, a few MB) under
`/home`:

- **in:** the upload field above the window, or drop files on the page
- **out:** Save and Export also download the file
- **print:** the PDF opens in a new tab; print it from there at actual size

The browser keeps some keys for itself (Ctrl-W, Ctrl-T, Ctrl-N), and the
system's outline fonts are not available, so text uses the built-in font.

Build it locally with `just web` (in `nix develop`) and serve `target/web`
with any static web server, e.g. `python3 -m http.server --directory
target/web`.
