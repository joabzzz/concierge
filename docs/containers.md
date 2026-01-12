# Containers

Concierge uses Docker containers to provide isolated execution environments for agents. Each container can run code, make API calls, and report progress back to the orchestrator.

## How Containers Work

```
1. Task submitted with coding goal
2. Orchestrator detects container-worthy task
3. Container spawned with:
   - System prompt (from automation)
   - Goal to accomplish
   - Environment variables for communication
4. Container runs entrypoint script
5. Entrypoint calls Ollama for LLM inference
6. Container reports progress via HTTP
7. Container exits, results saved
```

## Container Environment

Each container receives these environment variables:

| Variable | Description |
|----------|-------------|
| `ORCHESTRATOR_URL` | URL to report back (http://host.docker.internal:8080) |
| `OLLAMA_URL` | LLM API endpoint (http://host.docker.internal:11434) |
| `TASK_ID` | UUID of the task being executed |
| `CONTAINER_ID` | UUID of this container |
| `GOAL` | The goal to accomplish |
| `SYSTEM_PROMPT_B64` | Base64-encoded system prompt |

## Viewing Containers

### Web UI

The **Containers** panel shows all concierge containers with:
- Container name (concierge-{id})
- Status (running/exited)
- Image used

Click **Logs** to view container output.

### CLI

```bash
# List all concierge containers
docker ps -a --filter "label=concierge.task_id"

# View logs
docker logs concierge-{container_id}
```

### API

```bash
# List containers
curl http://localhost:8080/api/containers

# Get container details with logs
curl http://localhost:8080/api/containers/{container_id}

# Get just logs
curl http://localhost:8080/api/containers/{container_id}/logs
```

## Container Lifecycle

### Automatic Spawning

The orchestrator spawns containers when it detects certain keywords:

- "write code"
- "create a"
- "build a"
- "implement"
- "develop"
- "coding"
- "project"
- "application"
- "script"
- "program"
- "review"

### Manual Spawning

You can also spawn containers directly:

```bash
curl -X POST http://localhost:8080/api/containers/spawn \
  -H "Content-Type: application/json" \
  -d '{
    "task_id": "existing-task-id",
    "goal": "Implement a sorting algorithm",
    "system_prompt": "You are a skilled developer.",
    "image": "concierge-code:latest"
  }'
```

### Stopping Containers

```bash
# Via API
curl -X DELETE http://localhost:8080/api/containers/{container_id}

# Via Docker directly
docker stop concierge-{id}
```

## Container Communication

### Reporting Progress

Containers report back via the `/api/containers/{id}/report` endpoint:

```bash
curl -X POST http://localhost:8080/api/containers/{container_id}/report \
  -H "Content-Type: application/json" \
  -d '{
    "entry_type": "think",
    "content": {"message": "Working on the implementation"},
    "reasoning": "Breaking down the problem"
  }'
```

Entry types:
- `think`: Reasoning/thinking step
- `execute`: Executing an action
- `spawn`: Spawning a sub-agent
- `complete`: Task finished successfully
- `error`: Something went wrong

### Spawning Sub-Agents

Containers can spawn child containers for subtasks:

```bash
curl -X POST http://localhost:8080/api/containers/{parent_id}/spawn \
  -H "Content-Type: application/json" \
  -d '{
    "goal": "Implement the helper function",
    "automation_id": "code-project"
  }'
```

This creates:
1. A new child task (with `parent_id` set)
2. A new container for the child task
3. A `spawn` entry in the parent's chain log

## Built-in Container Images

### concierge-base:latest

Ubuntu 24.04 with common tools:
- curl, wget, git
- jq (JSON processing)
- Python 3 + pip
- ca-certificates

Location: `images/base/Dockerfile`

### concierge-code:latest

Extends base with development tools:
- Node.js + npm
- Rust + cargo
- Go
- Build essentials

Location: `images/code/Dockerfile`

## Building Images

```bash
# Build base image
cd images/base
docker build -t concierge-base:latest .

# Build code image
cd ../code
docker build -t concierge-code:latest .
```

## Entrypoint Script

The base image includes an entrypoint script that:

1. Decodes the system prompt
2. Reports "started" to orchestrator
3. Calls Ollama with the prompt and goal
4. Reports the response
5. Reports "complete"

Location: `images/base/entrypoint.sh`

You can customize this for different behaviors.

## Resource Limits

Containers are spawned with default limits:
- **Memory**: 2GB
- **CPU**: 1 core

These are configured in `src/docker/manager.rs`:

```rust
let host_config = bollard::models::HostConfig {
    memory: Some(2 * 1024 * 1024 * 1024), // 2GB
    cpu_period: Some(100000),
    cpu_quota: Some(100000), // 1 CPU
    ..Default::default()
};
```

## Debugging Containers

### Container Won't Start

Check Docker is running:
```bash
docker info
```

Check images exist:
```bash
docker images | grep concierge
```

### Container Exits Immediately

Check logs:
```bash
docker logs concierge-{id}
```

Common issues:
- Ollama not accessible (check OLLAMA_URL)
- Missing environment variables
- Script errors in entrypoint

### Container Can't Reach Services

Containers use `host.docker.internal` to reach host services. Verify:
```bash
docker run --rm --add-host=host.docker.internal:host-gateway \
  concierge-base:latest curl http://host.docker.internal:11434/api/tags
```

## Cleanup

Old containers are not auto-removed so you can read logs. Clean them up periodically:

```bash
# Remove stopped concierge containers
docker rm $(docker ps -a --filter "label=concierge.task_id" --filter "status=exited" -q)

# Or remove all concierge containers
docker rm -f $(docker ps -a --filter "label=concierge.task_id" -q)
```
