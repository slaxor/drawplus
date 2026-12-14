test:
    cargo test --workspace

build:
    cargo build --workspace --release

doc:
    cargo doc --workspace --no-deps --open

fmt:
    cargo fmt --all

lint:
    cargo clippy --workspace --all-targets -- -D warnings

fix:
    cargo clippy --workspace --all-targets --fix --allow-dirty
    cargo fmt --all

run *args:
    cargo run -p drawplus-gui -- {{ args }}

render in out="out.ppm" width="800":
    cargo run --release -p drawplus --example render -- {{ in }} {{ out }} {{ width }}

roundtrip +files:
    cargo run -p drawplus --example roundtrip -- {{ files }}

# Sets the version in Cargo.toml and Cargo.lock and refreshes outputHashes.json.
bump version:
    scripts/version.sh bump {{ version }}

# Bumps, commits, tags v<version>, pushes branch and tag; CI builds the packages.
release version: lint test
    scripts/version.sh release {{ version }}

# Refreshes outputHashes.json, the Nix hashes of the git dependencies in Cargo.lock.
hashes:
    scripts/version.sh hashes

# Moves wimp to its newest commit.
wimp:
    cargo update --package wimp
    scripts/version.sh hashes

# Builds the browser version into target/web.
web:
    scripts/web.sh drawplus-gui drawplus
