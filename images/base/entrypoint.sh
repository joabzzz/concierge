#!/bin/bash
set -e

echo "=== Concierge Agent Container (Goose + Beads) ==="
echo "Task ID: $TASK_ID"
echo "Container ID: $CONTAINER_ID"
echo "Goal: $GOAL"
echo "Provider: ${GOOSE_PROVIDER:-anthropic}"
echo "Model: ${GOOSE_MODEL:-claude-haiku-4-5-20251001}"
echo "================================================="

# Create workspace
mkdir -p /workspace/output
cd /workspace

# Verify Goose is installed
if ! command -v goose &> /dev/null; then
    echo "ERROR: Goose is not installed!"
    curl -s -X POST "${ORCHESTRATOR_URL}/api/containers/${CONTAINER_ID}/report" \
        -H "Content-Type: application/json" \
        -d '{"entry_type": "error", "content": {"error": "Goose not installed"}, "reasoning": "Container setup failed"}' || true
    exit 1
fi
GOOSE_VERSION=$(goose --version 2>/dev/null || echo "unknown")
echo "Goose version: $GOOSE_VERSION"

# Verify Beads is installed
if command -v bd &> /dev/null; then
    BEADS_VERSION=$(bd --version 2>/dev/null || echo "unknown")
    echo "Beads version: $BEADS_VERSION"
    BEADS_AVAILABLE=true
else
    echo "WARNING: Beads (bd) not installed - continuing without task tracking"
    BEADS_AVAILABLE=false
fi

# Configure Goose provider and model (defaults passed from orchestrator)
export GOOSE_PROVIDER="${GOOSE_PROVIDER:-anthropic}"
export GOOSE_MODEL="${GOOSE_MODEL:-claude-haiku-4-5-20251001}"

# Validate provider-specific requirements
if [ "$GOOSE_PROVIDER" = "anthropic" ]; then
    if [ -z "$ANTHROPIC_API_KEY" ]; then
        echo "ERROR: ANTHROPIC_API_KEY not set (required for anthropic provider)"
        curl -s -X POST "${ORCHESTRATOR_URL}/api/containers/${CONTAINER_ID}/report" \
            -H "Content-Type: application/json" \
            -d '{"entry_type": "error", "content": {"error": "ANTHROPIC_API_KEY not set"}, "reasoning": "Missing API key for anthropic provider"}' || true
        exit 1
    fi
elif [ "$GOOSE_PROVIDER" = "ollama" ]; then
    # For Ollama, ensure OLLAMA_HOST is set (passed from orchestrator)
    export OLLAMA_HOST="${OLLAMA_HOST:-http://host.docker.internal:11434}"
    echo "Ollama host: $OLLAMA_HOST"
else
    echo "ERROR: Unknown GOOSE_PROVIDER: $GOOSE_PROVIDER"
    curl -s -X POST "${ORCHESTRATOR_URL}/api/containers/${CONTAINER_ID}/report" \
        -H "Content-Type: application/json" \
        -d "{\"entry_type\": \"error\", \"content\": {\"error\": \"Unknown provider: ${GOOSE_PROVIDER}\"}, \"reasoning\": \"Invalid provider configuration\"}" || true
    exit 1
fi

# Create Goose config directory and config file
mkdir -p /root/.config/goose
cat > /root/.config/goose/config.yaml << EOF
GOOSE_PROVIDER: "${GOOSE_PROVIDER}"
GOOSE_MODEL: "${GOOSE_MODEL}"
GOOSE_MODE: "auto"

extensions:
  developer:
    bundled: true
    enabled: true
    name: developer
    timeout: 300
    type: builtin
EOF

# Goose settings for headless mode
export GOOSE_MODE=auto
export GOOSE_CLI_MIN_PRIORITY=0

