#!/usr/bin/env bash
set -euo pipefail

# AnandClaw — One-click setup script
# Usage: curl -sSf https://raw.githubusercontent.com/anand/AnandClaw/main/bootstrap.sh | bash

REPO="https://github.com/anand/AnandClaw"
INSTALL_DIR="${ANANDCLAW_INSTALL_DIR:-$HOME/.local/bin}"
DATA_DIR="${ANANDCLAW_DATA_DIR:-$HOME/.anandclaw}"

info()  { printf '\033[1;34m[info]\033[0m  %s\n' "$*"; }
warn()  { printf '\033[1;33m[warn]\033[0m  %s\n' "$*"; }
error() { printf '\033[1;31m[error]\033[0m %s\n' "$*" >&2; }
ok()    { printf '\033[1;32m[ok]\033[0m    %s\n' "$*"; }

# --- Pre-flight checks ---

check_rust() {
    if command -v rustup &>/dev/null; then
        ok "Rust toolchain found: $(rustc --version)"
        return 0
    fi
    warn "Rust not found. Installing via rustup..."
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable
    # shellcheck source=/dev/null
    source "$HOME/.cargo/env"
    ok "Rust installed: $(rustc --version)"
}

check_deps() {
    local missing=()
    for cmd in git gcc pkg-config; do
        if ! command -v "$cmd" &>/dev/null; then
            missing+=("$cmd")
        fi
    done
    if [[ ${#missing[@]} -gt 0 ]]; then
        error "Missing build dependencies: ${missing[*]}"
        info "Install them with your package manager:"
        info "  Ubuntu/Debian: sudo apt install build-essential pkg-config git"
        info "  Arch:          sudo pacman -S base-devel git"
        info "  macOS:         xcode-select --install && brew install pkg-config git"
        exit 1
    fi
    ok "Build dependencies satisfied"
}

# --- Build ---

build_from_source() {
    local tmpdir
    tmpdir=$(mktemp -d)
    info "Cloning AnandClaw into $tmpdir..."
    git clone --depth 1 "$REPO" "$tmpdir/AnandClaw"
    cd "$tmpdir/AnandClaw"

    info "Building release binary (this may take a few minutes)..."
    cargo build --release

    mkdir -p "$INSTALL_DIR"
    cp target/release/anandclaw "$INSTALL_DIR/anandclaw"
    chmod +x "$INSTALL_DIR/anandclaw"
    ok "Installed to $INSTALL_DIR/anandclaw"

    rm -rf "$tmpdir"
}

build_local() {
    info "Building from local source..."
    cargo build --release
    mkdir -p "$INSTALL_DIR"
    cp target/release/anandclaw "$INSTALL_DIR/anandclaw"
    chmod +x "$INSTALL_DIR/anandclaw"
    ok "Installed to $INSTALL_DIR/anandclaw"
}

# --- Setup ---

setup_data_dir() {
    mkdir -p "$DATA_DIR/workspace"

    if [[ ! -f "$DATA_DIR/config.toml" ]]; then
        if [[ -f config.example.toml ]]; then
            cp config.example.toml "$DATA_DIR/config.toml"
            ok "Created config at $DATA_DIR/config.toml"
        fi
    else
        ok "Config already exists at $DATA_DIR/config.toml"
    fi

    if [[ ! -f "$DATA_DIR/workspace/IDENTITY.md" ]]; then
        cat > "$DATA_DIR/workspace/IDENTITY.md" <<'EOF'
# AnandClaw Identity

You are AnandClaw, a helpful personal AI assistant.
You are concise, accurate, and helpful.
EOF
        ok "Created default identity file"
    fi
}

ensure_path() {
    case ":$PATH:" in
        *":$INSTALL_DIR:"*) ;;
        *)
            warn "$INSTALL_DIR is not in your PATH"
            info "Add it with:"
            info "  echo 'export PATH=\"$INSTALL_DIR:\$PATH\"' >> ~/.bashrc"
            info "  # or for zsh:"
            info "  echo 'export PATH=\"$INSTALL_DIR:\$PATH\"' >> ~/.zshrc"
            ;;
    esac
}

# --- Main ---

main() {
    info "AnandClaw Bootstrap"
    echo

    check_rust
    check_deps

    # If we're inside the repo, build locally; otherwise clone
    if [[ -f Cargo.toml ]] && grep -q 'name = "anandclaw"' Cargo.toml 2>/dev/null; then
        build_local
    else
        build_from_source
    fi

    setup_data_dir
    ensure_path

    echo
    ok "AnandClaw is ready!"
    echo
    info "Quick start:"
    info "  anandclaw onboard     # interactive setup"
    info "  anandclaw agent -m 'Hello!'  # send a message"
    info "  anandclaw status      # check provider status"
    info "  anandclaw doctor      # run diagnostics"
}

main "$@"
