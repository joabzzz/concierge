FROM concierge-base:latest

# Install additional development tools
RUN apt-get update && apt-get install -y \
    vim \
    tree \
    htop \
    ripgrep \
    cmake \
    && rm -rf /var/lib/apt/lists/*

# Install additional Rust tools
RUN cargo install cargo-watch cargo-edit

# Install additional Node tools
RUN npm install -g eslint prettier tailwindcss

# Workspace is inherited from base
WORKDIR /workspace
