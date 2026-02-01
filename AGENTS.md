# Concierge - Agent Lab

Personal autonomous agent orchestration system. Submit high-level goals, have agents work autonomously with full chain-of-thought logging.

## Architecture

```
Goose (Claude via Anthropic) <- Orchestrator (Rust/axum) -> SQLite
                                    |
                           Docker containers (Goose + Beads)
```

**Stack:** Rust, axum 0.8, sqlx (SQLite), Block Goose, Docker (bollard), Beads

## Project Structure

```
src/
  main.rs              # Entry point, task queue, server startup
  config.rs            # TOML config loading (server, database)
  agent/
    orchestrator.rs    # Task processing, container spawning
  db/
    schema.rs          # Task, ChainEntry, Automation, Container types
    tasks.rs           # Task CRUD operations
    chain.rs           # Chain log append/query
    automations.rs     # Automation registry CRUD
    containers.rs      # Container DB operations
  docker/
    manager.rs         # ContainerManager (bollard wrapper)
  http/
    mod.rs             # Router setup (axum)
    handlers.rs        # API endpoint handlers

web/                   # Static frontend (HTML/CSS/JS)
images/
  base/                # Base Docker image (ubuntu + Goose + Beads)
    Dockerfile
    entrypoint.sh      # Container startup (runs Goose headless)
  code/                # Code Docker image (+ dev tools + Agent Skills)
    Dockerfile
```

## Build and Run

```bash
export ANTHROPIC_API_KEY=sk-...  # Required for Goose
cargo run                         # Start server on http://localhost:8080

# Docker images (optional, for container features)
just docker-rebuild
```

## Key Commands

- `cargo build` - Build the Rust server
- `cargo check` - Type-check without building
- `cargo test` - Run tests
- `just run` - Build and run server
- `just docker-rebuild` - Rebuild all Docker images
- `just docker-stop-all` - Stop all concierge containers

## Configuration

Database: `~/Library/Application Support/concierge/concierge.db`
Config: `config.toml` in project root or `~/.config/concierge/config.toml`

Goose provider is configured in `config.toml`:
- `anthropic` (default): requires `ANTHROPIC_API_KEY` env var
- `ollama`: uses local Ollama instance at `http://localhost:11434`

## Important Conventions

- **Rust edition 2024** is used (valid, not a typo)
- **axum 0.8**: Use `fallback_service()` not `nest_service("/", ...)` for root static files
- Server works without Docker; container features degrade gracefully
- Goose runs in headless mode with `--no-session` and `--output-format stream-json`
- The entrypoint parses Goose's stream-json output into chain log entries
- SSE endpoint at `/api/tasks/:id/chain/stream` pushes live chain updates
- Agent Skills (agentskills.io) are baked into the code Docker image at `/opt/agent-skills/`

## API Endpoints

```
POST   /api/tasks              # Submit task {goal: string}
GET    /api/tasks              # List tasks (?status=pending|running|completed|failed)
GET    /api/tasks/:id          # Get task details
DELETE /api/tasks/:id          # Cancel task
GET    /api/tasks/:id/chain    # Get chain log for task
GET    /api/tasks/:id/chain/stream  # SSE stream of new chain entries
POST   /api/tasks/:id/revise   # Send feedback to revise completed task

GET    /api/automations        # List automations
POST   /api/automations        # Create automation
GET    /api/automations/:id    # Get automation
PUT    /api/automations/:id    # Update automation
DELETE /api/automations/:id    # Delete automation

GET    /api/containers         # List running containers
GET    /api/containers/:id     # Get container details + logs
DELETE /api/containers/:id     # Stop container
GET    /api/containers/:id/logs   # Get container logs
GET    /api/containers/:id/shell  # Get shell command for container
POST   /api/containers/:id/report # Container reports progress

GET    /api/outputs/:id        # List files in container output
GET    /api/outputs/:id/:file  # Serve specific output file
GET    /api/status             # Health check (includes docker: bool)
```

## Chain Entry Types

| Type | Description |
|------|-------------|
| `spawn` | Container started for task |
| `think` | Agent reasoning/planning |
| `execute` | Tool execution (bash, file write) |
| `plan` | Task breakdown created |
| `checkpoint` | Periodic progress snapshot |
| `complete` | Task verified and done |
| `error` | Task failed |
