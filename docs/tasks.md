# Submitting Tasks

Tasks are the core unit of work in Concierge. Each task represents a goal you want the agent to accomplish.

## Creating Tasks

### Via Web UI

1. Open [http://localhost:8080](http://localhost:8080)
2. Enter your goal in the text area
3. (Optional) Select an automation from the dropdown
4. Click **Submit**

### Via API

```bash
curl -X POST http://localhost:8080/api/tasks \
  -H "Content-Type: application/json" \
  -d '{"goal": "Explain quantum computing in simple terms"}'
```

Response:
```json
{
  "id": "abc123-...",
  "goal": "Explain quantum computing in simple terms",
  "status": "pending",
  "created_at": "2026-01-09 12:00:00"
}
```

## Task Lifecycle

```
pending → running → completed
                  → failed
                  → cancelled
```

1. **pending**: Task is queued, waiting to be processed
2. **running**: Orchestrator is actively working on the task
3. **completed**: Task finished successfully
4. **failed**: Task encountered an error
5. **cancelled**: Task was manually cancelled

## Task Types

### Simple Tasks

For straightforward questions or tasks that don't require code execution:

```
What is the capital of France?
Summarize the benefits of meditation
```

These are processed directly by the orchestrator without spawning containers.

### Container Tasks

For complex tasks that benefit from isolated execution:

```
Write code to parse JSON files
Create a Python script that downloads images
Build a simple REST API
```

The orchestrator detects keywords like "write code", "create", "build", "implement" and spawns a container.

### Tasks with Explicit Automation

You can specify which automation to use:

**Web UI**: Select from the dropdown before submitting

**API**:
```bash
curl -X POST http://localhost:8080/api/tasks \
  -H "Content-Type: application/json" \
  -d '{
    "goal": "Review this code for security issues: def login(pw): ...",
    "automation_id": "code-reviewer"
  }'
```

## Viewing Task Progress

### Chain Log

Every task has a chain log showing the agent's thought process:

1. Click on a task in the Tasks list
2. The Chain Log panel shows all entries

Entry types:
- **think**: Agent reasoning/thinking
- **spawn**: Agent spawned a container or sub-agent
- **execute**: Agent executed an action
- **complete**: Task completed successfully
- **error**: An error occurred

### Task Details

```bash
# Get task details
curl http://localhost:8080/api/tasks/{task_id}

# Get chain log
curl http://localhost:8080/api/tasks/{task_id}/chain
```

## Filtering Tasks

### Web UI

Click the filter tabs above the task list:
- **All**: Show all tasks
- **Pending**: Tasks waiting to run
- **Running**: Currently executing
- **Completed**: Successfully finished
- **Failed**: Tasks that encountered errors

### API

```bash
# All tasks
curl http://localhost:8080/api/tasks

# Filter by status
curl http://localhost:8080/api/tasks?status=running
curl http://localhost:8080/api/tasks?status=completed
```

## Cancelling Tasks

### Web UI

Click the X button on a running task (not yet implemented in UI).

### API

```bash
curl -X DELETE http://localhost:8080/api/tasks/{task_id}
```

## Parent-Child Tasks

When a container spawns a sub-agent, a child task is created:

```json
{
  "id": "child-task-id",
  "parent_id": "parent-task-id",
  "goal": "Subtask: implement helper function",
  "status": "completed"
}
```

You can see the task hierarchy in the chain log where spawn entries show:
```json
{
  "action": "spawn_sub_agent",
  "child_task_id": "...",
  "child_container_id": "...",
  "goal": "..."
}
```

## Examples

### Research Task

```bash
curl -X POST http://localhost:8080/api/tasks \
  -H "Content-Type: application/json" \
  -d '{
    "goal": "Research the pros and cons of microservices architecture",
    "automation_id": "research-agent"
  }'
```

### Code Review Task

```bash
curl -X POST http://localhost:8080/api/tasks \
  -H "Content-Type: application/json" \
  -d '{
    "goal": "Review this code for bugs:\n\ndef divide(a, b):\n    return a / b",
    "automation_id": "code-reviewer"
  }'
```

### Script Writing Task

```bash
curl -X POST http://localhost:8080/api/tasks \
  -H "Content-Type: application/json" \
  -d '{
    "goal": "Write a bash script to backup my Documents folder"
  }'
```

The orchestrator will auto-detect "script" and use the script-writer automation.
