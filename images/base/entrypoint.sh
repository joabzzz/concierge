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

# Goose settings for headless mode - auto mode means tools execute without approval
export GOOSE_MODE=auto
export GOOSE_CLI_MIN_PRIORITY=0

# Verify mode is set
echo "Goose mode: $GOOSE_MODE"
goose configure 2>/dev/null || true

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
FULL_PROMPT="GOAL: ${GOAL}

You MUST immediately start creating files. Do NOT just make a plan or todo list.

Write all files to /workspace/output/. For web projects, create index.html as the entry point.

CRITICAL: Do NOT run 'rm -rf /workspace/output' or recreate the output directory. It is a mounted volume. Just write files directly into it.

Tooling: Use 'uv' for Python (never pip), pnpm/npm for Node.js, cargo for Rust.

RULES:
- Do NOT start servers or long-running processes
- Do NOT just plan - actually create the files NOW
- Create complete, fully functional deliverables
- For web apps, use inline CSS/JS in a single HTML file when possible
- Make sure all features actually work (event handlers, game logic, etc.)

Start writing code immediately."

# Run Goose in headless mode with developer extension enabled
goose run --no-session \
    --with-builtin developer \
    --provider "${GOOSE_PROVIDER}" \
    --model "${GOOSE_MODEL}" \
    --max-turns 30 \
    --debug \
    -t "$FULL_PROMPT" 2>&1 | tee /workspace/agent_output.log
EXIT_CODE=${PIPESTATUS[0]}

# Safety net: if the agent broke the bind mount by rm -rf'ing /workspace/output,
# the files end up in the container filesystem. Check and recover.
MOUNT_DEVICE=$(stat -c %d /workspace/output 2>/dev/null || echo "0")
PARENT_DEVICE=$(stat -c %d /workspace 2>/dev/null || echo "0")
if [ "$MOUNT_DEVICE" = "$PARENT_DEVICE" ] && [ "$MOUNT_DEVICE" != "0" ]; then
    echo "WARNING: Bind mount may have been broken. Checking for orphaned files..."
    # The mount was likely destroyed and recreated - files are lost to host
    # Nothing we can recover here, but log it
fi

# Count files created
FILE_COUNT=$(find /workspace/output -type f 2>/dev/null | wc -l)

# Report completion or error
if [ $EXIT_CODE -eq 0 ]; then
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

# Re-check file count after Goose run (files may have been created)
FILE_COUNT=$(find /workspace/output -type f 2>/dev/null | wc -l)

# Always start HTTP server to keep container visible in the UI.
# Serves output files if any exist, otherwise a status page.
if [ "$FILE_COUNT" -eq 0 ]; then
    mkdir -p /workspace/output
    cat > /workspace/output/index.html << 'STATUSEOF'
<!DOCTYPE html><html><body style="background:#1a1a2e;color:#eee;font-family:monospace;padding:2em">
<h1>Agent completed but produced no output files.</h1>
<p>Check container logs for details.</p>
</body></html>
STATUSEOF
fi

echo ""
echo "========================================"
echo "=== Starting HTTP server on port 8000 ==="
echo "========================================"
cd /workspace/output
python -m http.server 8000