# Report start with verification info
curl -s -X POST "${ORCHESTRATOR_URL}/api/containers/${CONTAINER_ID}/report" \
    -H "Content-Type: application/json" \
    -d "{\"entry_type\": \"spawn\", \"content\": {\"message\": \"Container started\", \"goose_version\": \"${GOOSE_VERSION}\", \"beads_available\": ${BEADS_AVAILABLE}, \"model\": \"${GOOSE_MODEL}\", \"provider\": \"${GOOSE_PROVIDER}\"}, \"reasoning\": \"Initializing Goose agent\"}" || true

echo ""
echo "Starting Goose in headless mode..."
echo ""

# Initialize git for beads if available
if command -v bd &> /dev/null; then
    git init -q 2>/dev/null || true
    git config user.email "agent@concierge" 2>/dev/null || true
    git config user.name "Concierge Agent" 2>/dev/null || true
    bd init --stealth 2>/dev/null || true
    echo "Beads initialized for task tracking"
fi

# Build the goal prompt with instructions
FULL_PROMPT="You are an autonomous agent completing a task.

GOAL: ${GOAL}

WORKSPACE:
- Working directory: /workspace
- Output directory: /workspace/output (put ALL deliverables here)
- For web projects: create index.html as the entry point

TOOLING:
- Python: ALWAYS use 'uv' for Python projects
  - Create projects: uv init myproject
  - Add dependencies: uv add package_name
  - Run scripts: uv run python script.py
  - Run commands: uv run pytest, uv run black, etc.
  - NEVER use pip, python3 -m pip, or bare python3 commands
- Node.js: Use pnpm (preferred), npm, or npx
- Rust: Use cargo

INSTRUCTIONS:
1. Break down the goal into phases
2. Work through each phase systematically
3. Create all files in /workspace/output/
4. Test your work before finishing
5. Ensure everything is complete and functional

IMPORTANT:
- Do NOT start any servers or long-running processes
- Create complete, working deliverables
- For web apps, ensure they work as standalone HTML/CSS/JS
- For Python projects, always use uv (never pip or bare python3)

Begin working on the goal now."

# Run Goose in headless mode
goose run --no-session -t "$FULL_PROMPT" 2>&1 | tee /workspace/agent_output.log
EXIT_CODE=${PIPESTATUS[0]}

# Report completion or error
if [ $EXIT_CODE -eq 0 ]; then
    # Count files created
    FILE_COUNT=$(find /workspace/output -type f 2>/dev/null | wc -l)

    curl -s -X POST "${ORCHESTRATOR_URL}/api/containers/${CONTAINER_ID}/report" \
        -H "Content-Type: application/json" \
        -d "{\"entry_type\": \"complete\", \"content\": {\"summary\": \"Task completed\", \"files_created\": ${FILE_COUNT}}, \"reasoning\": \"Goose finished successfully\"}" || true
else
    curl -s -X POST "${ORCHESTRATOR_URL}/api/containers/${CONTAINER_ID}/report" \
        -H "Content-Type: application/json" \
        -d "{\"entry_type\": \"error\", \"content\": {\"error\": \"Goose exited with code ${EXIT_CODE}\"}, \"reasoning\": \"Agent failed\"}" || true
fi

# Check what was created
echo ""
echo "=== Files created ==="
find /workspace/output -type f 2>/dev/null | head -30 || echo "No files in output/"
ls -la /workspace/output/ 2>/dev/null || true

echo ""
echo "=== Agent finished with exit code $EXIT_CODE ==="

# Start a simple HTTP server to serve the output files
# This keeps the container running so you can view the results
if [ "$EXIT_CODE" -eq 0 ] && [ -d "/workspace/output" ] && [ "$(ls -A /workspace/output 2>/dev/null)" ]; then
    echo ""
    echo "========================================"
    echo "=== Starting HTTP server on port 8000 ==="
    echo "========================================"
    echo ""
    echo "View your app at: http://localhost:8000"
    echo "(Container will stay running until you stop it)"
    echo ""
    cd /workspace/output
    # Use python from /opt/venv (already in PATH)
    python -m http.server 8000
else
    exit $EXIT_CODE
fi
