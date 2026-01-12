-- Initial schema for Agent Lab

-- Automation templates (editable prompts)
CREATE TABLE IF NOT EXISTS automations (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    system_prompt TEXT NOT NULL,
    required_inputs TEXT,  -- JSON array of required input names
    container_image TEXT NOT NULL DEFAULT 'agent-lab/base:latest',
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- High-level tasks submitted by user or spawned by agents
CREATE TABLE IF NOT EXISTS tasks (
    id TEXT PRIMARY KEY,
    parent_id TEXT REFERENCES tasks(id),
    goal TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',  -- pending, running, completed, failed, cancelled
    automation_id TEXT REFERENCES automations(id),
    inputs TEXT,       -- JSON: inputs for the automation
    result TEXT,       -- JSON: final output
    error TEXT,        -- Error message if failed
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    started_at TEXT,
    completed_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_tasks_status ON tasks(status);
CREATE INDEX IF NOT EXISTS idx_tasks_parent ON tasks(parent_id);

-- Chain log: every thought and action
CREATE TABLE IF NOT EXISTS chain_log (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES tasks(id),
    parent_entry_id TEXT REFERENCES chain_log(id),
    sequence_num INTEGER NOT NULL,  -- Order within task
    timestamp TEXT NOT NULL DEFAULT (datetime('now')),
    actor TEXT NOT NULL,            -- 'orchestrator', container_id, or automation name
    entry_type TEXT NOT NULL,       -- think, execute, spawn, checkpoint, complete, error
    content TEXT NOT NULL,          -- JSON: type-specific data
    reasoning TEXT,                 -- LLM's explanation for this action
    state_snapshot_key TEXT,        -- R2 key if checkpoint
    metadata TEXT                   -- JSON: additional context
);

CREATE INDEX IF NOT EXISTS idx_chain_task ON chain_log(task_id);
CREATE INDEX IF NOT EXISTS idx_chain_sequence ON chain_log(task_id, sequence_num);

-- Running containers
CREATE TABLE IF NOT EXISTS containers (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES tasks(id),
    docker_id TEXT,
    image TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',  -- pending, running, stopped, failed
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    started_at TEXT,
    stopped_at TEXT,
    exit_code INTEGER
);

CREATE INDEX IF NOT EXISTS idx_containers_task ON containers(task_id);
CREATE INDEX IF NOT EXISTS idx_containers_status ON containers(status);
