# Getting Started

This guide will help you get Concierge up and running.

## Prerequisites

- **Rust** (1.75+): Install via [rustup](https://rustup.rs/)
- **Ollama**: Local LLM inference - [ollama.ai](https://ollama.ai)
- **Docker** (optional): For container-based agent isolation

## Installation

### 1. Clone and Build

```bash
git clone <your-repo>/concierge
cd concierge
cargo build --release
```

### 2. Install Ollama and a Model

```bash
# Install Ollama (macOS)
brew install ollama

# Or download from https://ollama.ai

# Pull a model (llama2-uncensored is fast and good for testing)
ollama pull llama2-uncensored:7b
```

### 3. Build Docker Images (Optional)

If you want container-based agent isolation:

```bash
# Build base image (Ubuntu + common tools)
cd images/base
docker build -t concierge-base:latest .

# Build code image (base + dev tools)
cd ../code
docker build -t concierge-code:latest .
```

## Running Concierge

### Start Ollama

```bash
ollama serve
```

This starts the Ollama API on `localhost:11434`.

### Start Concierge

```bash
# From the concierge directory
cargo run

# Or use the release build
./target/release/concierge
```

You should see:

```
INFO concierge: Database initialized
INFO concierge: Ollama is healthy
INFO concierge::docker::manager: Connected to Docker daemon
INFO concierge: Server listening on http://0.0.0.0:8080
```

### Open the Web UI

Navigate to [http://localhost:8080](http://localhost:8080)

## Your First Task

1. In the web UI, type a goal in the text area:
   ```
   What is the capital of France?
   ```

2. Click **Submit**

3. Watch the task appear in the Tasks list

4. Click on the task to see the chain log showing the agent's thinking

## Your First Container Task

Try a goal that triggers container spawning:

```
Write code to calculate the first 10 fibonacci numbers
```

The orchestrator will:
1. Detect "write code" in the goal
2. Select the "Code Project" automation
3. Spawn a Docker container
4. Run the agent inside the container
5. Report results back

You'll see the container appear in the Containers panel.

## Configuration

Concierge looks for config in these locations (in order):
1. `./config.toml` (project directory)
2. `~/.config/concierge/config.toml`

Example `config.toml`:

```toml
[server]
host = "0.0.0.0"
port = 8080

[database]
path = "~/.local/share/concierge/concierge.db"

[ollama]
url = "http://localhost:11434"
model = "llama2-uncensored:7b"
```

## Troubleshooting

### "Ollama not healthy"

Make sure Ollama is running:
```bash
ollama serve
```

Check it's accessible:
```bash
curl http://localhost:11434/api/tags
```

### "Docker not available"

Concierge works without Docker - container features will just be disabled.

To enable Docker:
1. Install Docker Desktop
2. Make sure it's running
3. Restart Concierge

### Container tasks fail immediately

Make sure you've built the Docker images:
```bash
cd images/base && docker build -t concierge-base:latest .
cd ../code && docker build -t concierge-code:latest .
```

## Next Steps

- [Submitting Tasks](./tasks.md) - Learn about task management
- [Automations](./automations.md) - Create custom agent templates
- [API Reference](./api.md) - Use the HTTP API directly
