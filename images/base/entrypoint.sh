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

# Discover Agent Skills if available
SKILLS_BLOCK=""
SKILLS_DIR="/opt/agent-skills/skills"
if [ -d "$SKILLS_DIR" ]; then
    echo "Discovering Agent Skills..."
    SKILLS_BLOCK="<available_skills>"
    for skill_dir in "$SKILLS_DIR"/*/; do
        skill_md="${skill_dir}SKILL.md"
        if [ -f "$skill_md" ]; then
            skill_name=$(sed -n 's/^name: *//p' "$skill_md" | head -1 | tr -d '"' | tr -d "'")
            skill_desc=$(sed -n 's/^description: *//p' "$skill_md" | head -1 | tr -d '"' | tr -d "'")
            if [ -n "$skill_name" ] && [ -n "$skill_desc" ]; then
                SKILLS_BLOCK="${SKILLS_BLOCK}
  <skill>
    <name>${skill_name}</name>
    <description>${skill_desc}</description>
    <location>${skill_md}</location>
  </skill>"
                echo "  Found skill: ${skill_name}"
            fi
        fi
    done
    SKILLS_BLOCK="${SKILLS_BLOCK}
</available_skills>"
    SKILL_COUNT=$(echo "$SKILLS_BLOCK" | grep -c "<name>")
    echo "Loaded ${SKILL_COUNT} skills"
fi

