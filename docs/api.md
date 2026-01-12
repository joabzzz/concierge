# API Reference

Concierge exposes a REST API on port 8080 (configurable).

Base URL: `http://localhost:8080/api`

## Tasks

### Create Task

```http
POST /api/tasks
Content-Type: application/json

{
  "goal": "string (required)",
  "automation_id": "string (optional)",
  "parent_id": "string (optional)",
  "inputs": "object (optional)"
}
```

**Response**: `201 Created`
```json
{
  "id": "uuid",
  "parent_id": null,
  "goal": "string",
  "status": "pending",
  "automation_id": null,
  "inputs": null,
  "result": null,
  "error": null,
  "created_at": "2026-01-09 12:00:00",
  "started_at": null,
  "completed_at": null
}
```

### List Tasks

```http
GET /api/tasks
GET /api/tasks?status=pending|running|completed|failed|cancelled
```

**Response**: `200 OK`
```json
[
  {
    "id": "uuid",
    "goal": "string",
    "status": "completed",
    ...
  }
]
```

### Get Task

```http
GET /api/tasks/{id}
```

**Response**: `200 OK` or `404 Not Found`

### Cancel Task

```http
DELETE /api/tasks/{id}
```

**Response**: `200 OK` or `404 Not Found`

### Get Task Chain Log

```http
GET /api/tasks/{id}/chain
```

**Response**: `200 OK`
```json
[
  {
    "id": "uuid",
    "task_id": "uuid",
    "parent_entry_id": null,
    "sequence_num": 0,
    "timestamp": "2026-01-09 12:00:00",
    "actor": "orchestrator",
    "entry_type": "think",
    "content": "{\"response\": \"...\"}",
    "reasoning": "Analyzing the request",
    "state_snapshot_key": null,
    "metadata": null
  }
]
```

---

## Automations

### List Automations

```http
GET /api/automations
```

**Response**: `200 OK`
```json
[
  {
    "id": "code-project",
    "name": "Code Project",
    "description": "Full software development agent",
    "system_prompt": "# Code Project Agent\n...",
    "required_inputs": null,
    "container_image": "concierge-code:latest",
    "created_at": "2026-01-09 12:00:00",
    "updated_at": "2026-01-09 12:00:00"
  }
]
```

### Get Automation

```http
GET /api/automations/{id}
```

**Response**: `200 OK` or `404 Not Found`

### Create Automation

```http
POST /api/automations
Content-Type: application/json

{
  "id": "string (required, unique)",
  "name": "string (required)",
  "description": "string (optional)",
  "system_prompt": "string (required)",
  "required_inputs": ["string"] (optional),
  "container_image": "string (optional, default: concierge-base:latest)"
}
```

**Response**: `201 Created`

### Update Automation

```http
PUT /api/automations/{id}
Content-Type: application/json

{
  "name": "string (optional)",
  "description": "string (optional)",
  "system_prompt": "string (optional)",
  "required_inputs": ["string"] (optional),
  "container_image": "string (optional)"
}
```

**Response**: `200 OK` or `404 Not Found`

### Delete Automation

```http
DELETE /api/automations/{id}
```

**Response**: `200 OK` or `404 Not Found`

---

## Containers

### List Containers

```http
GET /api/containers
```

**Response**: `200 OK` (or `503 Service Unavailable` if Docker not available)
```json
[
  {
    "id": "uuid",
    "name": "/concierge-abc123",
    "image": "concierge-base:latest",
    "status": "Exited (0) 5 minutes ago",
    "created": 1704812400
  }
]
```

### Spawn Container

```http
POST /api/containers/spawn
Content-Type: application/json

{
  "task_id": "string (required)",
  "goal": "string (required)",
  "system_prompt": "string (optional)",
  "image": "string (optional, default: concierge-base:latest)"
}
```

**Response**: `200 OK`
```json
{
  "container_id": "uuid"
}
```

### Get Container

```http
GET /api/containers/{id}
```

**Response**: `200 OK`
```json
{
  "id": "uuid",
  "logs": [
    "=== Concierge Agent Container ===\n",
    "Task ID: ...\n",
    "..."
  ]
}
```

### Get Container Logs

```http
GET /api/containers/{id}/logs
GET /api/containers/{id}/logs?tail=50
```

**Response**: `200 OK`
```json
[
  "line 1\n",
  "line 2\n"
]
```

### Stop Container

```http
DELETE /api/containers/{id}
```

**Response**: `200 OK`

### Container Report

Called by containers to report progress:

```http
POST /api/containers/{id}/report
Content-Type: application/json

{
  "entry_type": "think|execute|spawn|complete|error",
  "content": { ... },
  "reasoning": "string (optional)"
}
```

**Response**: `200 OK`

### Spawn Sub-Agent

Called by containers to spawn child containers:

```http
POST /api/containers/{parent_id}/spawn
Content-Type: application/json

{
  "goal": "string (required)",
  "automation_id": "string (optional)",
  "system_prompt": "string (optional)"
}
```

**Response**: `200 OK`
```json
{
  "container_id": "uuid"
}
```

---

## Chain

### Get Chain Entry

```http
GET /api/chain/{id}
```

**Response**: `200 OK` or `404 Not Found`

---

## System

### Status Check

```http
GET /api/status
```

**Response**: `200 OK`
```json
{
  "status": "ok",
  "version": "0.1.0",
  "docker": true
}
```

---

## Error Responses

All endpoints may return:

```json
{
  "error": "Description of what went wrong"
}
```

Status codes:
- `400 Bad Request`: Invalid input
- `404 Not Found`: Resource doesn't exist
- `500 Internal Server Error`: Server error
- `503 Service Unavailable`: Docker not available (container endpoints)

---

## Examples

### Complete Workflow

```bash
# 1. Create a task
TASK=$(curl -s -X POST http://localhost:8080/api/tasks \
  -H "Content-Type: application/json" \
  -d '{"goal": "Write a hello world script", "automation_id": "script-writer"}')
TASK_ID=$(echo $TASK | jq -r '.id')

# 2. Wait for completion
sleep 10

# 3. Check status
curl -s http://localhost:8080/api/tasks/$TASK_ID | jq '.status'

# 4. View chain log
curl -s http://localhost:8080/api/tasks/$TASK_ID/chain | jq '.'

# 5. List containers used
curl -s http://localhost:8080/api/containers | jq '.'
```

### Custom Automation Workflow

```bash
# 1. Create custom automation
curl -X POST http://localhost:8080/api/automations \
  -H "Content-Type: application/json" \
  -d '{
    "id": "haiku-writer",
    "name": "Haiku Writer",
    "description": "Writes haikus on any topic",
    "system_prompt": "You are a haiku poet. Write a haiku about the given topic. Format: three lines with 5-7-5 syllables.",
    "container_image": "concierge-base:latest"
  }'

# 2. Use it
curl -X POST http://localhost:8080/api/tasks \
  -H "Content-Type: application/json" \
  -d '{
    "goal": "Write a haiku about containers",
    "automation_id": "haiku-writer"
  }'
```
