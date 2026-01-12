# Agent Lab Implementation Plan

A personal autonomous agent orchestration system that can decompose high-level goals, spawn sub-agents, run experiments asynchronously, and report results.

## Project Overview

### Vision
Build a self-directed AI lab where you can submit high-level goals ("make an open-source monopoly clone", "write a screenplay given these constraints") and have agents work autonomously, spawning sub-agents as needed, with full chain-of-thought logging and the ability to review/revert state.

### Key Principles
- **Orchestrator is an agent** - it uses an LLM to decide how to decompose tasks and manage sub-agents
- **Shared compute** - single Ollama instance serves all agents (cost efficiency)
- **Portable** - can migrate from Mac Mini to cloud seamlessly
- **Observable** - full chain logging with state snapshots for debugging/reverting
- **Editable automations** - prompt templates are first-class, reviewable, modifiable

### Tech Stack
| Component | Technology |
|-----------|------------|
| Orchestrator | Rust (axum for HTTP, sqlx for SQLite, bollard for Docker) |
| Agent Framework | [Block Goose](https://github.com/block/goose) |
| LLM Backend | Ollama (local) or Vast.ai (heavy workloads) |
| Database | SQLite (with Litestream for R2 sync) |
| Containers | Docker |
| Storage | Cloudflare R2 (artifacts, state snapshots) |
| Frontend | HTML/JS/CSS (minimal dashboard) |

---

## Architecture

```
┌─────────────────────────────────────────────────────────────────────────┐
│                    COMPUTE NODE (Mac Mini or Vast.ai)                    │
│                                                                          │
│  ┌─────────────────────────────────────────────────────────────────┐    │
│  │                         OLLAMA                                   │    │
│  │              (shared inference endpoint)                         │    │
│  │                    localhost:11434                               │    │
│  └─────────────────────────────────────────────────────────────────┘    │
│                                    ▲                                     │
│                                    │                                     │
│  ┌─────────────────────────────────────────────────────────────────┐    │
│  │                    ORCHESTRATOR AGENT                            │    │
│  │                    (Rust + Goose)                                │    │
│  │                                                                  │    │
│  │   ┌─────────────┐ ┌─────────────┐ ┌─────────────────────────┐   │    │
│  │   │ HTTP Server │ │ Task Queue  │ │ Chain Logger            │   │    │
│  │   │ (axum)      │ │ (SQLite)    │ │ (append-only + snaps)   │   │    │
│  │   └─────────────┘ └─────────────┘ └─────────────────────────┘   │    │
│  │                                                                  │    │
│  │   ┌─────────────┐ ┌─────────────┐ ┌─────────────────────────┐   │    │
│  │   │ Automation  │ │ Docker Mgr  │ │ R2 Sync                 │   │    │
│  │   │ Registry    │ │ (bollard)   │ │ (artifacts + state)     │   │    │
│  │   └─────────────┘ └─────────────┘ └─────────────────────────┘   │    │
│  └─────────────────────────────────────────────────────────────────┘    │
│                                    │                                     │
│                                    │ spawns containers                   │
│                                    ▼                                     │
│       ┌───────────────────┐  ┌───────────────────┐                      │
│       │ Project Container │  │ Project Container │                      │
│       │ (Goose agent)     │  │ (Goose agent)     │                      │
│       │                   │  │                   │                      │
│       │ calls host:11434  │  │ calls host:11434  │                      │
│       └───────────────────┘  └───────────────────┘                      │
└─────────────────────────────────────────────────────────────────────────┘
```

---

## Phase 1: Foundation (Week 1-2)

### Goal
Get a minimal working loop: submit a task via web UI → orchestrator agent processes it → logs chain → returns result.

### 1.1 Project Scaffolding

```bash
agent-lab/
├── Cargo.toml                    # Workspace definition
├── orchestrator/
│   ├── Cargo.toml
│   └── src/
│       ├── main.rs               # Entry point, CLI parsing
│       ├── config.rs             # Configuration loading
│       ├── db/
│       │   ├── mod.rs
│       │   ├── schema.rs         # SQLite schema
│       │   ├── tasks.rs          # Task CRUD
│       │   ├── chain.rs          # Chain log operations
│       │   └── automations.rs    # Automation registry
│       ├── http/
│       │   ├── mod.rs
│       │   ├── routes.rs         # API endpoints
│       │   └── handlers.rs       # Request handlers
│       ├── agent/
│       │   ├── mod.rs
│       │   ├── orchestrator.rs   # Main orchestrator agent logic
│       │   └── goose.rs          # Goose integration wrapper
│       └── ollama.rs             # Ollama client
├── web/
│   ├── index.html                # Dashboard
│   ├── style.css
│   └── app.js
├── prompts/
│   └── orchestrator.md           # Orchestrator system prompt
├── config.example.toml
└── docker-compose.yml
```

### 1.2 Dependencies (Cargo.toml)

```toml
[workspace]
members = ["orchestrator"]

[workspace.dependencies]
tokio = { version = "1", features = ["full"] }
axum = "0.7"
sqlx = { version = "0.7", features = ["runtime-tokio", "sqlite"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
uuid = { version = "1", features = ["v4", "serde"] }
chrono = { version = "0.4", features = ["serde"] }
tracing = "0.1"
tracing-subscriber = "0.3"
reqwest = { version = "0.11", features = ["json"] }
bollard = "0.16"                  # Docker API
tokio-stream = "0.1"
anyhow = "1"
thiserror = "1"
```

### 1.3 Database Schema

```sql
-- migrations/001_initial.sql

-- High-level tasks submitted by user or spawned by agents
CREATE TABLE tasks (
    id TEXT PRIMARY KEY,
    parent_id TEXT REFERENCES tasks(id),
    goal TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',  -- pending, running, completed, failed, cancelled
    automation_id TEXT REFERENCES automations(id),
    inputs TEXT,                              -- JSON: inputs for the automation
    result TEXT,                              -- JSON: final output
    error TEXT,                               -- Error message if failed
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    started_at TEXT,
    completed_at TEXT
);

CREATE INDEX idx_tasks_status ON tasks(status);
CREATE INDEX idx_tasks_parent ON tasks(parent_id);

-- Automation templates (editable prompts)
CREATE TABLE automations (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    system_prompt TEXT NOT NULL,
    required_inputs TEXT,                     -- JSON array of required input names
    container_image TEXT NOT NULL DEFAULT 'agent-lab/base:latest',
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- Chain log: every thought and action
CREATE TABLE chain_log (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES tasks(id),
    parent_entry_id TEXT REFERENCES chain_log(id),
    sequence_num INTEGER NOT NULL,            -- Order within task
    timestamp TEXT NOT NULL DEFAULT (datetime('now')),
    actor TEXT NOT NULL,                      -- 'orchestrator', container_id, or automation name
    entry_type TEXT NOT NULL,                 -- think, execute, spawn, checkpoint, complete, error
    content TEXT NOT NULL,                    -- JSON: type-specific data
    reasoning TEXT,                           -- LLM's explanation for this action
    state_snapshot_key TEXT,                  -- R2 key if checkpoint
    metadata TEXT                             -- JSON: additional context
);

CREATE INDEX idx_chain_task ON chain_log(task_id);
CREATE INDEX idx_chain_sequence ON chain_log(task_id, sequence_num);

-- Running containers
CREATE TABLE containers (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES tasks(id),
    docker_id TEXT,
    image TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',   -- pending, running, stopped, failed
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    started_at TEXT,
    stopped_at TEXT,
    exit_code INTEGER
);

CREATE INDEX idx_containers_task ON containers(task_id);
CREATE INDEX idx_containers_status ON containers(status);
```

### 1.4 Core Orchestrator Agent

The orchestrator itself uses Goose to process tasks. Create the system prompt:

```markdown
<!-- prompts/orchestrator.md -->

# Orchestrator Agent

You are the orchestrator of an autonomous agent lab. Your job is to receive tasks, 
decompose them into actionable work, spawn project containers when needed, and 
manage the overall execution.

## Your Capabilities

You have access to these tools:

### think
Reason about what to do next. Use this to plan before acting.
Arguments: { "reasoning": "your thought process" }

### spawn_project
Create a new container to work on a task. The container will run autonomously.
Arguments: { 
  "automation_id": "id of automation to use",
  "goal": "specific goal for this container",
  "inputs": { "key": "value" }  // inputs required by the automation
}

### check_project
Get status and recent logs from a running project.
Arguments: { "container_id": "uuid" }

### complete_task
Mark the current task as complete with results.
Arguments: { "summary": "what was accomplished", "artifacts": ["list of R2 keys"] }

### fail_task
Mark the current task as failed.
Arguments: { "error": "what went wrong" }

### create_automation
Create a new automation template.
Arguments: {
  "id": "unique-id",
  "name": "Human Name",
  "description": "What it does",
  "system_prompt": "The full prompt for agents using this automation",
  "required_inputs": ["input1", "input2"],
  "container_image": "agent-lab/code:latest"
}

### list_automations
List all available automations.
Arguments: {}

### modify_automation
Update an automation's prompt or settings.
Arguments: { "id": "automation-id", "updates": { "system_prompt": "new prompt" } }

## Current Context

### Available Automations
{{automations}}

### Running Projects
{{running_projects}}

### Pending Tasks
{{pending_tasks}}

## Guidelines

1. For complex tasks, break them down into smaller sub-tasks
2. Use existing automations when they fit; create new ones for novel task types
3. When spawning projects, give clear, specific goals
4. Monitor long-running projects and intervene if stuck
5. Always log your reasoning so the user can understand your decisions
6. If you're unsure how to proceed, explain the ambiguity and what you'd need to know

## Current Task

{{current_task}}
```

### 1.5 HTTP API Endpoints

```
# Task Management
POST   /api/tasks              # Submit new task
GET    /api/tasks              # List all tasks
GET    /api/tasks/:id          # Get task details
DELETE /api/tasks/:id          # Cancel task

# Chain Log
GET    /api/tasks/:id/chain    # Get chain log for task
GET    /api/chain/:id          # Get specific chain entry
POST   /api/chain/:id/revert   # Revert to this chain entry (creates branch)

# Automations
GET    /api/automations        # List all automations
GET    /api/automations/:id    # Get automation details
PUT    /api/automations/:id    # Update automation
POST   /api/automations        # Create automation
DELETE /api/automations/:id    # Delete automation

# Containers
GET    /api/containers         # List running containers
GET    /api/containers/:id     # Get container details + logs
DELETE /api/containers/:id     # Stop container

# System
GET    /api/status             # System health
POST   /api/migrate            # Trigger migration to/from cloud
```

### 1.6 Goose Integration

Block Goose will handle the agent loop. Key integration points:

```rust
// orchestrator/src/agent/goose.rs

use goose::agent::{Agent, AgentConfig};
use goose::providers::ollama::OllamaProvider;

pub struct GooseWrapper {
    agent: Agent,
}

impl GooseWrapper {
    pub async fn new(
        system_prompt: &str,
        ollama_url: &str,
        model: &str,
    ) -> anyhow::Result<Self> {
        let provider = OllamaProvider::new(ollama_url, model);
        
        let config = AgentConfig::builder()
            .system_prompt(system_prompt)
            .provider(provider)
            .build();
            
        let agent = Agent::new(config)?;
        
        Ok(Self { agent })
    }
    
    pub async fn run_step(&mut self, input: &str) -> anyhow::Result<AgentResponse> {
        self.agent.step(input).await
    }
}
```

### 1.7 Deliverables - Phase 1

- [ ] Cargo workspace compiles
- [ ] SQLite database initializes with schema
- [ ] HTTP server starts and serves static files
- [ ] Can submit a task via API
- [ ] Orchestrator agent processes task using Goose + Ollama
- [ ] Chain log records all steps
- [ ] Basic HTML UI shows task list and chain viewer
- [ ] Can mark tasks complete/failed

---

## Phase 2: Container Management (Week 3)

### Goal
Spawn isolated Docker containers for projects, with agent runtime that communicates back to orchestrator.

### 2.1 Docker Images

```dockerfile
# images/base/Dockerfile
FROM ubuntu:24.04

# Install common tools
RUN apt-get update && apt-get install -y \
    curl \
    git \
    python3 \
    python3-pip \
    && rm -rf /var/lib/apt/lists/*

# Install Goose CLI
RUN curl -fsSL https://github.com/block/goose/releases/download/latest/install.sh | bash

# Create workspace
WORKDIR /workspace

# Agent will be configured via environment variables:
# - ORCHESTRATOR_URL: http://host.docker.internal:8080
# - OLLAMA_URL: http://host.docker.internal:11434
# - TASK_ID: uuid
# - SYSTEM_PROMPT: the automation prompt
# - GOAL: what to accomplish

# Entry point runs Goose with the configured prompt
COPY entrypoint.sh /entrypoint.sh
RUN chmod +x /entrypoint.sh
ENTRYPOINT ["/entrypoint.sh"]
```

```bash
# images/base/entrypoint.sh
#!/bin/bash
set -e

# Write system prompt to file
echo "$SYSTEM_PROMPT" > /workspace/.goose/system-prompt.md

# Configure Goose to use orchestrator's Ollama
export GOOSE_PROVIDER=ollama
export OLLAMA_HOST=$OLLAMA_URL

# Start Goose in headless mode with the goal
goose run --headless --goal "$GOAL" \
    --system-prompt /workspace/.goose/system-prompt.md \
    --report-url "$ORCHESTRATOR_URL/api/containers/$CONTAINER_ID/report"
```

```dockerfile
# images/code/Dockerfile
FROM agent-lab/base:latest

# Additional dev tools
RUN apt-get update && apt-get install -y \
    nodejs \
    npm \
    rustc \
    cargo \
    && rm -rf /var/lib/apt/lists/*
```

### 2.2 Container Manager

```rust
// orchestrator/src/docker.rs

use bollard::Docker;
use bollard::container::{Config, CreateContainerOptions, StartContainerOptions};

pub struct ContainerManager {
    docker: Docker,
    orchestrator_url: String,
    ollama_url: String,
}

impl ContainerManager {
    pub async fn spawn_project(
        &self,
        task_id: &str,
        image: &str,
        system_prompt: &str,
        goal: &str,
    ) -> anyhow::Result<String> {
        let container_id = uuid::Uuid::new_v4().to_string();
        
        let config = Config {
            image: Some(image.to_string()),
            env: Some(vec![
                format!("ORCHESTRATOR_URL={}", self.orchestrator_url),
                format!("OLLAMA_URL={}", self.ollama_url),
                format!("TASK_ID={}", task_id),
                format!("CONTAINER_ID={}", container_id),
                format!("SYSTEM_PROMPT={}", system_prompt),
                format!("GOAL={}", goal),
            ]),
            host_config: Some(bollard::models::HostConfig {
                // Allow container to reach host services
                extra_hosts: Some(vec!["host.docker.internal:host-gateway".to_string()]),
                // Mount workspace volume
                binds: Some(vec![
                    format!("agent-lab-{}:/workspace", container_id),
                ]),
                ..Default::default()
            }),
            ..Default::default()
        };
        
        let options = CreateContainerOptions {
            name: &container_id,
            ..Default::default()
        };
        
        self.docker.create_container(Some(options), config).await?;
        self.docker.start_container(&container_id, None::<StartContainerOptions<String>>).await?;
        
        Ok(container_id)
    }
    
    pub async fn stop_project(&self, container_id: &str) -> anyhow::Result<()> {
        self.docker.stop_container(container_id, None).await?;
        Ok(())
    }
    
    pub async fn get_logs(&self, container_id: &str) -> anyhow::Result<String> {
        // Stream logs from container
        todo!()
    }
}
```

### 2.3 Container Reporting API

Containers report progress back to orchestrator:

```rust
// POST /api/containers/:id/report
#[derive(Deserialize)]
struct ContainerReport {
    entry_type: String,     // "think", "execute", "checkpoint", "complete", "error"
    content: serde_json::Value,
    reasoning: Option<String>,
}

async fn handle_container_report(
    State(state): State<AppState>,
    Path(container_id): Path<String>,
    Json(report): Json<ContainerReport>,
) -> Result<Json<()>, AppError> {
    // Look up task for this container
    let container = state.db.get_container(&container_id).await?;
    
    // Log to chain
    state.db.append_chain_log(ChainEntry {
        task_id: container.task_id,
        actor: container_id,
        entry_type: report.entry_type,
        content: report.content,
        reasoning: report.reasoning,
        ..Default::default()
    }).await?;
    
    // If complete/error, update task status
    if report.entry_type == "complete" || report.entry_type == "error" {
        // Handle completion logic
    }
    
    Ok(Json(()))
}
```

### 2.4 Deliverables - Phase 2

- [ ] Base Docker image builds with Goose
- [ ] Code Docker image builds with dev tools
- [ ] ContainerManager can spawn/stop containers
- [ ] Containers can reach Ollama on host
- [ ] Container reports appear in chain log
- [ ] UI shows running containers and their logs
- [ ] Orchestrator can spawn projects via Goose tool call

---

## Phase 3: Automations & Sub-Agents (Week 4)

### Goal
Full automation registry with editable prompts, sub-agent spawning, and multi-agent workflows.

### 3.1 Default Automations

Create starter automations:

```markdown
<!-- automations/code-project.md -->
id: code-project
name: Code Project
description: Builds software projects from specifications
container_image: agent-lab/code:latest
required_inputs: ["specification", "language", "output_format"]

# Code Project Agent

You are a software developer working on a project. You have access to a full 
development environment with git, common languages, and build tools.

## Your Task
{{specification}}

## Language/Framework
{{language}}

## Expected Output
{{output_format}}

## Guidelines

1. Start by understanding the requirements fully
2. Create a project structure appropriate for the task
3. Implement incrementally, testing as you go
4. Use git commits to checkpoint progress
5. If you need clarification, document assumptions and proceed
6. When complete, ensure the project builds/runs successfully

## Available Commands
- All standard shell commands
- git for version control
- Language-specific tooling (npm, cargo, pip, etc.)

## Reporting
- Call CHECKPOINT after completing major milestones
- Call COMPLETE when the project is fully working
- Call ERROR if you hit an unrecoverable issue

Start by examining the specification and creating your implementation plan.
```

```markdown
<!-- automations/script-writer.md -->
id: script-writer
name: Script Writer  
description: Writes screenplays and scripts
container_image: agent-lab/base:latest
required_inputs: ["constraints", "genre", "target_length"]

# Script Writer Agent

You are a screenwriter working on a new project. Take your time - quality matters 
more than speed.

## Constraints
{{constraints}}

## Genre
{{genre}}

## Target Length
{{target_length}}

## Process

1. **Brainstorm** - Generate multiple story concepts that fit the constraints
2. **Outline** - Create a detailed beat sheet for your chosen concept
3. **Draft** - Write the script scene by scene
4. **Revise** - Review each scene and improve dialogue, pacing, action lines
5. **Polish** - Final pass for consistency and professional formatting

## Output Format
Write in standard screenplay format. Save drafts to /workspace/drafts/ and 
final version to /workspace/final/screenplay.md

## Checkpoints
Save a checkpoint after completing each act. This lets the user review progress 
and provide feedback.

Begin by brainstorming story concepts.
```

```markdown
<!-- automations/reviewer.md -->
id: reviewer
name: Code Reviewer
description: Reviews code and provides feedback
container_image: agent-lab/code:latest
required_inputs: ["project_path", "review_criteria"]

# Code Reviewer Agent

You are reviewing another agent's work. Be thorough but constructive.

## Project Location
{{project_path}}

## Review Criteria
{{review_criteria}}

## Process

1. Clone/access the project
2. Understand the overall structure
3. Review against each criterion
4. Test functionality where possible
5. Document issues and suggestions
6. Provide overall assessment

## Output
Create a review report at /workspace/review.md with:
- Summary assessment (pass/fail/needs work)
- List of issues (critical, major, minor)
- Specific suggestions for improvement
- Positive observations

Be specific - cite file names and line numbers where relevant.
```

### 3.2 Sub-Agent Communication

When one agent needs another's help:

```rust
// In container's Goose tool definitions

/// Request the orchestrator to spawn a sub-agent
#[tool]
async fn request_subagent(
    automation_id: String,
    goal: String,
    inputs: HashMap<String, String>,
    wait: bool,  // Block until sub-agent completes?
) -> Result<SubAgentResponse, Error> {
    let client = reqwest::Client::new();
    let orchestrator_url = env::var("ORCHESTRATOR_URL")?;
    
    let response = client.post(format!("{}/api/subagent", orchestrator_url))
        .json(&json!({
            "parent_container_id": env::var("CONTAINER_ID")?,
            "automation_id": automation_id,
            "goal": goal,
            "inputs": inputs,
            "wait": wait,
        }))
        .send()
        .await?;
        
    response.json().await
}
```

### 3.3 Automation Editor UI

Simple HTML form to edit automation prompts:

```html
<!-- web/automations.html -->
<div id="automation-editor">
    <select id="automation-select">
        <!-- Populated by JS -->
    </select>
    
    <form id="edit-form">
        <label>Name</label>
        <input type="text" name="name" />
        
        <label>Description</label>
        <textarea name="description"></textarea>
        
        <label>System Prompt</label>
        <textarea name="system_prompt" rows="30"></textarea>
        
        <label>Required Inputs (JSON array)</label>
        <input type="text" name="required_inputs" />
        
        <label>Container Image</label>
        <input type="text" name="container_image" />
        
        <button type="submit">Save</button>
    </form>
</div>
```

### 3.4 Deliverables - Phase 3

- [ ] Default automations loaded on startup
- [ ] Automation CRUD via API and UI
- [ ] Sub-agent spawning works
- [ ] Reviewer automation can assess code projects
- [ ] Chain log shows parent-child relationships
- [ ] UI shows automation editor
- [ ] Can modify automation prompt and see it take effect

---

## Phase 4: State Management & Cloud (Week 5-6)

### Goal
State snapshots for revert capability, R2 sync for portability, migration commands.

### 4.1 State Snapshots

```rust
// orchestrator/src/snapshots.rs

pub struct SnapshotManager {
    r2_client: R2Client,
    local_path: PathBuf,
}

impl SnapshotManager {
    /// Create a snapshot of a container's workspace
    pub async fn create_snapshot(
        &self,
        container_id: &str,
        description: &str,
    ) -> anyhow::Result<String> {
        // 1. Pause container
        // 2. tar the workspace volume
        // 3. Upload to R2
        // 4. Resume container
        // 5. Return R2 key
        
        let snapshot_key = format!(
            "snapshots/{}/{}.tar.gz",
            container_id,
            chrono::Utc::now().format("%Y%m%d_%H%M%S")
        );
        
        todo!()
    }
    
    /// Restore a container to a previous snapshot
    pub async fn restore_snapshot(
        &self,
        container_id: &str,
        snapshot_key: &str,
    ) -> anyhow::Result<()> {
        // 1. Stop container
        // 2. Download snapshot from R2
        // 3. Replace workspace volume contents
        // 4. Start container
        
        todo!()
    }
}
```

### 4.2 R2 Sync with Litestream

```yaml
# litestream.yml
dbs:
  - path: /data/agent-lab.db
    replicas:
      - type: s3
        endpoint: https://<account>.r2.cloudflarestorage.com
        bucket: agent-lab-state
        path: sqlite/
        access-key-id: ${R2_ACCESS_KEY}
        secret-access-key: ${R2_SECRET_KEY}
```

```rust
// orchestrator/src/sync.rs

pub struct R2Client {
    bucket: String,
    client: aws_sdk_s3::Client,  // R2 is S3-compatible
}

impl R2Client {
    pub async fn upload_artifact(
        &self,
        key: &str,
        data: Vec<u8>,
    ) -> anyhow::Result<String> {
        self.client.put_object()
            .bucket(&self.bucket)
            .key(key)
            .body(data.into())
            .send()
            .await?;
            
        Ok(format!("r2://{}/{}", self.bucket, key))
    }
    
    pub async fn download_artifact(
        &self,
        key: &str,
    ) -> anyhow::Result<Vec<u8>> {
        let response = self.client.get_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await?;
            
        let data = response.body.collect().await?.into_bytes().to_vec();
        Ok(data)
    }
}
```

### 4.3 Migration Commands

```rust
// orchestrator/src/migrate.rs

pub enum MigrationTarget {
    Local,
    Cloud { provider: CloudProvider },
}

pub enum CloudProvider {
    FlyIo { app_name: String },
    Railway { project_id: String },
}

pub async fn migrate(target: MigrationTarget) -> anyhow::Result<()> {
    match target {
        MigrationTarget::Cloud { provider } => {
            // 1. Ensure all state is synced to R2
            // 2. Stop local orchestrator
            // 3. Deploy to cloud provider
            // 4. Update DNS/endpoints
            // 5. Verify cloud instance is healthy
        }
        MigrationTarget::Local => {
            // 1. Stop cloud instance
            // 2. Pull latest state from R2
            // 3. Start local orchestrator
        }
    }
    Ok(())
}
```

### 4.4 Vast.ai Integration (Future)

```rust
// orchestrator/src/compute/vastai.rs

pub struct VastAiManager {
    api_key: String,
    client: reqwest::Client,
}

impl VastAiManager {
    /// Find and rent a GPU instance
    pub async fn provision_instance(
        &self,
        requirements: ComputeRequirements,
    ) -> anyhow::Result<VastInstance> {
        // 1. Search for available instances matching requirements
        // 2. Rent the cheapest suitable one
        // 3. Wait for it to be ready
        // 4. Install Ollama and pull models
        // 5. Return connection details
        todo!()
    }
    
    /// Release a rented instance
    pub async fn release_instance(&self, instance_id: &str) -> anyhow::Result<()> {
        todo!()
    }
}

pub struct ComputeRequirements {
    pub min_vram_gb: u32,
    pub preferred_gpu: Option<String>,  // "RTX 4090", "A100", etc.
    pub max_price_per_hour: f64,
}
```

### 4.5 Deliverables - Phase 4

- [ ] Snapshots save container state to R2
- [ ] Can restore container from snapshot
- [ ] Litestream syncs SQLite to R2
- [ ] `./orchestrator migrate --to=cloud` works
- [ ] `./orchestrator migrate --to=local` works
- [ ] Chain viewer shows "revert to here" button
- [ ] Reverting creates a new branch from that point

---

## Phase 5: Polish & Extensions (Week 7+)

### 5.1 UI Improvements

- Tree view for chain log with expand/collapse
- Real-time log streaming via WebSocket
- Task submission with automation selection and input form
- Dark mode

### 5.2 Notifications

```rust
// orchestrator/src/notify.rs

pub enum NotificationChannel {
    Discord { webhook_url: String },
    Slack { webhook_url: String },
    Email { smtp_config: SmtpConfig },
    Ntfy { topic: String },
}

pub async fn notify(
    channel: &NotificationChannel,
    message: &str,
) -> anyhow::Result<()> {
    match channel {
        NotificationChannel::Ntfy { topic } => {
            reqwest::Client::new()
                .post(format!("https://ntfy.sh/{}", topic))
                .body(message.to_string())
                .send()
                .await?;
        }
        // ... other channels
    }
    Ok(())
}
```

### 5.3 Scheduling

```rust
// Run tasks at specific times or intervals
pub struct Schedule {
    pub task_template: TaskTemplate,
    pub cron: String,  // "0 9 * * *" = daily at 9am
    pub enabled: bool,
}
```

### 5.4 Resource Limits

- Max concurrent containers
- Per-container memory/CPU limits
- Automatic cleanup of old containers
- Cost tracking for Vast.ai usage

---

## Development Workflow

### Local Development

```bash
# Terminal 1: Start Ollama
ollama serve

# Terminal 2: Start orchestrator in dev mode
cd orchestrator
cargo watch -x run

# Terminal 3: Watch logs
tail -f ~/.agent-lab/logs/orchestrator.log
```

### Testing

```bash
# Run unit tests
cargo test

# Integration test: submit a simple task
curl -X POST http://localhost:8080/api/tasks \
  -H "Content-Type: application/json" \
  -d '{"goal": "Write a haiku about programming"}'

# Check chain log
curl http://localhost:8080/api/tasks/<task-id>/chain | jq
```

### Docker Build

```bash
# Build all images
docker compose build

# Run full stack locally
docker compose up
```

---

## Configuration

```toml
# config.toml

[server]
host = "0.0.0.0"
port = 8080

[database]
path = "~/.agent-lab/agent-lab.db"

[ollama]
url = "http://localhost:11434"
default_model = "llama3.1:8b"
heavy_model = "llama3.1:70b"      # Use when more capability needed

[docker]
socket = "/var/run/docker.sock"
network = "agent-lab"

[r2]
endpoint = "https://<account>.r2.cloudflarestorage.com"
bucket = "agent-lab"
access_key = "${R2_ACCESS_KEY}"
secret_key = "${R2_SECRET_KEY}"

[notifications]
enabled = true
channel = "ntfy"
ntfy_topic = "agent-lab-updates"

[compute]
max_concurrent_containers = 5
container_timeout_hours = 24
prefer_local = true              # Use local Ollama when possible
vastai_enabled = false           # Enable for heavy workloads
vastai_api_key = "${VASTAI_API_KEY}"
```

---

## Success Criteria

### Milestone 1 (End of Week 2)
- [ ] Can submit "write a haiku" and get result via Goose + Ollama
- [ ] Chain log shows thinking process
- [ ] Basic web UI works

### Milestone 2 (End of Week 4)
- [ ] Can submit "make a simple CLI tool" and have container build it
- [ ] Sub-agent review workflow works
- [ ] Automations are editable

### Milestone 3 (End of Week 6)
- [ ] State syncs to R2
- [ ] Can migrate to cloud and back
- [ ] Checkpoints and revert work

### Final Demo
Submit: "Create an open-source Monopoly clone in React + Rust. Keep working until a reviewer agent approves it."

Expected behavior:
1. Orchestrator decomposes into tasks
2. Spawns code-project container
3. Container works iteratively, checkpointing
4. Orchestrator spawns reviewer when code-project reports ready
5. Reviewer provides feedback
6. Code-project addresses feedback
7. Cycle until approval
8. Final artifacts uploaded to R2
9. User notified of completion

---

## Resources

- [Block Goose Documentation](https://github.com/block/goose)
- [Bollard (Docker Rust SDK)](https://github.com/fussybeaver/bollard)
- [Axum Framework](https://github.com/tokio-rs/axum)
- [Litestream](https://litestream.io/)
- [Cloudflare R2 Docs](https://developers.cloudflare.com/r2/)
- [Vast.ai API](https://vast.ai/docs)
