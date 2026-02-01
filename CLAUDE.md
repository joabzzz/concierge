# Concierge - Agent Lab

Personal autonomous agent orchestration system. Submit high-level goals, have agents work autonomously with full chain-of-thought logging.

## Architecture

```
Goose (Claude via Anthropic) ← Orchestrator (Rust/axum) → SQLite
                                    ↓
                           Docker containers (Goose + Beads)
```

**Stack:** Rust, axum 0.8, sqlx (SQLite), Block Goose, Docker (bollard), Beads

## Project Structure

```
src/
├── main.rs              # Entry point, task queue, server startup
├── config.rs            # TOML config loading (server, database)
├── agent/
│   └── orchestrator.rs  # Task processing, container spawning
├── db/
│   ├── schema.rs        # Task, ChainEntry, Automation, Container types
│   ├── tasks.rs         # Task CRUD operations
│   ├── chain.rs         # Chain log append/query
│   ├── automations.rs   # Automation registry CRUD
│   └── containers.rs    # Container DB operations
├── docker/
│   └── manager.rs       # ContainerManager (bollard wrapper)
└── http/
    ├── mod.rs           # Router setup (axum)
    └── handlers.rs      # API endpoint handlers

web/                     # Static frontend (HTML/CSS/JS)
images/
├── base/                # Base Docker image (ubuntu + Goose + Beads)
│   ├── Dockerfile       # Image definition
│   └── entrypoint.sh    # Container startup (runs Goose headless)
└── code/                # Code Docker image (+ dev tools)
```

## Current Status

**Phase 1: COMPLETE** - Foundation working end-to-end
- Task submission via API/UI
- Chain logging (think → complete)
- Web dashboard with task list and chain viewer

**Phase 2: COMPLETE** - Container Management
- ContainerManager with bollard (spawn/stop/logs)
- Container API endpoints (/api/containers/*)
- Container reporting endpoint for progress updates
- Docker images built (concierge-base:latest, concierge-code:latest)
- UI shows containers panel with elapsed time
- Orchestrator auto-spawns containers for coding tasks
- Containers report progress back via /api/containers/:id/report
- Graceful degradation when Docker unavailable

**Phase 3: COMPLETE** - Automations & Sub-Agents
- Default automations seeded on startup
- Orchestrator auto-selects automation based on goal keywords
- Sub-agent spawning: containers can spawn child containers
- Child tasks track parent_id for hierarchical relationships

**Phase 4: COMPLETE** - Goose Agent Execution
- Block Goose runs in headless mode inside containers
- Beads integration for task tracking (when available)
- Goose uses Anthropic Claude as the LLM provider
- Shell access button for debugging running containers
- Agent Skills (agentskills.io) baked into code image
- Goose stream-json output parsed into chain entries (think, execute, checkpoint)
- SSE endpoint (`/api/tasks/:id/chain/stream`) for live chain updates
- Frontend uses EventSource for real-time chain streaming (2s polling fallback)

## Configuration

Database: `~/Library/Application Support/concierge/concierge.db`
Server: `http://localhost:8080`

**Goose Provider Configuration** (in `config.toml`):
```toml
[goose]
provider = "anthropic"  # or "ollama"
# model = "claude-sonnet-4-20250514"  # optional override

[ollama]
url = "http://localhost:11434"
model = "gpt-oss:20b"
```

**Provider Options:**
- `anthropic` (default): Uses Claude models, requires `ANTHROPIC_API_KEY` env var
- `ollama`: Uses local Ollama instance, no API key required

**Environment Variables:**
- `ANTHROPIC_API_KEY` - Required when using anthropic provider

Override config via `config.toml` in project root or `~/.config/concierge/config.toml`

## API Endpoints

```
# Tasks
POST   /api/tasks              # Submit task {goal: string}
GET    /api/tasks              # List tasks (?status=pending|running|completed|failed)
GET    /api/tasks/:id          # Get task details
DELETE /api/tasks/:id          # Cancel task
GET    /api/tasks/:id/chain    # Get chain log for task
GET    /api/tasks/:id/chain/stream  # SSE stream of new chain entries
POST   /api/tasks/:id/revise   # Send feedback to revise completed task

# Automations
GET    /api/automations        # List automations
POST   /api/automations        # Create automation
GET    /api/automations/:id    # Get automation
PUT    /api/automations/:id    # Update automation
DELETE /api/automations/:id    # Delete automation

# Containers
GET    /api/containers         # List running containers
GET    /api/containers/:id     # Get container details + logs
DELETE /api/containers/:id     # Stop container
GET    /api/containers/:id/logs   # Get container logs
GET    /api/containers/:id/shell  # Get shell command for container
POST   /api/containers/:id/report # Container reports progress

# Outputs
GET    /api/outputs/:id        # List files in container output
GET    /api/outputs/:id/:file  # Serve specific output file

# System
GET    /api/status             # Health check (includes docker: bool)
```

## Running

```bash
export ANTHROPIC_API_KEY=sk-...  # Required for Goose
cargo run                         # Start server
open http://localhost:8080
```

To use containers:
```bash
# Build Docker images
just docker-rebuild

# Or manually:
cd images/base && docker build -t concierge-base:latest .
cd ../code && docker build -t concierge-code:latest .

# Ensure Docker Desktop is running
```

## Justfile Commands

```bash
just                      # Show available commands
just run                  # Build and run server
just docker-rebuild       # Rebuild all Docker images
just docker-rebuild-fresh # Rebuild with --no-cache
just docker-status        # Show image/container status
just docker-stop-all      # Stop all concierge containers
just docker-clean         # Remove stopped containers
```

## Known Issues / Notes

1. **axum 0.8 breaking change**: Use `fallback_service()` not `nest_service("/", ...)` for root static files
2. **Edition 2024**: Rust edition 2024 is valid
3. **Docker graceful degradation**: Server works fine without Docker, just disables container features
4. **Beads availability**: If Beads CLI install fails in container, Goose continues without task tracking
5. **Goose headless mode**: Runs with `--no-session` for one-off task execution

## Agent Workflow

The container runs Goose in headless mode with the following flow:

1. **Initialization**: Container starts, configures Goose provider/model
2. **Beads Setup**: Initializes Beads for task tracking (if available)
3. **Goose Execution**: Runs `goose run --no-session -t "goal"` 
4. **File Creation**: Goose creates files in /workspace/output/
5. **Completion**: Reports success/failure to orchestrator

## Chain Entry Types

| Type | Description |
|------|-------------|
| `spawn` | Container started for task |
| `think` | Agent reasoning/planning |
| `execute` | Tool execution (bash, file write) |
| `plan` | Task breakdown created |
| `checkpoint` | Periodic progress snapshot |
| `phase_complete` | Phase finished |
| `complete` | Task verified and done |
| `error` | Task failed |

## Debugging

To shell into a running container:
1. Click "Shell" button on container in UI
2. Copy the `docker exec` command shown
3. Paste into your terminal

Or manually:
```bash
docker ps | grep concierge
docker exec -it concierge-<id> /bin/bash
```

## Next Steps

1. Phase 5: State snapshots and cloud sync
2. Phase 6: Real-time streaming, notifications, scheduling
3. Phase 7: Multi-agent collaboration and handoffs
