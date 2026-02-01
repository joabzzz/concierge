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

# Install Agent Skills (https://agentskills.io)
RUN git clone --depth 1 https://github.com/anthropics/skills.git /opt/agent-skills

# Workspace is inherited from base
WORKDIR /workspace
