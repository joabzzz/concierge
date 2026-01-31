FROM ubuntu:24.04

# Avoid interactive prompts
ENV DEBIAN_FRONTEND=noninteractive

# Install common tools and build essentials
RUN apt-get update && apt-get install -y \
    curl \
    wget \
    git \
    jq \
    python3 \
    python3-pip \
    python3-venv \
    python3-dev \
    ca-certificates \
    gnupg \
    bzip2 \
    build-essential \
    pkg-config \
    libssl-dev \
    && rm -rf /var/lib/apt/lists/*

# Install Node.js 20.x
RUN curl -fsSL https://deb.nodesource.com/setup_20.x | bash - \
    && apt-get install -y nodejs \
    && rm -rf /var/lib/apt/lists/*

# Install pnpm and common React tooling
RUN npm install -g pnpm create-react-app create-next-app vite typescript

# Install Rust
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
ENV PATH="/root/.cargo/bin:${PATH}"

# Install uv (fast Python package manager)
RUN curl -LsSf https://astral.sh/uv/install.sh | sh
ENV PATH="/root/.local/bin:${PATH}"

# Install Goose CLI (fetch latest release from GitHub)
RUN ARCH=$(uname -m) && \
    if [ "$ARCH" = "aarch64" ]; then GOOSE_ARCH="aarch64-unknown-linux-gnu"; \
    elif [ "$ARCH" = "x86_64" ]; then GOOSE_ARCH="x86_64-unknown-linux-gnu"; \
    else echo "Unsupported arch: $ARCH" && exit 1; fi && \
    GOOSE_VERSION=$(curl -sI https://github.com/block/goose/releases/latest | grep -i ^location: | sed 's|.*/tag/||;s/\r//') && \
    echo "Installing Goose ${GOOSE_VERSION} for ${GOOSE_ARCH}" && \
    curl -fsSL "https://github.com/block/goose/releases/download/${GOOSE_VERSION}/goose-${GOOSE_ARCH}.tar.bz2" | \
    tar -xjf - -C /tmp && \
    mv /tmp/goose /root/.local/bin/goose && \
    chmod +x /root/.local/bin/goose && \
    rm -rf /tmp/* && chmod 1777 /tmp

# Install Beads CLI for task tracking
RUN npm install -g @beads/bd || echo "Beads install failed, trying alternative..." \
    && command -v bd >/dev/null 2>&1 || (curl -fsSL https://raw.githubusercontent.com/steveyegge/beads/main/scripts/install.sh | bash) || true

# Create a global Python virtual environment and install common packages
RUN uv venv /opt/venv && \
    . /opt/venv/bin/activate && \
    uv pip install requests uvicorn fastapi flask pytest black ruff
ENV PATH="/opt/venv/bin:${PATH}"

# Create workspace
WORKDIR /workspace

# Create default Goose config (overridden at runtime via env vars)
RUN mkdir -p /root/.config/goose && \
    echo 'GOOSE_MODE: "auto"' > /root/.config/goose/config.yaml && \
    echo '' >> /root/.config/goose/config.yaml && \
    echo 'extensions:' >> /root/.config/goose/config.yaml && \
    echo '  developer:' >> /root/.config/goose/config.yaml && \
    echo '    bundled: true' >> /root/.config/goose/config.yaml && \
    echo '    enabled: true' >> /root/.config/goose/config.yaml && \
    echo '    name: developer' >> /root/.config/goose/config.yaml && \
    echo '    timeout: 300' >> /root/.config/goose/config.yaml && \
    echo '    type: builtin' >> /root/.config/goose/config.yaml

# Copy entrypoint script
COPY entrypoint.sh /entrypoint.sh
RUN chmod +x /entrypoint.sh

# Expose HTTP server port
EXPOSE 8000

# Environment variables set at runtime:
# - GOOSE_PROVIDER: ollama or anthropic
# - GOOSE_MODEL: model name (e.g. qwen2.5-coder:32b)
# - ANTHROPIC_API_KEY: required only when GOOSE_PROVIDER=anthropic
# - ORCHESTRATOR_URL: http://host.docker.internal:8080
# - TASK_ID: uuid
# - CONTAINER_ID: uuid
# - GOAL: what to accomplish

ENTRYPOINT ["/entrypoint.sh"]