# Build skills instructions if any were found
SKILLS_INSTRUCTIONS=""
if [ -n "$SKILLS_BLOCK" ] && [ "$SKILLS_BLOCK" != "<available_skills>
</available_skills>" ]; then
    SKILLS_INSTRUCTIONS="
${SKILLS_BLOCK}

You have access to Agent Skills listed above. When a task matches a skill's description, read the full SKILL.md file at the given location (e.g. cat <location>) to get detailed instructions, then follow them. Skills may include scripts, references, and assets in sibling directories you can use."
fi

# Build the goal prompt with instructions
FULL_PROMPT="GOAL: ${GOAL}
${SKILLS_INSTRUCTIONS}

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

# Report chain entries from Goose's stream-json output
report_chain_entry() {
    local entry_type="$1"
    local content="$2"
    local reasoning="$3"
    curl -s -X POST "${ORCHESTRATOR_URL}/api/containers/${CONTAINER_ID}/report" \
        -H "Content-Type: application/json" \
        -d "{\"entry_type\": \"${entry_type}\", \"content\": ${content}, \"reasoning\": ${reasoning}}" || true
}

# Run Goose in headless mode with stream-json for structured output parsing
# Use a helper script to buffer and parse the stream, avoiding per-token chain entries
cat > /tmp/parse_goose_stream.sh << 'PARSE_EOF'
#!/bin/bash
# Buffers assistant text across streamed chunks and flushes as a single
# "think" entry when the role/type changes (e.g. tool_use or tool result).

ORCHESTRATOR_URL="$1"
CONTAINER_ID="$2"

post_entry() {
    local etype="$1" content="$2"
    curl -s -X POST "${ORCHESTRATOR_URL}/api/containers/${CONTAINER_ID}/report" \
        -H "Content-Type: application/json" \
        -d "{\"entry_type\":\"${etype}\",\"content\":${content},\"reasoning\":null}" || true
}

flush_think() {
    if [ -n "$THINK_BUF" ] && [ ${#THINK_BUF} -gt 5 ]; then
        local summary
        summary=$(printf '%s' "$THINK_BUF" | head -c 800 | jq -Rs '.')
        post_entry "think" "{\"message\":${summary}}"
    fi
    THINK_BUF=""
}

THINK_BUF=""
LAST_TOOL_RESULT=""

while IFS= read -r line; do
    echo "$line" >> /workspace/agent_output.log
    [ -z "$line" ] && continue

    event_type=$(echo "$line" | jq -r '.type // empty' 2>/dev/null)
    [ -z "$event_type" ] && continue

    case "$event_type" in
        message)
            role=$(echo "$line" | jq -r '.message.role // "unknown"' 2>/dev/null)
            content_type=$(echo "$line" | jq -r '(.message.content[0].type // "text")' 2>/dev/null)

            if [ "$role" = "assistant" ]; then
                case "$content_type" in
                    tool_use)
                        # Flush any buffered thinking before reporting tool use
                        flush_think

                        # Report each tool_use block in this message
                        tool_count=$(echo "$line" | jq '[.message.content[] | select(.type=="tool_use")] | length' 2>/dev/null)
                        i=0
                        while [ "$i" -lt "${tool_count:-0}" ]; do
                            tool_name=$(echo "$line" | jq -r ".message.content[$i].name // \"tool\"" 2>/dev/null)
                            tool_input=$(echo "$line" | jq -c ".message.content[$i].input // {}" 2>/dev/null)
                            # Truncate large inputs (e.g. file writes)
                            if [ ${#tool_input} -gt 1000 ]; then
                                tool_input=$(echo "$tool_input" | head -c 1000 | jq -Rs '.')
                                post_entry "execute" "{\"action\":\"${tool_name}\",\"input_preview\":${tool_input}}"
                            else
                                post_entry "execute" "{\"action\":\"${tool_name}\",\"input\":${tool_input}}"
                            fi
                            i=$((i + 1))
                        done
                        ;;
                    *)
                        # Accumulate assistant text into buffer
                        text=$(echo "$line" | jq -r '[.message.content[] | select(.type=="text") | .text] | join("")' 2>/dev/null)
                        if [ -n "$text" ]; then
                            THINK_BUF="${THINK_BUF}${text}"
                        fi
                        ;;
                esac
            elif [ "$role" = "tool" ]; then
                # Flush thinking before tool results
                flush_think

                # Summarise tool result (first 300 chars)
                result_text=$(echo "$line" | jq -r '[.message.content[] | select(.type=="text") | .text] | join("")' 2>/dev/null | head -c 300)
                if [ -n "$result_text" ]; then
                    # Deduplicate consecutive identical tool results
                    if [ "$result_text" != "$LAST_TOOL_RESULT" ]; then
                        result_json=$(printf '%s' "$result_text" | jq -Rs '.')
                        post_entry "execute" "{\"result\":${result_json}}"
                        LAST_TOOL_RESULT="$result_text"
                    fi
                fi
            fi
            ;;
        notification)
            flush_think
            notif_msg=$(echo "$line" | jq -r '.log.message // .progress.message // "progress"' 2>/dev/null)
            progress=$(echo "$line" | jq -r '.progress.progress // empty' 2>/dev/null)
            if [ -n "$progress" ]; then
                notif_json=$(printf '%s' "$notif_msg" | jq -Rs '.')
                post_entry "checkpoint" "{\"message\":${notif_json},\"progress\":${progress}}"
            fi
            ;;
        error)
            flush_think
            err_msg=$(echo "$line" | jq -r '.error // "unknown error"' 2>/dev/null)
            err_json=$(printf '%s' "$err_msg" | jq -Rs '.')
            post_entry "error" "{\"error\":${err_json}}"
            ;;
        complete)
            flush_think
            ;;
    esac
done

# Flush any remaining buffered text
flush_think
PARSE_EOF
chmod +x /tmp/parse_goose_stream.sh

# Disable set -e for the pipeline so we can capture PIPESTATUS
set +e
goose run --no-session \
    --with-builtin developer \
    --provider "${GOOSE_PROVIDER}" \
    --model "${GOOSE_MODEL}" \
    --max-turns 30 \
    --output-format stream-json \
    -t "$FULL_PROMPT" 2>/workspace/goose_stderr.log \
    | bash /tmp/parse_goose_stream.sh "$ORCHESTRATOR_URL" "$CONTAINER_ID"
EXIT_CODE=${PIPESTATUS[0]}
set -e

# Also capture stderr for debugging
if [ -f /workspace/goose_stderr.log ]; then
    cat /workspace/goose_stderr.log >> /workspace/agent_output.log
fi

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
