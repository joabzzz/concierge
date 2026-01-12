# Concierge Documentation

Concierge is a personal autonomous agent orchestration system. Submit high-level goals and have agents work autonomously with full chain-of-thought logging.

## Documentation

1. [Getting Started](./getting-started.md) - Installation and first run
2. [Submitting Tasks](./tasks.md) - How to create and monitor tasks
3. [Automations](./automations.md) - Agent templates and customization
4. [Containers](./containers.md) - Docker-based agent isolation
5. [API Reference](./api.md) - Full HTTP API documentation

## Quick Start

```bash
# Terminal 1: Start Ollama
ollama serve

# Terminal 2: Start Concierge
cd concierge
cargo run

# Open the web UI
open http://localhost:8080
```

## Architecture Overview

```
                                    +------------------+
                                    |   Web UI (:8080) |
                                    +--------+---------+
                                             |
+------------------+              +----------v-----------+
|  Ollama (LLM)    |<------------>|  Orchestrator (Rust) |
|  localhost:11434 |              +----------+-----------+
+------------------+                         |
                                  +----------v-----------+
                                  |    SQLite Database   |
                                  +----------+-----------+
                                             |
                              +--------------+--------------+
                              |              |              |
                        +-----v----+  +------v-----+  +-----v----+
                        |Container1|  |Container 2 |  |Container3|
                        +----------+  +------------+  +----------+
```

## Key Features

- **Task Management**: Submit goals, track progress, view chain-of-thought logs
- **Automations**: Reusable agent templates with custom system prompts
- **Container Isolation**: Each complex task runs in its own Docker container
- **Sub-Agent Spawning**: Containers can spawn child agents for subtasks
- **Graceful Degradation**: Works without Docker (containers disabled)
